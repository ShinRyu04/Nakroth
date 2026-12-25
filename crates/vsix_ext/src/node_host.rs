//! Level 2 Lazy On-Demand Node.js VS Code Extension Host (~95% VS Code API Compatibility):
//! Spawns a lightweight `node` sidecar ONLY when installed JS `.vsix` extensions exist (0 MB idle).
//! Injects a rich `vscode` API shim (`commands`, `workspace` + persisted config/state, `window` +
//! real interactive `showQuickPick`/`showInputBox`/`createWebviewPanel`/`registerWebviewViewProvider`/
//! `registerCustomEditorProvider`/`registerTreeDataProvider`/`createTerminal`, `languages`, `env`, `l10n`)
//! and bridges events + RPC responses back and forth with Nakroth over newline-delimited JSON-RPC.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};

const NODE_HOST_SCRIPT: &str = r#"
'use strict';
const Module = require('module');
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');
const readline = require('readline');

function send(msg) {
  try { process.stdout.write(JSON.stringify(msg) + '\n'); } catch (_) {}
}

class EventEmitter {
  constructor() { this._listeners = []; }
  get event() {
    return (listener, thisArgs) => {
      const fn = thisArgs ? listener.bind(thisArgs) : listener;
      this._listeners.push(fn);
      return { dispose: () => { this._listeners = this._listeners.filter(l => l !== fn); } };
    };
  }
  fire(data) {
    for (const l of [...this._listeners]) {
      try {
        Promise.resolve(l(data)).catch(e => send({ type: 'log', level: 'error', message: String(e && e.stack || e) }));
      } catch (e) { send({ type: 'log', level: 'error', message: String(e && e.stack || e) }); }
    }
  }
  dispose() { this._listeners = []; }
}

class Disposable {
  constructor(fn) { this._fn = fn; }
  dispose() { if (this._fn) try { this._fn(); } catch (_) {} }
  static from(...ds) { return new Disposable(() => ds.forEach(d => d && d.dispose && d.dispose())); }
}

