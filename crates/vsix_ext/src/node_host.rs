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
    return `${this.scheme}:${this.authority ? '//' + this.authority : ''}${this.path}${this.query ? '?' + this.query : ''}${this.fragment ? '#' + this.fragment : ''}`;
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
    const custom = /^([a-zA-Z][\w+.-]*):(?:\/\/([^/?#]*))?([^?#]*)(?:\?([^#]*))?(?:#(.*))?$/.exec(str);
    if (custom && custom[1].length > 1) return new Uri(custom[1], custom[2], custom[3], custom[4], custom[5]);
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
  set(uri, edits) { this._edits.set(uri.toString(), [uri, edits]); }
  _push(uri, edit) {
    const key = uri.toString();
    if (!this._edits.has(key)) this.set(uri, []);
    this._edits.get(key)[1].push(edit);
  }
  entries() { return Array.from(this._edits.values()); }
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
class FileDecoration {
  constructor(badge, tooltip, color) { Object.assign(this, {badge, tooltip, color}); }
}
class ThemeIcon { constructor(id, color) { this.id = id; this.color = color; } }
class SnippetString { constructor(value = '') { this.value = value; } }
class Location { constructor(uri, rangeOrPos) { this.uri = uri; this.range = rangeOrPos; } }
class RelativePattern { constructor(base, pattern) { this.base = base; this.pattern = pattern; } }
class DataTransferItem {
  constructor(value) { this.value = value; }
  async asString() { return typeof this.value === 'string' ? this.value : JSON.stringify(this.value); }
  asFile() { return undefined; }
}
class DataTransfer extends Map {
  get(type) { return super.get(type.toLowerCase()); }
  set(type,item) { return super.set(type.toLowerCase(),item); }
  has(type) { return super.has(type.toLowerCase()); }
  delete(type) { return super.delete(type.toLowerCase()); }
}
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
  constructor() {
    this.emitter = new EventEmitter();
    this.token = { isCancellationRequested: false, onCancellationRequested: this.emitter.event };
  }
  cancel() {
    if (this.token.isCancellationRequested) return;
    this.token.isCancellationRequested = true;
    this.emitter.fire(undefined);
    this.emitter.dispose();
  }
  dispose() { this.emitter.dispose(); }
}

const progressTasks = new Map();
let progressSequence = 0;

let workspaceRoot = process.cwd();
let stateRoot = path.join(__dirname, 'state');
const docs = new Map();
const registeredCommands = new Map();
const formatProviders = [];
const formatRequests = new WeakMap();
const pendingWorkspaceEdits = new Map();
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
let nextDecorationId = 0;
const decorationKeys = new Set();
const knownLanguages = new Set(['plaintext']);
let languageStatusSequence = 0;
const languageStatusIds = new Set();
let languageConfigId = 0;
const fileProviders = new Map();
async function provideFileDecorations({handle, sequence, paths}) {
  const entry = fileProviders.get(handle);
  if (!entry) return;
  entry.pending?.cancel();
  const source = entry.pending = new CancellationTokenSource();
  const data = {};
  try {
    await Promise.all(paths.slice(0,128).map(async (path, index) => {
      try {
        const value = await extensionOwner.run(entry.owner, () => entry.provider.provideFileDecoration(Uri.file(path), source.token));
        if (value) data[index] = [!!value.propagate, value.tooltip, value.badge, value.color];
      } catch { /* A failed label must not discard the rest of the batch. */ }
    }));
    if (entry.pending === source && !source.token.isCancellationRequested && fileProviders.get(handle) === entry) {
      send({type:'file_decoration',action:'result',handle,sequence,data});
    }
  } finally {
    if (entry.pending === source) entry.pending = undefined;
    source.dispose();
  }
}

// 2-way RPC pending promises for showQuickPick & showInputBox
let nextRpcId = 1;
const pendingQuickPicks = new Map();
const pendingInputBoxes = new Map();
class TabInputText { constructor(uri) { this.uri = uri; } }
class TabInputWebview { constructor(viewType) { this.viewType = viewType; } }
const tabChanges = new EventEmitter(), groupChanges = new EventEmitter();
const tabCloseRequests = new Map(), tabIds = new WeakMap();
const groupStates = new Map();
function newGroup(dto) {
  const state = {dto, rows:[]};
  state.api = Object.freeze({
    get isActive() { return state.dto.isActive; },
    get viewColumn() { return state.dto.viewColumn + 1; },
    get tabs() { return Object.freeze(state.rows.map(row => row.tab)); },
    get activeTab() { return state.rows.find(row => row.dto.isActive)?.tab; }
  });
  groupStates.set(dto.groupId, state);
  return state;
}
newGroup({groupId:0, viewColumn:0, isActive:true});
const editorTabGroups = {
  get all() { return Object.freeze(Array.from(groupStates.values(), state => state.api)); },
  get activeTabGroup() { return this.all.find(group => group.isActive); },
  onDidChangeTabs:tabChanges.event, onDidChangeTabGroups:groupChanges.event,
  async close(target, preserveFocus) {
    const list = Array.isArray(target) ? target : [target];
    if (!list.length) return true;
    const groups = Array.from(groupStates.values());
    const group = groups.some(state => state.api === list[0]);
    const ids = list.map(t => group ? groups.find(state => state.api === t)?.dto.groupId : tabIds.get(t));
    if (ids.some(id => id == null)) return false;
    const request = crypto.randomUUID();
    return new Promise(resolve => {
      tabCloseRequests.set(request, resolve);
      send({type:'close_tabs',request,group,ids,preserveFocus});
    });
  }
};
function acceptTabOperations(operations, groups) {
  if (groups) {
    const changes = {opened:[],closed:[],changed:[]};
    const tabs = {opened:[],closed:[],changed:[]};
    for (const [id, state] of groupStates) {
      if (groups.some(g => g.groupId === id)) continue;
      groupStates.delete(id);
      changes.closed.push(state.api);
      for (const row of state.rows) { tabIds.delete(row.tab); tabs.closed.push(row.tab); }
    }
    for (const dto of groups) {
      let state = groupStates.get(dto.groupId);
      if (!state) { state = newGroup(dto); changes.opened.push(state.api); }
      else { state.dto = dto; changes.changed.push(state.api); }
      const previous = new Map(state.rows.map(row => [row.dto.id, row]));
      state.rows = dto.tabs.map(tab => {
        const row = previous.get(tab.id);
        if (!row) return newTab(state, tab, tabs);
        previous.delete(tab.id);
        if (row.dto.label !== tab.label || row.dto.isDirty !== tab.isDirty || row.dto.isActive !== tab.isActive ||
            row.dto.isPinned !== tab.isPinned || row.dto.isPreview !== tab.isPreview) tabs.changed.push(row.tab);
        row.dto = tab;
        return row;
      });
      for (const row of previous.values()) { tabIds.delete(row.tab); tabs.closed.push(row.tab); }
    }
    groupChanges.fire(changes);
    if (tabs.opened.length || tabs.closed.length || tabs.changed.length) tabChanges.fire(tabs);
  }
  for (const {kind,index,oldIndex,groupId,tabDto:dto} of operations) {
    const state = groupStates.get(groupId);
    if (!state) continue;
    const tabRows = state.rows;
    const change = {opened:[],closed:[],changed:[]};
    if (kind === 0) {
      tabRows.splice(index,0,newTab(state, dto, change));
    } else if (kind === 1) {
      const [row] = tabRows.splice(index,1);
      if (!row) continue;
      tabIds.delete(row.tab);
      change.closed.push(row.tab);
    } else {
      if (kind === 3) tabRows.splice(index,0,...tabRows.splice(oldIndex,1));
      const row = tabRows[index];
      if (!row || row.dto.id !== dto.id) continue;
      row.dto = dto;
      change.changed.push(row.tab);
    }
    if (dto.isActive && kind !== 1) for (const row of tabRows) {
      if (row.dto.id !== dto.id) row.dto.isActive = false;
    }
    tabChanges.fire(change);
  }
}
function newTab(state, dto, change) {
      const resource = dto.input.uri;
      const input = dto.input.kind === 1 ? new TabInputText(resource.scheme === 'file'
        ? Uri.file(resource.path.replace(/^\/(?=[A-Za-z]:\/)/, ''))
        : new Uri(resource.scheme,resource.authority,resource.path,resource.query,resource.fragment)) :
        dto.input.kind === 7 ? new TabInputWebview(dto.input.viewType) : undefined;
      const row = {dto};
      row.tab = Object.freeze({group:state.api,input,
        get label(){return row.dto.label},get isActive(){return row.dto.isActive},get isDirty(){return row.dto.isDirty},
        get isPinned(){return row.dto.isPinned},get isPreview(){return row.dto.isPreview}
      });
      tabIds.set(row.tab,dto.id);
      change.opened.push(row.tab);
      return row;
}
let syntaxColors = [];
const syntaxChanged = new EventEmitter();
const pendingSyntax = new Map();
async function computeFullSyntaxHighlighting(source, languageId) {
  if (typeof source !== 'string' || typeof languageId !== 'string') throw new TypeError('Expected source text and language ID');
  const request = crypto.randomUUID();
  return new Promise((resolve, reject) => {
    pendingSyntax.set(request, result => result ? resolve(result) : reject(new Error('Syntax highlighting failed')));
    send({type:'syntax_highlight', request, source, languageId, colors:syntaxColors});
  });
}
const pendingDiffs = new Map();
function getTextDiff(original, modified, options = {}, token) {
  const request = crypto.randomUUID();
  const promise = new Promise((resolve, reject) => {
    const cancel = () => {
      pendingDiffs.delete(request);
      const error = new Error('Canceled'); error.name = 'Canceled'; reject(error);
    };
    if (token?.isCancellationRequested) return cancel();
    const subscription = token?.onCancellationRequested(cancel);
    pendingDiffs.set(request, reply => {
      subscription?.dispose();
      if (!reply.result) return reject(new Error('Document comparison failed'));
      resolve(reply.result);
    });
    send({type:'document_diff',request,original:original.getText(),modified:modified.getText(),options});
  });
  const range = r => new Range(r.startLineNumber - 1,r.startColumn - 1,r.endLineNumber - 1,r.endColumn - 1);
  const map = change => ({originalRange:range(change.originalRange),modifiedRange:range(change.modifiedRange),
    innerChanges:change.innerChanges?.map(map)});
  return {
    changes: {async *[Symbol.asyncIterator]() {for (const change of (await promise).changes) yield map(change)}},
    complete: promise.then(result => ({identical:result.identical,mayBeIncomplete:result.quitEarly,
      moves:result.moves.map(m=>({...map(m),changes:m.changes.map(map)}))})),
  };
}
const pendingDialogs = new Map();
function requestDialog(save, options = {}) {
  const request = crypto.randomUUID();
  const defaultPath = options.defaultUri?.scheme === 'file' ? options.defaultUri.fsPath : undefined;
  return new Promise(resolve => {
    pendingDialogs.set(request, paths => {
      const selected = (paths || []).map(path => Uri.file(path));
      resolve(save ? selected[0] : selected.length ? selected : undefined);
    });
    send({type:'file_dialog', request, save, options:{...options,defaultPath}});
  });
}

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
const workspaceTrustGranted = new EventEmitter();
let trustedRoot, trustPending;
function canonicalFolder(folder) {
  try { return fs.realpathSync.native(folder); } catch { return undefined; }
}
function isResourceTrusted(resource) {
  if (!trustedRoot || resource?.scheme !== 'file' || resource.authority || !path.isAbsolute(resource.fsPath || '')) return false;
  const target = canonicalFolder(resource.fsPath);
  if (!target) return false;
  const relative = path.relative(trustedRoot, target);
  return relative !== '..' && !relative.startsWith('..' + path.sep) && !path.isAbsolute(relative);
}
async function requestWorkspaceTrust() {
  const root = canonicalFolder(workspaceRoot);
  if (!root) return false;
  if (trustedRoot === root) return true;
  if (trustPending) return trustPending;
  const pending = vscodeShim.window.showQuickPick(['Keep restricted', 'Trust this folder'], {
    title:'Trust this workspace for this session?', placeHolder:root
  }).then(choice => {
    if (trustPending !== pending || choice !== 'Trust this folder' || root !== canonicalFolder(workspaceRoot)) return false;
    trustedRoot = root;
    workspaceTrustGranted.fire();
    return true;
  });
  trustPending = pending;
  try { return await pending; } finally { if (trustPending === pending) trustPending = undefined; }
}
const documentContentProviders = new Map();
const virtualDocuments = new Map();
function virtualDocumentEvent(document, reveal) {
  send({type:'virtual_document',path:document.fileName,resource:document.uri,text:document.getText(),reveal});
}
async function readVirtual(entry, uri) {
  const key = uri.toString();
  const previous = entry.pending.get(key);
  previous?.cancel();
  const source = new CancellationTokenSource();
  entry.pending.set(key, source);
  try {
    const value = await extensionOwner.run(entry.owner, () => entry.provider.provideTextDocumentContent(uri, source.token));
    if (source.token.isCancellationRequested || entry.pending.get(key) !== source || documentContentProviders.get(uri.scheme) !== entry) return;
    if (typeof value !== 'string' || Buffer.byteLength(value) > 4*1024*1024) throw Error('Virtual document unavailable');
    return value.replace(/\r\n/g,'\n');
  } finally {
    if (entry.pending.get(key) === source) entry.pending.delete(key);
    source.dispose();
  }
}
const onDidChangeActiveEditor = new EventEmitter();
const visibleEditorsChanged = new EventEmitter();
const editorSelectionsChanged = new EventEmitter();
const editorOptionsChanged = new EventEmitter();
const documentOptions = new WeakMap();
function bindEditorOptions(editor, document) {
  let state = documentOptions.get(document);
  if (!state) {
    const defaults = {tabSize:4,indentSize:4,originalIndentSize:'tabSize',insertSpaces:true,cursorStyle:1,lineNumbers:1};
    state = {defaults, values:{...defaults}};
    documentOptions.set(document,state);
  }
  const update = patch => {
    if (docs.get(document.fileName) !== document || !patch) return;
    const next = {...state.values};
    for (const [key,min,max] of [['tabSize',1,8],['indentSize',1,8],['cursorStyle',1,6],['lineNumbers',0,3]]) {
      const raw = patch[key];
      const n = typeof raw === 'string' && /^\d+$/.test(raw) ? Number(raw) : raw;
      if (Number.isInteger(n) && n >= min && n <= max) next[key === 'indentSize' ? 'originalIndentSize' : key] = n;
    }
    if (patch.indentSize === 'tabSize') next.originalIndentSize = 'tabSize';
    if (patch.tabSize === 'auto') next.tabSize = state.defaults.tabSize;
    if (patch.insertSpaces === 'auto') next.insertSpaces = state.defaults.insertSpaces;
    else if (typeof patch.insertSpaces === 'boolean') next.insertSpaces = patch.insertSpaces;
    next.indentSize = next.originalIndentSize === 'tabSize' ? next.tabSize : next.originalIndentSize;
    if (Object.keys(next).every(k => state.values[k] === next[k])) return;
    state.values = next;
    const overrides = Object.fromEntries(Object.entries(next).filter(([key, value]) =>
      key !== 'indentSize' && value !== state.defaults[key]));
    send({type:'editor_options',path:document.fileName,options:overrides});
    editorOptionsChanged.fire({textEditor:editor,options:{...next}});
  };
  const options = {};
  for (const key of ['tabSize','indentSize','insertSpaces','cursorStyle','lineNumbers']) {
    Object.defineProperty(options,key,{enumerable:true,get:()=>state.values[key],set:value=>update({[key]:value})});
  }
  Object.defineProperty(editor,'options',{get:()=>options,set:update});
}
const onDidChangeColorTheme = new EventEmitter();

function makeTextDocument(filePath, languageId, text) {
  let content = text || '';
  let lines, starts;
  const getLines = () => {
    if (!lines) {
      starts = [0];
      lines = [];
      const breaks = /\r\n|\r|\n/g;
      let m;
      while ((m = breaks.exec(content))) {
        lines.push(content.slice(starts[lines.length], m.index));
        starts.push(breaks.lastIndex);
      }
      lines.push(content.slice(starts[lines.length]));
    }
    return lines;
  };
  return {
    uri: Uri.file(filePath),
    fileName: filePath,
    languageId: languageId || 'plaintext',
    version: 1,
    isDirty: false,
    isUntitled: false,
    get eol() { return content.includes('\r\n') ? 2 : 1; },
    get lineCount() { return getLines().length; },
    getText(range) {
      if (!range) return content;
      return content.slice(this.offsetAt(range.start), this.offsetAt(range.end));
    },
    lineAt(lineOrPos) {
      const idx = typeof lineOrPos === 'number' ? lineOrPos : lineOrPos.line;
      const ln = getLines()[idx] || '';
      return { lineNumber: idx, text: ln, range: new Range(idx, 0, idx, ln.length), isEmptyOrWhitespace: !ln.trim() };
    },
    positionAt(offset) {
      const lines = getLines();
      offset = Math.max(0, Math.min(content.length, Math.floor(offset)));
      let lo = 0, hi = starts.length;
      while (lo + 1 < hi) {
        const mid = Math.floor((lo + hi) / 2);
        if (starts[mid] <= offset) lo = mid;
        else hi = mid;
      }
      return new Position(lo, Math.min(lines[lo].length, offset - starts[lo]));
    },
    offsetAt(pos) {
      const lines = getLines();
      if (pos.line < 0) return 0;
      if (pos.line >= lines.length) return content.length;
      return starts[pos.line] + Math.max(0, Math.min(lines[pos.line].length, pos.character));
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
  let htmlVal = '', description, badge, options = {};
  const update = (field, value) => {
    if (webviewPanels.get(panelId) === panel) send({type:'webview_meta', panel_id:panelId, field, value:value ?? null});
  };
  const panel = {
    viewType,
    get title() { return title; },
    set title(value) { title = String(value ?? ''); update('title', title); },
    get description() { return description; },
    set description(value) { description = value; update('description', value); },
    get badge() { return badge; },
    set badge(value) { badge = value; update('badge', value); },
    visible: true,
    active: true,
    onDidDispose: onDispose.event,
    onDidChangeViewState: onVis.event,
    onDidChangeVisibility: onVis.event,
    show() { panel.reveal(); },
    webview: {
      get options() { return options; },
      set options(value) { options = value || {}; update('options', options); },
      get html() { return htmlVal; },
      set html(v) {
        if (webviewPanels.get(panelId) !== panel) return;
        htmlVal = String(v || '');
        send({ type: 'webview_html', panel_id: panelId, title: panel.title, html: htmlVal });
      },
      onDidReceiveMessage: onMsg.event,
      postMessage(msg) {
        if (webviewPanels.get(panelId) !== panel) return Promise.resolve(false);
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
    reveal() { if (webviewPanels.get(panelId) === panel) send({ type: 'webview_reveal', panel_id: panelId }); },
    dispose() {
      if (webviewPanels.get(panelId) !== panel) return;
      webviewPanels.delete(panelId);
      panel.visible = panel.active = false;
      onDispose.fire();
      onDispose.dispose(); onVis.dispose(); onMsg.dispose();
      send({type:'webview_dispose', panel_id:panelId});
    },
    _setVisible(visible) {
      if (webviewPanels.get(panelId) !== panel || panel.visible === visible) return;
      panel.visible = panel.active = visible;
      onVis.fire({ webviewPanel: panel });
    },
    _emitMsg(msg) { if (webviewPanels.get(panelId) === panel) onMsg.fire(msg); },
  };
  webviewPanels.set(panelId, panel);
  send({ type: 'webview_open', panel_id: panelId, view_type: viewType, title, owner });
  return panel;
}

async function openRegisteredWebviewView(viewId, fallbackTitle) {
  const prov = webviewViewProviders.get(viewId);
  const targetId = viewId;
  if (prov && typeof prov.resolveWebviewView === 'function') {
    const existing = prov.current;
    if (existing) {
      existing.reveal();
      return true;
    }
    const pid = 'view-' + crypto.randomUUID();
    const panel = makeWebviewPanel(pid, targetId, fallbackTitle || targetId, prov.owner);
    const source = new CancellationTokenSource();
    prov.current = panel;
    panel.onDidDispose(() => {
      if (prov.current === panel) prov.current = undefined;
      source.cancel();
      source.dispose();
    });
    try {
      await extensionOwner.run(prov.owner, () => prov.resolveWebviewView(panel, {}, source.token));
      return prov.current === panel;
    } catch (e) {
      if (prov.current !== panel) return false;
      send({type:'webview_failed', view_id:targetId, panel_id:pid, message:'The extension could not initialize this view.'});
      return false;
    }
  }
  send({type:'webview_failed',view_id:viewId,message:'The extension did not register this view.'});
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

const secretReplies = new Map();
function extensionSecrets(handle) {
  const changed = new EventEmitter();
  function request(method, key, value) {
    if (typeof key !== 'string' || (method === '$setPassword' && typeof value !== 'string')) {
      return Promise.reject(new TypeError('Expected a string key and value'));
    }
    const request_id = crypto.randomUUID();
    return new Promise((resolve,reject) => {
      secretReplies.set(request_id, response => {
        if (!response.ok) { reject(Error('Extension secret storage unavailable')); return; }
        if (method === '$setPassword' || method === '$deletePassword') changed.fire({key});
        resolve(response.value ?? undefined);
      });
      send({type:'secret_request',request_id,handle,method,key,value});
    });
  }
  return {
    get: key => request('$getPassword',key),
    store: (key,value) => request('$setPassword',key,value),
    delete: key => request('$deletePassword',key),
    keys: () => request('$getKeys',''),
    onDidChange: changed.event,
  };
}

const authProviders = new Map();
const authChanges = new EventEmitter();
const authText = value => typeof value === 'string' && !!value.trim();
const authAccount = account => authText(account?.id) && authText(account.label);
async function authProvider(id) {
  if (!authProviders.has(id)) await activateFor('onAuthenticationRequest:' + id);
  return authProviders.get(id);
}
async function authOperation(entry, run) {
  let cancel;
  const cancelled = new Promise(resolve => { cancel = resolve; });
  const revoked = new Set();
  entry.pending.set(cancel, revoked);
  try {
    return await Promise.race([cancelled, run(revoked)]);
  } catch {
    throw Error('Authentication provider could not complete this request');
  } finally {
    entry.pending.delete(cancel);
  }
}
const authentication = {
  onDidChangeSessions(listener, thisArgs, disposables) {
    const owner = extensionOwner.getStore();
    const subscription = authChanges.event(e => extensionOwner.run(owner, () => listener.call(thisArgs,e)));
    disposables?.push(subscription);
    return subscription;
  },
  registerAuthenticationProvider(id, label, provider) {
    if (!authText(id) || authProviders.has(id)) throw Error('Missing or duplicate authentication provider');
    const entry = {provider, owner:extensionOwner.getStore(), grants:new Map(), pending:new Map()};
    const listener = provider.onDidChangeSessions?.(event => {
      if (authProviders.get(id) !== entry) return;
      if (event?.removed?.length) {
        for (const revoked of entry.pending.values()) {
          for (const removed of event.removed) revoked.add(removed?.id);
        }
        for (const [key, grant] of entry.grants) {
          if (event.removed.some(s => s?.id === grant.session)) entry.grants.delete(key);
        }
      }
      authChanges.fire({provider:{id,label}});
    });
    authProviders.set(id,entry);
    return new Disposable(() => {
      if (authProviders.get(id) !== entry) return;
      authProviders.delete(id);
      entry.grants.clear();
      for (const cancel of entry.pending.keys()) cancel();
      listener?.dispose();
    });
  },
  async getAccounts(id) {
    const entry = await authProvider(id);
    if (!entry) return [];
    const sessions = await authOperation(entry, () => extensionOwner.run(entry.owner, () => entry.provider.getSessions(undefined,{})));
    if (authProviders.get(id) !== entry || !Array.isArray(sessions)) return [];
    const accounts = new Map();
    for (const s of sessions) {
      const account = s?.account;
      if (authAccount(account)) accounts.set(account.id,{id:account.id,label:account.label});
    }
    return [...accounts.values()];
  },
  async getSession(id, scopes, options = {}) {
    const caller = extensionOwner.getStore();
    if (!caller || !authText(id) || !Array.isArray(scopes) || !scopes.every(authText) ||
        (options.account != null && !authAccount(options.account))) return;
    const interactive = v => v === true || (v && typeof v === 'object' && !Array.isArray(v));
    const force = interactive(options.forceNewSession), create = force || interactive(options.createIfNone);
    if ((force && interactive(options.createIfNone)) || (options.silent && create)) {
      throw Error('Conflicting authentication options');
    }
    scopes = [...new Set(scopes)];
    options = {...options, account:options.account && {...options.account}};
    const key = JSON.stringify([caller, scopes.slice().sort(), options.authorizationServer]);
    const entry = await authProvider(id);
    if (!entry) return;
    return authOperation(entry, async revoked => {
      const active = () => authProviders.get(id) === entry;
      const valid = s => authText(s?.accessToken) && authText(s.id) && !revoked.has(s.id) && authAccount(s.account) &&
        (!options.account || options.account.id === s.account.id) && Array.isArray(s.scopes) &&
        s.scopes.every(k => scopes.includes(k)) && scopes.every(k => s.scopes.includes(k));
      const fetchSessions = async account => {
        const list = await extensionOwner.run(entry.owner, () =>
          entry.provider.getSessions(scopes.slice(),{...options,account:account && {...account}}));
        return active() && Array.isArray(list) ? list.filter(valid) : [];
      };
      if (options.clearSessionPreference) entry.grants.delete(key);
      const grant = entry.grants.get(key);
      if (!force && grant && (!options.account || options.account.id === grant.account.id)) {
        const sessions = await fetchSessions(grant.account);
        if (!active() || entry.grants.get(key) !== grant) return;
        const current = sessions.find(s => s.id === grant.session && s.account.id === grant.account.id);
        if (current) return current;
        entry.grants.delete(key);
      }
      if (options.silent) return;
      const allow = create ? 'Allow account access and sign in if needed' : 'Allow access to an existing session';
      const answer = await authPick(['Deny',allow], {
        title:caller + ' requests access to ' + id, placeHolder:'Requested permissions: ' + scopes.join(', ')
      });
      if (answer !== allow || !active()) return;
      let session;
      if (!force) {
        const sessions = await fetchSessions(options.account);
        if (!active()) return;
        const accounts = new Map(sessions.map(s => [s.account.id,s.account.label]));
        if (accounts.size === 1) session = sessions[0];
        if (accounts.size > 1) {
          const choices = [...accounts].map(([description,label]) => ({label,description}));
          const picked = await authPick(['Cancel', ...choices], {title:'Choose a ' + id + ' account'});
          if (!active() || !choices.includes(picked)) return;
          const current = await fetchSessions({id:picked.description,label:picked.label});
          session = current.find(s => s.account.id === picked.description);
          if (!session) return;
        }
      }
      if (!session && create && active() && !revoked.size) {
        session = await extensionOwner.run(entry.owner, () => entry.provider.createSession(scopes.slice(),
          {...options,account:options.account && {...options.account}}));
      }
      if (!active() || !valid(session)) return;
      const {id:accountId,label} = session.account;
      entry.grants.set(key,{account:{id:accountId,label},session:session.id});
      return session;
    });
  },
};

class Task {
  constructor(definition, scope, name, source, execution, problemMatchers = []) {
    Object.assign(this,{definition,scope,name,source,execution,problemMatchers,isBackground:false});
  }
}
class ProcessExecution {
  constructor(process, args = [], options) {
    this.process = process;
    this.args = Array.isArray(args) ? args : [];
    this.options = Array.isArray(args) ? options : args;
  }
}
class ShellExecution {
  constructor(command, args, options) {
    if (Array.isArray(args)) Object.assign(this,{command,args,options});
    else Object.assign(this,{commandLine:command,options:args});
  }
}
const taskProviders = new Set();
const taskRuns = new Map();
const terminalOpened = new EventEmitter(), terminalClosed = new EventEmitter(), terminalChanged = new EventEmitter();
const terminalSessions = new Map();
let nextTerminal = 0, activeTerminal;
function terminalStatus({id, stage, data}) {
  const session = terminalSessions.get(id);
  if (stage === 'active') {
    if (activeTerminal !== session?.api) terminalChanged.fire(activeTerminal = session?.api);
    return;
  }
  if (!session) return;
  const {api, pty, emit, disposables} = session;
  if (stage === 'closed') {
    terminalSessions.delete(id);
    disposeAll(disposables);
    session.resolve(undefined);
    api.exitStatus = {code:data.code ?? undefined, reason:data.reason};
    if (activeTerminal === api) terminalChanged.fire(activeTerminal = undefined);
    if (session.started && data.reason !== 2) { try { pty?.close(); } catch (_) {} }
    terminalClosed.fire(api);
    return;
  }
  try {
    if (stage === 'started' || stage === 'resize') {
      api.dimensions = {columns:data.columns,rows:data.rows};
      if (stage === 'resize') { pty?.setDimensions?.(api.dimensions); return; }
      session.started = true;
      session.resolve(data.pid ?? undefined);
      terminalOpened.fire(api);
      if (pty) {
        disposables.push(pty.onDidWrite(text => emit('data',{text})));
        if (pty.onDidClose) disposables.push(pty.onDidClose(code => emit('exit',{code})));
        if (pty.onDidChangeName) disposables.push(pty.onDidChangeName(title => emit('title',{title})));
        pty.open(api.dimensions);
      }
    } else if (stage === 'input') pty?.handleInput?.(data);
    else if (stage === 'title') api.name = data;
  } catch (_) { emit('dispose'); }
}
const taskStarted = new EventEmitter(), taskEnded = new EventEmitter();
const processStarted = new EventEmitter(), processEnded = new EventEmitter();
function taskStatus(msg) {
  const run = taskRuns.get(msg.id);
  if (!run) return;
  const execution = run.execution;
  if (msg.stage === 'approved' && !run.approved) {
    run.approved = true;
    send({type:vscodeShim.workspace.isTrusted && run.root === workspaceRoot ? 'task_start' : 'task_stop', id:msg.id});
  } else if (msg.stage === 'started' && !run.started) {
    run.started = true;
    run.resolve(execution);
    taskStarted.fire({execution});
    processStarted.fire({execution,processId:msg.pid});
  } else if (msg.stage === 'finished' || msg.stage === 'rejected') {
    taskRuns.delete(msg.id);
    if (!run.started) run.reject(new Error(msg.error || 'Task did not start'));
    else {
      processEnded.fire({execution,exitCode:msg.code ?? undefined});
      taskEnded.fire({execution});
    }
  }
}
const tasks = {
  get taskExecutions() { return [...taskRuns.values()].filter(run=>run.started).map(run=>run.execution); },
  onDidStartTask:taskStarted.event, onDidEndTask:taskEnded.event,
  onDidStartTaskProcess:processStarted.event, onDidEndTaskProcess:processEnded.event,
  async executeTask(task) {
    if (!vscodeShim.workspace.isTrusted) throw new Error('Workspace trust required');
    if (taskRuns.size) throw new Error('A task is already pending or running');
    if (!(task?.execution instanceof ShellExecution || task?.execution instanceof ProcessExecution)) throw new Error('Expected a shell or process task');
    if (task.scope?.uri && !isResourceTrusted(task.scope.uri)) throw new Error('Task is outside this workspace');
    const id = crypto.randomUUID();
    const execution = {task,terminate(){if(taskRuns.has(id))send({type:'task_stop',id});}};
    const payload = {type:'task_run', id, root:workspaceRoot, task:{name:task.name,execution:task.execution,
      source:{extensionId:extensionOwner.getStore(),label:task.source}}};
    JSON.stringify(payload);
    return new Promise((resolve,reject)=>{
      taskRuns.set(id,{execution,resolve,reject,root:workspaceRoot});
      send(payload);
    });
  },
  registerTaskProvider(type, provider) {
    const entry = {type,provider,owner:extensionOwner.getStore()};
    taskProviders.add(entry);
    return new Disposable(() => taskProviders.delete(entry));
  },
  async fetchTasks(filter = {}) {
    const configured = await readTaskDefinitions();
    const kinds = new Set(configured.map(task => task.type || 'shell'));
    if (filter.type) kinds.add(filter.type);
    for (const kind of kinds) {
      if (filter.type && kind !== filter.type) continue;
      if (![...taskProviders].some(entry => entry.type === kind)) await activateFor('onTaskType:' + kind);
    }
    const folder = vscodeShim.workspace.workspaceFolders[0];
    const result = [];
    for (const task of configured) {
      const type = task.type || 'shell';
      if (filter.type && type !== filter.type || !['process','shell'].includes(type) || !task.command) continue;
      const Execution = type === 'shell' ? ShellExecution : ProcessExecution;
      result.push(new Task({type},folder,task.label || task.command,'Workspace',new Execution(task.command,task.args || [],task.options),task.problemMatcher));
    }
    for (const entry of [...taskProviders]) {
      if (filter.type && filter.type !== entry.type) continue;
      const source = new CancellationTokenSource();
      try {
        const listed = await extensionOwner.run(entry.owner, () => entry.provider.provideTasks(source.token));
        if (!taskProviders.has(entry)) continue;
        const found = (listed || []).filter(task => task?.definition?.type === entry.type);
        for (const raw of configured.filter(task => task.type === entry.type)) {
          const definition = {...raw};
          for (const key of ['label','detail','group','problemMatcher','presentation','options','runOptions','dependsOn','dependsOrder','isBackground','windows','linux','osx','hide']) delete definition[key];
          const existing = found.find(task => Object.keys(definition).every(key => JSON.stringify(task.definition[key]) === JSON.stringify(definition[key])));
          if (existing) { if (raw.label) existing.name = raw.label; continue; }
          if (!entry.provider.resolveTask || !taskProviders.has(entry)) continue;
          const unresolved = new Task(definition,folder,raw.label || raw.script || entry.type,'Workspace');
          const resolved = await extensionOwner.run(entry.owner, () => entry.provider.resolveTask(unresolved,source.token));
          if (resolved?.definition === definition) found.push(resolved);
        }
        if (taskProviders.has(entry)) result.push(...found.slice(0,2048));
      } catch { send({type:'log',level:'warn',message:'Could not list tasks for ' + entry.type}); }
      finally { source.dispose(); }
    }
    return result;
  },
};
async function readTaskDefinitions() {
  try {
    const folder = await fs.promises.realpath(workspaceRoot);
    const file = await fs.promises.realpath(path.join(folder,'.vscode','tasks.json'));
    const rel = path.relative(folder,file);
    if (rel.startsWith('..' + path.sep) || path.isAbsolute(rel) || (await fs.promises.stat(file)).size > 4194304) return [];
    const raw = (await fs.promises.readFile(file,'utf8')).replace(/^\uFEFF/,'');
    const platform = process.platform === 'win32' ? 'windows' : process.platform === 'darwin' ? 'osx' : 'linux';
    // Keep comment markers and trailing-comma patterns inside quoted arguments intact.
    const clean = raw.replace(/"(?:\\[\s\S]|[^"\\])*"|\/\/[^\r\n]*|\/\*[\s\S]*?\*\//g,
      token => token.startsWith('"') ? token : ' ')
      .replace(/"(?:\\[\s\S]|[^"\\])*"|,(?=\s*[}\]])/g, token => token === ',' ? '' : token);
    const entries = JSON.parse(clean).tasks;
    return Array.isArray(entries) ? entries.slice(0,512).filter(task => task && typeof task === 'object').map(task => ({...task,...task[platform]})) : [];
  } catch { return []; }
}
const vscodeShim = {
  tasks, Task, ProcessExecution, ShellExecution, TaskScope:{Global:1,Workspace:2},
  authentication, TabInputText, TabInputWebview,
  version: '1.96.0',
  Uri, Position, Range, Selection, TextEdit, WorkspaceEdit,
  Diagnostic, DiagnosticSeverity, CompletionItem, CompletionItemKind, CompletionList,
  CompletionTriggerKind, InlineCompletionItem, InlineCompletionList, InlineCompletionTriggerKind,
  MarkdownString, Hover, ThemeColor, ThemeIcon, FileDecoration, EventEmitter, Disposable,
  SnippetString, Location, RelativePattern, TreeItem, TreeItemCollapsibleState,
  DataTransfer, DataTransferItem,
  TreeItemCheckboxState: { Unchecked: 0, Checked: 1 },
  CodeAction, CodeActionKind, SignatureHelp, SignatureInformation, ParameterInformation,
  DocumentSymbol, SymbolInformation, SymbolKind, ColorThemeKind, FileType, ProgressLocation, UIKind, ExtensionMode,
  CancellationTokenSource,
  DecorationRangeBehavior: { OpenOpen: 0, ClosedClosed: 1, OpenClosed: 2, ClosedOpen: 3 },
  OverviewRulerLane: { Left: 1, Center: 2, Right: 4, Full: 7 },
  StatusBarAlignment: { Left: 1, Right: 2 },
  ViewColumn: { Active: -1, Beside: -2, One: 1, Two: 2, Three: 3 },
  TextEditorLineNumbersStyle: { Off:0, On:1, Relative:2, Interval:3 },
  TextEditorCursorStyle: { Line:1, Block:2, Underline:3, LineThin:4, BlockOutline:5, UnderlineThin:6 },
  TextEditorRevealType: { Default: 0, InCenter: 1, InCenterIfOutsideViewport: 2, AtTop: 3 },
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
        send({ type: 'context_key', key: String(args[0] || ''), value: args[1] });
        return undefined;
      }
      if (id === 'workbench.action.openSettings') {
        send({ type: 'open_settings', query: String(args[0] || '') });
        return undefined;
      }
      if (id && (id.startsWith('workbench.view.extension.') || id.endsWith('.focus'))) {
        send({ type: 'focus_view', command: id });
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
    getTextDiff,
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
    get isTrusted() { return !!trustedRoot && trustedRoot === canonicalFolder(workspaceRoot); },
    onDidGrantWorkspaceTrust: workspaceTrustGranted.event,
    requestWorkspaceTrust,
    isResourceTrusted: async resource => isResourceTrusted(resource),
    requestResourceTrust: async options => isResourceTrusted(options?.uri),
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
      if (!scheme || ['file','http','https','untitled','nakroth'].includes(scheme) || documentContentProviders.has(scheme)) throw Error('Unavailable document scheme');
      const entry = {provider, owner:extensionOwner.getStore(), pending:new Map(), loading:new Map()};
      const listener = provider.onDidChange?.(async uri => {
        if (uri?.scheme !== scheme || documentContentProviders.get(scheme) !== entry) return;
        const record = virtualDocuments.get(uri.toString());
        if (!record || record.entry !== entry) return;
        const text = await readVirtual(entry,uri);
        if (text === undefined || virtualDocuments.get(uri.toString()) !== record || record.document.getText() === text) return;
        const d = record.document, old = d.getText();
        const range = new Range(new Position(0,0),d.positionAt(old.length));
        d._setText(text);
        onDidChangeDoc.fire({document:d,contentChanges:[{range,rangeOffset:0,rangeLength:old.length,text}]});
        if (record.shown) virtualDocumentEvent(d,false);
      });
      documentContentProviders.set(scheme,entry);
      return new Disposable(() => {
        if (documentContentProviders.get(scheme) !== entry) return;
        documentContentProviders.delete(scheme);
        for (const source of entry.pending.values()) source.cancel();
        for (const [key, record] of virtualDocuments) if (record.entry === entry) {
          virtualDocuments.delete(key);
          if (!record.shown) { docs.delete(record.document.fileName); onDidCloseDoc.fire(record.document); }
        }
        listener?.dispose();
      });
    },
    async openTextDocument(uriOrPath) {
      const uri = typeof uriOrPath === 'string' ? Uri.parse(uriOrPath) : uriOrPath;
      if (uri && documentContentProviders.has(uri.scheme)) {
        const key = uri.toString();
        const entry = documentContentProviders.get(uri.scheme);
        if (virtualDocuments.has(key)) return virtualDocuments.get(key).document;
        if (entry.loading.has(key)) return entry.loading.get(key);
        const load = readVirtual(entry,uri).then(content => {
          if (content === undefined || documentContentProviders.get(uri.scheme) !== entry) throw Error('Virtual document provider disposed');
          const path = 'nakroth://virtual/' + crypto.randomUUID();
          const document = makeTextDocument(path, 'plaintext', content);
          document.uri = uri;
          document.isReadonly = true;
          document.save = async () => false;
          virtualDocuments.set(key,{entry,document,shown:false});
          docs.set(path, document);
          onDidOpenDoc.fire(document);
          return document;
        }).finally(() => entry.loading.delete(key));
        entry.loading.set(key,load);
        return load;
      }
      if (uri?.scheme && uri.scheme !== 'file') throw Error('No document content provider for ' + uri.scheme);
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
        if (uri.scheme !== 'file' || uri.fsPath?.startsWith('nakroth://virtual/')) return false;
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
      if (!out.length) return false;
      const request_id = nextRpcId++;
      return new Promise(resolve => {
        pendingWorkspaceEdits.set(request_id, resolve);
        send({ type:'apply_edits', edits:out, request_id });
      });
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
    tabGroups: editorTabGroups,
    showOpenDialog(options) { return requestDialog(false, options); },
    showSaveDialog(options) { return requestDialog(true, options); },
    registerFileDecorationProvider(provider) {
      const handle = ++nextDecorationId;
      const entry = {provider, owner:extensionOwner.getStore()};
      const listener = provider.onDidChangeFileDecorations?.(change => {
        if (fileProviders.get(handle) !== entry) return;
        entry.pending?.cancel();
        const uris = Array.isArray(change) ? change : [change];
        const data = uris.length > 2048 ? null : uris.filter(uri => uri?.scheme === 'file').map(uri => uri.fsPath);
        send({type:'file_decoration',action:'invalidate',handle,data});
      });
      fileProviders.set(handle,entry);
      send({type:'file_decoration',action:'register',handle});
      return new Disposable(() => {
        if (!fileProviders.delete(handle)) return;
        entry.pending?.cancel(); listener?.dispose();
        send({type:'file_decoration',action:'remove',handle});
      });
    },
    get activeTextEditor() { return activeEditor; },
    get visibleTextEditors() { return activeEditor ? [activeEditor] : []; },
    activeColorTheme: { kind: ColorThemeKind.Dark },
    onDidChangeActiveColorTheme: onDidChangeColorTheme.event,
    onDidChangeActiveTextEditor: onDidChangeActiveEditor.event,
    onDidChangeVisibleTextEditors: visibleEditorsChanged.event,
    onDidChangeTextEditorSelection: editorSelectionsChanged.event,
    onDidChangeTextEditorOptions: editorOptionsChanged.event,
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
    createStatusBarItem(idOrAlignment, alignmentOrPriority, priority) {
      const owner = extensionOwner.getStore() || '';
      const named = typeof idOrAlignment === 'string';
      const id = named ? owner + ':' + idOrAlignment : 'sb-' + crypto.randomUUID();
      const rank = (named ? priority : alignmentOrPriority) || 0;
      let visible = false, disposed = false;
      const alignment = (named ? alignmentOrPriority : idOrAlignment) ?? 1;
      const fields = { text: '', tooltip: '', command: '', color: undefined, backgroundColor: undefined, name: undefined };
      const publish = () => {
        if (!visible || disposed) return;
        const c = fields.command;
        send({ type: 'status_bar', id, owner, priority: rank, text: fields.text, left: alignment === 1,
          color: fields.color?.id ?? fields.color, background: fields.backgroundColor?.id,
          tooltip: String(fields.tooltip?.value ?? fields.tooltip ?? ''),
          command: typeof c === 'string' ? c : (c?.command || ''), args: c?.arguments || [] });
      };
      const item = {
        id: named ? idOrAlignment : id, priority: rank, alignment,
        show() { visible = true; publish(); },
        hide() { if (visible && !disposed) send({ type: 'status_bar', id, text: '' }); visible = false; },
        dispose() { this.hide(); disposed = true; },
      };
      for (const key of Object.keys(fields)) Object.defineProperty(item, key, {
        get() { return fields[key]; }, set(value) { fields[key] = value; publish(); }
      });
      return item;
    },
    createWebviewPanel(viewType, title, _col, _opts) {
      const panel = makeWebviewPanel('wv-' + crypto.randomUUID(), viewType, title);
      panel.webview.options = _opts;
      return panel;
    },
    registerWebviewViewProvider(viewId, provider) {
      if (webviewViewProviders.has(viewId)) throw Error('View already registered: ' + viewId);
      const registration = { owner: extensionOwner.getStore(), resolveWebviewView: provider.resolveWebviewView.bind(provider) };
      webviewViewProviders.set(viewId, registration);
      send({ type: 'webview_provider_registered', view_id: viewId });
      return new Disposable(() => {
        if (webviewViewProviders.get(viewId) !== registration) return;
        webviewViewProviders.delete(viewId);
        registration.current?.dispose();
        send({ type: 'webview_provider_removed', view_id: viewId });
      });
    },
    registerCustomEditorProvider(viewType, provider) {
      customEditorProviders.set(viewType, provider);
      return new Disposable(() => customEditorProviders.delete(viewType));
    },
    registerTreeDataProvider(viewId, provider) {
      return vscodeShim.window.createTreeView(viewId, {treeDataProvider:provider});
    },
    createTreeView(viewId, opts) {
      if (treeDataProviders.has(viewId)) throw Error('Tree already registered: ' + viewId);
      const provider = opts.treeDataProvider, elements = new Map(), requests = new Map();
      const branches = new Map(), items = new Map(), resolutions = new Map();
      let selectedIds = [], focused;
      const cancelResolutions = () => {
        for (const value of resolutions.values()) value?.cancel();
        resolutions.clear();
      };
      const forget = root => {
        const pending = [root];
        while (pending.length) {
          const id = pending.pop();
          for (const child of branches.get(id) || []) pending.push(child);
          branches.delete(id);
          requests.delete(id);
          resolutions.get(id)?.cancel();
          resolutions.delete(id);
          elements.delete(id);
          items.delete(id);
        }
      };
      const itemHandle = (item, parent, counts) => {
        if (item.id != null) {
          if (!String(item.id)) throw Error('Invalid empty tree item id');
          return '1/' + item.id;
        }
        const label = item.label?.label ?? item.label;
        const name = String(label?.value || label || item.resourceUri?.path?.split('/').pop() || '').replaceAll('/', '//');
        const index = counts.get(name) || 0;
        counts.set(name,index + 1);
        return `${parent ?? '0'}/${index}:${name}`;
      };
      const syncSelection = () => {
        if (!elements.has(focused)) focused = undefined;
        selectedIds = selectedIds.filter(id => elements.has(id));
        const next = selectedIds.map(id => elements.get(id));
        if (next.length !== tree.selection.length || next.some((item,i) => tree.selection[i] !== item)) {
          tree.selection = next;
          selection.fire({selection:next.slice()});
        }
      };
      const toCommand = command => command && {id:command.command,arguments:command.arguments};
      const dnd = opts.dragAndDropController, owner = extensionOwner.getStore();
      const operations = new Set();
      const expand = new EventEmitter(), collapse = new EventEmitter(), selection = new EventEmitter(), visibility = new EventEmitter();
      const check = new EventEmitter();
      const emit = (data, parent) => send({type:'tree', view:viewId, parent, data});
      const active = () => treeDataProviders.get(viewId) === tree;
      let change;
      const tree = { onDidExpandElement:expand.event, onDidCollapseElement:collapse.event,
        onDidChangeSelection:selection.event, onDidChangeVisibility:visibility.event, visible:false, selection:[],
        onDidChangeCheckboxState:check.event,
        focusedItem() { return elements.get(focused); },
        resolveItem(handle) {
          if (!active() || !elements.has(handle)) throw Error('Tree item is no longer available');
          return elements.get(handle);
        },
        async reveal(element, options = {}) {
          if (!active()) return;
          if (element == null) { emit({event:'$reveal',options}); return; }
          if (typeof provider.getParent !== 'function') throw Error('Tree reveal requires getParent');
          const chain = [];
          for (let node=element; node!=null; node=await provider.getParent(node)) {
            if (!active()) return;
            if (chain.includes(node)) throw Error('Invalid tree parent chain');
            chain.push(node);
          }
          const parentChain = [];
          let parent, handle;
          for (const child of chain.reverse()) {
            if (!active()) return;
            const item = await provider.getTreeItem(child);
            if (!item) throw Error('Tree item is no longer available');
            const counts = new Map();
            if (item.id == null) {
              const siblings = await provider.getChildren(parent);
              for (const sibling of siblings || []) {
                if (sibling === child) break;
                const other = await provider.getTreeItem(sibling);
                if (other) itemHandle(other,handle,counts);
              }
              if (!siblings?.includes(child)) counts.clear();
            }
            handle = itemHandle(item,handle,counts);
            parentChain.push({handle});
            parent = child;
          }
          const item = parentChain.pop();
          if (active()) emit({event:'$reveal',payload:{item,parentChain},options});
        },
        dispose() {
          if (!active()) return;
          treeDataProviders.delete(viewId);
          for (const source of operations) source.cancel();
          operations.clear();
          cancelResolutions();
          requests.clear(); elements.clear(); branches.clear(); items.clear();
          selectedIds=[]; focused=undefined; tree.selection=[]; tree.visible=false;
          for (const event of [expand, collapse, selection, visibility, check]) event.dispose();
          change?.dispose();
          emit({event:'$disposeTree'});
        },
        async drop(source, handles, key, files) {
          if (!active() || !dnd?.handleDrop || !(source || files?.length) || key != null && !elements.has(key)) return;
          const token = new CancellationTokenSource(), data = new DataTransfer();
          const target = elements.get(key);
          operations.add(token);
          try {
            if (files?.length) {
              const uris = files.map(file => Uri.file(file));
              data.set('text/uri-list', new DataTransferItem(files.map(file => require('url').pathToFileURL(file).href).join('\r\n')));
              for (const [i,uri] of uris.entries()) {
                const file = files[i], name = path.basename(file);
                const item = new DataTransferItem('');
                item.asFile = () => ({name,uri,data:async () => {
                  if (!operations.has(token) || token.token.isCancellationRequested) throw Error('Drop expired');
                  const stat = await fs.promises.stat(file);
                  if (!stat.isFile() || stat.size > 64*1024*1024) throw Error('Unsupported drop file');
                  return fs.promises.readFile(file);
                }});
                data.set(i ? 'files/' + i : 'files',item);
              }
            } else await source.drag(handles, data, token);
            if (token.token.isCancellationRequested || !active() || elements.get(key) !== target) return;
            const accepts = dnd.dropMimeTypes || [];
            for (const type of data.keys()) if (!accepts.some(t => t.toLowerCase() === type || t === '*/*' || t.endsWith('/*') && type.startsWith(t.toLowerCase().slice(0,-1)) || files && t === 'files' && type.startsWith('files/'))) data.delete(type);
            if (data.size) await extensionOwner.run(owner, () => dnd.handleDrop(target, data, token.token));
          } finally { operations.delete(token); token.dispose(); }
        },
        async drag(handles, data, source) {
          if (!active() || !dnd || !Array.isArray(handles)) return;
          const selected = handles.filter(id => elements.has(id));
          if (!selected.length) return;
          data.set('application/vnd.code.tree.' + viewId, new DataTransferItem(JSON.stringify({id:viewId,itemHandles:selected})));
          operations.add(source);
          try {
            if (dnd.handleDrag) await extensionOwner.run(owner, () => dnd.handleDrag(selected.map(id=>elements.get(id)), data, source.token));
          } finally { operations.delete(source); }
        },
        async handle(action, key, handles) {
          if (!active()) return;
          const el=elements.get(key);
          if (action==='hide' || action==='open') {
            requests.clear(); cancelResolutions();
            for (const op of operations) op.cancel();
            const visible=action==='open';
            if (tree.visible!==visible) {tree.visible=visible;visibility.fire({visible});}
            if (!visible || !active()) return;
            key=undefined;
          } else if (action==='select') {
            if (key != null && !elements.has(key)) return;
            focused = key ?? undefined;
            selectedIds = Array.isArray(handles) ? [...new Set(handles)] : [key];
            if (!opts.canSelectMany) selectedIds = selectedIds.slice(0,1);
            syncSelection();
            return;
          } else if (!elements.has(key)) return;
          else if (action==='cancelResolve') {
            const source = resolutions.get(key);
            resolutions.delete(key);
            source?.cancel();
            return;
          } else if (action==='resolve') {
            if (typeof provider.resolveTreeItem !== 'function' || resolutions.has(key)) return;
            const source = new CancellationTokenSource();
            resolutions.set(key,source);
            const item = items.get(key);
            try {
              const resolved = await extensionOwner.run(owner, () => provider.resolveTreeItem(item,el,source.token)) ?? item;
              if (active() && resolutions.get(key) === source && !source.token.isCancellationRequested) {
                emit({event:'$resolved',payload:{handle:key,tooltip:resolved.tooltip,command:toCommand(resolved.command)}},key);
              }
            } catch (error) {
              if (active() && resolutions.get(key) === source) {
                resolutions.delete(key);
                emit({event:'$resolveFailed'},key);
              }
            } finally {
              if (resolutions.get(key) === source) resolutions.set(key,undefined);
              source.dispose();
            }
            return;
          } else if (action==='check' || action==='uncheck') {
            const state = action==='check' ? 1 : 0;
            const item = await provider.getTreeItem(el);
            if (!active() || elements.get(key)!==el || item?.checkboxState == null) return;
            if (typeof item.checkboxState === 'object') item.checkboxState = {...item.checkboxState,state};
            else item.checkboxState = state;
            check.fire({items:[[el,state]]});
            return;
          }
          else if (action==='collapse') {requests.delete(key);collapse.fire({element:el});return;}
          else if (action==='expand') expand.fire({element:el});
          else return;
          const token = Symbol();
          requests.set(key,token);
          const current = () => active() && requests.get(key)===token;
          try {
            const children = await provider.getChildren(action==='open' ? undefined : el);
            const rows=[], batch=new Map(), counts=new Map();
            for (const child of children || []) {
              if (!current()) return;
              const item=await provider.getTreeItem(child);
              if (!item) continue;
              const handle=itemHandle(item,key,counts);
              if (!handle || handle === key || batch.has(handle) || (elements.has(handle) && !branches.get(key)?.has(handle))) {
                throw Error('Duplicate or invalid tree item id: ' + handle);
              }
              batch.set(handle,{child,item});
              const checkbox = item.checkboxState == null ? undefined : {
                isChecked:(item.checkboxState.state ?? item.checkboxState) === 1,
                tooltip:item.checkboxState.tooltip, accessibilityInformation:item.checkboxState.accessibilityInformation
              };
              rows.push({handle,checkbox,accessibilityInformation:item.accessibilityInformation,contextValue:item.contextValue,label:item.label,description:item.description,collapsibleState:item.collapsibleState,
                  resourceUri:item.resourceUri,tooltip:item.tooltip,command:toCommand(item.command)});
            }
            if (!current()) return;
            for (const handle of batch.keys()) {
              if (elements.has(handle) && !branches.get(key)?.has(handle)) throw Error('Duplicate tree item id: ' + handle);
            }
            for (const previous of branches.get(key) || []) {
              if (!batch.has(previous)) forget(previous);
            }
            branches.set(key,new Set(batch.keys()));
            for (const [handle,{child,item}] of batch) {
              resolutions.get(handle)?.cancel();
              resolutions.delete(handle);
              if (!item.collapsibleState) {
                for (const id of branches.get(handle) || []) forget(id);
                branches.delete(handle);
                requests.delete(handle);
              }
              elements.set(handle,child);
              items.set(handle,item);
            }
            syncSelection();
            if (!current()) return;
            emit(rows,key);
          } catch (error) {
            if (current()) emit({error:String(error)},key);
          } finally {
            if (current()) requests.delete(key);
          }
        }
      };
      for (const [key, event] of [['title','$setTitle'],['description','$setDescription'],['badge','$setBadge'],['message','$setMessage']]) {
        let value;
        Object.defineProperty(tree,key,{get:()=>value,set(payload){
          if (active()) { value=payload; emit({event,payload,options:key==='title'?tree.description:undefined}); }
        }});
      }
      treeDataProviders.set(viewId,tree);
      emit({event:'$options',options:{canResolve:typeof provider.resolveTreeItem==='function',canSelectMany:!!opts.canSelectMany,showCollapseAll:!!opts.showCollapseAll,
        hasHandleDrag:!!dnd?.handleDrag,hasHandleDrop:!!dnd?.handleDrop,dragMimeTypes:dnd?.dragMimeTypes || [],dropMimeTypes:dnd?.dropMimeTypes || []}});
      change = provider.onDidChangeTreeData?.(() => {
        if (!active()) return;
        requests.clear(); cancelResolutions();
        for (const op of operations) op.cancel();
        emit({event:'$refresh'});
      });
      return tree;
    },
    get terminals() { return [...terminalSessions.values()].map(s => s.api); },
    get activeTerminal() { return activeTerminal; },
    onDidOpenTerminal:terminalOpened.event,
    onDidCloseTerminal:terminalClosed.event,
    onDidChangeActiveTerminal:terminalChanged.event,
    createTerminal(optsOrName, shellPath, shellArgs) {
      if (!vscodeShim.workspace.isTrusted) throw Error('Workspace trust required');
      if (terminalSessions.size >= 32) throw Error('Extension terminal limit reached');
      const opts = typeof optsOrName === 'object' && optsOrName ? optsOrName : {name:optsOrName,shellPath,shellArgs};
      const id = ++nextTerminal, root = workspaceRoot;
      let resolve, disposed = false;
      function emit(action, payload = {}) {
        if (disposed || !terminalSessions.has(id) || root !== workspaceRoot) return;
        if ((action === 'create' || action === 'send') && !vscodeShim.workspace.isTrusted) throw Error('Workspace trust required');
        send({type:'terminal',id,root,action,...payload});
        if (action === 'dispose' || action === 'exit') disposed = true;
      }
      const api = {
        name:opts.name || 'Extension', creationOptions:opts, processId:new Promise(r => resolve = r),
        show(preserveFocus) { emit('show',{preserve:!!preserveFocus}); },
        hide() { emit('hide'); },
        sendText(text, shouldExecute = true) { emit('send',{text:String(text),enter:!!shouldExecute}); },
        dispose() { emit('dispose'); },
      };
      terminalSessions.set(id,{api, resolve, emit, pty:opts.pty, disposables:[]});
      emit('create',{config:{name:api.name, shellPath:opts.shellPath, shellArgs:opts.shellArgs, cwd:opts.cwd?.fsPath ?? opts.cwd,
        env:opts.env, strictEnv:opts.strictEnv, isExtensionCustomPtyTerminal:!!opts.pty}});
      return api;
    },
    showTextDocument: async (docOrUri, options) => {
      const resource = docOrUri?.uri || docOrUri;
      if (resource?.scheme && resource.scheme !== 'file') {
        const document = await vscodeShim.workspace.openTextDocument(resource);
        const record = virtualDocuments.get(resource.toString());
        if (!record || record.document !== document) throw Error('Virtual document unavailable');
        record.shown = true;
        virtualDocumentEvent(document,true);
        const range = options?.selection;
        const selections = range ? [[range.start.line,range.start.character,range.end.line,range.end.character]] : undefined;
        if (selections) send({type:'editor_selection',path:document.fileName,selections});
        focusDocument(document,selections);
        return activeEditor;
      }
      const p = docOrUri && (docOrUri.fileName || (docOrUri.uri && docOrUri.uri.fsPath) || docOrUri.fsPath);
      if (p) {
        send({ type: 'open_file', path: p });
        const range = options?.selection;
        const selections = range ? [[range.start.line,range.start.character,range.end.line,range.end.character]] : undefined;
        if (selections) send({type:'editor_selection',path:p,selections});
        const document = docs.get(p) || await vscodeShim.workspace.openTextDocument(docOrUri.uri || docOrUri);
        if (selections || activeEditor?.document !== document) focusDocument(document, selections);
      }
      return activeEditor;
    },
    createTextEditorDecorationType(options = {}) {
      const key = `decoration-${++nextDecorationId}`;
      decorationKeys.add(key);
      send({type:'editor_decoration', action:'register', key, options});
      return {key, dispose() {
        if (decorationKeys.delete(key)) send({type:'editor_decoration', action:'remove', key});
      }};
    },
    async withProgress(opts, task) {
      const handle = ++progressSequence;
      const title = String(opts?.title || 'Extension');
      const source = new CancellationTokenSource();
      const cancellable = !!opts?.cancellable;
      let percent = 0;
      let active = true;
      if (cancellable) progressTasks.set(handle, source);
      const report = (step = {}) => {
        if (!active || source.token.isCancellationRequested) return;
        if (Number.isFinite(step.increment)) percent = Math.max(0, Math.min(100, percent + step.increment));
        const text = [title, percent ? Math.round(percent) + '%' : '', step.message].filter(Boolean).join(' ');
        send({type:'progress', handle, text, cancellable});
      };
      report();
      try { return await task({report}, source.token); }
      finally {
        active = false;
        progressTasks.delete(handle);
        source.dispose();
        send({type:'progress', handle, text:'', cancellable:false});
      }
    },
  },
  LanguageStatusSeverity: { Information:0, Warning:1, Error:2 },
  languages: {
    computeFullSyntaxHighlighting,
    onDidChangeSyntaxHighlighting: syntaxChanged.event,
    createLanguageStatusItem(id, selector) {
      const owner = extensionOwner.getStore() || 'local';
      const fullId = owner + ':' + id;
      if (languageStatusIds.has(fullId)) throw Error('Duplicate language status item');
      languageStatusIds.add(fullId);
      const handle = ++languageStatusSequence;
      let disposed = false;
      const data = {name:owner,selector,severity:0,text:'',detail:'',busy:false,command:undefined,accessibilityInformation:undefined};
      const item = {id,dispose() {
        if (disposed) return;
        disposed = true;
        languageStatusIds.delete(fullId);
        send({type:'language_status',handle,value:null});
      }};
      for (const field of Object.keys(data)) Object.defineProperty(item,field,{
        get:()=>data[field],set(value){
          if (disposed || data[field] === value) return;
          data[field] = value;
          const command = data.command && {id:data.command.command,arguments:data.command.arguments || []};
          send({type:'language_status',handle,value:{id:fullId,name:data.name,selector:data.selector,
            label:data.text,detail:data.detail,severity:data.severity+1,busy:data.busy,command}});
        }
      });
      return item;
    },
    async getLanguages() { return [...knownLanguages].sort(); },
    setLanguageConfiguration(language, config) {
      if (!language || !config) throw Error('Missing language or configuration');
      const handle = ++languageConfigId;
      send({type:'language_config',handle,language,config});
      let disposed = false;
      return new Disposable(() => {
        if (disposed) return;
        disposed = true;
        send({type:'language_config',handle});
      });
    },
    async setTextDocumentLanguage(document, language) {
      if (!document || docs.get(document.fileName) !== document || !knownLanguages.has(language)) {
        throw Error('Unknown document or language');
      }
      if (document.languageId === language) return document;
      onDidCloseDoc.fire(document);
      document.languageId = language;
      send({type:'document_language',path:document.fileName,language});
      onDidOpenDoc.fire(document);
      void activateFor('onLanguage', 'onLanguage:' + language);
      return document;
    },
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

const authPick = vscodeShim.window.showQuickPick;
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
    const activationStart = performance.now();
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
        secrets: extensionSecrets(ext.secret_handle),
      };
      extRecord.exports = await extensionOwner.run(ext.id, () => mod.activate(ctx));
    }
    activeExtensions.push({ mod, record: extRecord, subscriptions });
    extRecord.isActive = true;
    send({ type: 'activated', id: ext.id, ok: true, activation_ms: Math.round(performance.now() - activationStart) });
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
      show(column) {
        if (docs.get(d.fileName) !== d) return;
        send({type:'editor_visibility',path:d.fileName,show:true,column:column > 0 ? column - 1 : column});
      },
      hide() {
        if (docs.get(d.fileName) === d) send({type:'editor_visibility',path:d.fileName,show:false});
      },
      revealRange(range, mode = 0) {
        if (docs.get(d.fileName) !== d || !range?.start || !range?.end) return;
        const span = [range.start.line, range.start.character, range.end.line, range.end.character];
        if (!span.every(n => Number.isSafeInteger(n) && n >= 0)) return;
        send({type:'editor_reveal',path:d.fileName,span,mode:[0,1,2,3].includes(mode) ? mode : 0});
      },
      edit: async cb => {
        if (d.isReadonly || docs.get(d.fileName) !== d) return false;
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
      setDecorations(type, entries) {
        if (docs.get(d.fileName) !== d || !decorationKeys.has(type?.key) || !Array.isArray(entries)) return;
        const ranges = entries.slice(0, 16384).map(entry => {
          const {start, end} = entry.range || entry;
          return {range: {startLineNumber: start.line + 1, startColumn: start.character + 1,
            endLineNumber: end.line + 1, endColumn: end.character + 1}, renderOptions: entry.renderOptions, hoverMessage:entry.hoverMessage};
        });
        send({type:'editor_decoration', action:'set', key:type.key, path:d.fileName, ranges});
      },
    };
    bindEditorOptions(activeEditor,d);
  }
  activeEditor.selections = selections?.length ? selections.map(s => new Selection(...s)) : [new Selection(0, 0, 0, 0)];
  activeEditor.selection = activeEditor.selections[0];
  if (changed) {
    onDidChangeActiveEditor.fire(activeEditor);
    visibleEditorsChanged.fire([activeEditor]);
  }
  if (selections?.length) editorSelectionsChanged.fire({textEditor:activeEditor,selections:activeEditor.selections});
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
  if (['init', 'input_box_response', 'quick_pick_response', 'shutdown', 'webview_message', 'cancel_progress', 'secret_response', 'dialog_response', 'tab_operations', 'tab_close_response', 'edits_applied', 'terminal_status', 'task_status', 'syntax_response', 'document_diff_response'].includes(req.type)) {
    handleRequest(req).catch(report);
  } else if (['open_document', 'change_document', 'save_document', 'close_document', 'focus_document', 'workspace_changed', 'workspace_files'].includes(req.type)) {
    documentQueue = documentQueue.then(() => handleRequest(req)).catch(report);
  } else {
    documentQueue.then(() => handleRequest(req)).catch(report);
  }
});
async function handleRequest(req) {
  if (!['init', 'input_box_response', 'quick_pick_response', 'shutdown', 'webview_message', 'cancel_progress', 'secret_response', 'dialog_response', 'tab_operations', 'tab_close_response', 'edits_applied', 'terminal_status', 'task_status', 'syntax_response', 'document_diff_response'].includes(req.type)) {
    await activation;
    if (req.language_id) await activateFor('onLanguage', 'onLanguage:' + req.language_id);
    if (req.type === 'open_webview_view') await activateFor('onView:' + req.view_id);
  }
  if (req.type === 'init') {
    syntaxColors = req.syntax || [];
    for (const id of req.language_ids || []) knownLanguages.add(id);
    vscodeShim.env.language=req.locale || 'en';
    vscodeShim.window.activeColorTheme.kind=req.light ? ColorThemeKind.Light : ColorThemeKind.Dark;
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
  } else if (req.type === 'terminal_status') {
    terminalStatus(req);
  } else if (req.type === 'task_status') {
    taskStatus(req);
  } else if (req.type === 'syntax_response') {
    const reply = pendingSyntax.get(req.request);
    pendingSyntax.delete(req.request);
    reply?.(req.result);
  } else if (req.type === 'document_diff_response') {
    const reply = pendingDiffs.get(req.request);
    pendingDiffs.delete(req.request);
    reply?.(req);
  } else if (req.type === 'tab_operations') {
    acceptTabOperations(req.operations, req.groups);
  } else if (req.type === 'edits_applied') {
    const reply = pendingWorkspaceEdits.get(req.request_id);
    pendingWorkspaceEdits.delete(req.request_id);
    reply?.(req.ok === true);
  } else if (req.type === 'tab_close_response') {
    const reply = tabCloseRequests.get(req.request_id);
    tabCloseRequests.delete(req.request_id);
    reply?.(req.ok === true);
  } else if (req.type === 'dialog_response') {
    const reply = pendingDialogs.get(req.request_id);
    pendingDialogs.delete(req.request_id);
    reply?.(req.paths);
  } else if (req.type === 'secret_response') {
    const reply = secretReplies.get(req.request_id);
    secretReplies.delete(req.request_id);
    reply?.(req);
  } else if (req.type === 'cancel_progress') {
    progressTasks.get(req.handle)?.cancel();
  } else if (req.type === 'theme') {
    vscodeShim.window.activeColorTheme.kind=req.light ? ColorThemeKind.Light : ColorThemeKind.Dark;
    if (req.syntax && JSON.stringify(syntaxColors) !== JSON.stringify(req.syntax)) {
      syntaxColors = req.syntax;
      syntaxChanged.fire();
    }
    onDidChangeColorTheme.fire(vscodeShim.window.activeColorTheme);
  } else if (req.type === 'file_decorations') {
    await provideFileDecorations(req);
  } else if (req.type === 'workspace_files') {
    for (const [file, kind] of req.changes) for (const listener of fileWatchers) listener(file, kind);
  } else if (req.type === 'request_workspace_trust') {
    if (vscodeShim.workspace.isTrusted) send({type:'notification',level:'info',message:'This workspace is trusted for this session.'});
    else await requestWorkspaceTrust();
  } else if (req.type === 'workspace_changed') {
    const nextRoot = req.workspace_root;
    if (nextRoot && nextRoot !== workspaceRoot) {
      try { process.chdir(nextRoot); }
      catch (e) {
        send({ type: 'log', level: 'error', message: `Cannot open workspace ${nextRoot}: ${e}` });
        return;
      }
      const removed = { uri: Uri.file(workspaceRoot), name: path.basename(workspaceRoot), index: 0 };
      trustPending = trustedRoot = undefined;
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
    if (req.path?.startsWith('nakroth://virtual/')) return;
    const d = makeTextDocument(req.path, req.language_id, req.text);
    d.isDirty = req.dirty === true;
    if (req.editor_options) documentOptions.set(d,{defaults:req.editor_options,values:{...req.editor_options}});
    docs.set(req.path, d);
    onDidOpenDoc.fire(d);
    focusDocument(d);
  } else if (req.type === 'focus_document') {
    const d = docs.get(req.path);
    if (d) focusDocument(d, req.selections);
    else if (activeEditor) { activeEditor = undefined; onDidChangeActiveEditor.fire(undefined); visibleEditorsChanged.fire([]); }
  } else if (req.type === 'close_document') {
    const d = docs.get(req.path);
    if (!d) return;
    if (d.isReadonly && virtualDocuments.get(d.uri.toString())?.document === d) {
      const key = d.uri.toString();
      virtualDocuments.get(key).entry.pending.get(key)?.cancel();
      virtualDocuments.delete(key);
    }
    docs.delete(req.path);
    send({type:'editor_decoration', action:'close', path:req.path});
    if (activeEditor?.document === d) { activeEditor = undefined; onDidChangeActiveEditor.fire(undefined); visibleEditorsChanged.fire([]); }
    d.isClosed = true;
    onDidCloseDoc.fire(d);
  } else if (req.type === 'change_document') {
    if (req.path?.startsWith('nakroth://virtual/')) return;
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
      const convert = value => {
        if (typeof value?.$treeViewId !== 'string' || (!value.$focusedTreeItem && typeof value.$treeItemHandle !== 'string')) return value;
        const tree = treeDataProviders.get(value.$treeViewId);
        if (!tree) throw Error('Tree view is no longer available');
        return value.$focusedTreeItem ? tree.focusedItem() : tree.resolveItem(value.$treeItemHandle);
      };
      const args = (req.args || []).map(value => Array.isArray(value) ? value.map(convert) : convert(value));
      await vscodeShim.commands.executeCommand(req.command, ...args);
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
          const edits = await fp.provider.provideDocumentFormattingEdits(d, { tabSize: req.tab_size || 2, insertSpaces: req.insert_spaces !== false }, new CancellationTokenSource().token);
          if (docs.get(req.path) !== d || d.version !== version) return;
          if (Array.isArray(edits) && edits.length) {
            const changes = edits.filter(e => e.range && typeof e.newText === 'string' && d.getText(e.range) !== e.newText);
            if (!changes.length) break;
            send({type:'apply_edits', format_id:req.format_id, edits:changes.map(e => ({
              path:d.fileName, start_line:e.range.start.line, start_char:e.range.start.character,
              end_line:e.range.end.line, end_char:e.range.end.character, new_text:e.newText
            }))});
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
  } else if (req.type === 'tree') {
    try {
      if (req.action==='open') await activateFor('onView:'+req.view);
      const tree=treeDataProviders.get(req.view);
      if (!tree) throw Error('No tree provider registered');
      if (req.action === 'drop') await tree.drop(treeDataProviders.get(req.source),req.handles,req.handle,req.files);
      else await tree.handle(req.action, req.handle, req.handles);
    } catch(err) { send({type:'tree',view:req.view,parent:req.handle,data:{error:String(err)}}); }
  } else if (req.type === 'open_webview_view') {
    await openRegisteredWebviewView(req.view_id, req.title);
  } else if (req.type === 'webview_visibility') {
    webviewPanels.get(req.panel_id)?._setVisible(req.visible === true);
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

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "action", rename_all = "lowercase")]
pub enum TerminalAction {
    Create { config: Value },
    Show { preserve: bool },
    Hide,
    Send { text: String, enter: bool },
    Dispose,
    Data { text: String },
    Title { title: String },
    Exit { code: Option<i32> },
}

#[derive(Debug, Clone)]
pub enum NodeHostEvent {
    Ready,
    DebugAdapter { id: String, root: PathBuf, config: Value, events: std::sync::Arc<std::sync::Mutex<Option<Receiver<crate::debugger::DapEvent>>>> },
    TaskRun { id: String, root: PathBuf, task: Value },
    TaskStart { id: String },
    TaskStop { id: String },
    TaskOutput { id: String, text: String },
    TaskComplete { id: String, code: Option<i32> },
    Activated { id: String, ok: bool, error: Option<String>, activation_ms: Option<u64> },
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
    StatusBar { id: String, text: String, tooltip: String, command: String, args: Vec<Value>, owner: String, priority: i64, left: bool, color: String, background: String },
    FocusView { command: String },
    SaveDocuments { req:u32, path:Option<String> },
    ContextKey { key: String, value: Value },
    Tree { view:String, parent:Option<String>, data:Value },
    Progress { handle:u64, text:String, cancellable:bool },
    VirtualDocument { path: String, resource: Value, text: String, reveal: bool },
    CloseTabs { request: String, group: bool, ids: Value },
    FileDialog { request: String, save: bool, options: Value },
    LanguageStatus { handle:u64, value:Value },
    LanguageConfiguration { handle: u64, language: String, config: Value },
    DocumentLanguage { path: PathBuf, language: String },
    FileDecoration { handle: u64, action: String, sequence: u64, data: Value },
    EditorDecoration(crate::decorations::DecorationChange),
    Diagnostics { source: String, items: Vec<HostDiagnostic> },
    ApplyEdits { edits: Vec<HostTextEdit>, format_id: Option<u64> },
    WorkspaceEdits {request_id:u32, edits:Vec<HostTextEdit>},
    WebviewOpen { panel_id: String, view_type: String, title: String, owner: String },
    WebviewDisposed { panel_id: String },
    WebviewHtml { panel_id: String, title: String, html: String },
    WebviewReveal { panel_id: String },
    WebviewMeta { panel_id: String, field: String, value: Value },
    WebviewFailed { view_id: String, panel_id: Option<String>, message: String },
    WebviewProviderRemoved { view_id:String },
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
    Terminal { root: PathBuf, id: u32, action: TerminalAction },
    TerminalEnvironment { root: std::path::PathBuf, collections: crate::environment_collection::EnvironmentCollections },
    EditorOptions { path: PathBuf, options: Value },
    RevealRange { path: PathBuf, span: [usize; 4], mode: u8 },
    EditorVisibility { path: PathBuf, show: bool, column: Option<i64> },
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
    pub decorations: crate::decorations::Decorations,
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
        Self::spawn_localized(cache_dir, workspace_root, extensions, use_vscode, "en", false)
    }

    pub fn spawn_localized(cache_dir:&Path,workspace_root:&Path,extensions:&[(String,PathBuf,PathBuf)],use_vscode:bool,locale:&'static str, light:bool)->anyhow::Result<Self>{
        Self::spawn_with_languages(cache_dir, workspace_root, extensions, use_vscode, locale, light,
            crate::runtime::VsixLanguageRuntime::default().language_ids())
    }

    pub fn spawn_with_languages(cache_dir:&Path,workspace_root:&Path,extensions:&[(String,PathBuf,PathBuf)],use_vscode:bool,locale:&'static str, light:bool, language_ids:Vec<String>)->anyhow::Result<Self>{
        let theme = theme_core::NakrothTheme { is_light: light, ..Default::default() };
        Self::spawn_with_theme(cache_dir, workspace_root, extensions, use_vscode, locale, &theme, language_ids)
    }

    pub fn spawn_with_theme(cache_dir:&Path, workspace_root:&Path, extensions:&[(String,PathBuf,PathBuf)],
        use_vscode:bool, locale:&'static str, theme:&theme_core::NakrothTheme, language_ids:Vec<String>) -> anyhow::Result<Self> {
        Self::spawn_with_catalog(cache_dir, workspace_root, extensions, use_vscode, locale, theme, language_ids, Default::default())
    }

    pub fn spawn_with_catalog(cache_dir:&Path, workspace_root:&Path, extensions:&[(String,PathBuf,PathBuf)],
        use_vscode:bool, locale:&'static str, theme:&theme_core::NakrothTheme, mut language_ids:Vec<String>,
        zed_extensions:crate::zed::Catalog) -> anyhow::Result<Self> {
        let light = theme.is_light;
        let syntax_colors = crate::syntax::palette(theme);
        if use_vscode && std::env::var_os("NAKROTH_LEGACY_EXTENSION_HOST").is_none() {
            let (events, rx) = mpsc::sync_channel(512);
            let (send, commands) = mpsc::sync_channel(8);
            let (started, starting)=mpsc::sync_channel(1);
            let cache=cache_dir.to_owned();
            let root=workspace_root.to_owned();
            let installed=extensions.to_vec();
            std::thread::Builder::new().name("nakroth-host-start".to_owned()).spawn(move || {
                match crate::upstream_host::spawn_localized(&cache,&root,&installed,commands,events.clone(),locale,light,language_ids,syntax_colors,zed_extensions) {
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
            return Ok(Self {child:None, starting:Some(starting), outgoing, wake, rx, decorations: Default::default()});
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

        let (wake, signals) = mpsc::sync_channel(1);
        let outgoing = std::sync::Arc::new(std::sync::Mutex::new(std::collections::VecDeque::<HostRequest>::new()));
        let handles: Vec<_> = extensions.iter().map(|_| uuid::Uuid::new_v4().to_string()).collect();
        #[cfg(windows)]
        let allowed: std::collections::HashMap<_, _> = handles.iter().cloned()
            .zip(extensions.iter().map(|ext| ext.0.clone())).collect();
        #[cfg(windows)]
        let secret_root = cache_dir.join("vscode-host");
        let responses = std::sync::Arc::clone(&outgoing);
        let signal = wake.clone();
        let (diff_tx, diff_rx) = mpsc::sync_channel::<Value>(4);
        let diff_responses = responses.clone();
        let diff_signal = signal.clone();
        std::thread::Builder::new().name("nakroth-legacy-text".into()).spawn(move || {
            for input in diff_rx {
                let (kind, result) = if input["type"] == "syntax_highlight" {
                    ("syntax_response", input["source"].as_str().and_then(|source| {
                        crate::syntax::highlight(source, input["languageId"].as_str()?, &input["colors"]).ok()
                    }))
                } else {
                    ("document_diff_response", crate::upstream_host::legacy_diff(&input).ok())
                };
                let message = json!({"type":kind, "request":input["request"], "result":result});
                diff_responses.lock().unwrap_or_else(|e| e.into_inner()).push_back(HostRequest { message, snapshot:None });
                if let Err(mpsc::TrySendError::Disconnected(())) = diff_signal.try_send(()) { break; }
            }
        })?;
        let (tx, rx) = mpsc::sync_channel(512);
        std::thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines().map_while(Result::ok) {
                let Ok(v) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                let kind = v.get("type").and_then(|x| x.as_str()).unwrap_or("");
                let ev = match kind {
                    "document_diff" | "syntax_highlight" => {
                        if let Err(error) = diff_tx.try_send(v) {
                            let input = match error { mpsc::TrySendError::Full(v) | mpsc::TrySendError::Disconnected(v) => v };
                            let kind = if input["type"] == "syntax_highlight" { "syntax_response" } else { "document_diff_response" };
                            let message = json!({"type":kind, "request":input["request"], "result":null});
                            responses.lock().unwrap_or_else(|e| e.into_inner()).push_back(HostRequest { message, snapshot:None });
                            let _ = signal.try_send(());
                        }
                        continue;
                    }
                    "secret_request" => {
                        #[cfg(windows)]
                        let result = (|| -> Option<Value> {
                            let id = allowed.get(v["handle"].as_str()?)?;
                            std::fs::create_dir_all(&secret_root).ok()?;
                            crate::upstream_host::extension_secret(&secret_root.canonicalize().ok()?,
                                v["method"].as_str()?, id, v["key"].as_str()?, &v["value"]).ok()
                        })();
                        #[cfg(not(windows))]
                        let result: Option<Value> = None;
                        let message = json!({"type":"secret_response", "request_id":v["request_id"],
                            "ok":result.is_some(), "value":result});
                        responses.lock().unwrap_or_else(|e| e.into_inner())
                            .push_back(HostRequest { message, snapshot: None });
                        if let Err(mpsc::TrySendError::Disconnected(())) = signal.try_send(()) { break; }
                        continue;
                    }
                    "ready" => NodeHostEvent::Ready,
                    "activated" => NodeHostEvent::Activated {
                        activation_ms: v["activation_ms"].as_u64(),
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
                    "progress" => NodeHostEvent::Progress {
                        handle:v["handle"].as_u64().unwrap_or_default(),
                        text:v["text"].as_str().unwrap_or_default().chars().take(512).collect(),
                        cancellable:v["cancellable"]==true,
                    },
                    "notification" => NodeHostEvent::Notification {
                        level: v.get("level").and_then(|x| x.as_str()).unwrap_or("info").to_string(),
                        message: v.get("message").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    },
                    "tree" => NodeHostEvent::Tree { view:v["view"].as_str().unwrap_or_default().into(),parent:v["parent"].as_str().map(str::to_owned),data:v["data"].clone() },
                    "focus_view" => NodeHostEvent::FocusView { command: v["command"].as_str().unwrap_or_default().to_owned() },
                    "context_key" => NodeHostEvent::ContextKey { key: v["key"].as_str().unwrap_or_default().to_owned(), value: v["value"].clone() },
                    "status_bar" => NodeHostEvent::StatusBar {
                        left: v["left"] == true,
                        color: v["color"].as_str().unwrap_or_default().to_owned(),
                        background: v["background"].as_str().unwrap_or_default().to_owned(),
                        owner: v["owner"].as_str().unwrap_or_default().to_owned(),
                        args: v["args"].as_array().cloned().unwrap_or_default(),
                        priority: v["priority"].as_f64().unwrap_or_default() as i64,
                        id: v.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        text: v.get("text").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        tooltip: v.get("tooltip").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        command: v.get("command").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    },
                    "virtual_document" => NodeHostEvent::VirtualDocument {
                        path:v["path"].as_str().unwrap_or_default().into(), resource:v["resource"].clone(),
                        text:v["text"].as_str().unwrap_or_default().into(), reveal:v["reveal"] == true,
                    },
                    "close_tabs" => NodeHostEvent::CloseTabs {
                        request:v["request"].as_str().unwrap_or_default().into(), group:v["group"] == true, ids:v["ids"].clone(),
                    },
                    "file_dialog" => NodeHostEvent::FileDialog {
                        request: v["request"].as_str().unwrap_or_default().into(), save: v["save"] == true, options:v["options"].clone(),
                    },
                    "language_status" => NodeHostEvent::LanguageStatus {
                        handle:v["handle"].as_u64().unwrap_or_default(), value:v["value"].clone(),
                    },
                    "language_config" => NodeHostEvent::LanguageConfiguration {
                        handle: v["handle"].as_u64().unwrap_or_default(), language: v["language"].as_str().unwrap_or_default().into(), config:v["config"].clone(),
                    },
                    "document_language" => NodeHostEvent::DocumentLanguage {
                        path: PathBuf::from(v["path"].as_str().unwrap_or_default()), language:v["language"].as_str().unwrap_or_default().into(),
                    },
                    "file_decoration" => NodeHostEvent::FileDecoration {
                        handle: v["handle"].as_u64().unwrap_or_default(), action: v["action"].as_str().unwrap_or_default().into(),
                        sequence: v["sequence"].as_u64().unwrap_or_default(), data: v["data"].clone(),
                    },
                    "editor_decoration" => {
                        let Some(change) = crate::decorations::DecorationChange::legacy(&v) else { continue };
                        NodeHostEvent::EditorDecoration(change)
                    }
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
                        if let Some(id) = v["request_id"].as_u64().and_then(|id| u32::try_from(id).ok()) {
                            NodeHostEvent::WorkspaceEdits { request_id:id, edits }
                        } else {
                            NodeHostEvent::ApplyEdits { edits, format_id: v["format_id"].as_u64() }
                        }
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
                    "webview_failed" => NodeHostEvent::WebviewFailed {
                        view_id:v["view_id"].as_str().unwrap_or_default().into(),
                        panel_id:v["panel_id"].as_str().map(str::to_owned),
                        message:v["message"].as_str().unwrap_or("Could not open extension view").into(),
                    },
                    "webview_meta" => NodeHostEvent::WebviewMeta {
                        panel_id: v["panel_id"].as_str().unwrap_or_default().into(),
                        field: v["field"].as_str().unwrap_or_default().into(),
                        value: v["value"].clone(),
                    },
                    "webview_reveal" => NodeHostEvent::WebviewReveal {
                        panel_id: v.get("panel_id").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    },
                    "webview_post_message" => NodeHostEvent::WebviewPostMessage {
                        panel_id: v.get("panel_id").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        payload: v.get("payload").cloned().unwrap_or(Value::Null),
                    },
                    "webview_provider_removed" => NodeHostEvent::WebviewProviderRemoved {view_id:v["view_id"].as_str().unwrap_or_default().into()},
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
                    "editor_options" => NodeHostEvent::EditorOptions {
                        path: PathBuf::from(v["path"].as_str().unwrap_or_default()), options:v["options"].clone(),
                    },
                    "editor_visibility" => NodeHostEvent::EditorVisibility {
                        path: PathBuf::from(v["path"].as_str().unwrap_or_default()),
                        show: v["show"] == true, column: v["column"].as_i64(),
                    },
                    "editor_reveal" => {
                        let Ok(span) = serde_json::from_value::<[usize; 4]>(v["span"].clone()) else { continue };
                        NodeHostEvent::RevealRange { path:PathBuf::from(v["path"].as_str().unwrap_or_default()), span,
                            mode:v["mode"].as_u64().filter(|&m| m <= 3).unwrap_or_default() as u8 }
                    }
                    "editor_selection" => NodeHostEvent::FocusDocument {
                        path: v["path"].as_str().map(PathBuf::from),
                        selections: serde_json::from_value(v["selections"].clone()).unwrap_or_default(),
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
                    "task_run" | "task_start" | "task_stop" => {
                        let Some(id) = v["id"].as_str().filter(|s| uuid::Uuid::parse_str(s).is_ok()).map(str::to_owned) else { continue };
                        match kind {
                            "task_run" => NodeHostEvent::TaskRun { id, root: v["root"].as_str().unwrap_or_default().into(), task:v["task"].clone() },
                            "task_start" => NodeHostEvent::TaskStart { id },
                            _ => NodeHostEvent::TaskStop { id },
                        }
                    }
                    "terminal" => {
                        let Some(id) = v["id"].as_u64().and_then(|n| u32::try_from(n).ok()).filter(|id| (1..=i32::MAX as u32).contains(id)) else { continue };
                        let Ok(action) = serde_json::from_value(v.clone()) else { continue };
                        NodeHostEvent::Terminal { root:v["root"].as_str().unwrap_or_default().into(), id, action }
                    }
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
        let host = Self { child: Some(child), starting:None, outgoing, wake, rx, decorations: Default::default() };

        let ext_payload: Vec<Value> = extensions
            .iter()
            .zip(handles)
            .map(|((id, dir, main_js), secret_handle)| {
                let manifest = std::fs::read(dir.join("package.json")).ok()
                    .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok()).unwrap_or_default();
                language_ids.extend(manifest["contributes"]["languages"].as_array().into_iter().flatten()
                    .filter_map(|l| l["id"].as_str().map(str::to_owned)));
                json!({
                    "id": id,
                    "secret_handle": secret_handle,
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
            "locale":locale,"light":light,"language_ids":language_ids,"syntax":syntax_colors,
            "extensions": ext_payload,
        }));
        Ok(host)
    }

    pub fn debug_client(&self, id: String, events: std::sync::Arc<std::sync::Mutex<Option<Receiver<crate::debugger::DapEvent>>>>, config: Value) -> anyhow::Result<crate::debugger::DapStdioClient> {
        let rx = events.lock().unwrap_or_else(|e| e.into_inner()).take().ok_or_else(|| anyhow::anyhow!("Debug adapter is already in use"))?;
        let outgoing = self.outgoing.clone();
        let wake = self.wake.clone();
        let mut client = crate::debugger::DapStdioClient::hosted(rx, move |message| {
            let mut pending = outgoing.lock().unwrap_or_else(|e| e.into_inner());
            HostRequest { message: json!({"type":"debug_message","id":id,"message":message}), snapshot:None }.enqueue(&mut pending);
            anyhow::ensure!(!matches!(wake.try_send(()), Err(mpsc::TrySendError::Disconnected(()))), "Debug adapter disconnected");
            Ok(())
        });
        client.begin_launch(config)?;
        Ok(client)
    }

    pub fn decline_debug(&self, id: &str) {
        self.send_json(json!({"type":"debug_declined","id":id}));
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

    pub fn request_file_decorations(&self, handle: u64, sequence: u64, paths: &[PathBuf]) {
        self.send_json(json!({"type":"file_decorations", "handle":handle, "sequence":sequence, "paths":paths}));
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
        self.open_document_with_options(path, language_id, text, Value::Null);
    }

    pub fn open_document_with_options(&self, path: &Path, language_id: &str, text: &str, options: Value) {
        self.restore_document(path, language_id, text, options, false);
    }

    pub fn restore_document(&self, path: &Path, language_id: &str, text: &str, options: Value, dirty: bool) {
        self.send_json(json!({
            "type": "open_document",
            "dirty": dirty,
            "editor_options": options,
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
        self.format_with_options(path, tab_size, true, format_id);
    }

    pub fn format_with_options(&self, path: &Path, tab_size: usize, insert_spaces: bool, format_id: u64) {
        self.send_json(json!({
            "type": "format_document",
            "format_id": format_id,
            "path": path.to_string_lossy(),
            "tab_size": tab_size,
            "insert_spaces": insert_spaces,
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

    pub fn save_result(&self,req:u32,ok:bool){self.send_json(json!({"type":"save_result","request_id":req,"ok":ok}));}

    pub fn drop_tree_files(&self, files: &[std::path::PathBuf], view: &str, target: Option<&str>) {
        self.send_json(json!({"type":"tree","action":"drop","view":view,"files":files,"handle":target}));
    }

    pub fn drop_tree_items(&self, source: &str, handles: &[String], view: &str, target: Option<&str>) {
        self.send_json(json!({"type":"tree","action":"drop","view":view,"source":source,"handles":handles,"handle":target}));
    }

    pub fn select_tree_items(&self, view: &str, focus: &str, handles: &[String]) {
        self.sync_tree_selection(view, Some(focus), handles);
    }

    pub fn sync_tree_selection(&self, view: &str, focus: Option<&str>, handles: &[String]) {
        self.send_json(json!({"type":"tree", "view":view, "action":"select", "handle":focus, "handles":handles}));
    }

    pub fn request_tree(&self, view:&str, action:&str, handle:Option<&str>) {
        self.send_json(json!({"type":"tree","view":view,"action":action,"handle":handle}));
    }

    pub fn set_theme(&self, theme: &theme_core::NakrothTheme) {
        self.send_json(json!({"type":"theme","light":theme.is_light,"syntax":crate::syntax::palette(theme)}));
    }

    pub fn send_tab_groups(&self, groups: Value) {
        self.send_json(json!({"type":"tab_operations", "operations":[], "groups":groups}));
    }

    pub fn send_tab_operations(&self, operations: Vec<Value>) {
        self.send_json(json!({"type":"tab_operations", "operations":operations}));
    }

    pub fn respond_tab_close(&self, request: &str, ok: bool) {
        self.send_json(json!({"type":"tab_close_response", "request_id":request, "ok":ok}));
    }

    pub fn respond_file_dialog(&self, request: &str, paths: &[PathBuf]) {
        self.send_json(json!({"type":"dialog_response", "request_id":request, "paths":paths}));
    }

    pub fn terminal_status(&self, id: u32, stage: &str, data: Value) {
        self.send_json(json!({"type":"terminal_status","id":id,"stage":stage,"data":data}));
    }

    pub fn task_status(&self, id: &str, stage: &str, pid: Option<u32>, code: Option<i32>, error: Option<&str>) {
        self.send_json(json!({"type":"task_status","id":id,"stage":stage,"pid":pid,"code":code,"error":error}));
    }

    pub fn request_workspace_trust(&self) {
        self.send_json(json!({"type":"request_workspace_trust"}));
    }

    pub fn cancel_progress(&self, handle:u64) {
        self.send_json(json!({"type":"cancel_progress","handle":handle}));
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

    pub fn process_id(&self) -> Option<u32> {
        self.child.as_ref().map(std::process::Child::id)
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
    #[cfg(windows)]
    fn host_preferences_and_encrypted_values_persist_in_a_disposable_profile() {
        let root=tempfile::tempdir().unwrap(); let ext=root.path().join("plugin"); std::fs::create_dir(&ext).unwrap();
        let main=ext.join("extension.js");
        std::fs::write(ext.join("package.json"),r#"{"publisher":"demo","name":"prefs","version":"1.0.0","main":"./extension.js","engines":{"vscode":"^1.90.0"},"contributes":{"commands":[{"command":"demo.prefs","title":"Preferences"}]}}"#).unwrap();
        std::fs::write(&main,r#"const v=require('vscode');exports.activate=ctx=>{
            ctx.subscriptions.push(v.commands.registerCommand('demo.prefs',async pass=>{
              try {
                if(pass===1){
                    await v.workspace.getConfiguration('demo').update('choice','saved',false);
                    await ctx.secrets.store('marker','synthetic-private-value');
                }
                const result=[v.workspace.getConfiguration('demo').get('choice'),(await ctx.secrets.get('marker'))==='synthetic-private-value'];
                if(pass===2){await ctx.secrets.delete('marker');result.push((await ctx.secrets.get('marker'))===undefined);}
                await v.window.showInformationMessage(result.join('|'));
              }catch(e){await v.window.showErrorMessage('fixture settings request failed');}
            }));};"#).unwrap();
        for pass in [1,2] {
            let host=NodeExtensionHost::spawn(&root.path().join("cache"),root.path(),&[("demo.prefs".into(),ext.clone(),main.clone())]).unwrap();
            host.execute_command_with_arguments("demo.prefs",&[json!(pass)]);
            loop {if let NodeHostEvent::Notification{message,..}=host.rx.recv_timeout(std::time::Duration::from_secs(8)).unwrap(){
                assert_eq!(message,if pass==1 {"saved|true"}else{"saved|true|true"});break;
            }}
            let dir=root.path().join("cache/vscode-host/extension-secrets");
            let path=std::fs::read_dir(dir).unwrap().next().unwrap().unwrap().path();
            let encrypted=std::fs::read_to_string(path).unwrap();
            assert!(!encrypted.contains("synthetic-private-value"));
        }
        assert!(!root.path().join(".vscode/settings.json").exists());
    }

    #[test]
    fn localized_manifest_keeps_command_identity() {
        let root=tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("package.nls.json"),r#"{"label":"Default"}"#).unwrap();
        std::fs::write(root.path().join("package.nls.id.json"),r#"{"label":"Buka"}"#).unwrap();
        let mut m=json!({"name":"fixture","contributes":{"commands":[{"command":"fixture.run","title":"%label%"}]}});
        crate::runtime::localize_manifest(&mut m,root.path(),"id");
        assert_eq!(m["contributes"]["commands"][0]["command"],"fixture.run");
        assert_eq!(m["contributes"]["commands"][0]["title"],"Buka");
    }

    #[test]
    fn tree_drag_preserves_typed_data_and_scopes_file_reads_on_both_hosts() {
        for upstream in [true, false] {
            let root = tempfile::tempdir().unwrap();
            let ext = root.path().join("extension");
            std::fs::create_dir(&ext).unwrap();
            let main = ext.join("extension.js");
            std::fs::write(ext.join("package.json"), r#"{"publisher":"demo","name":"trees","version":"1.0.0","main":"./extension.js","engines":{"vscode":"^1.90.0"},"contributes":{"views":{"explorer":[{"id":"demo.src","name":"Source"},{"id":"demo.dst","name":"Target"}]}}}"#).unwrap();
            std::fs::write(&main, r#"const v = require('vscode');
                exports.activate = ctx => {
                  const obj = { typed: true };
                  for (const id of ['demo.src','demo.dst']) {
                    const treeDataProvider = {getChildren:()=>id==='demo.src'?['row']:[], getTreeItem:n=>new v.TreeItem(n)};
                    const dragAndDropController = {
                      dragMimeTypes:['application/test','text/excluded'], dropMimeTypes:['application/test','files','text/uri-list'],
                      handleDrag(items,data) {
                        if (items[0] !== 'row') throw Error('Wrong drag source');
                        data.set('application/test',new v.DataTransferItem(obj));
                        data.set('text/excluded',new v.DataTransferItem('ignored'));
                      },
                      async handleDrop(target,data,token) {
                        if (target != null || token.isCancellationRequested || data.get('text/excluded')) throw Error('Invalid drop');
                        const file = data.get('files')?.asFile();
                        if (file) {
                          const bytes = await file.data();
                          const paths = await data.get('text/uri-list').asString();
                          if (file.name==='sample.txt' && Buffer.from(bytes).toString()==='fixture' && paths.includes('sample.txt')) v.window.showInformationMessage('file');
                        } else if (data.get('application/test')?.value === obj) v.window.showInformationMessage(id);
                      }
                    };
                    ctx.subscriptions.push(v.window.createTreeView(id,{treeDataProvider,dragAndDropController}));
                  }
                };"#).unwrap();
            let file = root.path().join("sample.txt");
            std::fs::write(&file, "fixture").unwrap();
            let host = NodeExtensionHost::spawn_runtime(&root.path().join("cache"), root.path(), &[("demo.trees".into(),ext,main)], upstream).unwrap();
            host.request_tree("demo.src", "open", None);
            let mut seen = std::collections::HashSet::new();
            for _ in 0..60 {
                match host.rx.recv_timeout(std::time::Duration::from_secs(8)).unwrap() {
                    NodeHostEvent::Tree {view,data,..} if view == "demo.src" && data.is_array() => {
                        let handles = [data[0]["handle"].as_str().unwrap().to_owned()];
                        host.drop_tree_items(&view, &handles, &view, None);
                        host.drop_tree_items(&view, &handles, "demo.dst", None);
                        host.drop_tree_files(std::slice::from_ref(&file), "demo.dst", None);
                    }
                    NodeHostEvent::Tree {data,..} if data["error"].is_string() => panic!("{data}"),
                    NodeHostEvent::Notification { message, .. } => {
                        seen.insert(message);
                        if seen.len() == 3 { break; }
                    }
                    _ => {}
                }
            }
            assert!(seen.contains("demo.src") && seen.contains("demo.dst") && seen.contains("file"), "upstream={upstream}, seen={seen:?}");
        }
    }

    #[test]
    fn tree_items_expand_and_run_on_both_hosts() {
        for upstream in [true,false] {
            let root=tempfile::tempdir().unwrap(); let ext=root.path().join("plugin"); std::fs::create_dir(&ext).unwrap();
            let main=ext.join("extension.js");
            std::fs::write(ext.join("package.json"),r#"{"publisher":"demo","name":"list","version":"1.0.0","main":"./extension.js","engines":{"vscode":"^1.90.0"},"contributes":{"views":{"explorer":[{"id":"demo.list","name":"List"}]}}}"#).unwrap();
            std::fs::write(&main,r#"const v=require('vscode');exports.activate=ctx=>{
              ctx.subscriptions.push(v.commands.registerCommand('demo.pick',n=>v.window.showInformationMessage('picked '+n)),
              v.window.registerTreeDataProvider('demo.list',{getChildren:n=>[n?'leaf':'root'],getTreeItem:n=>{
                const item=new v.TreeItem(n,n==='root'?1:0);item.id=n;
                if(n!=='root')item.command={command:'demo.pick',arguments:[42],title:'Pick'};return item;
              }}));};"#).unwrap();
            let host=NodeExtensionHost::spawn_runtime(&root.path().join("cache"),root.path(),&[("demo.list".into(),ext,main)],upstream).unwrap();
            host.request_tree("demo.list","open",None);
            let mut passed=false;
            for _ in 0..50 {match host.rx.recv_timeout(std::time::Duration::from_secs(8)).unwrap(){
                NodeHostEvent::Tree{view,parent,data} if data.is_array()=>{
                    let row=&data[0]; let handle=row["handle"].as_str().unwrap();
                    if parent.is_none() {host.request_tree(&view,"expand",Some(handle));}
                    else {host.execute_command_with_arguments(row["command"]["id"].as_str().unwrap(),row["command"]["arguments"].as_array().unwrap());}
                }
                NodeHostEvent::Notification{message,..}=>{assert_eq!(message,"picked 42");passed=true;break;}
                NodeHostEvent::Tree{data,..} if data["error"].is_string()=>panic!("{data}"),
                _=>{}
            }}assert!(passed);
        }
    }

    #[test]
    fn file_decorations_register_provide_invalidate_and_dispose_on_both_hosts() {
        for upstream in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let ext = root.path().join("plugin");
            std::fs::create_dir(&ext).unwrap();
            let main = ext.join("extension.js");
            std::fs::write(ext.join("package.json"), r#"{"publisher":"demo","name":"badges","version":"1.0.0","main":"./extension.js","engines":{"vscode":"^1.95.0"},"contributes":{"commands":[{"command":"demo.fire","title":"Fire"},{"command":"demo.dispose","title":"Dispose"}]}}"#).unwrap();
            let target = root.path().join("a.txt").to_string_lossy().replace('\\', "/");
            let script = r#"const v = require('vscode');
exports.activate = ctx => {
    const emitter = new v.EventEmitter();
    const provider = {
        onDidChangeFileDecorations: emitter.event,
        provideFileDecoration(uri) {
            const name = uri.fsPath.split(/[\\/]/).pop();
            if (name === 'a.txt') return new v.FileDecoration('A', 'Tip A', new v.ThemeColor('gitDecoration.addedResourceForeground'));
            if (name === 'b.txt') { const d = new v.FileDecoration(); d.propagate = true; d.tooltip = 'Prop'; return d; }
            return undefined;
        }
    };
    const registration = v.window.registerFileDecorationProvider(provider);
    ctx.subscriptions.push(registration,
        v.commands.registerCommand('demo.fire', () => {}),
        v.commands.registerCommand('demo.change', () => emitter.fire([v.Uri.file(__TARGET__)])),
        v.commands.registerCommand('demo.dispose', () => registration.dispose()));
};"#.replace("__TARGET__", &serde_json::to_string(&target).unwrap());
            std::fs::write(&main, script).unwrap();
            let host = NodeExtensionHost::spawn_runtime(&root.path().join("cache"), root.path(),
                &[("demo.badges".into(), ext, main)], upstream).unwrap();
            host.execute_command("demo.fire");
            let handle = loop {
                match host.rx.recv_timeout(std::time::Duration::from_secs(8)).unwrap() {
                    NodeHostEvent::FileDecoration { handle, action, .. } if action == "register" => break handle,
                    _ => {}
                }
            };
            let paths = vec![root.path().join("a.txt"), root.path().join("b.txt"), root.path().join("c.txt")];
            host.request_file_decorations(handle, 7, &paths);
            let data = loop {
                match host.rx.recv_timeout(std::time::Duration::from_secs(8)).unwrap() {
                    NodeHostEvent::FileDecoration { handle: h, action, sequence, data }
                        if h == handle && action == "result" && sequence == 7 => break data,
                    _ => {}
                }
            };
            assert!(!data["0"][0].as_bool().unwrap_or(false), "upstream={upstream} {data}");
            assert_eq!(data["0"][1], "Tip A", "upstream={upstream} {data}");
            assert_eq!(data["0"][2], "A", "upstream={upstream} {data}");
            assert_eq!(data["0"][3]["id"], "gitDecoration.addedResourceForeground", "upstream={upstream} {data}");
            assert_eq!(data["1"][0], true, "upstream={upstream} {data}");
            assert_eq!(data["1"][1], "Prop", "upstream={upstream} {data}");
            assert!(data.get("2").is_none(), "upstream={upstream} {data}");
            host.execute_command("demo.change");
            let invalidated = loop {
                match host.rx.recv_timeout(std::time::Duration::from_secs(8)).unwrap() {
                    NodeHostEvent::FileDecoration { handle: h, action, data, .. } if h == handle && action == "invalidate" => break data,
                    _ => {}
                }
            };
            assert_eq!(invalidated.as_array().map(Vec::len), Some(1), "upstream={upstream} {invalidated}");
            assert!(invalidated[0].as_str().unwrap().ends_with("a.txt"), "upstream={upstream} {invalidated}");
            host.execute_command("demo.dispose");
            loop {
                match host.rx.recv_timeout(std::time::Duration::from_secs(8)).unwrap() {
                    NodeHostEvent::FileDecoration { handle: h, action, .. } if h == handle && action == "remove" => break,
                    _ => {}
                }
            }
        }
    }

    #[test]
    fn builtin_intl_peek_adds_a_translation_through_the_upstream_host() {
        let root = tempfile::tempdir().unwrap();
        let workspace = root.path().join("workspace");
        let locales = workspace.join("locales");
        std::fs::create_dir_all(&locales).unwrap();
        std::fs::write(locales.join("en.json"), "{\n  \"greeting\": {\n    \"title\": \"Hello\",\n    \"subtitle\": \"Subtitle\"\n  }\n}\n").unwrap();
        std::fs::write(locales.join("id.json"), "{\n  \"greeting\": {\n    \"title\": \"Halo\"\n  }\n}\n").unwrap();
        let source = workspace.join("src");
        std::fs::create_dir_all(&source).unwrap();
        let file = source.join("app.ts");
        let text = "import { useTranslation } from 'react-i18next';\nexport function App() {\n  const { t } = useTranslation();\n  return t('greeting.subtitle');\n}\n";
        std::fs::write(&file, text).unwrap();
        let extension = crate::builtin_root().unwrap().join("intl-peek");
        let main = extension.join("extension.js");
        let host = NodeExtensionHost::spawn_runtime(
            &root.path().join("cache"),
            &workspace,
            &[("nkr.intl-peek".into(), extension, main)],
            true,
        ).unwrap();
        host.notify_open_document(&file, "typescriptreact", text);
        loop {
            match host.rx.recv_timeout(std::time::Duration::from_secs(12)).unwrap() {
                NodeHostEvent::ContextKey { key, value } if key == "intl-peek.hasLocales" && value == Value::Bool(true) => break,
                NodeHostEvent::Notification { message, .. } => panic!("intl-peek notification: {message}"),
                NodeHostEvent::Activated { id, ok: false, error, .. } => panic!("intl-peek activation failed for {id}: {error:?}"),
                NodeHostEvent::Log { level, message } if level == "error" => panic!("intl-peek error: {message}"),
                _ => {}
            }
        }
        host.execute_command_with_arguments(
            "intl-peek.addTranslation",
            &[json!({"key": "greeting.subtitle", "locale": "id"})],
        );
        let mut applied = false;
        loop {
            match host.rx.recv_timeout(std::time::Duration::from_secs(12)).unwrap() {
                NodeHostEvent::WorkspaceEdits { edits, request_id } => {
                    let ok = edits.len() == 1
                        && edits[0].path.replace('\\', "/").ends_with("locales/id.json")
                        && edits[0].new_text.contains("\"subtitle\": \"Subtitle\"");
                    host.edits_applied(request_id, ok);
                    applied |= ok;
                    if applied { break; }
                }
                NodeHostEvent::Notification { message, .. } => panic!("intl-peek notification: {message}"),
                NodeHostEvent::Activated { id, ok: false, error, .. } => panic!("intl-peek activation failed for {id}: {error:?}"),
                NodeHostEvent::Log { level, message } if level == "error" => panic!("intl-peek error: {message}"),
                _ => {}
            }
        }
        drop(host);
        assert!(applied);
    }

    #[cfg(windows)]
    #[test]
    fn authentication_restart_restores_only_encrypted_provider_secrets() {
        for upstream in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let ext = root.path().join("plugin");
            std::fs::create_dir(&ext).unwrap();
            let main = ext.join("extension.js");
            std::fs::write(ext.join("package.json"), r#"{"publisher":"demo","name":"restore","version":"1.0.0","main":"./extension.js","engines":{"vscode":"^1.95.0"},"contributes":{"commands":[{"command":"demo.restore","title":"Restore"}],"authentication":[{"id":"fixture","label":"Fixture"}]}}"#).unwrap();
            std::fs::write(&main, r#"const v = require('vscode');
exports.activate = ctx => {
    const emitter = new v.EventEmitter();
    const provider = {
        onDidChangeSessions: emitter.event,
        getSessions: async () => JSON.parse(await ctx.secrets.get('sessions') || '[]'),
        createSession: async scopes => {
            const session = {id:'saved',account:{id:'one',label:'One'},scopes,accessToken:'{{SECRET_jm2dk1zf}}'};
            await ctx.secrets.store('sessions', JSON.stringify([session]));
            return session;
        },
        removeSession: async () => ctx.secrets.delete('sessions')
    };
    ctx.subscriptions.push(v.authentication.registerAuthenticationProvider('fixture','Fixture',provider),
        v.commands.registerCommand('demo.restore', async pass => {
            const silent = await v.authentication.getSession('fixture',['read'],{silent:true});
            const session = await v.authentication.getSession('fixture',['read'],{createIfNone:pass === 1});
            if (pass === 2) await provider.removeSession();
            await v.window.showInformationMessage([!!silent,session?.accessToken === '{{SECRET_jm2dk1zf}}'].join('|'));
        }));
};"#).unwrap();
            let cache = root.path().join("cache");
            let legacy = cache.join("vscode-host/secrets.json");
            std::fs::create_dir_all(legacy.parent().unwrap()).unwrap();
            std::fs::write(&legacy, "{}").unwrap();
            for pass in 1..=3 {
                let host = NodeExtensionHost::spawn_runtime(&cache, root.path(),
                    &[("demo.restore".into(), ext.clone(), main.clone())], upstream).unwrap();
                host.execute_command_with_arguments("demo.restore", &[json!(pass)]);
                let mut prompted = false;
                loop {
                    match host.rx.recv_timeout(std::time::Duration::from_secs(8)).unwrap() {
                        NodeHostEvent::QuickPickRequest { request_id, .. } => {
                            assert!(!prompted);
                            prompted = true;
                            host.respond_quick_pick(&request_id, Some(1));
                        }
                        NodeHostEvent::Notification { message, .. } => {
                            assert!(prompted);
                            assert_eq!(message, if pass == 3 { "false|false" } else { "false|true" });
                            break;
                        }
                        _ => {}
                    }
                }
                let dir = cache.join("vscode-host/extension-secrets");
                let path = std::fs::read_dir(dir).unwrap().next().unwrap().unwrap().path();
                let encrypted = std::fs::read_to_string(path).unwrap();
                assert!(!encrypted.contains("{{SECRET_jm2dk1zf}}"));
                assert_eq!(serde_json::from_str::<Value>(&encrypted).unwrap()["version"], 2);
                assert_eq!(std::fs::read_to_string(&legacy).unwrap(), "{}");
            }
        }
    }

    #[test]
    fn authentication_grants_follow_the_selected_session_on_both_hosts() {
        for upstream in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let ext = root.path().join("plugin");
            std::fs::create_dir(&ext).unwrap();
            let main = ext.join("extension.js");
            std::fs::write(ext.join("package.json"), r#"{"publisher":"demo","name":"sessions","version":"1.0.0","main":"./extension.js","engines":{"vscode":"^1.95.0"},"contributes":{"commands":[{"command":"demo.sessions","title":"Sessions"}],"authentication":[{"id":"fixture","label":"Fixture"}]}}"#).unwrap();
            std::fs::write(&main, r#"const v = require('vscode');
exports.activate = ctx => {
    const emitter = new v.EventEmitter();
    const scopes = ['read','write'];
    const session = id => ({id, account:{id,label:id}, scopes, accessToken:'synthetic-session-token'});
    let sessions = [session('one'), session('two'),
        {...session('invalid'), scopes:['read']}, {...session('invalid'), scopes:[...scopes,'admin']},
        {...session('invalid'), accessToken:' '}, {...session('invalid'), scopes:[...scopes,42]}];
    let created = 0;
    const provider = {
        onDidChangeSessions: emitter.event,
        getSessions: async () => sessions,
        createSession: async () => { created++; sessions = [session('new')]; return sessions[0]; },
        removeSession: async id => {
            const removed = sessions.filter(s => s.id === id);
            sessions = sessions.filter(s => s.id !== id);
            emitter.fire({added:[],changed:[],removed});
        }
    };
    const register = () => v.authentication.registerAuthenticationProvider('fixture','Fixture',provider,{supportsMultipleAccounts:true});
    const registration = register();
    ctx.subscriptions.push(registration, v.commands.registerCommand('demo.sessions', async () => {
        const ask = async (opts, permissions = scopes) => (await v.authentication.getSession('fixture', permissions, opts))?.id || '-';
        const silent = {silent:true};
        const result = [await ask(silent), await ask({createIfNone:true}), await ask(silent,['write','read']),
            await ask({...silent,account:{id:'one',label:'one'}}), await ask(silent,['read','admin']),
            await ask({clearSessionPreference:true}), await ask(silent), await ask({forceNewSession:true}),created];
        await provider.removeSession('new');
        sessions = [session('new')];
        result.push(await ask(silent), await ask({}), await ask(silent));
        registration.dispose();
        ctx.subscriptions.push(register());
        result.push(await ask(silent));
        await v.window.showInformationMessage(result.join('|'));
    }));
};"#).unwrap();
            let host = NodeExtensionHost::spawn_runtime(&root.path().join("cache"), root.path(),
                &[("demo.sessions".into(), ext, main)], upstream).unwrap();
            host.execute_command("demo.sessions");
            let mut picks = [Some(1), Some(2), Some(1), None, Some(1), Some(1)].into_iter();
            loop {
                match host.rx.recv_timeout(std::time::Duration::from_secs(8)).unwrap() {
                    NodeHostEvent::QuickPickRequest { request_id, items, .. } => {
                        assert!(!items.iter().any(|item| item.label == "invalid"));
                        host.respond_quick_pick(&request_id, picks.next().expect("unexpected prompt"));
                    }
                    NodeHostEvent::Notification { message, .. } => {
                        assert_eq!(message, "-|two|two|-|-|-|-|new|1|-|new|new|-", "upstream={upstream}");
                        assert_eq!(picks.len(), 0);
                        break;
                    }
                    _ => {}
                }
            }
        }
    }

    #[test]
    fn provider_requires_consent_and_actions_return_the_selected_handle() {
        let root=tempfile::tempdir().unwrap(); let ext=root.path().join("plugin"); std::fs::create_dir(&ext).unwrap();
        let main=ext.join("extension.js");
        std::fs::write(ext.join("package.json"),r#"{"publisher":"demo","name":"auth","version":"1.0.0","main":"./extension.js","engines":{"vscode":"^1.90.0"},"contributes":{"commands":[{"command":"demo.try","title":"Try"}],"authentication":[{"id":"fixture","label":"Fixture"}]}}"#).unwrap();
        std::fs::write(&main,r#"const v=require('vscode');exports.activate=ctx=>{
            const emitter=new v.EventEmitter();let count=0;
            ctx.subscriptions.push(v.authentication.registerAuthenticationProvider('fixture','Fixture',{
                onDidChangeSessions:emitter.event,getSessions:async()=>[],removeSession:async()=>{},
                createSession:async scopes=>{count++;return {id:'1',scopes,account:{label:'Sample',id:'sample'},accessToken:'fixture'}}
            }),v.commands.registerCommand('demo.try',async()=>{
                const ask=()=>v.authentication.getSession('fixture',['sample'],{createIfNone:true});
                const denied=await ask(); const accepted=await ask();
                const choice=await v.window.showInformationMessage('Select','First','Second');
                await v.window.showInformationMessage([!!denied,!!accepted,count,choice].join('|'));
            }));};"#).unwrap();
        let host=NodeExtensionHost::spawn(&root.path().join("cache"),root.path(),&[("demo.auth".into(),ext,main)]).unwrap();
        host.execute_command("demo.try");let mut prompts=0;
        for _ in 0..60 {match host.rx.recv_timeout(std::time::Duration::from_secs(8)).unwrap(){
            NodeHostEvent::QuickPickRequest{request_id,..}=>{host.respond_quick_pick(&request_id,Some(if prompts==0 {0}else{1}));prompts+=1;}
            NodeHostEvent::Notification{message,..}=>{assert_eq!(message,"false|true|1|Second");assert_eq!(prompts,3);return;}
            NodeHostEvent::Log{level,message} if level=="error"=>eprintln!("{message}"),
            _=>{}
        }}panic!("no response");
    }

    #[test]
    fn split_groups_and_restored_buffer_reach_both_hosts() {
        for upstream in [true, false] {
            let root = tempfile::tempdir().unwrap();
            let ext = root.path().join("plugin");
            std::fs::create_dir(&ext).unwrap();
            let main = ext.join("extension.js");
            std::fs::write(ext.join("package.json"), r#"{"name":"split","publisher":"sample","version":"1.0.0","main":"./extension.js","engines":{"vscode":"^1.95.0"},"contributes":{"commands":[{"command":"sample.split","title":"Split"}]}}"#).unwrap();
            std::fs::write(&main, r#"const v = require('vscode');
                exports.activate = ctx => ctx.subscriptions.push(v.commands.registerCommand('sample.split', async () => {
                    const g = v.window.tabGroups, d = v.window.activeTextEditor.document;
                    const summary = g.all.map(x => `${x.viewColumn}-${x.activeTab?.label}`).join(',');
                    await v.window.showInformationMessage(`${summary}|${g.activeTabGroup.viewColumn}|${d.isDirty}|${d.lineCount}|${d.lineAt(0).text.length}|${d.lineAt(1).text.length}`);
                    if (g.all.length === 2) await g.close(g.all[1]);
                }));"#).unwrap();
            let host = NodeExtensionHost::spawn_runtime(&root.path().join("cache"), root.path(), &[("sample.split".into(),ext,main)], upstream).unwrap();
            let path = root.path().join("fixture.rs");
            host.send_json(json!({"type":"open_document","path":path,"language_id":"rust","text":"a\r\n🙂\r\nz","dirty":true,"saved_text":"a"}));
            let groups: Vec<_> = ["left", "right"].iter().enumerate().map(|(id, label)| json!({
                "groupId":id,"isActive":id == 1,"viewColumn":id,
                "tabs":[{"id":label,"label":label,"isActive":true,"isDirty":id == 1,"isPinned":false,"isPreview":false,"input":{"kind":0}}]
            })).collect();
            host.send_json(json!({"type":"tab_operations","groups":groups,"operations":[]}));
            host.execute_command_with_arguments("sample.split", &[]);
            let mut observed = false;
            let mut requested_close = false;
            for _ in 0..50 {
                match host.rx.recv_timeout(std::time::Duration::from_secs(8)).unwrap() {
                    NodeHostEvent::Notification { message, .. } => {
                        assert_eq!(message,"1-left,2-right|2|true|3|1|2", "upstream={upstream}");
                        observed = true;
                    }
                    NodeHostEvent::CloseTabs { request, group, ids } => {
                        assert!(group && observed);
                        assert_eq!(ids, json!([1]));
                        host.respond_tab_close(&request, false);
                        requested_close = true;
                        break;
                    }
                    _ => continue,
                }
            }
            assert!(observed && requested_close);
        }
    }

    #[test]
    fn editor_options_only_override_requested_fields_on_both_hosts() {
        for upstream in [true, false] {
            let root = tempfile::tempdir().unwrap();
            let ext = root.path().join("plugin");
            std::fs::create_dir(&ext).unwrap();
            let main = ext.join("extension.js");
            std::fs::write(ext.join("package.json"), r#"{"name":"options","publisher":"sample","version":"1.0.0","main":"./extension.js","engines":{"vscode":"^1.95.0"},"contributes":{"commands":[{"command":"sample.options","title":"Options"}]}}"#).unwrap();
            std::fs::write(&main, r#"const v = require('vscode');
                exports.activate = ctx => ctx.subscriptions.push(v.commands.registerCommand('sample.options', () => {
                    const e = v.window.activeTextEditor;
                    e.options = {indentSize:2};
                    e.options = {tabSize:6,insertSpaces:true};
                    e.options = {tabSize:'auto',insertSpaces:'auto',indentSize:'tabSize'};
                }));"#).unwrap();
            let host = NodeExtensionHost::spawn_runtime(&root.path().join("cache"), root.path(), &[("sample.options".into(),ext,main)], upstream).unwrap();
            let path = root.path().join("fixture.rs");
            host.open_document_with_options(&path, "rust", "    abc", json!({"tabSize":8,"indentSize":8,"originalIndentSize":"tabSize","insertSpaces":false,"lineNumbers":1,"cursorStyle":1}));
            host.execute_command_with_arguments("sample.options", &[]);
            let mut events = Vec::new();
            for _ in 0..50 {
                if let NodeHostEvent::EditorOptions { path: actual, options } = host.rx.recv_timeout(std::time::Duration::from_secs(8)).unwrap() {
                    assert_eq!(actual, path);
                    events.push(options);
                    if events.len() == 3 { break; }
                }
            }
            assert_eq!(events, vec![json!({"originalIndentSize":2}), json!({"originalIndentSize":2,"tabSize":6,"insertSpaces":true}), json!({})], "upstream={upstream}");
        }
    }

    #[test]
    fn status_item_round_trips_command_arguments_and_visibility_on_both_hosts() {
        for upstream in [true, false] {
            let root = tempfile::tempdir().unwrap();
            let ext = root.path().join("plugin");
            std::fs::create_dir(&ext).unwrap();
            let main = ext.join("extension.js");
            std::fs::write(ext.join("package.json"), r#"{"name":"button","publisher":"sample","version":"1.0.0","main":"./extension.js","engines":{"vscode":"^1.95.0"},"contributes":{"commands":[{"command":"sample.start","title":"Start"}]}}"#).unwrap();
            std::fs::write(&main, r#"const v = require('vscode');
                exports.activate = ctx => {
                    const item = v.window.createStatusBarItem('sample.button', 1, 7);
                    ctx.subscriptions.push(item, v.commands.registerCommand('sample.start', n => {
                        item.text = 'Open ' + n;
                        item.tooltip = 'Open fixture';
                        item.command = {command:'sample.action',title:'Run',arguments:[n+1]};
                        item.show();
                    }), v.commands.registerCommand('sample.action', n => {
                        item.hide();
                        return v.window.showInformationMessage('received ' + n);
                    }));
                };"#).unwrap();
            let host = NodeExtensionHost::spawn_runtime(&root.path().join("cache"),root.path(),&[("sample.button".into(),ext,main)],upstream).unwrap();
            host.execute_command_with_arguments("sample.start", &[json!(41)]);
            let (mut hidden, mut called) = (false,false);
            for _ in 0..60 {
                match host.rx.recv_timeout(std::time::Duration::from_secs(8)).unwrap() {
                    NodeHostEvent::StatusBar {text, command, args, tooltip, id, ..} if !text.is_empty() => {
                        assert_eq!(text, "Open 41");
                        assert_eq!(tooltip, "Open fixture");
                        assert!(!command.is_empty() && command != id);
                        host.execute_command_with_arguments(&command,&args);
                    }
                    NodeHostEvent::StatusBar {..} => hidden=true,
                    NodeHostEvent::Notification {message,..} => {assert_eq!(message,"received 42");called=true;}
                    NodeHostEvent::Log {level,message} if level=="error" => eprintln!("{message}"),
                    _=>{}
                }
                if called && hidden {break;}
            }
            assert!(called && hidden, "upstream={upstream}");
        }
    }

    #[test]
    fn nk02_extension_view_receives_token_and_visibility_on_both_hosts() {
        for upstream in [true, false] {
            let root = tempfile::tempdir().unwrap();
            let ext = root.path().join("fixture");
            std::fs::create_dir(&ext).unwrap();
            let main = ext.join("extension.js");
            std::fs::write(ext.join("package.json"), r#"{
                "name":"view","publisher":"test","version":"1.0.0","main":"./extension.js",
                "engines":{"vscode":"^1.95.0"},"contributes":{"views":{"explorer":[
                    {"id":"test.view","type":"webview","name":"Fixture"}]}}
            }"#).unwrap();
            std::fs::write(&main, r#"const v = require('vscode');
                exports.activate = ctx => ctx.subscriptions.push(v.window.registerWebviewViewProvider('test.view', {
                    resolveWebviewView(view, context, token) {
                        if (token.isCancellationRequested) return;
                        view.onDidChangeVisibility(() => view.webview.postMessage({visible:view.visible}));
                        view.webview.html = '<main>fixture</main>';
                    }
                }));"#).unwrap();
            let host = NodeExtensionHost::spawn_runtime(&root.path().join("cache"), root.path(),
                &[("test.view".into(), ext, main)], upstream).unwrap();
            host.open_webview_view("test.view", "Fixture");
            let mut states = Vec::new();
            for _ in 0..64 {
                match host.rx.recv_timeout(std::time::Duration::from_secs(8)).unwrap() {
                    NodeHostEvent::WebviewHtml { panel_id, html, .. } => {
                        assert_eq!(html, "<main>fixture</main>");
                        for visible in [false, false, true] { host.webview_visibility(&panel_id, visible); }
                    }
                    NodeHostEvent::WebviewPostMessage { payload, .. } => {
                        states.push(payload["visible"].as_bool().unwrap());
                        if states.len() == 2 { break; }
                    }
                    NodeHostEvent::Activated { ok: false, error, .. } => panic!("{error:?}"),
                    _ => {}
                }
            }
            assert_eq!(states, [false, true], "upstream={upstream}");
        }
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
    panel.webview.onDidReceiveMessage(m => panel.webview.postMessage({answer:m.value+1, got:m.bytes.constructor.name+':'+[...m.bytes], parts:[new Uint16Array([7,258]).subarray(1), new Uint8Array([1,2]).buffer]}));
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
                NodeHostEvent::WebviewHtml {panel_id,..} => host.post_webview_message(&panel_id,json!({"value":41,"bytes":{"$$nakroth_buffer$$":"AP8=","type":2}})),
                NodeHostEvent::WebviewPostMessage {payload,..} => {assert!(opened);assert_eq!(payload["answer"],42);
                    assert_eq!(payload["got"],"Uint8Array:0,255");
                    assert_eq!(payload["parts"],json!([{"$$nakroth_buffer$$":"AgE=","type":5},{"$$nakroth_buffer$$":"AQI=","type":0}]));drop(host);let _=std::fs::remove_dir_all(root);return;}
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
                NodeHostEvent::WorkspaceEdits { edits, request_id } => {
                    host.edits_applied(request_id, false);
                    break edits;
                }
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
