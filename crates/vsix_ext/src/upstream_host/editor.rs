// Adapted for Nakroth from rokartur/rscode ca46d3a, native/crates/app/src/host_sync.rs.
// Apache-2.0. See third-party/rscode for copyright and license notices.
use super::*;
use crate::node_host::{
    HostCodeAction, HostCompletionItem, HostDiagnostic, HostDocumentSymbol, HostTextEdit,
};

#[derive(Default)]
pub(super) struct Editors {
    docs: HashMap<String, Document>,
    diagnostics: HashMap<String, HashMap<String, Vec<HostDiagnostic>>>,
    action_lists: HashMap<u64, u64>,
    completion_cache: HashMap<u64, (String, usize, usize, Vec<HostCompletionItem>)>,
    providers: std::collections::BTreeMap<u64, (String, Value)>,
    pending: HashMap<u32, (u64, Value)>,
    activating: HashMap<u32, String>,
    deferred: HashMap<String, Vec<Value>>,
    active_languages: std::collections::HashSet<String>,
}

struct Document {
    id: String,
    version: u64,
    visible: bool,
    language: String,
    end: (usize, usize),
    units: usize,
}

fn text_extent(text: &str) -> ((usize, usize), usize) {
    let mut row = 1;
    let mut column = 1;
    let mut units = 0;
    for c in text.chars() {
        if c == '\n' {
            row += 1;
            column = 1;
        } else {
            column += c.len_utf16();
        }
        units += c.len_utf16();
    }
    ((row, column), units)
}

fn selection(a: u64, b: u64, c: u64, d: u64) -> Value {
    json!({"selectionStartLineNumber":a+1,"selectionStartColumn":b+1,"positionLineNumber":c+1,"positionColumn":d+1})
}

fn as_text(v: &Value) -> String {
    v.as_str()
        .or_else(|| v["value"].as_str())
        .unwrap_or_default()
        .to_owned()
}
fn position(v: &Value) -> usize {
    v.as_u64().unwrap_or(1).saturating_sub(1) as usize
}
fn to_edit(path: &str, edit: &Value) -> Option<HostTextEdit> {
    let range = edit.get("range")?;
    Some(HostTextEdit {
        path: path.into(),
        snippet_selection: None,
        start_line: position(&range["startLineNumber"]),
        start_char: position(&range["startColumn"]),
        end_line: position(&range["endLineNumber"]),
        end_char: position(&range["endColumn"]),
        new_text: edit["text"].as_str().unwrap_or_default().to_owned(),
    })
}

pub(super) fn file_path(value: &Value) -> Option<String> {
    if value["scheme"] != "file" || value["authority"].as_str().is_some_and(|a| !a.is_empty()) {
        return None;
    }
    let path = value["path"].as_str()?;
    if cfg!(windows) {
        Some(path.trim_start_matches('/').replace('/', "\\"))
    } else {
        Some(path.to_owned())
    }
}

impl Editors {
    pub(super) fn prepare_edits(&self, method: &str, args: &[Value]) -> Option<Vec<HostTextEdit>> {
        let first = args.first()?;
        if matches!(method, "$tryApplyEdits" | "$tryInsertSnippet") {
            let version = args.get(1)?.as_u64()?;
            let (path, _) = self
                .docs
                .iter()
                .find(|(_, d)| first == &d.id && version == d.version)?;
            if method == "$tryInsertSnippet" {
                let snippet = crate::snippet::for_file(args.get(2)?.as_str()?, path);
                let to_byte = |index| {
                    snippet
                        .text
                        .char_indices()
                        .nth(index)
                        .map_or(snippet.text.len(), |(i, _)| i)
                };
                let selection = [
                    to_byte(snippet.selection.start),
                    to_byte(snippet.selection.end),
                ];
                return args
                    .get(3)?
                    .as_array()?
                    .iter()
                    .map(|range| {
                        let mut edit = to_edit(path, &json!({"range":range,"text":snippet.text}))?;
                        edit.snippet_selection = Some(selection);
                        Some(edit)
                    })
                    .collect();
            }
            return args
                .get(2)?
                .as_array()?
                .iter()
                .map(|edit| to_edit(path, edit))
                .collect();
        }
        let changes = first["edits"].as_array()?;
        if changes.is_empty() {
            return None;
        }
        changes
            .iter()
            .map(|change| {
                if change["metadata"]["needsConfirmation"] == true {
                    return None;
                }
                let path = file_path(&change["resource"])?;
                let (original, doc) = self.docs.iter().find(|(p, _)| {
                    *p == &path || (cfg!(windows) && p.eq_ignore_ascii_case(&path))
                })?;
                if change["versionId"]
                    .as_u64()
                    .is_some_and(|v| v != doc.version)
                {
                    return None;
                }
                to_edit(original, change.get("textEdit")?)
            })
            .collect()
    }
}