class Uri {
  constructor(scheme, authority, p, query, fragment) {
    this.scheme = scheme || 'file';
    this.authority = authority || '';
    this.path = p || '';
    this.fsPath = p || '';
    this.query = query || '';
    this.fragment = fragment || '';
  }
  toString(_skipEncoding) {
    if (this.scheme === 'nakroth-webview') {
      return this.path + (this.query ? '?' + this.query : '');
    }
    if (this.scheme === 'http' || this.scheme === 'https') {
      const auth = this.authority ? '//' + this.authority : '';
      return `${this.scheme}:${auth}${this.path}${this.query ? '?' + this.query : ''}${this.fragment ? '#' + this.fragment : ''}`;
    }
    if (this.scheme === 'file') {
      return 'file:///' + this.fsPath.replace(/\\/g, '/').replace(/^\/+/, '');
    }
    return `${this.scheme}://${this.authority}${this.path}${this.query ? '?' + this.query : ''}`;
  }
  with(c) {
    return new Uri(
      c.scheme ?? this.scheme,
      c.authority ?? this.authority,
      c.path ?? this.path,
      c.query ?? this.query,
      c.fragment ?? this.fragment
    );
  }
  static file(p) { return new Uri('file', '', p, '', ''); }
  static parse(s) {
    const str = String(s || '');
    if (str.startsWith('/__nakroth_file')) {
      const [p, q] = str.split('?');
      return new Uri('nakroth-webview', '', p, q || '', '');
    }
    if (str.startsWith('http://') || str.startsWith('https://')) {
      try {
        const u = new URL(str);
        return new Uri(u.protocol.replace(':', ''), u.host, u.pathname, u.search.replace(/^\?/, ''), u.hash.replace(/^#/, ''));
      } catch (_) {}
    }
    if (str.startsWith('file://')) return Uri.file(str.replace(/^file:\/\/\/?/, ''));
    return new Uri('file', '', str, '', '');
  }
  static joinPath(base, ...segs) { return Uri.file(path.join(base.fsPath || base.path || '', ...segs)); }
}

class Position {
  constructor(line, character) { this.line = line; this.character = character; }
  translate(dl = 0, dc = 0) { return new Position(Math.max(0, this.line + dl), Math.max(0, this.character + dc)); }
  with(l, c) { return new Position(l ?? this.line, c ?? this.character); }
  isEqual(o) { return o && this.line === o.line && this.character === o.character; }
  isBefore(o) { return o && (this.line < o.line || (this.line === o.line && this.character < o.character)); }
  isAfter(o) { return o && (this.line > o.line || (this.line === o.line && this.character > o.character)); }
  compareTo(o) { return this.isEqual(o) ? 0 : (this.isBefore(o) ? -1 : 1); }
}

class Range {
  constructor(start, end, endLine, endChar) {
    if (typeof start === 'number') {
      this.start = new Position(start, end);
      this.end = new Position(endLine, endChar);
    } else {
      this.start = start;
      this.end = end;
    }
  }
  get isEmpty() { return this.start.isEqual(this.end); }
  get isSingleLine() { return this.start.line === this.end.line; }
  contains(p) { return p && !p.isBefore(this.start) && !p.isAfter(this.end); }
}

class Selection extends Range {
  constructor(anchor, active, eL, eC) {
    super(anchor, active, eL, eC);
    this.anchor = this.start;
    this.active = this.end;
    if (this.active.isBefore(this.anchor)) [this.start, this.end] = [this.active, this.anchor];
  }
  get isReversed() { return this.active.isBefore(this.anchor); }
}

class TextEdit {
  constructor(range, newText) { this.range = range; this.newText = newText; }
  static replace(range, newText) { return new TextEdit(range, newText); }
  static insert(pos, newText) { return new TextEdit(new Range(pos, pos), newText); }
  static delete(range) { return new TextEdit(range, ''); }
}

class WorkspaceEdit {
  constructor() { this._edits = new Map(); }
  replace(uri, range, newText) { this._push(uri, TextEdit.replace(range, newText)); }
  insert(uri, pos, newText) { this._push(uri, TextEdit.insert(pos, newText)); }
  delete(uri, range) { this._push(uri, TextEdit.delete(range)); }
  set(uri, edits) { this._edits.set(uri.fsPath || String(uri), edits); }
  _push(uri, edit) {
    const k = uri.fsPath || String(uri);
    if (!this._edits.has(k)) this._edits.set(k, []);
    this._edits.get(k).push(edit);
  }
  entries() { return Array.from(this._edits.entries()).map(([k, v]) => [Uri.file(k), v]); }
}

const DiagnosticSeverity = { Error: 0, Warning: 1, Information: 2, Hint: 3 };
class Diagnostic {
  constructor(range, message, severity = 0) {
    this.range = range; this.message = message; this.severity = severity;
  }
}
const CompletionItemKind = {
  Text: 0, Method: 1, Function: 2, Constructor: 3, Field: 4, Variable: 5, Class: 6,
  Interface: 7, Module: 8, Property: 9, Unit: 10, Value: 11, Enum: 12, Keyword: 13,
  Snippet: 14, Color: 15, File: 16, Reference: 17, Folder: 18, EnumMember: 19,
  Constant: 20, Struct: 21, Event: 22, Operator: 23, TypeParameter: 24,
};
const CompletionTriggerKind = { Invoke: 0, TriggerCharacter: 1, TriggerForIncompleteCompletions: 2 };
const InlineCompletionTriggerKind = { Invoke: 0, Automatic: 1 };
class CompletionItem {
  constructor(label, kind = 0) {
    this.label = label;
    this.kind = kind;
    this.detail = undefined;
    this.documentation = undefined;
    this.sortText = undefined;
    this.filterText = undefined;
    this.insertText = undefined;
    this.range = undefined;
    this.additionalTextEdits = undefined;
    this.commitCharacters = undefined;
    this.preselect = false;
  }
}
class CompletionList {
  constructor(items = [], isIncomplete = false) {
    this.items = Array.isArray(items) ? items : [];
    this.isIncomplete = Boolean(isIncomplete);
  }
}
class InlineCompletionItem {
  constructor(insertText, range, command) {
    this.insertText = insertText;
    this.range = range;
    this.command = command;
  }
}
class InlineCompletionList {
  constructor(items = []) {
    this.items = Array.isArray(items) ? items : [];
  }
}
class MarkdownString {
  constructor(value = '', supportThemeIcons = false) {
    this.value = value;
    this.isTrusted = false;
    this.supportThemeIcons = supportThemeIcons;
    this.supportHtml = false;
    this.baseUri = undefined;
  }
  appendMarkdown(s) { this.value += s; return this; }
  appendText(s) { this.value += s; return this; }
  appendCodeblock(code, lang = '') { this.value += `\n\`\`\`${lang}\n${code}\n\`\`\`\n`; return this; }
}
class Hover { constructor(contents, range) { this.contents = contents; this.range = range; } }
class ThemeColor { constructor(id) { this.id = id; } }
class ThemeIcon { constructor(id, color) { this.id = id; this.color = color; } }
class SnippetString { constructor(value = '') { this.value = value; } }
class Location { constructor(uri, rangeOrPos) { this.uri = uri; this.range = rangeOrPos; } }
class RelativePattern { constructor(base, pattern) { this.base = base; this.pattern = pattern; } }
class TreeItem {
  constructor(label, collapsibleState = 0) {
    this.label = label;
    this.collapsibleState = collapsibleState;
  }
}
class CodeAction {
  constructor(title, kind) {
    this.title = title;
    this.kind = kind;
    this.edit = undefined;
    this.command = undefined;
    this.isPreferred = false;
  }
}
class SignatureHelp {
  constructor() { this.signatures = []; this.activeSignature = 0; this.activeParameter = 0; }
}
class SignatureInformation {
  constructor(label, documentation) { this.label = label; this.documentation = documentation; this.parameters = []; }
}
class ParameterInformation {
  constructor(label, documentation) { this.label = label; this.documentation = documentation; }
}
class DocumentSymbol {
  constructor(name, detail, kind, range, selectionRange) {
    this.name = name; this.detail = detail; this.kind = kind;
    this.range = range; this.selectionRange = selectionRange; this.children = [];
  }
}
class SymbolInformation {
  constructor(name, kind, containerName, location) {
    this.name = name; this.kind = kind; this.containerName = containerName; this.location = location;
  }
}
const SymbolKind = {
  File: 0, Module: 1, Namespace: 2, Package: 3, Class: 4, Method: 5, Property: 6,
  Field: 7, Constructor: 8, Enum: 9, Interface: 10, Function: 11, Variable: 12,
  Constant: 13, String: 14, Number: 15, Boolean: 16, Array: 17, Object: 18,
  Key: 19, Null: 20, EnumMember: 21, Struct: 22, Event: 23, Operator: 24, TypeParameter: 25,
};
const CodeActionKind = { Empty: '', QuickFix: 'quickfix', Refactor: 'refactor', Source: 'source', SourceOrganizeImports: 'source.organizeImports' };
const TreeItemCollapsibleState = { None: 0, Collapsed: 1, Expanded: 2 };
const ColorThemeKind = { Light: 1, Dark: 2, HighContrast: 3, HighContrastLight: 4 };
const FileType = { Unknown: 0, File: 1, Directory: 2, SymbolicLink: 64 };
const ProgressLocation = { SourceControl: 1, Window: 10, Notification: 15 };
const UIKind = { Desktop: 1, Web: 2 };
const ExtensionMode = { Production: 1, Development: 2, Test: 3 };
class CancellationTokenSource {
  constructor() { this.token = { isCancellationRequested: false, onCancellationRequested: new EventEmitter().event }; }
  cancel() { this.token.isCancellationRequested = true; }
  dispose() {}
}

let workspaceRoot = process.cwd();
let stateRoot = path.join(__dirname, 'state');
const docs = new Map();
const registeredCommands = new Map();
const formatProviders = [];
const formatRequests = new WeakMap();
const completionProviders = [];
const hoverProviders = [];
const inlineCompletionProviders = [];
const definitionProviders = [];
const signatureHelpProviders = [];
const codeActionProviders = [];
const documentSymbolProviders = [];
const extensionOwner = new (require('node:async_hooks').AsyncLocalStorage)();
const webviewPanels = new Map();
const webviewViewProviders = new Map();
const customEditorProviders = new Map();
const treeDataProviders = new Map();
const loadedExtensions = new Map();
const contextKeys = new Map();
const configDefaults = {};
let persistedConfig = {};
let activeEditor = undefined;

// 2-way RPC pending promises for showQuickPick & showInputBox
let nextRpcId = 1;
const pendingQuickPicks = new Map();
const pendingInputBoxes = new Map();

function configFilePath() {
  try { fs.mkdirSync(stateRoot, { recursive: true }); } catch (_) {}
  return path.join(stateRoot, 'ext-settings.json');
}
function loadPersistedConfig() {
  try {
    const p = configFilePath();
    if (fs.existsSync(p)) {
      persistedConfig = JSON.parse(fs.readFileSync(p, 'utf8')) || {};
    }
  } catch (_) { persistedConfig = {}; }
}
function savePersistedConfig() {
  try {
    fs.writeFileSync(configFilePath(), JSON.stringify(persistedConfig, null, 2), 'utf8');
  } catch (_) {}
}
function readNested(obj, dotted) {
  if (!dotted) return obj;
  if (Object.prototype.hasOwnProperty.call(obj, dotted)) return obj[dotted];
  const parts = dotted.split('.');
  let cur = obj;
  for (const part of parts) {
    if (cur && typeof cur === 'object' && Object.prototype.hasOwnProperty.call(cur, part)) {
      cur = cur[part];
    } else {
      return undefined;
    }
  }
  return cur;
}

const onDidOpenDoc = new EventEmitter();
const onDidChangeDoc = new EventEmitter();
const onDidSaveDoc = new EventEmitter();
const onDidCloseDoc = new EventEmitter();
const onDidChangeConfig = new EventEmitter();
const onDidChangeWorkspaceFolders = new EventEmitter();
const documentContentProviders = new Map();
const onDidChangeActiveEditor = new EventEmitter();
const onDidChangeColorTheme = new EventEmitter();

function makeTextDocument(filePath, languageId, text) {
  let content = text || '';
  let lines;
  const getLines = () => lines ??= content.split(/\r?\n/);
  return {
    uri: Uri.file(filePath),
    fileName: filePath,
    languageId: languageId || 'plaintext',
    version: 1,
    isDirty: false,
    isUntitled: false,
    eol: 1,
    get lineCount() { return getLines().length; },
    getText(range) {
      if (!range) return content;
      const lines = getLines();
      if (range.start.line === range.end.line) {
        return (lines[range.start.line] || '').slice(range.start.character, range.end.character);
      }
      const out = [];
      for (let r = range.start.line; r <= range.end.line && r < lines.length; r++) {
        let ln = lines[r];
        if (r === range.start.line) ln = ln.slice(range.start.character);
        else if (r === range.end.line) ln = ln.slice(0, range.end.character);
        out.push(ln);
      }
      return out.join('\n');
    },
    lineAt(lineOrPos) {
      const idx = typeof lineOrPos === 'number' ? lineOrPos : lineOrPos.line;
      const ln = getLines()[idx] || '';
      return { lineNumber: idx, text: ln, range: new Range(idx, 0, idx, ln.length), isEmptyOrWhitespace: !ln.trim() };
    },
    positionAt(offset) {
      let rem = offset;
      const lines = getLines();
      for (let r = 0; r < lines.length; r++) {
        if (rem <= lines[r].length) return new Position(r, rem);
        rem -= lines[r].length + 1;
      }
      return new Position(Math.max(0, lines.length - 1), 0);
    },
    offsetAt(pos) {
      let off = 0;
      const lines = getLines();
      for (let r = 0; r < pos.line && r < lines.length; r++) off += lines[r].length + 1;
      return off + pos.character;
    },
    getWordRangeAtPosition(pos, regex) {
      if (!pos) return undefined;
      const lines = getLines();
      const lineText = lines[pos.line];
      if (typeof lineText !== 'string') return undefined;
      const ch = Math.max(0, Math.min(pos.character, lineText.length));
      let re;
      if (regex instanceof RegExp) {
        const flags = regex.flags.includes('g') ? regex.flags : (regex.flags + 'g');
        re = new RegExp(regex.source, flags);
      } else {
        re = /(-?\d*\.\d\w*)|([^\`\~\!\@\#\%\^\&\*\(\)\-\=\+\[\{\]\}\\\|\;\:\'\"\,\.\<\>\/\?\s]+)/g;
      }
      let m;
      let best = undefined;
      while ((m = re.exec(lineText)) !== null) {
        const start = m.index;
        const end = start + m[0].length;
        if (m[0].length === 0) {
          re.lastIndex += 1;
          continue;
        }
        if (start <= ch && ch <= end) {
          best = new Range(pos.line, start, pos.line, end);
          break;
        }
        if (start > ch) break;
      }
      return best;
    },
    save: async () => true,
    _setText(t) { if (content !== t) { lines = undefined; content = t; this.version += 1; } },
  };
}

function globToRegExp(glob) {
  let g = String(glob || '').replace(/\\/g, '/');
  let re = '^';
  for (let i = 0; i < g.length; i++) {
    const c = g[i];
    if (c === '*') {
      if (g[i + 1] === '*') {
        if (g[i + 2] === '/') { re += '(?:.*/)?'; i += 2; }
        else { re += '.*'; i += 1; }
      } else {
        re += '[^/]*';
      }
    } else if (c === '?') {
      re += '[^/]';
    } else if (c === '{') {
      const close = g.indexOf('}', i + 1);
      if (close !== -1) {
        const alts = g.slice(i + 1, close).split(',').map(s => s.replace(/[.+^$|()[\]\\]/g, '\\$&'));
        re += '(?:' + alts.join('|') + ')';
        i = close;
      } else {
        re += '\\{';
      }
    } else if (/[.+^$|()[\]\\]/.test(c)) {
      re += '\\' + c;
    } else {
      re += c;
    }
  }
  re += '$';
  try { return new RegExp(re, 'i'); } catch (_) { return /.*/; }
}

function matchDocumentSelector(selector, doc) {
  if (!selector) return true;
  if (selector === '*') return true;
  if (Array.isArray(selector)) return selector.some(s => matchDocumentSelector(s, doc));
  if (typeof selector === 'string') {
    if (selector === '*') return true;
    if (selector.includes('*') || selector.includes('/')) {
      const norm = String(doc.fileName || '').replace(/\\/g, '/');
      return globToRegExp(selector).test(norm);
    }
    return String(doc.languageId || '').toLowerCase() === selector.toLowerCase();
  }
  if (typeof selector === 'object') {
    if (selector.scheme && selector.scheme !== '*' && doc.uri && doc.uri.scheme !== selector.scheme) {
      return false;
    }
    if (selector.language && selector.language !== '*' && String(doc.languageId || '').toLowerCase() !== String(selector.language).toLowerCase()) {
      return false;
    }
    if (selector.pattern) {
      const pat = typeof selector.pattern === 'string' ? selector.pattern : selector.pattern.pattern;
      if (pat) {
        const norm = String(doc.fileName || '').replace(/\\/g, '/');
        if (!globToRegExp(pat).test(norm)) return false;
      }
    }
    return true;
  }
  return true;
}

function completionKindName(kind) {
  const map = {
    0: 'Text', 1: 'Method', 2: 'Fn', 3: 'Ctor', 4: 'Field', 5: 'Var', 6: 'Class',
    7: 'Iface', 8: 'Mod', 9: 'Prop', 10: 'Unit', 11: 'Val', 12: 'Enum', 13: 'Kw',
    14: 'Snip', 15: 'Color', 16: 'File', 17: 'Icon', 18: 'Dir', 19: 'Enum',
    20: 'Const', 21: 'Struct', 22: 'Event', 23: 'Op', 24: 'Type',
  };
  return map[kind] || 'Ext';
}

function cleanSnippetText(raw) {
  let s = typeof raw === 'string' ? raw : (raw && typeof raw.value === 'string' ? raw.value : '');
  // Convert ${1:default} -> default and strip bare $0/$1 tabstops
  s = s.replace(/\$\{\d+:([^}]*)\}/g, '$1').replace(/\$\d+/g, '');
  return s;
}

function extractIconSvgPath(docField) {
  if (!docField) return null;
  let raw = '';
  if (typeof docField === 'string') raw = docField;
  else if (typeof docField.value === 'string') raw = docField.value;
  else if (Array.isArray(docField)) {
    for (const part of docField) {
      const hit = extractIconSvgPath(part);
      if (hit) return hit;
    }
    return null;
  }
  const m = raw.match(/data:image\/svg\+xml(?:;[^;,\s)]*)?;base64,([A-Za-z0-9+/=]+)/i);
  if (!m) return null;
  try {
    let svgTxt = Buffer.from(m[1], 'base64').toString('utf8').trim();
    if (!svgTxt.includes('<svg')) return null;
    // Ensure explicit width/height attributes so resvg/GPUI renders crisp 64x64 previews
    if (!/\bwidth\s*=/.test(svgTxt)) {
      svgTxt = svgTxt.replace(/<svg\b/i, '<svg width="64" height="64"');
    }
    const cacheDir = path.join(stateRoot, 'icon-cache');
    fs.mkdirSync(cacheDir, { recursive: true });
    const hash = crypto.createHash('md5').update(svgTxt).digest('hex').slice(0, 16);
    const outPath = path.join(cacheDir, `${hash}.svg`);
    if (!fs.existsSync(outPath)) {
      fs.writeFileSync(outPath, svgTxt, 'utf8');
    }
    return outPath;
  } catch (_) {
    return null;
  }
}

function extractMarkdownText(docField) {
  if (!docField) return '';
  if (typeof docField === 'string') return docField;
  if (typeof docField.value === 'string') {
    // Strip huge inline base64 data URIs and markdown table chrome while keeping crisp readable text
    return docField.value
      .replace(/!\[([^\]]*)\]\(data:image\/[^)]+\)/g, (_, alt) => alt ? `[${alt}] ` : '')
      .replace(/\[([^\]]+)\]\([^)]+\)/g, '$1')
      .replace(/\|?\s*[-:]{2,}\s*(\|\s*[-:]{2,}\s*)+\|?/g, ' ')
      .replace(/&nbsp;/gi, ' ')
      .replace(/<[^>]+>/g, ' ')
      .replace(/\*\*([^*]+)\*\*/g, '$1')
      .replace(/`([^`]+)`/g, '$1')
      .replace(/\|/g, ' ')
      .replace(/\s+/g, ' ')
      .trim();
  }
  if (Array.isArray(docField)) {
    return docField.map(extractMarkdownText).filter(Boolean).join('\n');
  }
  return '';
}

function makeWebviewPanel(panelId, viewType, title, owner = extensionOwner.getStore()) {
  const onMsg = new EventEmitter();
  const onDispose = new EventEmitter();
  const onVis = new EventEmitter();
  let htmlVal = '';
  const panel = {
    viewType,
    title,
    visible: true,
    active: true,
    onDidDispose: onDispose.event,
    onDidChangeViewState: onVis.event,
    onDidChangeVisibility: onVis.event,
    show() { send({ type: 'webview_reveal', panel_id: panelId }); },
    webview: {
      options: { enableScripts: true, localResourceRoots: [] },
      get html() { return htmlVal; },
      set html(v) {
        htmlVal = String(v || '');
        send({ type: 'webview_html', panel_id: panelId, title: panel.title, html: htmlVal });
      },
      onDidReceiveMessage: onMsg.event,
      postMessage(msg) {
        send({ type: 'webview_post_message', panel_id: panelId, payload: msg });
        return Promise.resolve(true);
      },
      asWebviewUri(uri) {
        const fsP = (uri && (uri.fsPath || uri.path)) ? (uri.fsPath || uri.path) : String(uri || '');
        const enc = encodeURIComponent(fsP);
        return new Uri('nakroth-webview', '', '/__nakroth_file', `path=${enc}`, '');
      },
      cspSource: "'self'",
    },
    reveal() { send({ type: 'webview_reveal', panel_id: panelId }); },
    dispose() {
      if (webviewPanels.get(panelId) !== panel) return;
      webviewPanels.delete(panelId);
      panel.visible = panel.active = false;
      onDispose.fire();
      onDispose.dispose(); onVis.dispose(); onMsg.dispose();
      send({type:'webview_dispose', panel_id:panelId});
    },
    _emitMsg(msg) { onMsg.fire(msg); },
  };
  webviewPanels.set(panelId, panel);
  send({ type: 'webview_open', panel_id: panelId, view_type: viewType, title, owner });
  return panel;
}

async function openRegisteredWebviewView(viewId, fallbackTitle) {
  let prov = webviewViewProviders.get(viewId);
  let targetId = viewId;
  if (!prov) {
    const low = String(viewId || '').toLowerCase();
    for (const [k, v] of webviewViewProviders.entries()) {
      if (k.toLowerCase().includes(low) || low.includes(k.toLowerCase())) {
        prov = v;
        targetId = k;
        break;
      }
    }
  }
  if (!prov && webviewViewProviders.size === 1) {
    const first = webviewViewProviders.entries().next().value;
    targetId = first[0];
    prov = first[1];
  }
  if (prov && typeof prov.resolveWebviewView === 'function') {
    const pid = 'view-' + targetId;
    const existing = webviewPanels.get(pid);
    if (existing) {
      existing.reveal();
      return true;
    }
    const panel = makeWebviewPanel(pid, targetId, fallbackTitle || targetId, prov.owner);
    try {
      await prov.resolveWebviewView(panel, {}, new CancellationTokenSource().token);
      return true;
    } catch (e) {
      send({ type: 'log', level: 'error', message: `resolveWebviewView(${targetId}): ${e && e.stack || e}` });
    }
  }
  return false;
}

const fileWatchers = new Set();
function matchesFile(pattern, root, defaultValue) {
  if (!pattern) return () => defaultValue;
  const base = pattern.baseUri || pattern.base || root;
  const folder = base.uri?.fsPath || base.fsPath || base;
  const match = globToRegExp(typeof pattern === 'string' ? pattern : pattern.pattern);
  return file => {
    const relative = path.relative(folder, file).split(path.sep).join('/');
    return relative !== '..' && !relative.startsWith('../') && !path.isAbsolute(relative) && match.test(relative);
  };
}
async function walkWorkspaceFiles(root, include, exclude, limit, token) {
  const out = [];
  const included = matchesFile(include, root, true);
  const excluded = matchesFile(exclude, root, false);
  const pending = [root];
  while (pending.length && out.length < limit && !token?.isCancellationRequested) {
    const dir = pending.pop();
    let entries;
    try { entries = await fs.promises.readdir(dir, { withFileTypes:true }); } catch { continue; }
    for (const ent of entries) {
      if (out.length >= limit || token?.isCancellationRequested) break;
      if (ent.isSymbolicLink() || ent.name === '.git') continue;
      if (exclude === undefined && ['node_modules', 'target', 'dist'].includes(ent.name)) continue;
      const file = path.join(dir, ent.name);
      if (excluded(file)) continue;
      if (ent.isDirectory()) pending.push(file);
      else if (ent.isFile() && included(file)) out.push(Uri.file(file));
    }
  }
  return out;
}

const vscodeShim = {
  version: '1.96.0',
  Uri, Position, Range, Selection, TextEdit, WorkspaceEdit,
  Diagnostic, DiagnosticSeverity, CompletionItem, CompletionItemKind, CompletionList,
  CompletionTriggerKind, InlineCompletionItem, InlineCompletionList, InlineCompletionTriggerKind,
  MarkdownString, Hover, ThemeColor, ThemeIcon, EventEmitter, Disposable,
  SnippetString, Location, RelativePattern, TreeItem, TreeItemCollapsibleState,
  CodeAction, CodeActionKind, SignatureHelp, SignatureInformation, ParameterInformation,
  DocumentSymbol, SymbolInformation, SymbolKind, ColorThemeKind, FileType, ProgressLocation, UIKind, ExtensionMode,
  CancellationTokenSource,
  StatusBarAlignment: { Left: 1, Right: 2 },
  ViewColumn: { Active: -1, Beside: -2, One: 1, Two: 2, Three: 3 },
  ConfigurationTarget: { Global: 1, Workspace: 2, WorkspaceFolder: 3 },
  EndOfLine: { LF: 1, CRLF: 2 },
  l10n: {
    t(msg, ...args) {
      let s = typeof msg === 'string' ? msg : (msg && msg.message ? msg.message : String(msg || ''));
      args.forEach((a, i) => { s = s.replace(`{${i}}`, String(a)); });
      return s;
    },
    bundle: undefined,
  },
  env: {
    appName: 'Nakroth',
    appRoot: workspaceRoot,
    language: 'en',
    uiKind: UIKind.Desktop,
    machineId: 'nakroth-desktop',
    sessionId: 'nakroth-session',
    openExternal(uri) { send({ type: 'open_external', uri: String(uri) }); return Promise.resolve(true); },
    clipboard: {
      readText: async () => '',
      writeText: async (text) => { send({ type: 'clipboard_write', text: String(text || '') }); },
    },
  },
  commands: {
    registerCommand(id, cb, thisArg) {
      const fn = thisArg ? cb.bind(thisArg) : cb;
      const owner = extensionOwner.getStore();
      registeredCommands.set(id, (...args) => extensionOwner.run(owner, fn, ...args));
      send({ type: 'command_registered', command: id });
      return new Disposable(() => registeredCommands.delete(id));
    },
    registerTextEditorCommand(id, cb, thisArg) {
      const fn = thisArg ? cb.bind(thisArg) : cb;
      const owner = extensionOwner.getStore();
      registeredCommands.set(id, (...args) => {
        const editor = activeEditor;
        if (!editor) return;
        return editor.edit(edit => extensionOwner.run(owner, fn, editor, edit, ...args));
      });
      send({ type: 'command_registered', command: id });
      return new Disposable(() => registeredCommands.delete(id));
    },
    async executeCommand(id, ...args) {
      if (!registeredCommands.has(id)) await activateFor('onCommand:' + id);
      const fn = registeredCommands.get(id);
      if (fn) return await fn(...args);
      // Built-in VS Code Workbench Command Bridge!
      if (id === 'setContext') {
        contextKeys.set(String(args[0] || ''), args[1]);
        return undefined;
      }
      if (id === 'workbench.action.openSettings') {
        send({ type: 'open_settings', query: String(args[0] || '') });
        return undefined;
      }
      if (id && (id.startsWith('workbench.view.extension.') || id.endsWith('.focus'))) {
        const viewKey = id.replace(/^workbench\.view\.extension\./, '').replace(/\.focus$/, '');
        await openRegisteredWebviewView(viewKey, viewKey);
        return undefined;
      }
      if (id === 'vscode.openWith' && args[0] && args[1]) {
        const prov = customEditorProviders.get(String(args[1]));
        if (prov && typeof prov.resolveCustomTextEditor === 'function') {
          const doc = await vscodeShim.workspace.openTextDocument(args[0]);
          const panel = makeWebviewPanel('ce-' + Date.now(), String(args[1]), path.basename(doc.fileName || 'Custom Editor'));
          await prov.resolveCustomTextEditor(doc, panel, new CancellationTokenSource().token);
          return undefined;
        }
      }
      if (id === 'vscode.open' && args[0]) {
        const target = args[0].fsPath || String(args[0]);
        send({ type: 'open_file', path: target });
        return undefined;
      }
      throw new Error(`Command is not registered: ${id}`);
    },
    async getCommands(_filterInternal) { return Array.from(registeredCommands.keys()); },
  },
  workspace: {
    get workspaceFolders() { return [{ uri: Uri.file(workspaceRoot), name: path.basename(workspaceRoot), index: 0 }]; },
    get rootPath() { return workspaceRoot; },
    get name() { return path.basename(workspaceRoot); },
    get textDocuments() { return Array.from(docs.values()); },
    onDidOpenTextDocument: onDidOpenDoc.event,
    onDidChangeTextDocument: onDidChangeDoc.event,
    onDidSaveTextDocument: onDidSaveDoc.event,
    onDidCloseTextDocument: onDidCloseDoc.event,
    onDidChangeConfiguration: onDidChangeConfig.event,
    onDidChangeWorkspaceFolders: onDidChangeWorkspaceFolders.event,
    getConfiguration(section) {
      const prefix = section ? section + '.' : '';
      return {
        get(key, defVal) {
          const fullKey = prefix + key;
          const pv = readNested(persistedConfig, fullKey);
          if (pv !== undefined) return pv;
          const dv = readNested(configDefaults, fullKey);
          if (dv !== undefined) return dv;
          return defVal;
        },
        has(key) {
          const fullKey = prefix + key;
          return readNested(persistedConfig, fullKey) !== undefined || readNested(configDefaults, fullKey) !== undefined;
        },
        inspect(key) {
          const fullKey = prefix + key;
          return {
            key: fullKey,
            defaultValue: readNested(configDefaults, fullKey),
            globalValue: readNested(persistedConfig, fullKey),
            workspaceValue: undefined,
          };
        },
        async update(key, value, _target) {
          const fullKey = prefix + key;
          persistedConfig[fullKey] = value;
          savePersistedConfig();
          onDidChangeConfig.fire({
            affectsConfiguration(s) {
              return fullKey === s || fullKey.startsWith(s + '.') || s.startsWith(fullKey + '.');
            },
          });
        },
      };
    },
    registerTextDocumentContentProvider(scheme, provider) {
      documentContentProviders.set(scheme, provider);
      return new Disposable(() => documentContentProviders.delete(scheme));
    },
    async openTextDocument(uriOrPath) {
      const uri = typeof uriOrPath === 'string' ? Uri.parse(uriOrPath) : uriOrPath;
      if (uri && documentContentProviders.has(uri.scheme)) {
        const key = uri.toString();
        if (docs.has(key)) return docs.get(key);
        const content = await documentContentProviders.get(uri.scheme).provideTextDocumentContent(uri, new CancellationTokenSource().token);
        const document = makeTextDocument(key, 'plaintext', String(content || ''));
        document.uri = uri;
        docs.set(key, document);
        return document;
      }
      const p = typeof uriOrPath === 'string' ? uriOrPath : (uriOrPath.fsPath || uriOrPath.path);
      if (docs.has(p)) return docs.get(p);
      const txt = fs.existsSync(p) ? fs.readFileSync(p, 'utf8') : '';
      const d = makeTextDocument(p, 'plaintext', txt);
      docs.set(p, d);
      return d;
    },
    async applyEdit(we) {
      const out = [];
      for (const [uri, edits] of we.entries()) {
        for (const e of edits) {
          out.push({
            path: uri.fsPath,
            start_line: e.range.start.line,
            start_char: e.range.start.character,
            end_line: e.range.end.line,
            end_char: e.range.end.character,
            new_text: e.newText,
          });
        }
      }
      if (out.length) send({ type: 'apply_edits', edits: out, format_id: formatRequests.get(we) });
      return true;
    },
    createFileSystemWatcher(pattern, ignoreCreateEvents = false, ignoreChangeEvents = false, ignoreDeleteEvents = false) {
      const events = {create:new EventEmitter(), change:new EventEmitter(), delete:new EventEmitter()};
      const ignored = {create:ignoreCreateEvents, change:ignoreChangeEvents, delete:ignoreDeleteEvents};
      const listener = (file, kind) => {
        if (!ignored[kind] && matchesFile(pattern, workspaceRoot, true)(file)) events[kind]?.fire(Uri.file(file));
      };
      fileWatchers.add(listener);
      return { ignoreCreateEvents, ignoreChangeEvents, ignoreDeleteEvents,
        onDidCreate: events.create.event, onDidChange: events.change.event, onDidDelete: events.delete.event,
        dispose() { fileWatchers.delete(listener); for (const e of Object.values(events)) e.dispose(); }
      };
    },
    async findFiles(include, exclude, maxResults, token) {
      return walkWorkspaceFiles(workspaceRoot, include, exclude, maxResults ?? Number.MAX_SAFE_INTEGER, token);
    },
    fs: {
      readFile: async (u) => Buffer.from(fs.readFileSync(u.fsPath)),
      writeFile: async (u, buf) => { fs.mkdirSync(path.dirname(u.fsPath), { recursive: true }); fs.writeFileSync(u.fsPath, buf); },
      createDirectory: async (u) => { fs.mkdirSync(u.fsPath, { recursive: true }); },
      delete: async (u) => { try { fs.rmSync(u.fsPath, { recursive: true, force: true }); } catch (_) {} },
      readDirectory: async (u) => fs.readdirSync(u.fsPath, { withFileTypes: true }).map(d => [d.name, d.isDirectory() ? 2 : 1]),
      stat: async (u) => { const s = fs.statSync(u.fsPath); return { type: s.isDirectory() ? 2 : 1, size: s.size, ctime: s.ctimeMs, mtime: s.mtimeMs }; },
    },
  },
  window: {
    get activeTextEditor() { return activeEditor; },
    get visibleTextEditors() { return activeEditor ? [activeEditor] : []; },
    activeColorTheme: { kind: ColorThemeKind.Dark },
    onDidChangeActiveColorTheme: onDidChangeColorTheme.event,
    onDidChangeActiveTextEditor: onDidChangeActiveEditor.event,
    onDidChangeVisibleTextEditors: new EventEmitter().event,
    onDidChangeTextEditorSelection: new EventEmitter().event,
    showInformationMessage(msg, ...items) {
      send({ type: 'notification', level: 'info', message: String(msg) });
      const btns = items.filter(x => typeof x === 'string' || (x && typeof x.title === 'string'));
      if (btns.length > 0) {
        return vscodeShim.window.showQuickPick(
          btns.map(b => (typeof b === 'string' ? b : b.title)),
          { title: String(msg), placeHolder: 'Choose an action...' }
        ).then(sel => {
          if (!sel) return undefined;
          return btns.find(b => (typeof b === 'string' ? b : b.title) === sel);
        });
      }
      return Promise.resolve(undefined);
    },
    showWarningMessage(msg, ...items) {
      send({ type: 'notification', level: 'warn', message: String(msg) });
      return items.length ? vscodeShim.window.showInformationMessage(msg, ...items) : Promise.resolve(undefined);
    },
    showErrorMessage(msg) { send({ type: 'notification', level: 'error', message: String(msg) }); return Promise.resolve(undefined); },
    async showQuickPick(itemsOrPromise, options = {}) {
      const rawItems = await Promise.resolve(itemsOrPromise);
      if (!Array.isArray(rawItems) || rawItems.length === 0) return undefined;
      const reqId = 'qp-' + (nextRpcId++);
      const normalized = rawItems.map((it, idx) => {
        if (typeof it === 'string') return { index: idx, label: it, description: '', detail: '' };
        return {
          index: idx,
          label: String(it.label || ''),
          description: String(it.description || ''),
          detail: String(it.detail || ''),
        };
      });
      return new Promise((resolve) => {
        pendingQuickPicks.set(reqId, (selectedIdx) => {
          if (typeof selectedIdx === 'number' && selectedIdx >= 0 && selectedIdx < rawItems.length) {
            resolve(rawItems[selectedIdx]);
          } else {
            resolve(undefined);
          }
        });
        send({
          type: 'quick_pick_request',
          request_id: reqId,
          title: String(options.title || 'Select Option'),
          placeholder: String(options.placeHolder || 'Type to filter or click an item...'),
          items: normalized,
        });
      });
    },
    async showInputBox(options = {}) {
      const reqId = 'ib-' + (nextRpcId++);
      return new Promise((resolve) => {
        pendingInputBoxes.set(reqId, (val) => resolve(val === null ? undefined : val));
        send({
          type: 'input_box_request',
          request_id: reqId,
          title: String(options.title || options.prompt || 'Input'),
          placeholder: String(options.placeHolder || ''),
          value: String(options.value || ''),
        });
      });
    },
    createQuickPick() {
      const onAccept = new EventEmitter();
      const onHide = new EventEmitter();
      const qp = {
        title: '', placeholder: '', items: [], selectedItems: [], activeItems: [],
        onDidAccept: onAccept.event,
        onDidHide: onHide.event,
        onDidChangeSelection: new EventEmitter().event,
        onDidChangeValue: new EventEmitter().event,
        show() {
          vscodeShim.window.showQuickPick(qp.items, { title: qp.title, placeHolder: qp.placeholder }).then(res => {
            if (res !== undefined) { qp.selectedItems = [res]; onAccept.fire(); }
            onHide.fire();
          });
        },
        hide() { onHide.fire(); },
        dispose() {},
      };
      return qp;
    },
    createOutputChannel(name) {
      return {
        name,
        append(v) { send({ type: 'log', level: 'info', message: `[${name}] ${v}` }); },
        appendLine(v) { send({ type: 'log', level: 'info', message: `[${name}] ${v}` }); },
        replace() {}, clear() {}, show() {}, hide() {}, dispose() {},
      };
    },
    createStatusBarItem(_align, _prio) {
      const id = 'sb-' + Math.random().toString(36).slice(2, 8);
      const item = {
        text: '', tooltip: '', command: '',
        show() {
          const cmd = typeof this.command === 'string' ? this.command : (this.command && this.command.command ? this.command.command : '');
          send({ type: 'status_bar', id, text: this.text, tooltip: String(this.tooltip || ''), command: cmd });
        },
        hide() { send({ type: 'status_bar', id, text: '', tooltip: '', command: '' }); },
        dispose() { send({ type: 'status_bar', id, text: '', tooltip: '', command: '' }); },
      };
      return item;
    },
    createWebviewPanel(viewType, title, _col, _opts) {
      const pid = 'wv-' + Math.random().toString(36).slice(2, 9);
      return makeWebviewPanel(pid, viewType, title);
    },
    registerWebviewViewProvider(viewId, provider) {
      webviewViewProviders.set(viewId, { owner: extensionOwner.getStore(), resolveWebviewView: provider.resolveWebviewView.bind(provider) });
      send({ type: 'webview_provider_registered', view_id: viewId });
      return new Disposable(() => webviewViewProviders.delete(viewId));
    },
    registerCustomEditorProvider(viewType, provider) {
      customEditorProviders.set(viewType, provider);
      return new Disposable(() => customEditorProviders.delete(viewType));
    },
    registerTreeDataProvider(viewId, provider) {
      treeDataProviders.set(viewId, provider);
      return new Disposable(() => treeDataProviders.delete(viewId));
    },
    createTreeView(viewId, opts) {
      if (opts && opts.treeDataProvider) treeDataProviders.set(viewId, opts.treeDataProvider);
      return { onDidExpandElement: new EventEmitter().event, onDidCollapseElement: new EventEmitter().event, onDidChangeSelection: new EventEmitter().event, onDidChangeVisibility: new EventEmitter().event, reveal: async () => {}, dispose() {} };
    },
    createTerminal(optsOrName) {
      const name = typeof optsOrName === 'string' ? optsOrName : (optsOrName && optsOrName.name ? optsOrName.name : 'Extension');
      return {
        name,
        show() {},
        hide() {},
        sendText(text) { send({ type: 'terminal_command', name, text: String(text || '') }); },
        dispose() {},
      };
    },
    showTextDocument: async (docOrUri) => {
      const p = docOrUri && (docOrUri.fileName || (docOrUri.uri && docOrUri.uri.fsPath) || docOrUri.fsPath);
      if (p) send({ type: 'open_file', path: p });
      return activeEditor;
    },
    createTextEditorDecorationType() { return { dispose() {} }; },
    withProgress(_opts, task) { return task({ report() {} }, new CancellationTokenSource().token); },
  },
  languages: {
    createDiagnosticCollection(name) {
      const store = new Map();
      const emit = () => {
        const flat = [];
        for (const [p, list] of store.entries()) {
          for (const d of list) {
            flat.push({
              file: p,
              line: (d.range?.start?.line ?? 0) + 1,
              severity: d.severity === 0 ? 'error' : 'warning',
              message: String(d.message || ''),
              source: name || 'extension',
            });
          }
        }
        send({ type: 'diagnostics', source: name || 'extension', items: flat });
      };
      return {
        name,
        set(uri, diags) {
          if (Array.isArray(uri)) { for (const [u, ds] of uri) store.set(u.fsPath, ds || []); }
          else if (uri) { store.set(uri.fsPath, diags || []); }
          emit();
        },
        delete(uri) { store.delete(uri.fsPath); emit(); },
        clear() { store.clear(); emit(); },
        dispose() { store.clear(); emit(); },
      };
    },
    registerDocumentFormattingEditProvider(selector, provider) {
      const entry = { selector, provider };
      formatProviders.push(entry);
      return new Disposable(() => {
        const idx = formatProviders.indexOf(entry);
        if (idx >= 0) formatProviders.splice(idx, 1);
      });
    },
    registerCompletionItemProvider(selector, provider, ...triggerCharacters) {
      const entry = { selector, provider, triggerCharacters: triggerCharacters.filter(Boolean) };
      completionProviders.push(entry);
      send({ type: 'completion_provider_registered', triggers: entry.triggerCharacters });
      return new Disposable(() => {
        const idx = completionProviders.indexOf(entry);
        if (idx >= 0) completionProviders.splice(idx, 1);
      });
    },
    registerHoverProvider(selector, provider) {
      const entry = { selector, provider };
      hoverProviders.push(entry);
      return new Disposable(() => {
        const idx = hoverProviders.indexOf(entry);
        if (idx >= 0) hoverProviders.splice(idx, 1);
      });
    },
    registerInlineCompletionItemProvider(selector, provider) {
      const entry = { selector, provider };
      inlineCompletionProviders.push(entry);
      return new Disposable(() => {
        const idx = inlineCompletionProviders.indexOf(entry);
        if (idx >= 0) inlineCompletionProviders.splice(idx, 1);
      });
    },
    match(selector, doc) {
      return matchDocumentSelector(selector, doc) ? 10 : 0;
    },
    registerCodeActionsProvider(selector, provider) {
      const entry = { selector, provider };
      codeActionProviders.push(entry);
      return new Disposable(() => {
        const idx = codeActionProviders.indexOf(entry);
        if (idx >= 0) codeActionProviders.splice(idx, 1);
      });
    },
    registerDefinitionProvider(selector, provider) {
      const entry = { selector, provider };
      definitionProviders.push(entry);
      return new Disposable(() => {
        const idx = definitionProviders.indexOf(entry);
        if (idx >= 0) definitionProviders.splice(idx, 1);
      });
    },
    registerSignatureHelpProvider(selector, provider, ...triggerCharacters) {
      const entry = { selector, provider, triggerCharacters: triggerCharacters.filter(Boolean) };
      signatureHelpProviders.push(entry);
      return new Disposable(() => {
        const idx = signatureHelpProviders.indexOf(entry);
        if (idx >= 0) signatureHelpProviders.splice(idx, 1);
      });
    },
    registerDocumentSymbolProvider(selector, provider) {
      const entry = { selector, provider };
      documentSymbolProviders.push(entry);
      return new Disposable(() => {
        const idx = documentSymbolProviders.indexOf(entry);
        if (idx >= 0) documentSymbolProviders.splice(idx, 1);
      });
    },
    registerCodeLensProvider() { return new Disposable(); },
    getDiagnostics() { return []; },
  },
  extensions: {
    get all() { return Array.from(loadedExtensions.values()); },
    getExtension(id) { return loadedExtensions.get(String(id).toLowerCase()); },
    onDidChange: new EventEmitter().event,
  },
};

const origLoad = Module._load;
Module._load = function(request, parent, isMain) {
  if (request === 'vscode') return vscodeShim;
  return origLoad.apply(this, arguments);
};

// VS Code's NodeModuleRequireInterceptor, as used by RSCode, resolves ESM imports separately.
let esmHooks;
if (typeof Module.registerHooks === 'function') {
  const key = Symbol.for('nakroth.extension.api');
  globalThis[key] = vscodeShim;
  const names = Object.keys(vscodeShim).filter(k => /^[A-Za-z_$][\w$]*$/.test(k) && k !== 'default');
  const source = ["const api = globalThis[Symbol.for('nakroth.extension.api')]; export default api;",
    ...names.map(k => 'export const ' + k + ' = api.' + k + ';')].join('\n');
  const url = 'data:text/javascript;base64,' + Buffer.from(source).toString('base64');
  esmHooks = Module.registerHooks({
    resolve(name, context, next) {
      if (name === 'vscode' && context.parentURL) return { url, shortCircuit: true };
      return next(name, context);
    },
  });
}

function makePersistentMemento(filePath) {
  let data = {};
  try {
    if (fs.existsSync(filePath)) data = JSON.parse(fs.readFileSync(filePath, 'utf8')) || {};
  } catch (_) { data = {}; }
  const flush = () => {
    try {
      fs.mkdirSync(path.dirname(filePath), { recursive: true });
      fs.writeFileSync(filePath, JSON.stringify(data, null, 2), 'utf8');
    } catch (_) {}
  };
  return {
    get: (k, d) => Object.prototype.hasOwnProperty.call(data, k) ? data[k] : d,
    update: async (k, v) => {
      if (v === undefined) delete data[k];
      else data[k] = v;
      flush();
    },
    keys: () => Object.keys(data),
    setKeysForSync() {},
  };
}

function registerPackageDefaults(installDir) {
  try {
    const pkgPath = path.join(installDir, 'package.json');
    if (!fs.existsSync(pkgPath)) return {};
    const pkg = JSON.parse(fs.readFileSync(pkgPath, 'utf8'));
    const cfg = pkg && pkg.contributes && pkg.contributes.configuration;
    const cfgs = Array.isArray(cfg) ? cfg : (cfg ? [cfg] : []);
    for (const c of cfgs) {
      if (c && c.properties && typeof c.properties === 'object') {
        for (const [k, meta] of Object.entries(c.properties)) {
          if (meta && Object.prototype.hasOwnProperty.call(meta, 'default')) {
            configDefaults[k] = meta.default;
          }
        }
      }
    }
    return pkg;
  } catch (_) { return {}; }
}

const installed = new Map();
const activations = new Map();
function registerExtension(ext) {
  const id = ext.id.toLowerCase();
  installed.set(id, ext);
  loadedExtensions.set(id, {
    id: ext.id, extensionPath: ext.install_dir, extensionUri: Uri.file(ext.install_dir),
    packageJSON: registerPackageDefaults(ext.install_dir), isActive: false, exports: undefined,
    activate: () => activateOnce(id),
  });
}
function activateOnce(id, ancestors = []) {
  if (ancestors.includes(id)) return Promise.reject(new Error('Circular extension dependency: ' + id));
  if (!activations.has(id)) {
    const ext = installed.get(id);
    if (!ext) return Promise.reject(new Error('Missing extension dependency: ' + id));
    activations.set(id, Promise.resolve().then(() => activateExtension(ext, [...ancestors, id])));
  }
  return activations.get(id);
}
async function activateFor(...events) {
  for (const [id, ext] of installed) {
    if (ext.events.some(e => events.includes(e))) {
      try { await activateOnce(id); } catch (_) { /* reported by activateExtension */ }
    }
  }
}
async function activateWorkspace() {
  for (const [id, ext] of installed) {
    for (const event of ext.events) {
      if (!event.startsWith('workspaceContains:')) continue;
      const pattern = event.slice('workspaceContains:'.length).replaceAll('\\', '/');
      if (!pattern || path.isAbsolute(pattern) || pattern.split('/').includes('..')) continue;
      try {
        let found = fs.existsSync(path.join(workspaceRoot, pattern));
        if (!found && fs.promises.glob && /[*?{]/.test(pattern)) {
          for await (const match of fs.promises.glob(pattern, { cwd: workspaceRoot, exclude: ['**/node_modules/**', '**/.git/**'] })) {
            if (match) { found = true; break; }
          }
        }
        if (found) { await activateOnce(id); break; }
      } catch (error) { send({type:'log', level:'error', message:String(error)}); }
    }
  }
}
const activeExtensions = [];
let shuttingDown = false;
function disposeAll(subscriptions) {
  for (const disposable of subscriptions.splice(0).reverse()) {
    try { disposable?.dispose?.(); } catch (e) { send({ type:'log', level:'error', message:String(e) }); }
  }
}
async function shutdown() {
  if (shuttingDown) return;
  shuttingDown = true;
  setTimeout(() => process.exit(0), 5000);
  await Promise.allSettled([...activations.values()]);
  await Promise.allSettled(activeExtensions.reverse().map(async ({ mod, record, subscriptions }) => {
    try { await mod.deactivate?.(); }
    finally { record.isActive = false; disposeAll(subscriptions); }
  }));
  esmHooks?.deregister();
  process.exit(0);
}
async function activateExtension(ext, ancestors) {
  const subscriptions = [];
  try {
    const extRecord = loadedExtensions.get(ext.id.toLowerCase());
    const pkg = extRecord.packageJSON;
    for (const dependency of pkg.extensionDependencies || []) {
      await activateOnce(dependency.toLowerCase(), ancestors);
    }
    const storageDir = path.join(stateRoot, 'ws-' + ext.id.replace(/[^a-z0-9._-]/gi, '_'));
    const globalDir = path.join(stateRoot, 'gl-' + ext.id.replace(/[^a-z0-9._-]/gi, '_'));
    fs.mkdirSync(storageDir, {recursive:true});
    fs.mkdirSync(globalDir, {recursive:true});
    const esm = ext.main_js.endsWith('.mjs') || (pkg.type === 'module' && !ext.main_js.endsWith('.cjs'));
    if (esm && !esmHooks) throw Error('ES modules require Node.js 22.15+ or 24+');
    const mod = esm ? await import(require('node:url').pathToFileURL(ext.main_js).href) : require(ext.main_js);
    if (mod && typeof mod.activate === 'function') {
      const ctx = {
        subscriptions,
        extensionPath: ext.install_dir,
        extensionUri: Uri.file(ext.install_dir),
        storagePath: storageDir,
        globalStoragePath: globalDir,
        globalStorageUri: Uri.file(globalDir),
        storageUri: Uri.file(storageDir),
        logPath: globalDir,
        logUri: Uri.file(globalDir),
        extensionMode: ExtensionMode.Production,
        extension: extRecord,
        asAbsolutePath: (rel) => path.join(ext.install_dir, rel),
        workspaceState: makePersistentMemento(path.join(storageDir, 'workspace-state.json')),
        globalState: makePersistentMemento(path.join(globalDir, 'global-state.json')),
        secrets: {
          get: async (k) => makePersistentMemento(path.join(globalDir, 'secrets.json')).get(k),
          store: async (k, v) => makePersistentMemento(path.join(globalDir, 'secrets.json')).update(k, v),
          delete: async (k) => makePersistentMemento(path.join(globalDir, 'secrets.json')).update(k, undefined),
          onDidChange: new EventEmitter().event,
        },
      };
      extRecord.exports = await extensionOwner.run(ext.id, () => mod.activate(ctx));
    }
    activeExtensions.push({ mod, record: extRecord, subscriptions });
    extRecord.isActive = true;
    send({ type: 'activated', id: ext.id, ok: true });
    return extRecord.exports;
  } catch (e) {
    disposeAll(subscriptions);
    send({ type: 'activated', id: ext.id, ok: false, error: String(e && e.message || e) });
    throw e;
  }
}

function focusDocument(d, selections) {
  const changed = !activeEditor || activeEditor.document !== d;
  if (changed) {
    activeEditor = {
      document: d,
      edit: async cb => {
        if (docs.get(d.fileName) !== d) return false;
        const we = new WorkspaceEdit();
        let valid = true;
        const check = () => { if (!valid) throw Error('Edit builder expired'); };
        try {
          cb({
            replace(r, t) { check(); we.replace(d.uri, r instanceof Position ? new Range(r, r) : r, t); },
            insert(p, t) { check(); we.insert(d.uri, p, t); },
            delete(r) { check(); we.delete(d.uri, r); },
          });
        } finally { valid = false; }
        return vscodeShim.workspace.applyEdit(we);
      },
      setDecorations() {},
    };
  }
  activeEditor.selections = selections?.length ? selections.map(s => new Selection(...s)) : [new Selection(0, 0, 0, 0)];
  activeEditor.selection = activeEditor.selections[0];
  if (changed) onDidChangeActiveEditor.fire(activeEditor);
}

let activation = Promise.resolve();
let documentQueue = Promise.resolve();
const rl = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });
rl.on('close', shutdown);
rl.on('line', line => {
  if (shuttingDown) return;
  if (!line.trim()) return;
  let req;
  try { req = JSON.parse(line); } catch (_) { return; }
  const report = e => send({type:'log', level:'error', message:String(e)});
  if (['init', 'input_box_response', 'quick_pick_response', 'shutdown', 'webview_message'].includes(req.type)) {
    handleRequest(req).catch(report);
  } else if (['open_document', 'change_document', 'save_document', 'close_document', 'focus_document', 'workspace_changed', 'workspace_files'].includes(req.type)) {
    documentQueue = documentQueue.then(() => handleRequest(req)).catch(report);
  } else {
    documentQueue.then(() => handleRequest(req)).catch(report);
  }
});
async function handleRequest(req) {
  if (!['init', 'input_box_response', 'quick_pick_response', 'shutdown', 'webview_message'].includes(req.type)) {
    await activation;
    if (req.language_id) await activateFor('onLanguage', 'onLanguage:' + req.language_id);
    if (req.type === 'open_webview_view') await activateFor('onView:' + req.view_id);
  }
  if (req.type === 'init') {
    workspaceRoot = req.workspace_root || workspaceRoot;
    if (req.state_root) stateRoot = req.state_root;
    loadPersistedConfig();
    activation = (async () => {
      for (const ext of req.extensions || []) {
        if (!ext.events.length) ext.events.push('*');
        registerExtension(ext);
      }
      await activateFor('*');
      await activateWorkspace();
      send({ type: 'ready' });
      await activateFor('onStartupFinished');
    })();
  } else if (req.type === 'workspace_files') {
    for (const [file, kind] of req.changes) for (const listener of fileWatchers) listener(file, kind);
  } else if (req.type === 'workspace_changed') {
    const nextRoot = req.workspace_root;
    if (nextRoot && nextRoot !== workspaceRoot) {
      try { process.chdir(nextRoot); }
      catch (e) {
        send({ type: 'log', level: 'error', message: `Cannot open workspace ${nextRoot}: ${e}` });
        return;
      }
      const removed = { uri: Uri.file(workspaceRoot), name: path.basename(workspaceRoot), index: 0 };
      workspaceRoot = nextRoot;
      const added = { uri: Uri.file(workspaceRoot), name: path.basename(workspaceRoot), index: 0 };
      onDidChangeWorkspaceFolders.fire({ added: [added], removed: [removed] });
      await activateWorkspace();
    }
  } else if (req.type === 'quick_pick_response') {
    const cb = pendingQuickPicks.get(req.request_id);
    if (cb) {
      pendingQuickPicks.delete(req.request_id);
      cb(req.selected_index);
    }
  } else if (req.type === 'input_box_response') {
    const cb = pendingInputBoxes.get(req.request_id);
    if (cb) {
      pendingInputBoxes.delete(req.request_id);
      cb(req.value);
    }
  } else if (req.type === 'open_document') {
    const d = makeTextDocument(req.path, req.language_id, req.text);
    docs.set(req.path, d);
    onDidOpenDoc.fire(d);
    focusDocument(d);
  } else if (req.type === 'focus_document') {
    const d = docs.get(req.path);
    if (d) focusDocument(d, req.selections);
    else if (activeEditor) { activeEditor = undefined; onDidChangeActiveEditor.fire(undefined); }
  } else if (req.type === 'close_document') {
    const d = docs.get(req.path);
    if (!d) return;
    docs.delete(req.path);
    if (activeEditor?.document === d) { activeEditor = undefined; onDidChangeActiveEditor.fire(undefined); }
    d.isClosed = true;
    onDidCloseDoc.fire(d);
  } else if (req.type === 'change_document') {
    const d = docs.get(req.path) || makeTextDocument(req.path, req.language_id, req.text);
    const previous = d.getText();
    if (previous === req.text && docs.has(req.path)) return;
    const range = new Range(new Position(0, 0), d.positionAt(previous.length));
    d._setText(req.text);
    d.isDirty = true;
    docs.set(req.path, d);
    onDidChangeDoc.fire({ document: d, contentChanges: [{ range, rangeOffset: 0, rangeLength: previous.length, text: req.text }] });
  } else if (req.type === 'save_document') {
    const d = docs.get(req.path);
    if (d) { d.isDirty = false; onDidSaveDoc.fire(d); }
  } else if (req.type === 'execute_command') {
    try {
      await vscodeShim.commands.executeCommand(req.command, ...(req.args || []));
    } catch (e) {
      send({ type: 'notification', level: 'error', message: `Command ${req.command}: ${e && e.message || e}` });
    }
  } else if (req.type === 'format_document') {
    const d = docs.get(req.path);
    if (d) {
      const version = d.version;
      for (const fp of formatProviders) {
        if (!matchDocumentSelector(fp.selector, d)) continue;
        try {
          const edits = await fp.provider.provideDocumentFormattingEdits(d, { tabSize: req.tab_size || 2, insertSpaces: true }, new CancellationTokenSource().token);
          if (docs.get(req.path) !== d || d.version !== version) return;
          if (Array.isArray(edits) && edits.length) {
            const changes = edits.filter(e => e.range && typeof e.newText === 'string' && d.getText(e.range) !== e.newText);
            if (!changes.length) break;
            const we = new WorkspaceEdit();
            we.set(d.uri, changes);
            formatRequests.set(we, req.format_id);
            await vscodeShim.workspace.applyEdit(we);
            break;
          }
        } catch (_) {}
      }
    }
  } else if (req.type === 'request_completions') {
    const filePath = req.path || '';
    const d = docs.get(filePath) || makeTextDocument(filePath, req.language_id || 'plaintext', req.text || '');
    if (typeof req.text === 'string') d._setText(req.text);
    if (req.language_id) d.languageId = req.language_id;
    docs.set(filePath, d);
    const pos = new Position(req.line || 0, req.character || 0);
    const lineTxt = (d.lineAt(pos.line) && d.lineAt(pos.line).text) || '';
    const beforeCursor = lineTxt.slice(0, pos.character);
    const wordTail = (beforeCursor.match(/[\w-]+$/) || [''])[0].toLowerCase();
    const trigChar = req.trigger_character || undefined;
    const context = {
      triggerKind: trigChar ? CompletionTriggerKind.TriggerCharacter : CompletionTriggerKind.Invoke,
      triggerCharacter: trigChar,
    };
    const collected = [];
    for (const entry of completionProviders) {
      if (!matchDocumentSelector(entry.selector, d)) continue;
      try {
        const res = await entry.provider.provideCompletionItems(d, pos, new CancellationTokenSource().token, context);
        const rawItems = Array.isArray(res) ? res : (res && Array.isArray(res.items) ? res.items : []);
        for (const it of rawItems) {
          if (!it) continue;
          const lbl = typeof it.label === 'string' ? it.label : (it.label && it.label.label ? String(it.label.label) : '');
          if (!lbl) continue;
          const filterTxt = String(it.filterText || lbl).toLowerCase();
          if (wordTail && wordTail.length >= 1) {
            const matches = filterTxt.includes(wordTail) || lbl.toLowerCase().includes(wordTail);
            if (!matches) continue;
          }
          const ins = it.insertText !== undefined ? cleanSnippetText(it.insertText) : lbl;
          const detail = String(it.detail || (typeof it.label === 'object' && it.label.detail) || '');
          const documentation = extractMarkdownText(it.documentation);
          const iconSvgPath = extractIconSvgPath(it.documentation);
          const sortText = String(it.sortText || lbl);
          const addEdits = Array.isArray(it.additionalTextEdits)
            ? it.additionalTextEdits
                .filter(e => e && e.range && e.range.start && e.range.end)
                .map(e => ({
                  path: filePath,
                  start_line: e.range.start.line,
                  start_char: e.range.start.character,
                  end_line: e.range.end.line,
                  end_char: e.range.end.character,
                  new_text: String(e.newText || ''),
                }))
            : [];
          collected.push({
            label: lbl,
            insert_text: ins || lbl,
            detail,
            documentation: documentation.slice(0, 320),
            icon_svg_path: iconSvgPath,
            kind: completionKindName(it.kind),
            sort_text: sortText,
            additional_edits: addEdits,
          });
          if (collected.length >= 160) break;
        }
      } catch (e) {
        send({ type: 'log', level: 'error', message: `provideCompletionItems: ${e && e.message || e}` });
      }
    }
    collected.sort((a, b) => {
      const aStarts = wordTail && (a.label.toLowerCase().startsWith(wordTail) || a.insert_text.toLowerCase().startsWith(wordTail)) ? 0 : 1;
      const bStarts = wordTail && (b.label.toLowerCase().startsWith(wordTail) || b.insert_text.toLowerCase().startsWith(wordTail)) ? 0 : 1;
      if (aStarts !== bStarts) return aStarts - bStarts;
      return a.sort_text.localeCompare(b.sort_text);
    });
    send({
      type: 'completions_result',
      request_id: req.request_id || '',
      path: filePath,
      line: pos.line,
      character: pos.character,
      items: collected.slice(0, 32),
    });
  } else if (req.type === 'request_hover') {
    const filePath = req.path || '';
    const d = docs.get(filePath) || makeTextDocument(filePath, req.language_id || 'plaintext', req.text || '');
    if (typeof req.text === 'string') d._setText(req.text);
    if (req.language_id) d.languageId = req.language_id;
    docs.set(filePath, d);
    const pos = new Position(req.line || 0, req.character || 0);
    const parts = [];
    let hoverIconSvgPath = null;
    for (const entry of hoverProviders) {
      if (!matchDocumentSelector(entry.selector, d)) continue;
      try {
        const hv = await entry.provider.provideHover(d, pos, new CancellationTokenSource().token);
        if (hv && hv.contents) {
          const txt = extractMarkdownText(hv.contents);
          if (txt) parts.push(txt);
          if (!hoverIconSvgPath) {
            hoverIconSvgPath = extractIconSvgPath(hv.contents);
          }
        }
      } catch (_) {}
    }
    send({
      type: 'hover_result',
      request_id: req.request_id || '',
      path: filePath,
      line: pos.line,
      character: pos.character,
      contents: parts.join('\n').slice(0, 480),
      icon_svg_path: hoverIconSvgPath,
    });
  } else if (req.type === 'request_definition') {
    const filePath = req.path || '';
    const d = docs.get(filePath) || makeTextDocument(filePath, req.language_id || 'plaintext', req.text || '');
    if (typeof req.text === 'string') d._setText(req.text);
    docs.set(filePath, d);
    const pos = new Position(req.line || 0, req.character || 0);
    let target = null;
    for (const entry of definitionProviders) {
      if (!matchDocumentSelector(entry.selector, d)) continue;
      try {
        const res = await entry.provider.provideDefinition(d, pos, new CancellationTokenSource().token);
        const first = Array.isArray(res) ? res[0] : res;
        if (first) {
          const uri = first.targetUri || first.uri;
          const range = first.targetSelectionRange || first.targetRange || first.range;
          const p = uri && (uri.fsPath || uri.path);
          if (p) {
            target = {
              path: p,
              line: range && range.start ? range.start.line : 0,
              character: range && range.start ? range.start.character : 0,
            };
            break;
          }
        }
      } catch (_) {}
    }
    if (target) {
      send({ type: 'definition_result', request_id: req.request_id || '', ...target });
    }
  } else if (req.type === 'request_signature_help') {
    const filePath = req.path || '';
    const d = docs.get(filePath) || makeTextDocument(filePath, req.language_id || 'plaintext', req.text || '');
    if (typeof req.text === 'string') d._setText(req.text);
    docs.set(filePath, d);
    const pos = new Position(req.line || 0, req.character || 0);
    for (const entry of signatureHelpProviders) {
      if (!matchDocumentSelector(entry.selector, d)) continue;
      try {
        const sh = await entry.provider.provideSignatureHelp(
          d, pos, new CancellationTokenSource().token, { triggerKind: 1, isRetrigger: false }
        );
        if (sh && Array.isArray(sh.signatures) && sh.signatures.length > 0) {
          const sig = sh.signatures[sh.activeSignature || 0] || sh.signatures[0];
          send({
            type: 'signature_help_result',
            request_id: req.request_id || '',
            label: String(sig.label || ''),
            documentation: extractMarkdownText(sig.documentation).slice(0, 260),
            active_parameter: sh.activeParameter || 0,
          });
          break;
        }
      } catch (_) {}
    }
  } else if (req.type === 'request_code_actions') {
    const filePath = req.path || '';
    const d = docs.get(filePath) || makeTextDocument(filePath, req.language_id || 'plaintext', req.text || '');
    if (typeof req.text === 'string') d._setText(req.text);
    docs.set(filePath, d);
    const range = new Range(req.line || 0, req.character || 0, req.end_line ?? (req.line || 0), req.end_character ?? (req.character || 0));
    const actions = [];
    for (const entry of codeActionProviders) {
      if (!matchDocumentSelector(entry.selector, d)) continue;
      try {
        const res = await entry.provider.provideCodeActions(
          d, range, { diagnostics: [], triggerKind: 1 }, new CancellationTokenSource().token
        );
        for (const a of (Array.isArray(res) ? res : [])) {
          if (!a || !a.title) continue;
          const edits = [];
          if (a.edit && typeof a.edit.entries === 'function') {
            for (const [uri, list] of a.edit.entries()) {
              for (const e of list) {
                edits.push({
                  path: uri.fsPath || uri.path || filePath,
                  start_line: e.range.start.line,
                  start_char: e.range.start.character,
                  end_line: e.range.end.line,
                  end_char: e.range.end.character,
                  new_text: String(e.newText || ''),
                });
              }
            }
          }
          actions.push({
            title: String(a.title),
            kind: String((a.kind && a.kind.value) || a.kind || 'quickfix'),
            command: a.command && typeof a.command === 'object' ? String(a.command.command || '') : String(a.command || ''),
            edits,
          });
        }
      } catch (_) {}
    }
    send({ type: 'code_actions_result', request_id: req.request_id || '', actions: actions.slice(0, 12) });
  } else if (req.type === 'request_document_symbols') {
    const filePath = req.path || '';
    const d = docs.get(filePath) || makeTextDocument(filePath, req.language_id || 'plaintext', req.text || '');
    if (typeof req.text === 'string') d._setText(req.text);
    docs.set(filePath, d);
    const symbols = [];
    const pushSym = (s) => {
      if (!s || !s.name) return;
      const r = s.selectionRange || s.range || (s.location && s.location.range);
      symbols.push({
        name: String(s.name),
        detail: String(s.detail || s.containerName || ''),
        kind: String(s.kind ?? ''),
        line: r && r.start ? r.start.line : 0,
      });
      if (Array.isArray(s.children)) {
        for (const c of s.children) pushSym(c);
      }
    };
    for (const entry of documentSymbolProviders) {
      if (!matchDocumentSelector(entry.selector, d)) continue;
      try {
        const res = await entry.provider.provideDocumentSymbols(d, new CancellationTokenSource().token);
        if (Array.isArray(res)) {
          for (const s of res) pushSym(s);
        }
      } catch (_) {}
    }
    send({ type: 'document_symbols_result', request_id: req.request_id || '', path: filePath, symbols: symbols.slice(0, 120) });
  } else if (req.type === 'request_inline_completions') {
    const filePath = req.path || '';
    const d = docs.get(filePath) || makeTextDocument(filePath, req.language_id || 'plaintext', req.text || '');
    if (typeof req.text === 'string') d._setText(req.text);
    if (req.language_id) d.languageId = req.language_id;
    docs.set(filePath, d);
    const pos = new Position(req.line || 0, req.character || 0);
    let bestText = '';
    for (const entry of inlineCompletionProviders) {
      if (!matchDocumentSelector(entry.selector, d)) continue;
      try {
        const res = await entry.provider.provideInlineCompletionItems(
          d, pos, { triggerKind: InlineCompletionTriggerKind.Automatic }, new CancellationTokenSource().token
        );
        const list = Array.isArray(res) ? res : (res && Array.isArray(res.items) ? res.items : []);
        for (const it of list) {
          const txt = cleanSnippetText(it && it.insertText);
          if (txt) { bestText = txt; break; }
        }
        if (bestText) break;
      } catch (_) {}
    }
    send({
      type: 'inline_completions_result',
      request_id: req.request_id || '',
      path: filePath,
      line: pos.line,
      character: pos.character,
      text: bestText,
    });
  } else if (req.type === 'open_webview_view') {
    await openRegisteredWebviewView(req.view_id, req.title);
  } else if (req.type === 'close_webview') {
    webviewPanels.get(req.panel_id)?.dispose();
  } else if (req.type === 'webview_message') {
    const panel = webviewPanels.get(req.panel_id);
    if (panel) panel._emitMsg(req.payload);
  } else if (req.type === 'shutdown') {
    await shutdown();
  }
}
"#;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostTextEdit {
    pub path: String,
    #[serde(default)]
    pub snippet_selection:Option<[usize;2]>,
    pub start_line: usize,
    pub start_char: usize,
    pub end_line: usize,
    pub end_char: usize,
    pub new_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostDiagnostic {
    pub file: String,
    pub line: usize,
    pub severity: String,
    pub message: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuickPickItemData {
    pub index: usize,
    pub label: String,
    pub description: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostCompletionItem {
    pub label: String,
    pub insert_text: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub documentation: String,
    #[serde(default)]
    pub icon_svg_path: Option<String>,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub additional_edits: Vec<HostTextEdit>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostCodeAction {
    pub title: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub arguments: Vec<Value>,
    #[serde(default)]
    pub edits: Vec<HostTextEdit>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostDocumentSymbol {
    pub name: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub line: usize,
}

#[derive(Debug, Clone)]
pub enum NodeHostEvent {
    Ready,
    Activated { id: String, ok: bool, error: Option<String> },
    CommandRegistered { command: String },
    CompletionProviderRegistered { triggers: Vec<String> },
    CompletionsResult {
        request_id: String,
        path: String,
        line: usize,
        character: usize,
        items: Vec<HostCompletionItem>,
    },
    HoverResult {
        request_id: String,
        path: String,
        line: usize,
        character: usize,
        contents: String,
        icon_svg_path: Option<String>,
    },
    InlineCompletionsResult {
        request_id: String,
        path: String,
        line: usize,
        character: usize,
        text: String,
    },
    DefinitionResult {
        request_id: String,
        path: String,
        line: usize,
        character: usize,
    },
    SignatureHelpResult {
        request_id: String,
        label: String,
        documentation: String,
        active_parameter: usize,
    },
    CodeActionsResult {
        request_id: String,
        actions: Vec<HostCodeAction>,
    },
    DocumentSymbolsResult {
        request_id: String,
        path: String,
        symbols: Vec<HostDocumentSymbol>,
    },
    Notification { level: String, message: String },
    StatusBar { id: String, text: String, tooltip: String, command: String },
    Diagnostics { source: String, items: Vec<HostDiagnostic> },
    ApplyEdits { edits: Vec<HostTextEdit>, format_id: Option<u64> },
    WorkspaceEdits {request_id:u32, edits:Vec<HostTextEdit>},
    WebviewOpen { panel_id: String, view_type: String, title: String, owner: String },
    WebviewDisposed { panel_id: String },
    WebviewHtml { panel_id: String, title: String, html: String },
    WebviewReveal { panel_id: String },
    WebviewPostMessage { panel_id: String, payload: Value },
    WebviewProviderRegistered { view_id: String },
    QuickPickRequest {
        request_id: String,
        title: String,
        placeholder: String,
        items: Vec<QuickPickItemData>,
    },
    InputBoxRequest {
        request_id: String,
        title: String,
        placeholder: String,
        value: String,
    },
    OpenSettings { query: String },
    OpenFile { path: String },
    OpenExternal { uri: String },
    ClipboardWrite { text: String },
    ExtensionOutput { channel: String, line: String, clear: bool, reveal: bool },
    TerminalCommand { name: String, text: String },
    TerminalEnvironment { root: std::path::PathBuf, collections: crate::environment_collection::EnvironmentCollections },
    FocusDocument { path: Option<PathBuf>, selections: Vec<[usize; 4]> },
    Log { level: String, message: String },
}

struct HostRequest {
    message: Value,
    snapshot: Option<Box<dyn FnOnce() -> String + Send>>,
}

impl HostRequest {
    fn replaceable(&self) -> bool {
        matches!(self.message["type"].as_str(), Some("change_document" | "request_completions" | "request_inline_completions"))
    }

    fn enqueue(self, queue: &mut std::collections::VecDeque<Self>) {
        // A save, command or other observer must see the document as it was at that point.
        if self.replaceable() {
            let changed = self.message["type"] == "change_document";
            let mut index = queue.len();
            while index > 0 {
                index -= 1;
                let older = &queue[index];
                if !older.replaceable() { break; }
                if self.message["path"] == older.message["path"] && (changed || self.message["type"] == older.message["type"]) {
                    queue.remove(index);
                }
            }
        }
        queue.push_back(self);
    }

    fn into_message(mut self) -> Value {
        if let Some(snapshot) = self.snapshot { self.message["text"] = Value::String(snapshot()); }
        self.message
    }
}

pub struct NodeExtensionHost {
    child: Option<Child>,
    starting: Option<Receiver<Child>>,
    outgoing: std::sync::Arc<std::sync::Mutex<std::collections::VecDeque<HostRequest>>>,
    wake: mpsc::SyncSender<()>,
    rx: Receiver<NodeHostEvent>,
}

impl NodeExtensionHost {
    pub fn spawn(
        cache_dir: &Path,
        workspace_root: &Path,
        extensions: &[(String, PathBuf, PathBuf)],
    ) -> anyhow::Result<Self> {
        let use_vscode = extensions.iter().any(|(_,dir,_)| {
            std::fs::read(dir.join("package.json")).ok()
                .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
                .is_some_and(|manifest| manifest["engines"]["vscode"].is_string())
        });
        Self::spawn_runtime(cache_dir,workspace_root,extensions,use_vscode)
    }

    pub fn spawn_runtime(cache_dir:&Path,workspace_root:&Path,extensions:&[(String,PathBuf,PathBuf)],use_vscode:bool)->anyhow::Result<Self>{
        if use_vscode && std::env::var_os("NAKROTH_LEGACY_EXTENSION_HOST").is_none() {
            let (events, rx) = mpsc::sync_channel(512);
            let (send, commands) = mpsc::sync_channel(8);
            let (started, starting)=mpsc::sync_channel(1);
            let cache=cache_dir.to_owned();
            let root=workspace_root.to_owned();
            let installed=extensions.to_vec();
            std::thread::Builder::new().name("nakroth-host-start".to_owned()).spawn(move || {
                match crate::upstream_host::spawn(&cache,&root,&installed,commands,events.clone()) {
                    Ok(child)=>if let Err(mpsc::SendError(mut child))=started.send(child){let _=child.kill();let _=child.wait();},
                    Err(error)=>{let _=events.send(NodeHostEvent::Log{level:"error".into(),message:format!("Extension host start failed: {error}")});}
                }
            })?;
            let (wake, signals) = mpsc::sync_channel(1);
            let outgoing = std::sync::Arc::new(std::sync::Mutex::new(std::collections::VecDeque::<HostRequest>::new()));
            let pending = std::sync::Arc::clone(&outgoing);
            std::thread::spawn(move || {
                for () in signals {
                    loop {
                        let next = pending.lock().unwrap_or_else(|e| e.into_inner()).pop_front();
                        let Some(request) = next else { break };
                        if send.send(request.into_message()).is_err() { return; }
                    }
                }
            });
            return Ok(Self {child:None, starting:Some(starting), outgoing, wake, rx});
        }
        let host_dir = cache_dir.join("ext-host");
        std::fs::create_dir_all(&host_dir)?;
        let script_path = host_dir.join("host.cjs");
        std::fs::write(&script_path, NODE_HOST_SCRIPT)?;

        let mut cmd = Command::new("node");
        cmd.arg(&script_path)
            .current_dir(workspace_root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }

        let mut child = cmd.spawn()?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| anyhow::anyhow!("Node host missing stdin"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow::anyhow!("Node host missing stdout"))?;

        let (tx, rx) = mpsc::sync_channel(512);
        std::thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines().map_while(Result::ok) {
                let Ok(v) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                let kind = v.get("type").and_then(|x| x.as_str()).unwrap_or("");
                let ev = match kind {
                    "ready" => NodeHostEvent::Ready,
                    "activated" => NodeHostEvent::Activated {
                        id: v.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        ok: v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false),
                        error: v.get("error").and_then(|x| x.as_str()).map(|s| s.to_string()),
                    },
                    "command_registered" => NodeHostEvent::CommandRegistered {
                        command: v.get("command").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    },
                    "completion_provider_registered" => {
                        let triggers: Vec<String> = v
                            .get("triggers")
                            .and_then(|x| serde_json::from_value(x.clone()).ok())
                            .unwrap_or_default();
                        NodeHostEvent::CompletionProviderRegistered { triggers }
                    }
                    "completions_result" => {
                        let items: Vec<HostCompletionItem> = v
                            .get("items")
                            .and_then(|x| serde_json::from_value(x.clone()).ok())
                            .unwrap_or_default();
                        NodeHostEvent::CompletionsResult {
                            request_id: v.get("request_id").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                            path: v.get("path").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                            line: v.get("line").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
                            character: v.get("character").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
                            items,
                        }
                    }
                    "hover_result" => NodeHostEvent::HoverResult {
                        request_id: v.get("request_id").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        path: v.get("path").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        line: v.get("line").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
                        character: v.get("character").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
                        contents: v.get("contents").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        icon_svg_path: v.get("icon_svg_path").and_then(|x| x.as_str()).map(|s| s.to_string()),
                    },
                    "inline_completions_result" => NodeHostEvent::InlineCompletionsResult {
                        request_id: v.get("request_id").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        path: v.get("path").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        line: v.get("line").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
                        character: v.get("character").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
                        text: v.get("text").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    },
                    "definition_result" => NodeHostEvent::DefinitionResult {
                        request_id: v.get("request_id").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        path: v.get("path").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        line: v.get("line").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
                        character: v.get("character").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
                    },
                    "signature_help_result" => NodeHostEvent::SignatureHelpResult {
                        request_id: v.get("request_id").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        label: v.get("label").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        documentation: v.get("documentation").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        active_parameter: v.get("active_parameter").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
                    },
                    "code_actions_result" => {
                        let actions: Vec<HostCodeAction> = v
                            .get("actions")
                            .and_then(|x| serde_json::from_value(x.clone()).ok())
                            .unwrap_or_default();
                        NodeHostEvent::CodeActionsResult {
                            request_id: v.get("request_id").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                            actions,
                        }
                    }
                    "document_symbols_result" => {
                        let symbols: Vec<HostDocumentSymbol> = v
                            .get("symbols")
                            .and_then(|x| serde_json::from_value(x.clone()).ok())
                            .unwrap_or_default();
                        NodeHostEvent::DocumentSymbolsResult {
                            request_id: v.get("request_id").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                            path: v.get("path").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                            symbols,
                        }
                    }
                    "notification" => NodeHostEvent::Notification {
                        level: v.get("level").and_then(|x| x.as_str()).unwrap_or("info").to_string(),
                        message: v.get("message").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    },
                    "status_bar" => NodeHostEvent::StatusBar {
                        id: v.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        text: v.get("text").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        tooltip: v.get("tooltip").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        command: v.get("command").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    },
                    "diagnostics" => {
                        let source = v.get("source").and_then(|x| x.as_str()).unwrap_or("ext").to_string();
                        let items: Vec<HostDiagnostic> = v
                            .get("items")
                            .and_then(|x| serde_json::from_value(x.clone()).ok())
                            .unwrap_or_default();
                        NodeHostEvent::Diagnostics { source, items }
                    }
                    "apply_edits" => {
                        let edits: Vec<HostTextEdit> = v
                            .get("edits")
                            .and_then(|x| serde_json::from_value(x.clone()).ok())
                            .unwrap_or_default();
                        NodeHostEvent::ApplyEdits { edits, format_id: v["format_id"].as_u64() }
                    }
                    "webview_dispose" => NodeHostEvent::WebviewDisposed {
                        panel_id: v["panel_id"].as_str().unwrap_or_default().to_string(),
                    },
                    "webview_open" => NodeHostEvent::WebviewOpen {
                        owner: v["owner"].as_str().unwrap_or_default().to_owned(),
                        panel_id: v.get("panel_id").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        view_type: v.get("view_type").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        title: v.get("title").and_then(|x| x.as_str()).unwrap_or("Extension").to_string(),
                    },
                    "webview_html" => NodeHostEvent::WebviewHtml {
                        panel_id: v.get("panel_id").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        title: v.get("title").and_then(|x| x.as_str()).unwrap_or("Extension").to_string(),
                        html: v.get("html").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    },
                    "webview_reveal" => NodeHostEvent::WebviewReveal {
                        panel_id: v.get("panel_id").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    },
                    "webview_post_message" => NodeHostEvent::WebviewPostMessage {
                        panel_id: v.get("panel_id").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        payload: v.get("payload").cloned().unwrap_or(Value::Null),
                    },
                    "webview_provider_registered" => NodeHostEvent::WebviewProviderRegistered {
                        view_id: v.get("view_id").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    },
                    "quick_pick_request" => {
                        let items: Vec<QuickPickItemData> = v
                            .get("items")
                            .and_then(|x| serde_json::from_value(x.clone()).ok())
                            .unwrap_or_default();
                        NodeHostEvent::QuickPickRequest {
                            request_id: v.get("request_id").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                            title: v.get("title").and_then(|x| x.as_str()).unwrap_or("Select Option").to_string(),
                            placeholder: v.get("placeholder").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                            items,
                        }
                    }
                    "input_box_request" => NodeHostEvent::InputBoxRequest {
                        request_id: v.get("request_id").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        title: v.get("title").and_then(|x| x.as_str()).unwrap_or("Input").to_string(),
                        placeholder: v.get("placeholder").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        value: v.get("value").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    },
                    "open_settings" => NodeHostEvent::OpenSettings {
                        query: v.get("query").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    },
                    "open_file" => NodeHostEvent::OpenFile {
                        path: v.get("path").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    },
                    "open_external" => NodeHostEvent::OpenExternal {
                        uri: v.get("uri").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    },
                    "clipboard_write" => NodeHostEvent::ClipboardWrite {
                        text: v.get("text").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    },
                    "terminal_command" => NodeHostEvent::TerminalCommand {
                        name: v.get("name").and_then(|x| x.as_str()).unwrap_or("Extension").to_string(),
                        text: v.get("text").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    },
                    "log" => NodeHostEvent::Log {
                        level: v.get("level").and_then(|x| x.as_str()).unwrap_or("info").to_string(),
                        message: v.get("message").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    },
                    _ => continue,
                };
                if tx.send(ev).is_err() {
                    break;
                }
            }
        });

        let (wake, signals) = mpsc::sync_channel(1);
        let outgoing = std::sync::Arc::new(std::sync::Mutex::new(std::collections::VecDeque::<HostRequest>::new()));
        let requests = std::sync::Arc::clone(&outgoing);
        std::thread::spawn(move || {
            let mut stdin = std::io::BufWriter::new(stdin);
            for () in signals {
                loop {
                    let request = requests.lock().unwrap_or_else(|e| e.into_inner()).pop_front();
                    let Some(request) = request else { break };
                    let message = request.into_message();
                    if writeln!(stdin, "{message}").and_then(|_| stdin.flush()).is_err() { return; }
                }
            }
        });
        let host = Self { child: Some(child), starting:None, outgoing, wake, rx };

        let ext_payload: Vec<Value> = extensions
            .iter()
            .map(|(id, dir, main_js)| {
                let manifest = std::fs::read(dir.join("package.json")).ok()
                    .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok()).unwrap_or_default();
                json!({
                    "id": id,
                    "events": crate::activation_events::read_activation_events(id, &manifest),
                    "install_dir": dir.to_string_lossy(),
                    "main_js": main_js.to_string_lossy(),
                })
            })
            .collect();
        let state_root = host_dir.join("state");
        host.send_json(json!({
            "type": "init",
            "workspace_root": workspace_root.to_string_lossy(),
            "state_root": state_root.to_string_lossy(),
            "extensions": ext_payload,
        }));
        Ok(host)
    }

    fn send_json(&self, v: Value) {
        self.queue(HostRequest { message: v, snapshot: None });
    }

    fn queue(&self, request: HostRequest) {
        let mut pending = self.outgoing.lock().unwrap_or_else(|e| e.into_inner());
        request.enqueue(&mut pending);
        if let Err(mpsc::TrySendError::Disconnected(())) = self.wake.try_send(()) {
            pending.clear();
        }
    }

    pub fn queue_document_change(&self, path: &Path, language: &str, snapshot: impl FnOnce() -> String + Send + 'static) {
        self.queue(HostRequest {
            message: json!({ "type": "change_document", "path": path.to_string_lossy(), "language_id": language }),
            snapshot: Some(Box::new(snapshot)),
        });
    }

    pub fn suggest_for_open_document(&self, seq: u64, path: &Path, language: &str, line: usize, character: usize, trigger: Option<&str>, word:&str) {
        for (kind, prefix) in [("request_completions", "cmp"), ("request_inline_completions", "inl")] {
            self.send_json(json!({"type":kind, "request_id":format!("{prefix}-{seq}"), "path":path.to_string_lossy(),
                "language_id":language, "line":line, "character":character, "trigger_character":trigger, "word":word}));
        }
    }

    pub fn notify_workspace_files(&self, changes: &[(PathBuf, &'static str)]) {
        self.send_json(json!({"type":"workspace_files", "changes":changes}));
    }

    pub fn set_workspace_root(&self, root: &Path) {
        self.send_json(json!({
            "type": "workspace_changed",
            "workspace_root": root.to_string_lossy(),
        }));
    }

    pub fn notify_open_document(&self, path: &Path, language_id: &str, text: &str) {
        self.send_json(json!({
            "type": "open_document",
            "path": path.to_string_lossy(),
            "language_id": language_id,
            "text": text,
        }));
    }

    pub fn notify_change_document(&self, path: &Path, language_id: &str, text: &str) {
        self.send_json(json!({
            "type": "change_document",
            "path": path.to_string_lossy(),
            "language_id": language_id,
            "text": text,
        }));
    }

    pub fn notify_close_document(&self, path: &Path) {
        self.send_json(json!({ "type": "close_document", "path": path }));
    }

    pub fn focus_document(&self, path: Option<&Path>, selections: &[[usize; 4]]) {
        self.send_json(json!({ "type": "focus_document", "path": path, "selections": selections }));
    }

    pub fn notify_save_document(&self, path: &Path) {
        self.send_json(json!({
            "type": "save_document",
            "path": path.to_string_lossy(),
        }));
    }

    pub fn execute_command_with_arguments(&self, command:&str, args:&[Value]) {
        self.send_json(json!({"type":"execute_command","command":command,"args":args}));
    }

    pub fn execute_command(&self, command: &str) {
        self.send_json(json!({
            "type": "execute_command",
            "command": command,
        }));
    }

    pub fn format_document(&self, path: &Path, tab_size: usize, format_id: u64) {
        self.send_json(json!({
            "type": "format_document",
            "format_id": format_id,
            "path": path.to_string_lossy(),
            "tab_size": tab_size,
        }));
    }

    pub fn request_completions(
        &self,
        request_id: &str,
        path: &Path,
        language_id: &str,
        text: &str,
        line: usize,
        character: usize,
        trigger_character: Option<&str>,
    ) {
        self.send_json(json!({
            "type": "request_completions",
            "request_id": request_id,
            "path": path.to_string_lossy(),
            "language_id": language_id,
            "text": text,
            "line": line,
            "character": character,
            "trigger_character": trigger_character,
        }));
    }

    pub fn request_hover(
        &self,
        request_id: &str,
        path: &Path,
        language_id: &str,
        text: &str,
        line: usize,
        character: usize,
    ) {
        self.send_json(json!({
            "type": "request_hover",
            "request_id": request_id,
            "path": path.to_string_lossy(),
            "language_id": language_id,
            "text": text,
            "line": line,
            "character": character,
        }));
    }

    pub fn request_inline_completions(
        &self,
        request_id: &str,
        path: &Path,
        language_id: &str,
        text: &str,
        line: usize,
        character: usize,
    ) {
        self.send_json(json!({
            "type": "request_inline_completions",
            "request_id": request_id,
            "path": path.to_string_lossy(),
            "language_id": language_id,
            "text": text,
            "line": line,
            "character": character,
        }));
    }

    pub fn request_definition(
        &self,
        request_id: &str,
        path: &Path,
        language_id: &str,
        text: &str,
        line: usize,
        character: usize,
    ) {
        self.send_json(json!({
            "type": "request_definition",
            "request_id": request_id,
            "path": path.to_string_lossy(),
            "language_id": language_id,
            "text": text,
            "line": line,
            "character": character,
        }));
    }

    pub fn request_signature_help(
        &self,
        request_id: &str,
        path: &Path,
        language_id: &str,
        text: &str,
        line: usize,
        character: usize,
    ) {
        self.send_json(json!({
            "type": "request_signature_help",
            "request_id": request_id,
            "path": path.to_string_lossy(),
            "language_id": language_id,
            "text": text,
            "line": line,
            "character": character,
        }));
    }

    pub fn request_code_actions(
        &self,
        request_id: &str,
        path: &Path,
        language_id: &str,
        text: &str,
        line: usize,
        character: usize,
    ) {
        self.send_json(json!({
            "type": "request_code_actions",
            "request_id": request_id,
            "path": path.to_string_lossy(),
            "language_id": language_id,
            "text": text,
            "line": line,
            "character": character,
        }));
    }

    pub fn request_document_symbols(
        &self,
        request_id: &str,
        path: &Path,
        language_id: &str,
        text: &str,
    ) {
        self.send_json(json!({
            "type": "request_document_symbols",
            "request_id": request_id,
            "path": path.to_string_lossy(),
            "language_id": language_id,
            "text": text,
        }));
    }

    pub fn open_webview_view(&self, view_id: &str, title: &str) {
        self.send_json(json!({
            "type": "open_webview_view",
            "view_id": view_id,
            "title": title,
        }));
    }

    pub fn webview_visibility(&self, panel_id: &str, visible: bool) {
        self.send_json(json!({"type":"webview_visibility", "panel_id":panel_id, "visible":visible}));
    }

    pub fn close_webview(&self, panel_id: &str) {
        self.send_json(json!({ "type": "close_webview", "panel_id": panel_id }));
    }

    pub fn post_webview_message(&self, panel_id: &str, payload: Value) {
        self.send_json(json!({
            "type": "webview_message",
            "panel_id": panel_id,
            "payload": payload,
        }));
    }

    pub fn respond_quick_pick(&self, request_id: &str, selected_index: Option<usize>) {
        self.send_json(json!({
            "type": "quick_pick_response",
            "request_id": request_id,
            "selected_index": selected_index,
        }));
    }

    pub fn edits_applied(&self,request_id:u32,ok:bool) {
        self.send_json(json!({"type":"edits_applied","request_id":request_id,"ok":ok}));
    }

    pub fn respond_input_box(&self, request_id: &str, value: Option<String>) {
        self.send_json(json!({
            "type": "input_box_response",
            "request_id": request_id,
            "value": value,
        }));
    }

    pub fn drain_events(&self) -> Vec<NodeHostEvent> {
        self.rx.try_iter().take(128).collect()
    }

    /// Returns `true` if the isolated out-of-process Node.js Extension Host sidecar is still running.
    /// If an extension triggers a fatal crash in Node.js, returns `false` so Nakroth can cleanly
    /// report the crash and auto-recover without affecting core Rust/GPUI state.
    pub fn is_alive(&mut self) -> bool {
        if let Some(starting)=&self.starting {
            match starting.try_recv() {
                Ok(child)=>{self.child=Some(child);self.starting=None;}
                Err(mpsc::TryRecvError::Empty)=>return true,
                Err(mpsc::TryRecvError::Disconnected)=>return false,
            }
        }
        self.child.as_mut().is_some_and(|child| matches!(child.try_wait(), Ok(None)))
    }
}

impl Drop for NodeExtensionHost {
    fn drop(&mut self) {
        let child=self.child.take();
        let starting=self.starting.take();
        self.outgoing.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.send_json(json!({ "type": "shutdown" }));
        // RSCode exthost/src/lib.rs gives deactivate five seconds and reaps the host after six.
        std::thread::spawn(move || {
            let Some(mut child)=child.or_else(||starting.and_then(|rx|rx.recv().ok())) else {return};
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(6);
            while std::time::Instant::now() < deadline {
                match child.try_wait() {
                    Ok(Some(_)) => return,
                    Ok(None) => std::thread::sleep(std::time::Duration::from_millis(25)),
                    Err(_) => break,
                }
            }
            let _ = child.kill();
            let _ = child.wait();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_coalesces_snapshots_without_crossing_a_save() {
        let mut queue = std::collections::VecDeque::new();
        let push = |queue: &mut std::collections::VecDeque<_>, kind: &str, seq: u64| {
            HostRequest {
                message: json!({"type":kind, "path":"main.rs", "seq":seq}),
                snapshot: (kind == "change_document").then(|| Box::new(move || seq.to_string()) as Box<dyn FnOnce() -> String + Send>),
            }.enqueue(queue);
        };
        for seq in 0..1000 {
            if seq == 500 { push(&mut queue, "save_document", seq); }
            for kind in ["change_document", "request_completions", "request_inline_completions"] {
                push(&mut queue, kind, seq);
            }
        }
        let messages: Vec<_> = queue.into_iter().map(HostRequest::into_message).collect();
        assert_eq!(messages.len(), 7);
        assert_eq!(messages[0]["text"], "499");
        assert_eq!(messages[3]["type"], "save_document");
        assert_eq!(messages[4]["text"], "999");
        assert!(messages[5].get("text").is_none() && messages[6].get("text").is_none());
    }

    #[test]
    fn esm_extensions_can_import_vscode_and_await_activation() {
        let root = std::env::temp_dir().join(format!("nk esm #{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let main = root.join("main.mjs");
        std::fs::write(root.join("package.json"), r#"{"main":"./main.mjs","type":"module","activationEvents":["*"]}"#).unwrap();
        std::fs::write(&main, r#"import vscode, { commands, window } from 'vscode';
await Promise.resolve();
export function activate(context) {
    if (vscode.commands !== commands) throw Error('mismatched API');
    context.subscriptions.push(commands.registerCommand('esm.run', () => window.showInformationMessage('esm ok')));
}"#).unwrap();
        let host = NodeExtensionHost::spawn(&root, &root, &[("test.esm".into(), root.clone(), main)]).unwrap();
        host.execute_command("esm.run");
        loop {
            match host.rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap() {
                NodeHostEvent::Activated { ok: false, error, .. } => panic!("{error:?}"),
                NodeHostEvent::Notification { message, .. } => { assert_eq!(message, "esm ok"); break; }
                _ => {}
            }
        }
        drop(host);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn dropping_host_calls_deactivate_and_disposes_subscriptions_once() {
        let root = std::env::temp_dir().join(format!("nk-exit-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let main = root.join("main.js");
        std::fs::write(root.join("package.json"), r#"{"main":"./main.js","activationEvents":["*"]}"#).unwrap();
        std::fs::write(&main, r#"const fs = require('fs');
exports.activate = ctx => {
    fs.writeFileSync('events', '');
    ctx.subscriptions.push({dispose() { fs.appendFileSync('events', 'dispose '); }});
};
exports.deactivate = async () => {
    await new Promise(resolve => setImmediate(resolve));
    fs.appendFileSync('events', 'deactivate ');
};"#).unwrap();
        let mut host = NodeExtensionHost::spawn(&root, &root, &[("test.exit".into(), root.clone(), main)]).unwrap();
        let rx = std::mem::replace(&mut host.rx, std::sync::mpsc::channel().1);
        while !matches!(rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap(), NodeHostEvent::Ready) {}
        drop(host);
        loop {
            match rx.recv_timeout(std::time::Duration::from_secs(8)) {
                Ok(_) => continue,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                Err(_) => panic!("host did not stop"),
            }
        }
        let events = std::fs::read_to_string(root.join("events")).unwrap();
        let mut events = events.split_whitespace().collect::<Vec<_>>();
        events.sort();
        let _ = std::fs::remove_dir_all(root);
        assert_eq!(events, ["deactivate", "dispose"]);
    }

    #[test]
    fn extension_dispose_requests_view_closure_and_releases_listeners() {
        let root = std::env::temp_dir().join(format!("nk-panel-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let main = root.join("main.js");
        std::fs::write(root.join("package.json"), r#"{"main":"main.js","activationEvents":["*"]}"#).unwrap();
        std::fs::write(&main, r#"const v = require('vscode');
exports.activate = () => v.commands.registerCommand('show.panel', () => {
    const p = v.window.createWebviewPanel('test', 'Demo', 1, {enableScripts:true});
    p.onDidDispose(() => v.window.showInformationMessage('disposed'));
    p.webview.onDidReceiveMessage(msg => { if (msg.close) { p.dispose(); p.dispose(); } });
    p.webview.html = '<html>demo</html>';
});"#).unwrap();
        let host = NodeExtensionHost::spawn(&root, &root, &[("test.panel".into(), root.clone(), main)]).unwrap();
        loop {
            match host.rx.recv_timeout(std::time::Duration::from_secs(12)).expect("extension startup timed out") {
                NodeHostEvent::Ready => break,
                NodeHostEvent::Activated { ok:false, error,.. } => panic!("{error:?}"),
                _ => {}
            }
        }
        host.execute_command("show.panel");
        let mut disposed = 0;
        loop {
            match host.rx.recv_timeout(std::time::Duration::from_secs(2)) {
                Ok(NodeHostEvent::WebviewOpen { owner, .. }) => assert_eq!(owner, "test.panel"),
                Ok(NodeHostEvent::WebviewDisposed { .. }) => break,
                Ok(NodeHostEvent::WebviewHtml { panel_id, .. }) => host.post_webview_message(&panel_id, json!({"close":true})),
                Ok(NodeHostEvent::Notification { message, .. }) if message == "disposed" => {
                    disposed += 1;
                    if disposed > 1 { panic!("dispose callback fired twice"); }
                }
                Ok(_) => {}
                Err(error) => panic!("panel did not close: {error}"),
            }
        }
        assert_eq!(disposed, 1);
        drop(host);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn upstream_document_and_workbench_commands_reach_nakroth() {
        let root=std::env::temp_dir().join(format!("nk-workbench-{}",uuid::Uuid::new_v4()));
        let ext=root.join("plugin");
        std::fs::create_dir_all(&ext).unwrap();
        let path=root.join("sample.txt");
        std::fs::write(&path,"sample text").unwrap();
        let main=ext.join("extension.js");
        std::fs::write(ext.join("package.json"),r#"{"publisher":"local","name":"fixture","version":"1.0.0","main":"./extension.js","engines":{"vscode":"^1.95.0"},"contributes":{"commands":[{"command":"fixture.open","title":"Open"}]}}"#).unwrap();
        std::fs::write(&main,r#"const v=require('vscode');
exports.activate=ctx=>ctx.subscriptions.push(v.commands.registerCommand('fixture.open',async()=>{
 try {
  await v.commands.executeCommand('workbench.action.openSettings','editor.fontSize');
  const uri=v.Uri.joinPath(v.workspace.workspaceFolders[0].uri,'sample.txt');
  const doc=await v.workspace.openTextDocument(uri);
  const editor=await v.window.showTextDocument(doc);
  await v.window.showInformationMessage(editor.document.getText());
 } catch(error) {await v.window.showErrorMessage(String(error));}
}));"#).unwrap();
        let host=NodeExtensionHost::spawn(&root.join("cache"),&root,&[("local.fixture".into(),ext,main)]).unwrap();
        host.execute_command("fixture.open");
        let mut settings=false;
        let mut opened=false;
        loop {
            match host.rx.recv_timeout(std::time::Duration::from_secs(8)).unwrap() {
                NodeHostEvent::OpenSettings{query}=>settings=query=="editor.fontSize",
                NodeHostEvent::OpenFile{path:opened_path}=>opened=path.to_string_lossy().eq_ignore_ascii_case(&opened_path),
                NodeHostEvent::Notification{message,..}=>{assert_eq!(message,"sample text");break;}
                _=>{}
            }
        }
        drop(host);
        let _=std::fs::remove_dir_all(root);
        assert!(settings && opened);
    }

    #[test]
    fn installed_vscode_package_uses_its_settings_and_applies_workspace_edits() {
        let root = std::env::temp_dir().join(format!("nk-real-vsix-{}",uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join(".vscode")).unwrap();
        let path=root.join("source.rs");
        std::fs::write(&path,"demo").unwrap();
        std::fs::write(root.join(".vscode/settings.json"),r#"{ // project preferences
            "fixture.color":"green",
        }"#).unwrap();
        let archive = root.join("pack.vsix");
        let mut zip=zip::ZipWriter::new(std::fs::File::create(&archive).unwrap());
        let opts=zip::write::SimpleFileOptions::default();
        zip.start_file("extension/package.json",opts).unwrap();
        zip.write_all(br#"{"publisher":"local","name":"fixture","version":"1.0.0","main":"./main.js","engines":{"vscode":"^1.95.0"},"contributes":{"configuration":{"properties":{"fixture.color":{"type":"string","default":"blue"},"fixture.width":{"type":"number","default":6}}},"commands":[{"command":"fixture.run","title":"Run fixture"}]}}"#).unwrap();
        zip.start_file("extension/main.js",opts).unwrap();
        zip.write_all(br#"const v=require('vscode');
exports.activate=ctx=>ctx.subscriptions.push(v.commands.registerCommand('fixture.run',async()=>{
 const settings=v.workspace.getConfiguration('fixture');
 const edit=new v.WorkspaceEdit(); const doc=v.window.activeTextEditor.document;
 edit.replace(doc.uri,new v.Range(0,0,0,4),'after');
 const ok=await v.workspace.applyEdit(edit);
 await v.window.showInformationMessage([v.version,settings.get('color'),settings.get('width'),ok].join('|'));
}));"#).unwrap();
        zip.finish().unwrap();
        let installed=crate::install_local_vsix(&archive,&root.join("extensions")).unwrap();
        let rt=crate::runtime::VsixLanguageRuntime::scan_installed(&root.join("extensions"));
        let ext=rt.js_extensions()[0];
        let host=NodeExtensionHost::spawn(&root.join("cache"),&root,&[(ext.id.clone(),ext.install_dir.clone(),ext.main_js.clone().unwrap())]).unwrap();
        host.notify_open_document(&path,"rust","demo");
        host.execute_command("fixture.run");
        let mut edited=false;
        loop {
            match host.rx.recv_timeout(std::time::Duration::from_secs(8)).unwrap() {
                NodeHostEvent::WorkspaceEdits{edits,request_id}=>{
                    edited=edits.len()==1 && edits[0].new_text=="after" && Path::new(&edits[0].path)==path;
                    host.edits_applied(request_id,edited);
                }
                NodeHostEvent::Notification{message,..}=>{assert_eq!(message,"1.151.0|green|6|true");break;}
                NodeHostEvent::Activated{ok:false,error,..}=>panic!("{error:?}"),
                NodeHostEvent::Log{level,message} if level=="error"=>eprintln!("{}",message.chars().take(120).collect::<String>()),
                _=>{}
            }
        }
        assert!(edited);
        drop(host);
        crate::uninstall_extension(&installed).unwrap();
        let _=std::fs::remove_dir_all(root);
    }

    #[test]
    fn upstream_workspace_file_search_and_state_survive_restart() {
        let root = std::env::temp_dir().join(format!("nk-host-state-{}",uuid::Uuid::new_v4()));
        let ext = root.join("plugin");
        std::fs::create_dir_all(&ext).unwrap();
        let main = ext.join("extension.js");
        std::fs::write(ext.join("package.json"),r#"{"name":"demo","publisher":"test","version":"1.0.0","main":"./extension.js","engines":{"vscode":"^1.90.0"},"contributes":{"commands":[{"command":"test.files","title":"Files"}]}}"#).unwrap();
        std::fs::write(&main,r#"const v = require('vscode');
exports.activate = ctx => ctx.subscriptions.push(v.commands.registerCommand('test.files',async () => {
 try {
    const files = await v.workspace.findFiles('src/**/*.rs','**/skip/**',8);
    if(files.length!==1) throw Error('bad search: '+files.length);
    const data = await v.workspace.fs.readFile(files[0]);
    const stat = await v.workspace.fs.stat(files[0]);
    const a=ctx.workspaceState.get('local',0), b=ctx.globalState.get('session',0);
    await ctx.workspaceState.update('local',a+1);
    await ctx.globalState.update('session',b+1);
    await v.window.showInformationMessage([Buffer.from(data).toString(),stat.size,a,b].join('|'));
 } catch(e) {await v.window.showErrorMessage(String(e));}
}));"#).unwrap();
        for (name, expected) in [("one","hi|2|0|0"),("one","hi|2|1|1"),("two","hi|2|0|2")] {
            let project = root.join(name);
            std::fs::create_dir_all(project.join("src/skip")).unwrap();
            std::fs::write(project.join("src/example.rs"), "hi").unwrap();
            std::fs::write(project.join("src/skip/excluded.rs"), "no").unwrap();
            let host = NodeExtensionHost::spawn(&root.join("cache"),&project,&[("test.demo".into(),ext.clone(),main.clone())]).unwrap();
            host.execute_command("test.files");
            loop {
                match host.rx.recv_timeout(std::time::Duration::from_secs(8)).unwrap() {
                    NodeHostEvent::Notification {message,..} => { assert_eq!(message,expected); break; }
                    NodeHostEvent::Activated {ok:false,error,..} => panic!("{error:?}"),
                    _=>{}
                }
            }
        }
        let _=std::fs::remove_dir_all(root);
    }

    #[test]
    fn host_roundtrips_external_uri_and_panel_visibility() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("extension");
        std::fs::create_dir_all(&dir).unwrap();
        let main = dir.join("extension.js");
        std::fs::write(dir.join("package.json"),r#"{"name":"visibility","publisher":"test","version":"1.0.0","main":"./extension.js","engines":{"vscode":"^1.95.0"},"contributes":{"commands":[{"command":"test.external","title":"Local URI"}]}}"#).unwrap();
        std::fs::write(&main,r#"const v=require('vscode');exports.activate=ctx=>ctx.subscriptions.push(v.commands.registerCommand('test.external',async()=>{
            try {
                const uri=await v.env.asExternalUri(v.Uri.parse('http://localhost:3000/demo?q=1'));
                const panel=v.window.createWebviewPanel('example','Demo',1,{enableScripts:true});
                panel.onDidChangeViewState(()=>panel.webview.postMessage({visible:panel.visible, path:uri.path, query:uri.query}));
                panel.webview.html='<html><body>demo</body></html>';
            } catch(e) { await v.window.showErrorMessage(String(e)); }
        }));"#).unwrap();
        let host = NodeExtensionHost::spawn(&root.path().join("cache"),root.path(),&[("test.visibility".into(),dir,main)]).unwrap();
        host.execute_command("test.external");
        for _ in 0..60 {
            match host.rx.recv_timeout(std::time::Duration::from_secs(8)).unwrap() {
                NodeHostEvent::WebviewHtml {panel_id,..} => host.webview_visibility(&panel_id,false),
                NodeHostEvent::WebviewPostMessage {payload,..} => {
                    assert_eq!(payload, json!({"visible":false,"path":"/demo","query":"q=1"}));return;
                }
                NodeHostEvent::Notification {message,..} => panic!("{message}"),
                _=>{}
            }
        }
        panic!("no panel visibility callback");
    }

    #[test]
    fn workspace_host_uses_vscode_with_picks_and_webview_messages() {
        let root = std::env::temp_dir().join(format!("nk-upstream-ui-{}",uuid::Uuid::new_v4()));
        let ext = root.join("plugin");
        std::fs::create_dir_all(&ext).unwrap();
        let main = ext.join("extension.js");
        std::fs::write(ext.join("package.json"),r#"{"name":"demo","publisher":"test","version":"1.0.0","main":"./extension.js","engines":{"vscode":"^1.90.0"},"contributes":{"commands":[{"command":"test.panel","title":"Panel"}]}}"#).unwrap();
        std::fs::write(&main,r#"const v = require('vscode');
exports.activate = ctx => ctx.subscriptions.push(v.commands.registerCommand('test.panel',async () => {
    await v.window.showInformationMessage(v.version);
    const pick = await v.window.showQuickPick(['first','second']);
    const panel = v.window.createWebviewPanel('sample',pick,1,{enableScripts:true});
    panel.webview.onDidReceiveMessage(m => panel.webview.postMessage({answer:m.value+1}));
    panel.webview.html = '<html>test</html>';
}));"#).unwrap();
        let host = NodeExtensionHost::spawn(&root.join("cache"),&root,&[("test.demo".into(),ext,main)]).unwrap();
        host.execute_command("test.panel");
        let mut opened=false;
        for _ in 0..40 {
            match host.rx.recv_timeout(std::time::Duration::from_secs(8)).unwrap() {
                NodeHostEvent::Notification {message,..} => assert_eq!(message,"1.151.0"),
                NodeHostEvent::QuickPickRequest {request_id,items,..} => {
                    assert_eq!(items[1].label,"second"); host.respond_quick_pick(&request_id,Some(1));
                }
                NodeHostEvent::WebviewOpen {owner,title,..} => {assert_eq!(owner,"test.demo");assert_eq!(title,"second");opened=true;}
                NodeHostEvent::WebviewHtml {panel_id,..} => host.post_webview_message(&panel_id,json!({"value":41})),
                NodeHostEvent::WebviewPostMessage {payload,..} => {assert!(opened);assert_eq!(payload["answer"],42);drop(host);let _=std::fs::remove_dir_all(root);return;}
                NodeHostEvent::Log {message,..} => eprintln!("{}",message.chars().take(140).collect::<String>()),
                _=>{}
            }
        }
        panic!("extension panel did not reply");
    }

    #[test]
    fn workspace_files_and_watchers_respect_patterns_and_disposal() {
        let root = std::env::temp_dir().join(format!("nk-watch-{}", std::process::id()));
        std::fs::create_dir_all(root.join("src/skip")).unwrap();
        let main = root.join("main.js");
        for file in ["foo.rs", "src/sample.rs", "src/skip/other.rs", "src/notes.txt"] { std::fs::write(root.join(file), "").unwrap(); }
        std::fs::write(root.join("package.json"), r#"{"main":"main.js","activationEvents":["*"]}"#).unwrap();
        std::fs::write(&main, r#"const v = require('vscode');
exports.activate = async () => {
    const events = [];
    const w = v.workspace.createFileSystemWatcher('src/**/*.{rs,ts}');
    w.onDidCreate(() => events.push('create'));
    w.onDidChange(() => events.push('change'));
    w.onDidDelete(() => events.push('delete'));
    const hits = await v.workspace.findFiles('src/**/*.rs','**/skip/**');
    if (hits.length !== 1 || !hits[0].fsPath.endsWith('sample.rs')) throw Error('filters ignored');
    v.commands.registerCommand('done', () => { w.dispose(); v.window.showInformationMessage(events.join(',')); });
};"#).unwrap();
        let host = NodeExtensionHost::spawn(&root, &root, &[("test.watcher".into(), root.clone(), main)]).unwrap();
        let changes = json!({"type":"workspace_files", "changes":[[root.join("src/a.rs"), "create"],
            [root.join("src/z.py"), "change"], [root.join("src/a.rs"), "change"], [root.join("src/a.ts"), "delete"]]});
        host.send_json(changes.clone());
        host.execute_command("done");
        host.send_json(changes);
        host.execute_command("done");
        let mut replies = 0;
        while replies < 2 {
            match host.rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap() {
                NodeHostEvent::Notification { message, .. } => { assert_eq!(message, "create,change,delete"); replies += 1; }
                NodeHostEvent::Activated { ok: false, error, .. } => panic!("{error:?}"),
                _ => {}
            }
        }
        drop(host);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn late_formatter_cannot_replace_new_typing() {
        let root = std::env::temp_dir().join(format!("nk-format-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let main = root.join("main.js");
        std::fs::write(root.join("package.json"), r#"{"main":"main.js"}"#).unwrap();
        std::fs::write(&main, r#"const v = require('vscode');
exports.activate = () => {
    let release;
    v.languages.registerDocumentFormattingEditProvider('python', {
        async provideDocumentFormattingEdits(d) {
            const edit = v.TextEdit.replace(d.lineAt(0).range, 'stale');
            await new Promise(resolve => { release = resolve; });
            return [edit];
        }
    });
    v.workspace.onDidChangeTextDocument(() => { if (release) release(); });
    v.commands.registerCommand('test.done', () => setImmediate(() => v.window.showInformationMessage('done')));
};"#).unwrap();
        let host = NodeExtensionHost::spawn(&root, &root, &[("test.format".into(), root.clone(), main)]).unwrap();
        let path = root.join("demo.py");
        host.notify_open_document(&path, "python", "old");
        host.format_document(&path, 4, 7);
        host.notify_change_document(&path, "python", "new typing");
        host.execute_command("test.done");
        loop {
            match host.rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap() {
                NodeHostEvent::ApplyEdits { .. } => panic!("stale formatter edits were forwarded"),
                NodeHostEvent::Notification { message, .. } if message == "done" => break,
                _ => {}
            }
        }
        drop(host);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn installed_editor_command_returns_ordered_edits() {
        use std::io::Write;
        let root = std::env::temp_dir().join(format!("nk-vsix-command-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let archive = root.join("editor.vsix");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&archive).unwrap());
        let opts = zip::write::SimpleFileOptions::default();
        zip.start_file("extension/package.json", opts).unwrap();
        zip.write_all(br#"{"name":"editor","publisher":"fixture","version":"1.0.0","main":"./entry","contributes":{"commands":[{"command":"fixture.edit","title":"Edit"}]}}"#).unwrap();
        zip.start_file("extension/entry.js", opts).unwrap();
        zip.write_all(br#"const v = require('vscode');
exports.activate = ctx => ctx.subscriptions.push(v.commands.registerTextEditorCommand('fixture.edit', (editor, edit) => {
    if (editor.document.getText() !== 'changed') throw Error('stale editor');
    if (v.workspace.textDocuments.length !== 1) throw Error('closed document retained');
    if (!editor.selection.isReversed || editor.document.getText(editor.selection) !== 'han') throw Error('lost selection');
    edit.insert(new v.Position(0, 0), 'start');
    edit.replace(new v.Range(0, 3, 0, 5), 'ok');
    edit.delete(new v.Range(0, 6, 0, 7));
}));"#).unwrap();
        zip.finish().unwrap();
        let extensions = root.join("extensions");
        let installed = crate::install_local_vsix(&archive, &extensions).unwrap();
        let rt = crate::runtime::VsixLanguageRuntime::scan_installed(&extensions);
        let meta = rt.js_extensions()[0];
        let host = NodeExtensionHost::spawn(&root, &root, &[(meta.id.clone(), meta.install_dir.clone(), meta.main_js.clone().unwrap())]).unwrap();
        assert!(!rt.startup_host && !rt.needs_host_for_document(Path::new("main.rs")));
        let doc = root.join("main.rs");
        host.notify_open_document(&doc, "rust", "initial");
        host.notify_change_document(&doc, "rust", "changed");
        let other = root.join("other.rs");
        host.notify_open_document(&other, "rust", "other");
        host.notify_close_document(&other);
        host.focus_document(Some(&doc), &[[0, 4, 0, 1]]);
        host.execute_command("fixture.edit");
        let edits = loop {
            match host.rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap() {
                NodeHostEvent::ApplyEdits { edits, format_id: None } => break edits,
                NodeHostEvent::Notification { message, .. } => panic!("{message}"),
                _ => {}
            }
        };
        assert_eq!(edits.iter().map(|e| (e.start_char, e.new_text.as_str())).collect::<Vec<_>>(), [(0, "start"), (3, "ok"), (6, "")]);
        assert!(edits.iter().all(|e| Path::new(&e.path) == doc));
        drop(host);
        crate::uninstall_extension(&installed).unwrap();
        assert!(crate::runtime::VsixLanguageRuntime::scan_installed(&extensions).js_extensions().is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn contributed_command_activates_once_on_demand() {
        let dir = std::env::temp_dir().join(format!("nk-command-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let main = dir.join("extension.js");
        std::fs::write(dir.join("package.json"), r#"{"main":"extension.js","contributes":{"commands":[{"command":"nk.sample"}]}}"#).unwrap();
        std::fs::write(&main, r#"const vscode = require('vscode');
            exports.activate = () => vscode.commands.registerCommand('nk.sample', () => {});"#).unwrap();
        let host = NodeExtensionHost::spawn(&dir, &dir, &[("test.command".into(), dir.clone(), main)]).unwrap();
        let mut activations = 0;
        let mut ready = false;
        for _ in 0..15 {
            match host.rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap() {
                NodeHostEvent::Ready => {
                    assert_eq!(activations, 0, "activated before command");
                    ready = true;
                    host.execute_command("nk.sample");
                    host.execute_command("nk.sample");
                }
                NodeHostEvent::Activated { ok, .. } => {
                    assert!(ok);
                    activations += 1;
                    if ready { break; }
                }
                _ => {}
            }
        }
        assert!(ready);
        assert_eq!(activations, 1);
        drop(host);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn node_host_script_contains_quickpick_config_and_webview_uri_fix() {
        assert!(NODE_HOST_SCRIPT.contains("showQuickPick"));
        assert!(NODE_HOST_SCRIPT.contains("showInputBox"));
        assert!(NODE_HOST_SCRIPT.contains("nakroth-webview"));
        assert!(NODE_HOST_SCRIPT.contains("workbench.view.extension."));
        assert!(NODE_HOST_SCRIPT.contains("ext-settings.json"));
        assert!(NODE_HOST_SCRIPT.contains("registerCustomEditorProvider"));
        assert!(NODE_HOST_SCRIPT.contains("getWordRangeAtPosition"));
        assert!(NODE_HOST_SCRIPT.contains("registerInlineCompletionItemProvider"));
        assert!(NODE_HOST_SCRIPT.contains("completions_result"));
    }

    #[test]
    fn installed_git_graph_discovers_repo_after_workspace_switch() {
        let Ok(extension_dir) = std::env::var("NAKROTH_TEST_GIT_GRAPH_DIR") else { return };
        let dir = PathBuf::from(extension_dir);
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap();
        let empty_workspace = std::env::temp_dir().join(format!("nakroth-empty-workspace-{}", std::process::id()));
        std::fs::create_dir_all(&empty_workspace).unwrap();
        let host = NodeExtensionHost::spawn(
            &std::env::temp_dir().join(format!("nakroth-git-graph-host-{}", std::process::id())),
            &empty_workspace,
            &[("mhutchie.git-graph".to_string(), dir.clone(), dir.join("out/extension.js"))],
        ).unwrap();
        let expected_repo = workspace.to_string_lossy().replace('\\', "/");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(12);
        let mut activated = false;
        let mut initial_scan_done = false;
        let mut switched = false;
        let mut opened = false;
        let mut loaded_repos = false;
        let mut errors = Vec::new();
        while std::time::Instant::now() < deadline && !loaded_repos {
            for event in host.drain_events() {
                match event {
                    NodeHostEvent::Activated { ok, error, .. } => {
                        activated = ok;
                        if let Some(error) = error { errors.push(error); }

                    }
                    NodeHostEvent::WebviewHtml { panel_id, html, .. } if !html.is_empty() => {
                        opened = true;
                        host.post_webview_message(&panel_id, serde_json::json!({"command": "loadRepos", "check": false}));
                    }
                    NodeHostEvent::WebviewPostMessage { payload, .. } if payload.get("command").and_then(|v| v.as_str()) == Some("loadRepos") => {
                        let repos = payload.get("repos").and_then(|v| v.as_object());
                        errors.push(format!("discovered repos: {:?}", repos.map(|r| r.keys().collect::<Vec<_>>() )));
                        loaded_repos = repos.is_some_and(|repos| repos.keys().any(|repo| repo.replace('\\', "/").eq_ignore_ascii_case(&expected_repo)));
                    }
                    NodeHostEvent::Log { level, message } => {
                        if message.contains("Completed searching workspace for new repos") {
                            initial_scan_done = true;
                        }
                        if level == "error" || message.contains("Git Graph") || message.contains("git rev-parse") || message.contains("repo") {
                            errors.push(message);
                        }
                    },
                    NodeHostEvent::Notification { level, message } if level == "error" => errors.push(message),
                    _ => {}
                }
            }
            if activated && initial_scan_done && !switched {
                switched = true;
                host.set_workspace_root(workspace);
                host.execute_command("git-graph.view");
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        assert!(activated && opened && loaded_repos, "Git Graph activated={activated} webview={opened} found_repo={loaded_repos}: {}", errors.join("; "));
        let _ = std::fs::remove_dir(&empty_workspace);
    }

    #[test]
    fn node_host_executes_real_completion_and_hover_providers() {
        if Command::new("node").arg("--version").output().is_err() {
            return;
        }
        let tmp = std::env::temp_dir().join(format!(
            "nk-ext-host-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let ext_dir = tmp.join("mock-fa-ext");
        let _ = std::fs::create_dir_all(&ext_dir);
        let main_js = ext_dir.join("extension.js");
        let _ = std::fs::write(
            ext_dir.join("package.json"),
            r#"{"name":"mock-fa","version":"1.0.0","main":"extension.js"}"#,
        );
        let _ = std::fs::write(
            &main_js,
            r#"
const vscode = require('vscode');
exports.activate = async function(ctx) {
  await new Promise(resolve => setTimeout(resolve, 150));
  ctx.subscriptions.push(
    vscode.languages.registerCompletionItemProvider(
      [{ pattern: '**/*.html' }],
      {
        provideCompletionItems(doc, pos) {
          const r = doc.getWordRangeAtPosition(pos, /fa-[\w-]*/);
          if (!r) return [];
          const it = new vscode.CompletionItem('fa-home', vscode.CompletionItemKind.Reference);
          it.insertText = 'fas fa-home';
          it.detail = 'Font Awesome Solid';
          it.documentation = new vscode.MarkdownString('Home icon (solid)');
          it.additionalTextEdits = [vscode.TextEdit.replace(r, '')];
          return [it];
        }
      },
      '-'
    ),
    vscode.languages.registerHoverProvider(
      [{ pattern: '**/*.html' }],
      {
        provideHover(doc, pos) {
          const r = doc.getWordRangeAtPosition(pos, /fa-[\w-]+/);
          if (!r) return null;
          return new vscode.Hover(new vscode.MarkdownString('Icon preview: ' + doc.getText(r)), r);
        }
      }
    )
  );
};
"#,
        );
        let host = NodeExtensionHost::spawn(
            &tmp,
            &tmp,
            &[("mock.fa".to_string(), ext_dir.clone(), main_js)],
        )
        .expect("spawn host");
        let html_path = tmp.join("index.html");
        // A document and completion request can arrive before async activation finishes.
        host.notify_open_document(&html_path, "html", "<i class=\"fa-\"></i>");
        host.request_completions(
            "req-1",
            &html_path,
            "html",
            "<i class=\"fa-\"></i>",
            0,
            13,
            Some("-"),
        );
        host.request_hover("req-2", &html_path, "html", "<i class=\"fa-home\"></i>", 0, 12);

        let mut got_comp = false;
        let mut got_hover = false;
        let result_deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
        while std::time::Instant::now() < result_deadline {
            for ev in host.drain_events() {
                match ev {
                    NodeHostEvent::CompletionsResult { items, .. } => {
                        if let Some(first) = items.first() {
                            assert_eq!(first.label, "fa-home");
                            assert_eq!(first.insert_text, "fas fa-home");
                            assert_eq!(first.kind, "Icon");
                            assert_eq!(first.additional_edits.len(), 1);
                            got_comp = true;
                        }
                    }
                    NodeHostEvent::HoverResult { contents, .. } => {
                        if contents.contains("fa-home") {
                            got_hover = true;
                        }
                    }
                    _ => {}
                }
            }
            if got_comp && got_hover {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        drop(host);
        let _ = std::fs::remove_dir_all(&tmp);
        assert!(got_comp, "expected completion result from Node Extension Host");
        assert!(got_hover, "expected hover result from Node Extension Host");
    }
}
