// Workbench-facing actor registries: SCM, TreeViews, Notebooks, Testing, Tasks, Debug, CustomEditors.
use super::*;

#[derive(Default)]
pub(super) struct Registries {
    pub scm: HashMap<u64, Value>,
    pub trees: HashMap<String, Value>,
    pub outputs: HashMap<String, (String, String)>,
    pub test_controllers: HashMap<String, Value>,
    pub quick_diff: HashMap<u64, Value>,
    pub serializers: HashMap<String, Value>,
    pub notebooks: HashMap<u64, String>,
    pub custom_editors: HashMap<String, String>,
    pub debug_factories: HashMap<u64, String>,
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
            ("MainThreadTreeViews", "$registerTreeViewDataProvider" | "$registerTreeDataProvider") => {
                self.registry.trees.insert(text(0), json!({"options":get(1)}));
            }
            ("MainThreadTreeViews", "$setChildren" | "$setMessage" | "$setTitle" | "$setBadge" | "$refresh" | "$collapse" | "$reveal") => {
                if let Some(tree) = self.registry.trees.get_mut(&text(0)) {
                    tree[method] = get(if method == "$setChildren" { 2 } else { 1 });
                }
            }
            ("MainThreadTreeViews", "$disposeTree" | "$unregisterTreeDataProvider") => { self.registry.trees.remove(&text(0)); }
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
            ("MainThreadTask", "$executeTask") => reply = Reply::Json(json!({ "success": false })),
            ("MainThreadTask", "$customExecutionComplete") => {}
            ("MainThreadDebugService", "$registerDebugAdapterDescriptorFactory") => {
                if let Some(handle) = get(1).as_u64() { self.registry.debug_factories.insert(handle, text(0)); }
            }
            ("MainThreadDebugService", "$unregisterDebugAdapterDescriptorFactory") => {
                if let Some(handle) = get(0).as_u64() { self.registry.debug_factories.remove(&handle); }
            }
            ("MainThreadDebugService", "$acceptDAMessage" | "$startDebugging" | "$registerDebugConfigurationProvider") => {}
            ("MainThreadDecorations", "$registerDecorations" | "$unregisterDecorations") => {}
            ("MainThreadDocumentContentProviders", "$registerTextContentProvider" | "$unregisterTextContentProvider" | "$onVirtualDocumentChange") => {}
            ("MainThreadDocumentDiff", "$computeDocumentDiff") => reply = Reply::Json(json!([])),
            ("MainThreadEditorInsets", "$createEditorInsets") => {}
            ("MainThreadEditorTabs", "$moveTab" | "$closeTab" | "$closeGroup") => {}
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
            ("MainThreadFileSystemEventService", "$confirmParticipantEdits") => reply = Reply::Json(json!(true)),
            ("MainThreadTerminalShellIntegration", "$executeCommand") => {
                self.emit(Event::TerminalCommand { name: text(0), text: text(1) });
            }
            ("MainThreadTerminalService", "$setEnvironmentVariableCollection") => {
                let entries = get(2);
                self.files.terminal_env.set(&text(0), get(1) == true, entries.as_array().map(|_| &entries), &get(3));
                self.files.save_terminal_env()?;
                self.emit(Event::TerminalEnvironment { root: self.files.root().into(), collections: self.files.terminal_env.clone() });
            }
            ("MainThreadTerminalService", "$createTerminal") => {
                self.emit(Event::TerminalCommand { name: text(1), text: String::new() });
            }
            ("MainThreadTerminalService", "$show" | "$hide" | "$dispose" | "$sendProcessData" | "$sendProcessProperty" | "$sendProcessReady" | "$sendProcessExit" | "$startSendingDataEvents" | "$stopSendingDataEvents" | "$startSendingCommandEvents" | "$stopSendingCommandEvents" | "$registerCompletionProvider" | "$unregisterCompletionProvider" | "$startLinkProvider" | "$stopLinkProvider" | "$registerProfileProvider" | "$unregisterProfileProvider") => {}
            ("MainThreadLanguageFeatures", "$setLanguageConfiguration" | "$emitFoldingRangeEvent" | "$emitDocumentSemanticTokensEvent" | "$emitInlayHintsEvent" | "$emitCodeLensEvent" | "$emitInlineCompletionsChange" | "$emitInlineCompletionModelInfoChange" | "$resolvePasteFileData") => {}
            ("MainThreadTextEditors", "$registerTextEditorDecorationType" | "$removeTextEditorDecorationType" | "$tryShowEditor" | "$tryHideEditor" | "$getDiffInformation" | "$trySetOptions" | "$trySetDecorations" | "$trySetDecorationsFast") => {
                if method == "$getDiffInformation" { reply = Reply::Json(json!([])); }
            }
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
