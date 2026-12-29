// Adapted for Nakroth from rokartur/rscode ca46d3a, native/crates/app/src/host_sync.rs.
// Apache-2.0. See third-party/rscode for copyright and license notices.
use super::*;
mod virtual_documents;
use crate::node_host::{
    HostCodeAction, HostCompletionItem, HostDiagnostic, HostDocumentSymbol, HostTextEdit,
};

#[derive(Default)]
pub(super) struct Editors {
    virtuals: virtual_documents::VirtualDocuments,
    docs: HashMap<String, Document>,
    pub(super) language_ids: std::collections::BTreeSet<String>,
    configurations: std::collections::HashSet<u64>,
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
    options: Value,
    defaults: Value,
    snapshot: Option<std::sync::Arc<str>>,
    saved: Option<std::sync::Arc<str>>,
    version: u64,
    visible: bool,
    language: String,
    end: (usize, usize),
    units: usize,
}

pub(super) fn document_lines(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = Some(text);
    std::iter::from_fn(move || {
        let text = rest.take()?;
        let Some(i) = text.find(['\r', '\n']) else { return Some(text) };
        let skip = if text[i..].starts_with("\r\n") { 2 } else { 1 };
        rest = Some(&text[i + skip..]);
        Some(&text[..i])
    })
}

fn text_extent(text: &str) -> ((usize, usize), usize) {
    let mut row = 1;
    let mut column = 1;
    let mut units = 0;
    let mut previous_cr = false;
    for c in text.chars() {
        if matches!(c, '\r' | '\n') {
            if c != '\n' || !previous_cr { row += 1; }
            column = 1;
        } else {
            column += c.len_utf16();
        }
        previous_cr = c == '\r';
        units += c.len_utf16();
    }
    ((row, column), units)
}

