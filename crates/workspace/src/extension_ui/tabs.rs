use super::*;
use serde_json::json;

#[derive(Default)]
pub(super) struct TabState {
    rows: Vec<Tab>,
    active: Option<usize>,
    split: Option<(usize, usize, bool)>,
    closing: Option<(String, Vec<String>)>,
}

struct Tab {
    id: String,
    path: PathBuf,
    title: String,
    dirty: bool,
    input: Value,
}

impl Tab {
    fn dto(&self, active: bool) -> Value {
        json!({"id": self.id, "label":self.title, "isActive":active, "isDirty":self.dirty,
            "isPinned":false, "isPreview":false, "input":self.input})
    }
}

impl TabState {
    fn groups(&self) -> Value {
        let split = self.split;
        let primary = split.map(|(left, _, _)| left).or(self.active);
        let left: Vec<_> = self.rows.iter().enumerate()
            .filter(|(i, _)| !split.is_some_and(|(left, right, _)| left != right && *i == right))
            .map(|(i, tab)| tab.dto(Some(i) == primary)).collect();
        let mut groups = vec![json!({"groupId":0,"viewColumn":0,"isActive":!split.is_some_and(|s| s.2),"tabs":left})];
        if let Some((left, right, focused)) = split {
            let tab = &self.rows[right];
            let mut dto = tab.dto(true);
            if left == right { dto["id"] = json!(format!("{}:right", tab.id)); }
            groups.push(json!({"groupId":1,"viewColumn":1,"isActive":focused,"tabs":[dto]}));
        }
        Value::Array(groups)
    }
}

impl Workspace {
    pub(crate) fn sync_extension_tabs(&mut self) {
        let Some(host) = &self.node_ext_host else { return };
        let state = &mut self.extension_ui.tabs;
        let active = self.active_tab_idx;
        let split = self.primary_tab_idx.zip(self.split_tab_idx)
            .filter(|&(left, right)| left < self.open_tabs.len() && right < self.open_tabs.len())
            .map(|(left, right)| (left, right, self.split_focused_right));
        let same = active == state.active && state.split == split && state.rows.len() == self.open_tabs.len()
            && state.rows.iter().zip(&self.open_tabs).all(|(a,b)| a.path == b.path && a.title == b.title && a.dirty == b.is_dirty);
        if !same {
            let mut previous = std::mem::take(&mut state.rows);
            let mut operations = Vec::new();
            let mut previous_active = state.active.and_then(|i| previous.get(i)).map(|t| t.id.clone());
            for (index, tab) in self.open_tabs.iter().enumerate() {
                let is_active = active == Some(index);
                let found = previous[index..].iter().position(|t| t.path == tab.path).map(|offset| index + offset);
                if let Some(old) = found {
                    if old != index {
                        let moved = previous.remove(old);
                        operations.push(json!({"kind":3,"groupId":0,"oldIndex":old,"index":index,"tabDto":moved.dto(is_active)}));
                        previous.insert(index, moved);
                    }
                    let current = &mut previous[index];
                    if current.title != tab.title || current.dirty != tab.is_dirty || (previous_active.as_ref() == Some(&current.id)) != is_active {
                        current.title.clone_from(&tab.title);
                        current.dirty = tab.is_dirty;
                        operations.push(json!({"kind":2,"groupId":0,"index":index,"tabDto":current.dto(is_active)}));
                    }
                } else {
                    let input = match &tab.kind {
                        OpenDocumentKind::Code(_) if self.extension_ui.virtual_resources.contains_key(&tab.path) => {
                            json!({"kind":1,"uri":self.extension_ui.virtual_resources[&tab.path]})
                        }
                        OpenDocumentKind::Code(_) => {
                            let mut path = tab.path.to_string_lossy().replace('\\', "/");
                            if cfg!(windows) && path.as_bytes().get(1) == Some(&b':') { path.insert(0, '/'); }
                            let scheme = if tab.path.is_absolute() { "file" } else { "untitled" };
                            json!({"kind":1,"uri":{"$mid":1,"scheme":scheme,"path":path,"authority":"","query":"","fragment":""}})
                        }
                        OpenDocumentKind::ExtensionWebview { view_type, .. } => json!({"kind":7,"viewType":view_type}),
                        _ => json!({"kind":0}),
                    };
                    let entry = Tab { id: uuid::Uuid::new_v4().to_string(), path: tab.path.clone(), title: tab.title.clone(), dirty: tab.is_dirty, input };
                    operations.push(json!({"kind":0,"groupId":0,"index":index,"tabDto":entry.dto(is_active)}));
                    previous.insert(index, entry);
                }
                if is_active { previous_active = None; }
            }
            while previous.len() > self.open_tabs.len() {
                if let Some(tab) = previous.pop() {
                    operations.push(json!({"kind":1,"groupId":0,"index":previous.len(),"tabDto":tab.dto(false)}));
                }
            }
            state.rows = previous;
            state.active = active;
            if split.is_some() || state.split.is_some() {
                state.split = split;
                host.send_tab_groups(state.groups());
            } else if !operations.is_empty() {
                host.send_tab_operations(operations);
            }
        }
        if self.pending_tab_close.is_empty() {
            if let Some((request, ids)) = state.closing.take() {
                let closed = !state.rows.iter().any(|row| ids.contains(&row.id));
                host.respond_tab_close(&request, closed);
            }
        }
    }

    pub(crate) fn close_extension_tabs(&mut self, request: String, group: bool, ids: &Value) {
        self.sync_extension_tabs();
        let Some(host) = &self.node_ext_host else { return };
        let state = &mut self.extension_ui.tabs;
        let mut indices = Vec::new();
        let targets = ids.as_array().map(Vec::as_slice).unwrap_or_default();
        let mirror = state.split.filter(|(left, right, _)| left == right).map(|(_, i, _)| i);
        if let Some(i) = mirror {
            let second = format!("{}:right", state.rows[i].id);
            if (group && targets == [json!(1)]) || (!group && targets == [json!(second)]) {
                self.split_tab_idx = None;
                self.primary_tab_idx = None;
                self.split_focused_right = false;
                host.respond_tab_close(&request, true);
                self.sync_extension_tabs();
                return;
            }
        }
        if group {
            if targets.iter().any(|id| *id != 0 && (*id != 1 || state.split.is_none())) {
                host.respond_tab_close(&request, false);
                return;
            }
            let right = state.split.map(|s| s.1);
            if targets.contains(&json!(0)) {
                indices.extend((0..state.rows.len()).filter(|&i| Some(i) != right));
            }
            if targets.contains(&json!(1)) { indices.extend(right); }
        } else {
            for id in targets {
                let Some(index) = state.rows.iter().position(|row| id.as_str() == Some(row.id.as_str())) else {
                    host.respond_tab_close(&request, false);
                    return;
                };
                indices.push(index);
            }
        }
        if indices.is_empty() || state.closing.is_some() || !self.pending_tab_close.is_empty() {
            host.respond_tab_close(&request, false);
            return;
        }
        indices.sort_unstable_by(|a,b| b.cmp(a));
        indices.dedup();
        state.closing = Some((request, indices.iter().map(|&i| state.rows[i].id.clone()).collect()));
        self.request_tab_close(indices);
        self.sync_extension_tabs();
    }
}
