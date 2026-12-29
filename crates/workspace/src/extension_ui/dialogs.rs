use super::*;

#[derive(Default)]
pub(super) struct Dialogs {
    pending: std::collections::VecDeque<(String, bool, Value)>,
    active: Option<String>,
}

impl Workspace {
    pub(crate) fn queue_extension_dialog(&mut self, request: String, save: bool, options: Value) {
        let dialogs = &mut self.extension_ui.dialogs;
        if dialogs.pending.len() >= 8 {
            if let Some(host) = &self.node_ext_host { host.respond_file_dialog(&request, &[]); }
            return;
        }
        dialogs.pending.push_back((request, save, options));
    }

    pub(crate) fn show_extension_dialog(&mut self, cx: &mut Context<Self>) {
        let dialogs = &mut self.extension_ui.dialogs;
        if dialogs.active.is_some() || self.ext_quick_pick.is_some() || self.ext_input_box.is_some() { return; }
        let Some((request, save, options)) = dialogs.pending.pop_front() else { return };
        dialogs.active = Some(request.clone());
        let cwd = PathBuf::from(&self.project_path);
        cx.spawn(async move |this, cx| {
            let default = options["defaultPath"].as_str().map(PathBuf::from)
                .filter(|p| p.is_absolute() && !p.to_string_lossy().starts_with("\\\\"));
            let folder = default.as_deref().and_then(|p| if p.is_dir() { Some(p) } else { p.parent() })
                .filter(|p| p.is_dir()).unwrap_or(&cwd);
            let files = options["canSelectFiles"] != false;
            let folders = options["canSelectFolders"] == true;
            let multiple = options["canSelectMany"] == true;
            let title: String = options["title"].as_str().unwrap_or("Open").chars().filter(|c| !c.is_control()).take(160).collect();
            let result: Vec<PathBuf> = if save {
                let name = default.as_deref().filter(|p| !p.is_dir()).and_then(|p| p.file_name()).and_then(|s|s.to_str());
                let picker = cx.update(|app| app.prompt_for_new_path(folder, name));
                match picker {
                    Ok(picker) => picker.await.ok().and_then(Result::ok).flatten().into_iter().collect(),
                    Err(_) => Vec::new(),
                }
            } else if !multiple && files != folders {
                let folder = folder.to_path_buf();
                let filters: Vec<_> = options["filters"].as_object().into_iter().flatten().take(32)
                    .filter_map(|(label, extensions)| {
                        let specs = extensions.as_array()?.iter().filter_map(Value::as_str).take(32)
                            .filter(|v| !v.is_empty() && v.len() <= 64 && (*v == "*" || v.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_'))))
                            .map(|v| format!("*.{v}")).collect::<Vec<_>>().join(";");
                        (!specs.is_empty()).then(|| (label.chars().filter(|c| !c.is_control()).take(100).collect::<String>(), specs))
                    }).collect();
                cx.background_executor().spawn(async move {
                    if folders { crate::native_dialogs::pick_folder(&title, Some(&folder)) }
                    else {
                        let filters: Vec<_> = filters.iter().map(|(name, spec)| (name.as_str(), spec.as_str())).collect();
                        crate::native_dialogs::pick_file(&title, &filters, Some(&folder))
                    }
                }).await.into_iter().collect()
            } else if files || folders {
                let picker = cx.update(|app| app.prompt_for_paths(gpui::PathPromptOptions {
                    files, directories: folders, multiple, prompt: Some(title.into()),
                }));
                match picker {
                    Ok(picker) => picker.await.ok().and_then(Result::ok).flatten().unwrap_or_default(),
                    Err(_) => Vec::new(),
                }
            } else { Vec::new() };
            let _ = this.update(cx, |ws, cx| {
                if ws.extension_ui.dialogs.active.as_ref() != Some(&request) { return; }
                ws.extension_ui.dialogs.active = None;
                if let Some(host) = &ws.node_ext_host { host.respond_file_dialog(&request, &result); }
                cx.notify();
            });
        }).detach();
    }
}