impl Session {
    pub(super) fn document_request(&mut self, method: &str, resource: &Value) -> Result<Reply> {
        let requested = file_path(resource)
            .ok_or_else(|| anyhow!("Only local file documents are supported"))?;
        let path = self
            .editor
            .docs
            .keys()
            .find(|p| **p == requested || (cfg!(windows) && p.eq_ignore_ascii_case(&requested)))
            .cloned()
            .unwrap_or(requested);
        if !self.editor.docs.contains_key(&path) {
            let text = self.files.read_document(resource)?;
            let ext = Path::new(&path)
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or_default();
            let runtime = crate::runtime::VsixLanguageRuntime::default();
            let lang = runtime.language_for_ext(ext).unwrap_or(ext);
            self.editor_message(json!({"type":"open_document","path":path,"text":text,"language_id":lang,"background":true}))?;
        }
        if method == "$tryOpenDocument" {
            return Ok(Reply::Json(uri(Path::new(&path))));
        }
        self.show_editor(&path)?;
        self.emit(Event::OpenFile { path: path.clone() });
        Ok(Reply::Json(json!(self.editor.docs[&path].id)))
    }

    fn show_editor(&mut self, path: &str) -> Result<()> {
        let Some(doc) = self.editor.docs.get_mut(path) else {
            return Ok(());
        };
        let mut delta = json!({"newActiveEditor":doc.id});
        if !doc.visible {
            doc.visible = true;
            delta["addedEditors"] = json!([{"id":doc.id,"documentUri":uri(Path::new(path)),"options":{"tabSize":4,"indentSize":4,"originalIndentSize":"tabSize","insertSpaces":true,"cursorStyle":1,"lineNumbers":1},
                "selections":[selection(0,0,0,0)],"visibleRanges":[{"startLineNumber":1,"startColumn":1,"endLineNumber":doc.end.0,"endColumn":doc.end.1}],"editorPosition":0}]);
        }
        self.request(
            "ExtHostDocumentsAndEditors",
            "$acceptDocumentsAndEditorsDelta",
            vec![delta],
        )?;
        Ok(())
    }

