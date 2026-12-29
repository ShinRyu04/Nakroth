use super::*;
use vsix_ext::node_host::{HostTextEdit, QuickPickItemData};

pub(super) struct EditPrompt {
    prompt: String,
    request: u32,
    edits: Vec<HostTextEdit>,
    versions: HashMap<PathBuf, (u64, u64)>,
}

fn version(tabs: &[OpenTab], path: &std::path::Path) -> Option<(u64, u64)> {
    let tab = tabs.iter().find(|tab| tab.path == path)?;
    let OpenDocumentKind::Code(editor) = &tab.kind else { return None };
    (!editor.buffer.read_only).then_some((editor.buffer.id.0, editor.buffer.version))
}

impl Workspace {
    pub(crate) fn prompt_extension_edits(&mut self, request: u32, edits: Vec<HostTextEdit>) {
        let Some(host) = &self.node_ext_host else { return };
        if edits.is_empty() || self.ext_quick_pick.is_some() || self.ext_input_box.is_some()
            || self.extension_ui.edit_prompt.is_some() || !self.pending_tab_close.is_empty() {
            host.edits_applied(request, false);
            return;
        }
        let mut versions = HashMap::new();
        for edit in &edits {
            let path = std::path::Path::new(&edit.path);
            if versions.contains_key(path) { continue; }
            let Some(current) = version(&self.open_tabs, path) else {
                host.edits_applied(request, false);
                return;
            };
            versions.insert(path.to_owned(), current);
        }
        let prompt = format!("edit-{}", uuid::Uuid::new_v4());
        let mut items = vec![
            QuickPickItemData { index: 0, label: "Cancel".into(), description: String::new(), detail: String::new() },
            QuickPickItemData { index: 1, label: "Apply once".into(), description: format!("{} file(s)", versions.len()), detail: String::new() },
        ];
        for (i, edit) in edits.iter().enumerate() {
            let sample: String = edit.new_text.chars().take(160).flat_map(char::escape_default).collect();
            items.push(QuickPickItemData {
                index: i + 2, label: edit.path.clone(),
                description: format!("{}:{} to {}:{}", edit.start_line.saturating_add(1), edit.start_char.saturating_add(1),
                    edit.end_line.saturating_add(1), edit.end_char.saturating_add(1)),
                detail: if sample.is_empty() { "Delete selection".into() } else { sample },
            });
        }
        self.ext_quick_pick = Some(crate::ExtQuickPickModal {
            request_id: prompt.clone(), title: format!("Apply {} extension edit(s)?", edits.len()),
            placeholder: "Review the changes, then choose Apply once or Cancel".into(),
            filter: String::new(), selected_visible_idx: 0, items,
        });
        self.extension_ui.edit_prompt = Some(EditPrompt { prompt, request, edits, versions });
        self.input_target = InputTarget::ExtQuickPickSearch;
    }

    pub(crate) fn answer_extension_edits(&mut self, prompt: &str, choice: Option<usize>) -> bool {
        if !self.extension_ui.edit_prompt.as_ref().is_some_and(|edit| edit.prompt == prompt) { return false; }
        let Some(pending) = self.extension_ui.edit_prompt.take() else { return false };
        let applied = choice == Some(1) && self.pending_tab_close.is_empty()
            && pending.versions.iter().all(|(path, old)| version(&self.open_tabs, path) == Some(*old))
            && self.apply_extension_edits(&pending.edits);
        if let Some(host) = &self.node_ext_host { host.edits_applied(pending.request, applied); }
        self.input_target = InputTarget::None;
        true
    }
}