#[test]
fn full_document_range_counts_crlf_and_lone_cr_in_utf16() {
    assert_eq!(text_extent("a\r🙂\r\nx"), ((3, 2), 7));
    assert_eq!(text_extent("🙂\r"), ((2, 1), 3));
    assert_eq!(text_extent("\r\n🙂"), ((2, 3), 4));
    assert_eq!(text_extent(""), ((1, 1), 0));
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

fn diff_snapshot(text: &str) -> Option<std::sync::Arc<str>> {
    (text.len() <= 4 * 1024 * 1024).then(|| std::sync::Arc::from(text))
}

impl Editors {
    pub(super) fn saved_diff(&self, id: &str) -> Option<document_diff::Comparison> {
        let doc = self.docs.values().find(|d| d.id == id && d.visible)?;
        Some(document_diff::Comparison::saved(doc.saved.clone()?, doc.snapshot.clone()?))
    }

    pub(super) fn snapshot_for_diff(&self, resource: &Value) -> Option<std::sync::Arc<str>> {
        let path = file_path(resource).or_else(|| self.virtuals.path(resource))?;
        self.docs.get(&path).or_else(|| {
            if !cfg!(windows) { return None; }
            self.docs.iter().find(|(name, _)| name.eq_ignore_ascii_case(&path)).map(|(_, doc)| doc)
        })?.snapshot.clone()
    }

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
    pub(super) fn document_request(&mut self, method: &str, resource: &Value, options: Option<&Value>) -> Result<Reply> {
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
        if let Some(range) = options.and_then(|o| o.get("selection")).filter(|v| v.is_object()) {
            self.emit(Event::FocusDocument {
                path: Some(PathBuf::from(path.as_str())),
                selections: vec![[position(&range["startLineNumber"]), position(&range["startColumn"]),
                    position(&range["endLineNumber"]), position(&range["endColumn"])]],
            });
        }
        Ok(Reply::Json(json!(self.editor.docs[&path].id)))
    }

    pub(super) fn set_editor_options(&mut self, args: &[Value]) -> Result<()> {
        let Some(id) = args.first().and_then(Value::as_str) else { return Ok(()) };
        let Some(update) = args.get(1).filter(|v| v.is_object()) else { return Ok(()) };
        let Some((path, doc)) = self.editor.docs.iter_mut().find(|(_, d)| d.visible && d.id == id) else { return Ok(()) };
        let mut options = doc.options.clone();
        for (key, min, max) in [("tabSize", 1, 8), ("cursorStyle", 1, 6), ("lineNumbers", 0, 3)] {
            if let Some(n) = update[key].as_u64().filter(|n| (min..=max).contains(n)) { options[key] = json!(n); }
        }
        if update["tabSize"] == "auto" { options["tabSize"] = doc.defaults["tabSize"].clone(); }
        if update["insertSpaces"] == "auto" { options["insertSpaces"] = doc.defaults["insertSpaces"].clone(); }
        else if update["insertSpaces"].is_boolean() { options["insertSpaces"] = update["insertSpaces"].clone(); }
        if update["indentSize"] == "tabSize" || update["indentSize"].as_u64().is_some_and(|n| (1..=8).contains(&n)) {
            options["originalIndentSize"] = update["indentSize"].clone();
        }
        let size = if options["originalIndentSize"] == "tabSize" { &options["tabSize"] } else { &options["originalIndentSize"] };
        let size = size.clone();
        options["indentSize"] = size;
        if options == doc.options { return Ok(()); }
        doc.options = options.clone();
        // Keep the full snapshot in the host. Only overrides belong to the native editor.
        if let Some(fields) = options.as_object_mut() {
            fields.retain(|key, value| key != "indentSize" && doc.defaults.get(key) != Some(value));
        }
        let properties = json!({"options":doc.options});
        let path = PathBuf::from(path.as_str());
        self.request("ExtHostEditors", "$acceptEditorPropertiesChanged", vec![json!(id), properties])?;
        self.emit(Event::EditorOptions { path, options });
        Ok(())
    }

    fn show_editor(&mut self, path: &str) -> Result<()> {
        let resource = self.editor.virtuals.resource(path).cloned().unwrap_or_else(|| uri(Path::new(path)));
        let Some(doc) = self.editor.docs.get_mut(path) else {
            return Ok(());
        };
        let mut delta = json!({"newActiveEditor":doc.id});
        if !doc.visible {
            doc.visible = true;
            delta["addedEditors"] = json!([{"id":doc.id,"documentUri":resource,"options":doc.options,
                "selections":[selection(0,0,0,0)],"visibleRanges":[{"startLineNumber":1,"startColumn":1,"endLineNumber":doc.end.0,"endColumn":doc.end.1}],"editorPosition":0}]);
        }
        self.request(
            "ExtHostDocumentsAndEditors",
            "$acceptDocumentsAndEditorsDelta",
            vec![delta],
        )?;
        Ok(())
    }

    fn activate_language(&mut self, language: &str) -> Result<()> {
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
        Ok(())
    }

    pub(super) fn change_document_language(&mut self, args: &[Value]) -> Result<()> {
        let path = args.first().and_then(file_path).ok_or_else(|| anyhow!("Expected a local document"))?;
        let language = args.get(1).and_then(Value::as_str).unwrap_or_default();
        ensure!(self.editor.language_ids.contains(language), "Unknown language: {language}");
        let (file, doc) = self.editor.docs.iter_mut().find(|(p, _)| **p == path || (cfg!(windows) && p.eq_ignore_ascii_case(&path)))
            .ok_or_else(|| anyhow!("Document is not open"))?;
        if doc.language == language { return Ok(()); }
        language.clone_into(&mut doc.language);
        let path = PathBuf::from(file.as_str());
        self.request("ExtHostDocuments", "$acceptModelLanguageChanged", vec![uri(&path), json!(language)])?;
        self.emit(Event::DocumentLanguage { path, language: language.into() });
        self.activate_language(language)
    }

    pub(super) fn editor_message(&mut self, msg: Value) -> Result<()> {
        let path = msg["path"].as_str().unwrap_or_default();
        let virtual_file = self.editor.virtuals.resource(path);
        if path.starts_with("nakroth://virtual/") && virtual_file.is_none() { return Ok(()); }
        if virtual_file.is_some() && msg["virtual"] != true && matches!(msg["type"].as_str(), Some("change_document" | "open_document" | "save_document")) { return Ok(()); }
        let resource = virtual_file.cloned().unwrap_or_else(|| uri(Path::new(path)));
        let language = msg["language_id"].as_str().unwrap_or("plaintext");
        let raw = msg["text"].as_str().unwrap_or_default();
        let eol = if raw.contains("\r\n") { "\r\n" } else { "\n" };
        // The extension host stores one EOL per document, including mixed-EOL files.
        let normalized;
        let text = if raw.contains('\r') && (raw.split('\r').skip(1).any(|s| !s.starts_with('\n'))
            || raw.match_indices('\n').any(|(i, _)| i == 0 || raw.as_bytes()[i - 1] != b'\r')) {
            normalized = document_lines(raw).collect::<Vec<_>>().join(eol);
            normalized.as_str()
        } else { raw };
        match msg["type"].as_str().unwrap_or_default() {
            "open_document" | "change_document" if !self.editor.docs.contains_key(path) => {
                let (end, units) = text_extent(text);
                let id = format!(
                    "vs.editor.ICodeEditor:{},$model{}",
                    self.sequence, self.sequence
                );
                let dirty = msg["virtual"] != true && (msg["dirty"] == true || msg["type"] == "change_document");
                let delta = json!({"addedDocuments":[{"uri":resource,"versionId":1,"lines":document_lines(text).collect::<Vec<_>>(),"EOL":eol,
                    "languageId":language,"isDirty":dirty,"isReadonly":msg["virtual"] == true,"encoding":"utf8"}]});
                self.request(
                    "ExtHostDocumentsAndEditors",
                    "$acceptDocumentsAndEditorsDelta",
                    vec![delta],
                )?;
                let defaults = msg.get("editor_options").filter(|v| v.is_object()).cloned().unwrap_or_else(||
                    json!({"tabSize":4,"indentSize":4,"originalIndentSize":"tabSize","insertSpaces":true,"cursorStyle":1,"lineNumbers":1}));
                let snapshot = diff_snapshot(text);
                let saved = if dirty {
                    msg["saved_text"].as_str().and_then(diff_snapshot).or_else(|| {
                        if snapshot.is_none() || !Path::new(path).is_absolute() { return None; }
                        self.files.read_document(&resource).ok().as_deref().and_then(diff_snapshot)
                    })
                } else { snapshot.clone() };
                self.editor.docs.insert(
                    path.into(),
                    Document {
                        id,
                        options: defaults.clone(), defaults,
                        saved, snapshot,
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
                self.activate_language(language)?;
            }
            "change_document" | "open_document" => {
                if msg["type"] == "open_document" {
                    self.show_editor(path)?;
                }
                let Some(doc) = self.editor.docs.get_mut(path) else {
                    return Ok(());
                };
                doc.version += 1;
                doc.snapshot = diff_snapshot(text);
                let event = json!({"changes":[{"range":{"startLineNumber":1,"startColumn":1,"endLineNumber":doc.end.0,"endColumn":doc.end.1},"rangeOffset":0,"rangeLength":doc.units,"text":text}],
                    "eol":eol,"versionId":doc.version,"isUndoing":false,"isRedoing":false,"isFlush":false,"isEolChange":false});
                (doc.end, doc.units) = text_extent(text);
                self.request(
                    "ExtHostDocuments",
                    "$acceptModelChanged",
                    vec![resource, event, json!(msg["virtual"] != true)],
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
                self.editor.virtuals.close(path);
                if let Some(doc) = self.editor.docs.remove(path) {
                    self.emit(Event::EditorDecoration(crate::decorations::DecorationChange::Close(path.into())));
                    self.request(
                        "ExtHostDocumentsAndEditors",
                        "$acceptDocumentsAndEditorsDelta",
                        vec![json!({"removedDocuments":[resource],"removedEditors":[doc.id]})],
                    )?;
                }
            }
            "save_document" => {
                if let Some(doc) = self.editor.docs.get_mut(path) { doc.saved.clone_from(&doc.snapshot); }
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
                if msg["changes"].as_array().into_iter().flatten().any(|pair|pair[0].as_str().is_some_and(|file|Path::new(file)==self.files.root().join(".vscode/settings.json"))) {
                    self.refresh_configuration(None)?;
                }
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
                        if self.workbench.notify_file(self.files.root(),Path::new(file)){items.push(uri(Path::new(file)));}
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
                        let scheme = resource["scheme"].as_str().unwrap_or("file");
                        let name = if scheme == "file" {path} else {resource["path"].as_str().unwrap_or(path)};
                        reg == registration && crate::runtime::matches_document_selector(selector, &doc.language, scheme, Path::new(name))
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
                        "format_document"=>args[2]=json!({"tabSize":msg["tab_size"],"insertSpaces":msg["insert_spaces"] != false}),
                        _=>{}
                    }
                    let req = self.request("ExtHostLanguageFeatures", method, args)?;
                    let mut context = msg.clone();
                    if kind == "request_completions" && context["word"].is_null() {
                        let row = msg["line"].as_u64().unwrap_or_default() as usize;
                        let column = msg["character"].as_u64().unwrap_or_default() as usize;
                        let line = document_lines(text).nth(row).unwrap_or_default();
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
            ("MainThreadLanguageFeatures", "$setLanguageConfiguration") => {
                let handle = arg(0).as_u64()?;
                let language = arg(1).as_str()?.to_owned();
                self.editor.configurations.insert(handle);
                self.emit(Event::LanguageConfiguration { handle, language, config: arg(2).clone() });
            }
            ("MainThreadLanguageFeatures", "$unregister") => {
                let handle = arg(0).as_u64()?;
                if self.editor.configurations.remove(&handle) {
                    self.emit(Event::LanguageConfiguration { handle, language: String::new(), config: Value::Null });
                }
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
            ("MainThreadTextEditors", "$registerTextEditorDecorationType" | "$removeTextEditorDecorationType"
                | "$trySetDecorations" | "$trySetDecorationsFast") => {
                let change = crate::decorations::DecorationChange::rpc(method, args, |id| {
                    self.editor.docs.iter().find(|(_, doc)| doc.visible && doc.id == id)
                        .map(|(path, _)| path.clone())
                });
                if let Some(change) = change { self.emit(Event::EditorDecoration(change)); }
            }
            ("MainThreadTextEditors", "$trySetSelections") => {
                if let Some((path, _)) = self.editor.docs.iter().find(|(_, d)| arg(0) == &d.id) {
                    if let Some(sels) = arg(1).as_array() {
                        let selections = sels.iter().take(1024).filter(|s| s["selectionStartLineNumber"].is_u64()
                            && s["positionLineNumber"].is_u64()).map(|s| [
                                position(&s["selectionStartLineNumber"]), position(&s["selectionStartColumn"]),
                                position(&s["positionLineNumber"]), position(&s["positionColumn"]),
                            ]).collect();
                        self.emit(Event::FocusDocument { path: Some(PathBuf::from(path)), selections });
                    }
                }
            }
            ("MainThreadTextEditors", "$tryShowEditor" | "$tryHideEditor" | "$tryRevealRange") => {
                let (path, _) = self.editor.docs.iter().find(|(_, d)| d.visible && arg(0) == &d.id)?;
                let path = PathBuf::from(path);
                if method == "$tryRevealRange" {
                    let range = arg(1);
                    let line = |key: &str| range[key].as_u64()?.checked_sub(1).and_then(|n| usize::try_from(n).ok());
                    let span = [line("startLineNumber")?, line("startColumn")?, line("endLineNumber")?, line("endColumn")?];
                    self.emit(Event::RevealRange { path, span, mode: arg(2).as_u64().filter(|&m| m <= 3).unwrap_or_default() as u8 });
                } else {
                    self.emit(Event::EditorVisibility { path, show: method == "$tryShowEditor", column: arg(1).as_i64() });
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
