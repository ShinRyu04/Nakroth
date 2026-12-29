// Workbench-facing actor registries: SCM, TreeViews, Notebooks, Testing, Tasks, Debug, CustomEditors.
use super::*;

#[derive(Default)]
pub(super) struct Registries {
    pub extension_log_path: Option<PathBuf>,
    pub scm: HashMap<u64, Value>,
    pub trees: HashMap<String, Value>,
    pub outputs: HashMap<String, (String, String)>,
    pub test_controllers: HashMap<String, Value>,
    pub quick_diff: HashMap<u64, Value>,
    pub serializers: HashMap<String, Value>,
    pub notebooks: HashMap<u64, String>,
    pub custom_editors: HashMap<String, String>,
}

impl Session {
    pub(super) fn dispatch_view_actor(
        &mut self,
        req: u32,
        proxy: &str,
        method: &str,
        args: &[Arg],
    ) -> Result<bool> {
        let get = |i: usize| match args.get(i) {
            Some(Arg::Json(value)) => value.clone(),
            Some(Arg::JsonWithBuffers { json, .. }) => json.clone(),
            _ => Value::Null,
        };
        let text = |i: usize| get(i).as_str().unwrap_or_default().to_owned();
        let mut reply = Reply::Empty;
        match (proxy, method) {
            ("MainThreadWebviews", "$postMessage") => {
                let sent = self.post_panel_message(&text(0), &text(1), args.get(2..).unwrap_or_default());
                reply = Reply::Json(json!(sent));
            }
            ("MainThreadSCM", "$registerSourceControl" | "$registerSCMProvider") => {
                if let Some(handle) = get(0).as_u64() {
                    self.registry.scm.insert(handle, json!({"id":get(2),"label":get(3),"root":get(4)}));
                }
            }
            ("MainThreadSCM", "$unregisterSourceControl" | "$unregisterSCMProvider") => {
                if let Some(handle) = get(0).as_u64() { self.registry.scm.remove(&handle); }
            }
            ("MainThreadSCM", "$updateSourceControl" | "$setInputBoxValue" | "$setInputBoxPlaceholder" | "$updateInput" | "$setSelected" | "$setActionState") => {
                if let Some(state) = get(0).as_u64().and_then(|k| self.registry.scm.get_mut(&k)) {
                    if method == "$updateSourceControl" {
                        if let (Some(obj), Value::Object(patch)) = (state.as_object_mut(),get(1)) { obj.extend(patch); }
                    } else { state[method] = get(1); }
                }
            }
            ("MainThreadTreeViews", "$resolveDropFileData") => {
                let Some(resource) = self.workbench.dropped_file(&text(0), &text(1), &text(2)) else {
                    self.wb_error(req, "Drop item unavailable")?;
                    return Ok(true);
                };
                return self.files.dispatch(req, "MainThreadFileSystem", "$readFile", &[Arg::Json(resource.clone())]);
            }
            ("MainThreadTreeViews", "$registerTreeViewDataProvider" | "$registerTreeDataProvider") => {
                self.registry.trees.insert(text(0), json!({"options":get(1)}));
                let seq = self.request("ExtHostTreeViews", "$hasResolve", vec![get(0)])?;
                self.workbench.resolve_support.insert(seq, text(0));
                self.emit(Event::Tree { view:text(0), parent:None, data:json!({"event":"$options", "options":get(1)}) });
            }
            ("MainThreadTreeViews", "$setChildren" | "$setMessage" | "$setTitle" | "$setBadge" | "$refresh" | "$collapse" | "$reveal") => {
                if matches!(method, "$refresh" | "$collapse") {
                    self.cancel_tree_resolutions(&text(0))?;
                    self.cancel_tree_drags(&text(0))?;
                    self.workbench.invalidate_tree(&text(0), None);
                }
                if let Some(tree) = self.registry.trees.get_mut(&text(0)) {
                    tree[method] = get(if method == "$setChildren" { 2 } else { 1 });
                    self.emit(Event::Tree { view: text(0),parent:None,data:json!({"event":method,"payload":get(1),"options":get(2)}) });
                }
            }
            ("MainThreadTreeViews", "$disposeTree" | "$unregisterTreeDataProvider") => {
                self.workbench.invalidate_tree(&text(0), None);
                self.cancel_tree_drags(&text(0))?;
                self.cancel_tree_resolutions(&text(0))?;
                let view = text(0);
                self.workbench.resolve_support.retain(|_, id| *id != view);
                self.registry.trees.remove(&view);
                self.emit(Event::Tree { view: text(0), parent: None, data: json!({"event":"$disposeTree"}) });
            }
            ("MainThreadNotebook", "$registerNotebookSerializer") => {
                if let Some(handle) = get(0).as_u64() { self.registry.notebooks.insert(handle,text(2)); }
            }
            ("MainThreadNotebook", "$unregisterNotebookSerializer") => {
                if let Some(handle) = get(0).as_u64() { self.registry.notebooks.remove(&handle); }
            }
            ("MainThreadWebviewPanels", "$registerSerializer") => { self.registry.serializers.insert(text(0), get(1)); }
            ("MainThreadWebviewPanels", "$unregisterSerializer") => { self.registry.serializers.remove(&text(0)); }
            ("MainThreadNotebookDocuments", "$tryCreateNotebook" | "$tryOpenNotebook" | "$trySaveNotebook") => {
                reply = Reply::Json(json!(false));
            }
            ("MainThreadNotebookEditors", "$tryShowNotebookDocument" | "$tryRevealRange" | "$trySetSelections") => {
                reply = Reply::Json(json!(Value::Null));
            }
            ("MainThreadNotebookKernels", "$addKernel" | "$receiveVariable" | "$createExecution" | "$completeExecution") => {
                if method == "$createExecution" { reply = Reply::Json(json!(get(1).as_u64().unwrap_or(0))); }
            }
            ("MainThreadNotebookRenderers", "$postMessage") => {}
            ("MainThreadCustomEditors", "$registerTextEditorProvider" | "$registerCustomEditorProvider" | "$unregisterEditorProvider" | "$onDidChangeCustomTextEditorSelection" | "$onDidChangeCustomEditorOutline" | "$onDidEdit" | "$onContentChange") => {
                if matches!(method, "$registerTextEditorProvider" | "$registerCustomEditorProvider") {
                    self.registry.custom_editors.insert(text(1), get(0)["id"]["value"].as_str().unwrap_or_default().into());
                } else if method == "$unregisterEditorProvider" {
                    self.registry.custom_editors.remove(&text(0));
                }
            }
            ("MainThreadTesting", "$registerTestController") => {
                self.registry.test_controllers.insert(text(0), json!({"label":get(1),"capabilities":get(2)}));
            }
            ("MainThreadTesting", "$unregisterTestController") => { self.registry.test_controllers.remove(&text(0)); }
            ("MainThreadTesting", "$updateController" | "$publishDiff" | "$updateTestCollection" | "$appendTestResults" | "$setSelectedTests" | "$diffTests") => {
                if let Some(controller) = self.registry.test_controllers.get_mut(&text(0)) { controller[method] = get(1); }
            }
            ("MainThreadDecorations", "$registerDecorationProvider" | "$unregisterDecorationProvider" | "$onDidChange") => {
                if let Some(handle) = get(0).as_u64() {
                    self.file_provider_event(handle, method, &get(1))?;
                }
            }
            ("MainThreadEditorInsets", "$createEditorInsets") => {}
            ("MainThreadTimeline", "$registerTimelineProvider" | "$unregisterTimelineProvider") => {}
            ("MainThreadComments", "$registerCommentController" | "$unregisterCommentController" | "$updateCommentThread" | "$updateComments") => {}
            ("MainThreadQuickDiff", "$registerQuickDiffProvider" | "$createQuickDiffProvider") => {
                if let Some(handle) = get(0).as_u64() {
                    self.registry.quick_diff.insert(handle, json!({"selector":get(1),"id":get(2),"label":get(3)}));
                }
            }
            ("MainThreadQuickDiff", "$unregisterQuickDiffProvider") => {
                if let Some(handle) = get(0).as_u64() { self.registry.quick_diff.remove(&handle); }
            }
            ("MainThreadQuickDiff", "$setQuickDiffProviderVisible") => {
                if let Some(provider) = get(0).as_u64().and_then(|k| self.registry.quick_diff.get_mut(&k)) { provider["visible"] = get(1); }
            }
            ("MainThreadTerminalShellIntegration", "$executeCommand") => {
                self.terminal_request(method, get(0), get(1), true)?;
            }
            ("MainThreadTerminalService", "$setEnvironmentVariableCollection") => {
                let entries = get(2);
                self.files.terminal_env.set(&text(0), get(1) == true, entries.as_array().map(|_| &entries), &get(3));
                self.files.save_terminal_env()?;
                self.emit(Event::TerminalEnvironment { root: self.files.root().into(), collections: self.files.terminal_env.clone() });
            }
            ("MainThreadTerminalService", "$createTerminal" | "$sendText" | "$show" | "$hide" | "$dispose"
                | "$sendProcessData" | "$sendProcessExit" | "$sendProcessProperty" | "$sendProcessReady") => {
                if !self.task_terminal(method, &get(0), &get(1))? {
                    self.terminal_request(method, get(0), get(1), get(2) == true)?;
                }
            }
            ("MainThreadTerminalService", "$startSendingDataEvents" | "$stopSendingDataEvents" | "$startSendingCommandEvents" | "$stopSendingCommandEvents" | "$registerCompletionProvider" | "$unregisterCompletionProvider" | "$startLinkProvider" | "$stopLinkProvider" | "$registerProfileProvider" | "$unregisterProfileProvider") => {}
            ("MainThreadLanguageFeatures", "$emitFoldingRangeEvent" | "$emitDocumentSemanticTokensEvent" | "$emitInlayHintsEvent" | "$emitCodeLensEvent" | "$emitInlineCompletionsChange" | "$emitInlineCompletionModelInfoChange" | "$resolvePasteFileData") => {}
            ("MainThreadWindow", "$openUri") => {
                let uri = text(1);
                let ok = uri.starts_with("https://") || uri.starts_with("http://");
                if ok { self.emit(Event::OpenExternal { uri }); }
                return self.send(rpc::encode(&Message::ReplyOk { req, value: Reply::Json(json!(ok)) })).map(|_| true);
            }
            _ => return Ok(false),
        }
        self.send(rpc::encode(&Message::ReplyOk { req, value: reply }))?;
        Ok(true)
    }
}