    pub(super) fn editor_message(&mut self, msg: Value) -> Result<()> {
        let path = msg["path"].as_str().unwrap_or_default();
        let resource = uri(Path::new(path));
        let language = msg["language_id"].as_str().unwrap_or("plaintext");
        let text = msg["text"].as_str().unwrap_or_default();
        match msg["type"].as_str().unwrap_or_default() {
            "open_document" | "change_document" if !self.editor.docs.contains_key(path) => {
                let (end, units) = text_extent(text);
                let id = format!(
                    "vs.editor.ICodeEditor:{},$model{}",
                    self.sequence, self.sequence
                );
                let delta = json!({"addedDocuments":[{"uri":resource,"versionId":1,"lines":text.split('\n').collect::<Vec<_>>(),"EOL":"\n",
                    "languageId":language,"isDirty":false,"isReadonly":false,"encoding":"utf8"}]});
                self.request(
                    "ExtHostDocumentsAndEditors",
                    "$acceptDocumentsAndEditorsDelta",
                    vec![delta],
                )?;
                self.editor.docs.insert(
                    path.into(),
                    Document {
                        id,
                        version: 1,
                        visible: false,
                        language: language.into(),
                        end,
                        units,
                    },
                );
                if msg["background"] != true {
                    self.show_editor(path)?;
                }
                if self.editor.active_languages.insert(language.into()) {
                    self.request(
                        "ExtHostExtensionService",
                        "$activateByEvent",
                        vec![json!("onLanguage"), json!(0)],
                    )?;
                    let req = self.request(
                        "ExtHostExtensionService",
                        "$activateByEvent",
                        vec![json!(format!("onLanguage:{language}")), json!(0)],
                    )?;
                    self.editor.activating.insert(req, language.into());
                    self.editor.deferred.insert(language.into(), Vec::new());
                }
            }
            "change_document" | "open_document" => {
                if msg["type"] == "open_document" {
                    self.show_editor(path)?;
                }
                let Some(doc) = self.editor.docs.get_mut(path) else {
                    return Ok(());
                };
                doc.version += 1;
                let event = json!({"changes":[{"range":{"startLineNumber":1,"startColumn":1,"endLineNumber":doc.end.0,"endColumn":doc.end.1},"rangeOffset":0,"rangeLength":doc.units,"text":text}],
                    "eol":"\n","versionId":doc.version,"isUndoing":false,"isRedoing":false,"isFlush":false,"isEolChange":false});
                (doc.end, doc.units) = text_extent(text);
                self.request(
                    "ExtHostDocuments",
                    "$acceptModelChanged",
                    vec![resource, event, json!(true)],
                )?;
            }
            "focus_document" => {
                let id = self.editor.docs.get(path).map(|d| d.id.clone());
                self.request(
                    "ExtHostDocumentsAndEditors",
                    "$acceptDocumentsAndEditorsDelta",
                    vec![json!({"newActiveEditor":id})],
                )?;
                if let Some(id) = id {
                    let selections: Vec<_> = msg["selections"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|s| {
                            selection(
                                s[0].as_u64().unwrap_or(0),
                                s[1].as_u64().unwrap_or(0),
                                s[2].as_u64().unwrap_or(0),
                                s[3].as_u64().unwrap_or(0),
                            )
                        })
                        .collect();
                    if !selections.is_empty() {
                        self.request("ExtHostEditors","$acceptEditorPropertiesChanged",vec![json!(id),json!({"options":null,"selections":{"selections":selections,"source":"keyboard"},"visibleRanges":null})])?;
                    }
                }
            }
            "close_document" => {
                self.editor
                    .pending
                    .retain(|_, (_, ctx)| ctx["path"] != path);
                self.editor
                    .deferred
                    .values_mut()
                    .for_each(|queue| queue.retain(|v| v["path"] != path));
                self.editor
                    .completion_cache
                    .retain(|_, (file, ..)| file != path);
                if let Some(doc) = self.editor.docs.remove(path) {
                    self.request(
                        "ExtHostDocumentsAndEditors",
                        "$acceptDocumentsAndEditorsDelta",
                        vec![json!({"removedDocuments":[resource],"removedEditors":[doc.id]})],
                    )?;
                }
            }
            "save_document" => {
                self.request(
                    "ExtHostDocuments",
                    "$acceptDirtyStateChanged",
                    vec![resource.clone(), json!(false)],
                )?;
                self.request("ExtHostDocuments", "$acceptModelSaved", vec![resource])?;
            }
            "workspace_changed" => {
                if let Some(root) = msg["workspace_root"].as_str() {
                    self.request(
                        "ExtHostWorkspace",
                        "$acceptWorkspaceData",
                        vec![workspace(Path::new(root)), json!(1)],
                    )?;
                }
            }
            "workspace_files" => {
                let mut events = json!({"created":[],"changed":[],"deleted":[]});
                for pair in msg["changes"].as_array().into_iter().flatten() {
                    let key = match pair[1].as_str() {
                        Some("create") => "created",
                        Some("delete") => "deleted",
                        _ => "changed",
                    };
                    if let (Some(items), Some(file)) =
                        (events[key].as_array_mut(), pair[0].as_str())
                    {
                        items.push(uri(Path::new(file)));
                    }
                }
                self.request(
                    "ExtHostFileSystemEventService",
                    "$onFileEvent",
                    vec![events],
                )?;
            }
            kind => {
                let Some(doc) = self.editor.docs.get(path) else {
                    return Ok(());
                };
                let (registration, method) = match kind {
                    "request_hover" => ("$registerHoverProvider", "$provideHover"),
                    "request_completions" => {
                        ("$registerCompletionsProvider", "$provideCompletionItems")
                    }
                    "request_definition" => ("$registerDefinitionSupport", "$provideDefinition"),
                    "request_inline_completions" => (
                        "$registerInlineCompletionsSupport",
                        "$provideInlineCompletions",
                    ),
                    "request_code_actions" => ("$registerCodeActionSupport", "$provideCodeActions"),
                    "request_document_symbols" => {
                        ("$registerDocumentSymbolProvider", "$provideDocumentSymbols")
                    }
                    "request_signature_help" => {
                        ("$registerSignatureHelpProvider", "$provideSignatureHelp")
                    }
                    "format_document" => (
                        "$registerDocumentFormattingSupport",
                        "$provideDocumentFormattingEdits",
                    ),
                    _ => return Ok(()),
                };
                if let Some(queue) = self.editor.deferred.get_mut(&doc.language) {
                    queue.retain(|v| v["path"] != msg["path"] || v["type"] != msg["type"]);
                    queue.push(msg);
                    return Ok(());
                }
                let handles: Vec<u64> = self
                    .editor
                    .providers
                    .iter()
                    .filter(|(_, (reg, selector))| {
                        reg == registration
                            && selector.as_array().is_none_or(|filters| {
                                filters.iter().any(|filter| {
                                    filter["language"]
                                        .as_str()
                                        .is_none_or(|lang| lang == "*" || lang == doc.language)
                                        && filter["scheme"]
                                            .as_str()
                                            .is_none_or(|scheme| scheme == "file" || scheme == "*")
                                })
                            })
                    })
                    .map(|(handle, _)| *handle)
                    .collect();
                let pos = json!({"lineNumber":msg["line"].as_u64().unwrap_or_default()+1,"column":msg["character"].as_u64().unwrap_or_default()+1});
                for handle in handles {
                    let mut args = vec![json!(handle), resource.clone(), pos.clone()];
                    match kind {
                        "request_hover"=>args.push(rpc::undefined()),
                        "request_document_symbols"=>args.truncate(2),
                        "request_inline_completions"=>args.push(json!({"triggerKind":0,"requestUuid":uuid::Uuid::new_v4().to_string()})),
                        "request_code_actions"=>{
                            if let Some(cache)=self.editor.action_lists.remove(&handle) {
                                self.request("ExtHostLanguageFeatures","$releaseCodeActions",vec![json!(handle),json!(cache)])?;
                            }
                            args[2]=json!({"startLineNumber":pos["lineNumber"],"startColumn":pos["column"],"endLineNumber":pos["lineNumber"],"endColumn":pos["column"]});
                            args.push(json!({"trigger":1}));
                        }
                        "request_completions"=>args.push(json!({"triggerKind":if msg["trigger_character"].is_null(){0}else{1},"triggerCharacter":msg["trigger_character"]})),
                        "request_signature_help"=>args.push(json!({"triggerKind":1,"isRetrigger":false})),
                        "format_document"=>args[2]=json!({"tabSize":msg["tab_size"],"insertSpaces":true}),
                        _=>{}
                    }
                    let req = self.request("ExtHostLanguageFeatures", method, args)?;
                    let mut context = msg.clone();
                    if kind == "request_completions" && context["word"].is_null() {
                        let row = msg["line"].as_u64().unwrap_or_default() as usize;
                        let column = msg["character"].as_u64().unwrap_or_default() as usize;
                        let line = text.split('\n').nth(row).unwrap_or_default();
                        let mut units = 0;
                        let mut word = String::new();
                        for ch in line.chars() {
                            units += ch.len_utf16();
                            if units > column {
                                break;
                            }
                            if ch.is_alphanumeric() || matches!(ch, '_' | '-') {
                                word.push(ch);
                            } else {
                                word.clear();
                            }
                        }
                        context["word"] = json!(word);
                    }
                    if let Some(o) = context.as_object_mut() {
                        o.remove("text");
                    }
                    self.editor.pending.insert(req, (handle, context));
                    if kind == "format_document" {
                        break;
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) fn editor_service(
        &mut self,
        proxy: &str,
        method: &str,
        args: &[Value],
    ) -> Option<Reply> {
        let arg = |i: usize| args.get(i).unwrap_or(&Value::Null);
        match (proxy, method) {
            ("MainThreadLanguageFeatures", "$unregister") => {
                self.editor.providers.remove(&arg(0).as_u64()?);
                self.editor.completion_cache.remove(&arg(0).as_u64()?);
            }
            ("MainThreadLanguageFeatures", registration)
                if registration.starts_with("$register") =>
            {
                self.editor
                    .providers
                    .insert(arg(0).as_u64()?, (method.into(), arg(1).clone()));
                if method == "$registerCompletionsProvider" {
                    self.emit(Event::CompletionProviderRegistered {
                        triggers: serde_json::from_value(arg(2).clone()).unwrap_or_default(),
                    });
                }
            }
            ("MainThreadDiagnostics", "$changeMany" | "$clear") => {
                let source = as_text(arg(0));
                let by_file = self.editor.diagnostics.entry(source.clone()).or_default();
                if method == "$clear" {
                    by_file.clear();
                }
                for pair in arg(1).as_array().into_iter().flatten() {
                    let Some(file) = file_path(&pair[0]) else {
                        continue;
                    };
                    let items: Vec<_> = pair[1]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|d| HostDiagnostic {
                            file: file.clone(),
                            line: d["startLineNumber"].as_u64().unwrap_or(1) as usize,
                            severity: match d["severity"].as_u64() {
                                Some(8) => "error",
                                Some(4) => "warning",
                                Some(2) => "info",
                                _ => "hint",
                            }
                            .into(),
                            message: as_text(&d["message"]),
                            source: source.clone(),
                        })
                        .collect();
                    if items.is_empty() {
                        by_file.remove(&file);
                    } else {
                        by_file.insert(file, items);
                    }
                }
                let items = by_file.values().flatten().cloned().collect();
                self.emit(Event::Diagnostics { source, items });
            }
            ("MainThreadTextEditors", "$trySetSelections") => {
                if let Some((path, doc)) = self.editor.docs.iter().find(|(_, d)| arg(0) == &d.id) {
                    let doc_line_end = doc.end.0;
                    let _ = doc_line_end;
                    if let Some(sels) = arg(1).as_array() {
                        if sels.iter().all(|s| {
                            s["selectionStartLineNumber"].as_u64().is_some()
                                && s["positionLineNumber"].as_u64().is_some()
                        }) {
                            let file_text = std::fs::read_to_string(path).unwrap_or_default();
                            let to_utf16 = |line: u64, col: u64| {
                                let row = line.saturating_sub(1) as usize;
                                file_text
                                    .lines()
                                    .nth(row)
                                    .unwrap_or_default()
                                    .encode_utf16()
                                    .take((col.saturating_sub(1)) as usize)
                                    .count()
                            };
                            let selections: Vec<_> = sels
                                .iter()
                                .map(|s| {
                                    [
                                        s["selectionStartLineNumber"]
                                            .as_u64()
                                            .unwrap_or(1)
                                            .saturating_sub(1)
                                            as usize,
                                        to_utf16(
                                            s["selectionStartLineNumber"].as_u64().unwrap_or(1),
                                            s["selectionStartColumn"].as_u64().unwrap_or(1),
                                        ),
                                        s["positionLineNumber"]
                                            .as_u64()
                                            .unwrap_or(1)
                                            .saturating_sub(1)
                                            as usize,
                                        to_utf16(
                                            s["positionLineNumber"].as_u64().unwrap_or(1),
                                            s["positionColumn"].as_u64().unwrap_or(1),
                                        ),
                                    ]
                                })
                                .collect();
                            self.emit(Event::FocusDocument {
                                path: Some(PathBuf::from(path)),
                                selections,
                            });
                        }
                    }
                }
            }
            ("MainThreadTextEditors", "$tryRevealRange") => {
                if let Some((path, _)) = self.editor.docs.iter().find(|(_, d)| arg(0) == &d.id) {
                    self.emit(Event::OpenFile { path: path.clone() });
                }
            }
            _ => return None,
        }
        Some(Reply::Empty)
    }

    pub(super) fn editor_response(&mut self, req: u32, result: Value) -> Result<()> {
        if let Some(lang) = self.editor.activating.remove(&req) {
            for queued in self.editor.deferred.remove(&lang).unwrap_or_default() {
                self.editor_message(queued)?;
            }
        }
        let Some((handle, context)) = self.editor.pending.remove(&req) else {
            return Ok(());
        };
        if result.is_null() && context["type"] != "request_completions" {
            return Ok(());
        }
        let path = as_text(&context["path"]);
        let request_id = as_text(&context["request_id"]);
        let line = context["line"].as_u64().unwrap_or_default() as usize;
        let character = context["character"].as_u64().unwrap_or_default() as usize;
        let mut release = None;
        match context["type"].as_str().unwrap_or_default() {
            "request_hover" => {
                let contents = result["contents"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(as_text)
                    .collect::<Vec<_>>()
                    .join("\n");
                self.emit(Event::HoverResult {
                    path,
                    request_id,
                    line,
                    character,
                    contents,
                    icon_svg_path: None,
                });
                release = Some(("$releaseHover", &result["id"]));
            }
            "request_completions" => {
                let word = context["word"]
                    .as_str()
                    .unwrap_or_default()
                    .rsplit('.')
                    .next()
                    .unwrap_or_default();
                let lower = word.to_lowercase();
                let mut ranked: Vec<_> = result["b"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|item| {
                        let filter = item["f"]
                            .as_str()
                            .or_else(|| item["a"].as_str())
                            .or_else(|| item["a"]["label"].as_str())
                            .unwrap_or_default();
                        let rank = if lower.is_empty() {
                            0
                        } else {
                            let candidate = filter.to_lowercase();
                            if candidate == lower {
                                0
                            } else if candidate.starts_with(&lower) {
                                1
                            } else if candidate.contains(&lower) {
                                2
                            } else {
                                3
                            }
                        };
                        (rank, item)
                    })
                    .collect();
                ranked.sort_by_key(|(rank, _)| *rank);
                let mut items: Vec<_> = ranked
                    .into_iter()
                    .take(200)
                    .map(|(_, item)| item)
                    .map(|item| {
                        let label = if item["a"].is_string() {
                            as_text(&item["a"])
                        } else {
                            as_text(&item["a"]["label"])
                        };
                        let additional_edits = item["l"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|e| to_edit(&path, e))
                            .collect();
                        HostCompletionItem {
                            insert_text: {
                                let raw = item["h"].as_str().unwrap_or(&label);
                                if item["i"].as_u64().unwrap_or_default() & 4 != 0 {
                                    crate::snippet::for_file(raw, &path).text
                                } else {
                                    raw.to_owned()
                                }
                            },
                            label,
                            detail: as_text(&item["c"]),
                            documentation: as_text(&item["d"]),
                            icon_svg_path: None,
                            kind: item["b"].to_string(),
                            additional_edits,
                        }
                    })
                    .collect();
                if context["trigger_character"] == "/" && !items.is_empty() {
                    self.editor
                        .completion_cache
                        .insert(handle, (path.clone(), line, character, items.clone()));
                } else if items.is_empty() && !lower.is_empty() {
                    if let Some((file, row, base, saved)) =
                        self.editor.completion_cache.get(&handle)
                    {
                        if file == &path
                            && *row == line
                            && *base + word.encode_utf16().count() == character
                        {
                            items = saved
                                .iter()
                                .filter(|i| i.label.to_lowercase().starts_with(&lower))
                                .cloned()
                                .collect();
                        }
                    }
                } else {
                    self.editor.completion_cache.remove(&handle);
                }
                self.emit(Event::CompletionsResult {
                    path,
                    request_id,
                    line,
                    character,
                    items,
                });
                release = Some(("$releaseCompletionItems", &result["x"]));
            }
            "request_inline_completions" => {
                let insert = &result["items"][0]["insertText"];
                let text = insert
                    .as_str()
                    .or_else(|| insert["snippet"].as_str())
                    .unwrap_or_default()
                    .to_owned();
                self.emit(Event::InlineCompletionsResult {
                    request_id,
                    path,
                    line,
                    character,
                    text,
                });
                if let Some(pid) = result["pid"].as_u64() {
                    self.request(
                        "ExtHostLanguageFeatures",
                        "$freeInlineCompletionsList",
                        vec![json!(handle), json!(pid), json!({"kind":"other"})],
                    )?;
                }
            }
            "request_document_symbols" => {
                let mut stack: Vec<_> = result.as_array().into_iter().flatten().rev().collect();
                let mut symbols = Vec::new();
                while let Some(item) = stack.pop() {
                    let range = item.get("selectionRange").unwrap_or(&item["range"]);
                    symbols.push(HostDocumentSymbol {
                        name: as_text(&item["name"]),
                        detail: as_text(&item["detail"]),
                        kind: item["kind"].to_string(),
                        line: position(&range["startLineNumber"]),
                    });
                    stack.extend(item["children"].as_array().into_iter().flatten().rev());
                }
                self.emit(Event::DocumentSymbolsResult {
                    request_id,
                    path,
                    symbols,
                });
            }
            "request_code_actions" => {
                if let Some(cache) = result["cacheId"].as_u64() {
                    self.editor.action_lists.insert(handle, cache);
                }
                let actions = result["actions"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|action| {
                        if !action["disabled"].is_null() {
                            return None;
                        }
                        let edits = action["edit"]["edits"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|change| {
                                let file = file_path(&change["resource"])?;
                                let original = self.editor.docs.keys().find(|p| {
                                    *p == &file || (cfg!(windows) && p.eq_ignore_ascii_case(&file))
                                })?;
                                to_edit(original, &change["textEdit"])
                            })
                            .collect::<Option<Vec<_>>>()?;
                        let command = as_text(&action["command"]["id"]);
                        if edits.is_empty() && command.is_empty() {
                            return None;
                        }
                        let arguments = action["command"]["arguments"]
                            .as_array()
                            .cloned()
                            .unwrap_or_default();
                        Some(HostCodeAction {
                            title: as_text(&action["title"]),
                            kind: as_text(&action["kind"]),
                            command,
                            arguments,
                            edits,
                        })
                    })
                    .collect();
                self.emit(Event::CodeActionsResult {
                    request_id,
                    actions,
                });
            }
            "request_definition" => {
                if let Some(target) = result.as_array().and_then(|items| items.first()) {
                    if let Some(path) = file_path(&target["uri"]) {
                        let range = target
                            .get("targetSelectionRange")
                            .unwrap_or(&target["range"]);
                        self.emit(Event::DefinitionResult {
                            path,
                            request_id,
                            line: position(&range["startLineNumber"]),
                            character: position(&range["startColumn"]),
                        });
                    }
                }
            }
            "request_signature_help" => {
                let index = result["activeSignature"].as_u64().unwrap_or_default() as usize;
                let sig = &result["signatures"][index];
                self.emit(Event::SignatureHelpResult {
                    request_id,
                    label: as_text(&sig["label"]),
                    documentation: as_text(&sig["documentation"]),
                    active_parameter: result["activeParameter"].as_u64().unwrap_or_default()
                        as usize,
                });
                release = Some(("$releaseSignatureHelp", &result["id"]));
            }
            "format_document" => {
                let edits = result
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|e| to_edit(&path, e))
                    .collect();
                self.emit(Event::ApplyEdits {
                    edits,
                    format_id: context["format_id"].as_u64(),
                });
            }
            _ => {}
        }
        if let Some((method, id)) = release {
            if id.is_number() {
                self.request(
                    "ExtHostLanguageFeatures",
                    method,
                    vec![json!(handle), id.clone()],
                )?;
            }
        }
        Ok(())
    }
}
