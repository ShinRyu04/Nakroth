use super::*;

#[derive(Default)]
pub(super) struct Tree {
    children: HashMap<String, Vec<Value>>,
    expanded: HashSet<String>,
    collapsed: HashSet<String>,
    selected: Vec<String>,
    anchor: Option<String>,
    can_select_many: bool,
    can_resolve: bool,
    resolved: HashSet<String>,
    pending: std::collections::VecDeque<String>,
    fetching: HashSet<String>,
    show_collapse_all: bool,
    draggable: bool,
    accepts_drop: bool,
    expand_levels: HashMap<String, u8>,
    reveal: Option<(String, bool)>,
    scroll: gpui::UniformListScrollHandle,
    pub(super) focused: bool,
    cursor: Option<String>,
    context_menu: Option<(String, usize)>,
    resolving: HashSet<String>,
    accepts_files: bool,
    message: String,
    error: String,
    loading: bool,
    visible: bool,
}

#[test]
fn deep_and_large_tree_keeps_last_row_reachable() {
    let mut tree = Tree { can_select_many:true, ..Default::default() };
    tree.children.insert(String::new(), (0..2100).map(|n| serde_json::json!({"handle":n.to_string()})).collect());
    for id in 2099..2199 {
        tree.expanded.insert(id.to_string());
        tree.children.insert(id.to_string(), vec![serde_json::json!({"handle":(id+1).to_string()})]);
    }
    tree.expanded.insert("2199".into());
    tree.children.insert("2199".into(), vec![serde_json::json!({"handle":"2099"})]);
    let mut rows = Vec::new();
    tree.flatten("", 0, &mut rows);
    assert_eq!(rows.len(), 2200);
    assert_eq!(rows.last().unwrap().0, 100);
    tree.select("2099", false, false);
    tree.select("2199", false, true);
    assert_eq!(tree.selected.len(), 101);
}

#[test]
fn tree_refresh_removes_stale_descendants_and_selection() {
    let mut tree = Tree::default();
    tree.children.insert(String::new(), vec![serde_json::json!({"handle":"a","collapsibleState":1})]);
    tree.children.insert("a".into(), vec![serde_json::json!({"handle":"b"})]);
    tree.children.insert("b".into(), vec![serde_json::json!({"handle":"c"})]);
    tree.expanded.extend(["a".to_owned(), "b".to_owned()]);
    tree.select("c", false, false);
    tree.resolving.insert("c".into());
    tree.replace_rows("", &[serde_json::json!({"handle":"a","collapsibleState":0})]);
    assert!(tree.selected.is_empty() && tree.anchor.is_none() && tree.cursor.is_none());
    assert!(tree.expanded.is_empty() && tree.children.is_empty() && tree.resolving.is_empty());
}

struct DragItems {
    source: String,
    handles: Vec<String>,
    label: String,
}

impl Tree {
    fn reset_requests(&mut self) {
        self.pending.clear();
        self.fetching.clear();
        self.resolved.clear();
        self.resolving.clear();
        self.context_menu = None;
    }

    fn fetch_next(&mut self, host: &vsix_ext::node_host::NodeExtensionHost, view: &str) {
        while self.fetching.len() < 32 {
            let Some(id) = self.pending.pop_front() else { break };
            if !self.expanded.contains(&id) || self.fetching.contains(&id) { continue; }
            host.request_tree(view, "expand", Some(&id));
            self.fetching.insert(id);
        }
    }

    fn toggle_expansion(&mut self, host: &vsix_ext::node_host::NodeExtensionHost, view: &str, handle: &str) {
        if self.expanded.insert(handle.into()) {
            self.collapsed.remove(handle);
            self.pending.push_front(handle.to_owned());
        } else {
            self.expanded.remove(handle);
            self.collapsed.insert(handle.to_owned());
            self.fetching.remove(handle);
            self.expand_levels.remove(handle);
            host.request_tree(view, "collapse", Some(handle));
        }
        self.fetch_next(host, view);
    }

    fn remove_branch(&mut self, id: String) {
        let mut removed = vec![id];
        while let Some(key) = removed.pop() {
            if let Some(children) = self.children.remove(&key) {
                removed.extend(children.iter().filter_map(|row| row["handle"].as_str().map(str::to_owned)));
            }
            self.expanded.remove(&key);
            self.collapsed.remove(&key);
            self.expand_levels.remove(&key);
            self.resolved.remove(&key);
            self.resolving.remove(&key);
            if self.cursor.as_ref() == Some(&key) { self.cursor = None; }
            if self.context_menu.as_ref().is_some_and(|(target, _)| target == &key) { self.context_menu = None; }
            self.fetching.remove(&key);
            self.selected.retain(|h| h != &key);
            if self.anchor.as_ref() == Some(&key) { self.anchor = None; }
            if self.reveal.as_ref().is_some_and(|(target, _)| target == &key) { self.reveal = None; }
        }
    }

    fn replace_rows(&mut self, parent: &str, rows: &[Value]) {
        let new: HashSet<_> = rows.iter().filter_map(|row| row["handle"].as_str()).collect();
        for row in self.children.remove(parent).unwrap_or_default() {
            if let Some(key) = row["handle"].as_str() {
                self.resolved.remove(key);
                if !new.contains(key) { self.remove_branch(key.to_owned()); }
            }
        }
        for row in rows {
            let Some(key) = row["handle"].as_str() else { continue };
            if row["collapsibleState"].as_u64().unwrap_or_default() != 0 && self.expanded.contains(key) { continue; }
            self.expand_levels.remove(key);
            self.expanded.remove(key);
            if row["collapsibleState"].as_u64().unwrap_or_default() == 0 { self.collapsed.remove(key); }
            self.fetching.remove(key);
            for child in self.children.remove(key).unwrap_or_default() {
                if let Some(id) = child["handle"].as_str() { self.remove_branch(id.to_owned()); }
            }
        }
    }

    fn select(&mut self, handle: &str, toggle: bool, extend: bool) {
        self.cursor = Some(handle.to_owned());
        if self.can_select_many && extend {
            let mut visible = Vec::new();
            self.flatten("", 0, &mut visible);
            let find = |id: &str| visible.iter().position(|(_, item)| item["handle"] == id);
            if let (Some(start), Some(end)) = (self.anchor.as_deref().and_then(&find), find(handle)) {
                let range = visible[start.min(end)..=start.max(end)].iter()
                    .filter_map(|(_,item)| item["handle"].as_str().map(str::to_owned)).collect::<Vec<_>>();
                if toggle {
                    let mut seen: HashSet<_> = self.selected.iter().cloned().collect();
                    self.selected.extend(range.into_iter().filter(|id| seen.insert(id.clone())));
                } else { self.selected = range; }
                return;
            }
        }
        self.anchor = Some(handle.to_owned());
        if self.can_select_many && toggle {
            if let Some(i) = self.selected.iter().position(|id| id == handle) {
                self.selected.remove(i);
                return;
            }
        } else { self.selected.clear(); }
        self.selected.push(handle.to_owned());
    }

    fn flatten<'a>(&'a self, parent: &str, depth: usize, rows: &mut Vec<(usize, &'a Value)>) {
        let mut seen = HashSet::new();
        let mut pending = vec![(depth, self.children.get(parent).into_iter().flatten())];
        while let Some((depth, siblings)) = pending.last_mut() {
            let Some(node) = siblings.next() else { pending.pop(); continue };
            let Some(handle) = node["handle"].as_str() else { continue };
            if !seen.insert(handle) { continue; }
            let level = *depth;
            rows.push((level, node));
            if self.expanded.contains(handle) && !self.fetching.contains(handle) {
                pending.push((level + 1, self.children.get(handle).into_iter().flatten()));
            }
        }
    }
}

impl Workspace {
    pub(crate) fn sync_tree_visibility(&mut self) {
        let changes: Vec<_> = self
            .extension_ui
            .trees
            .iter()
            .filter_map(|(view, tree)| {
                let visible =
                    self.view_is_selected(view) && self.side_views().any(|(_, v)| v.view == *view);
                (visible != tree.visible).then(|| (view.clone(), visible))
            })
            .collect();
        for (id, visible) in changes {
            if let Some(tree) = self.extension_ui.trees.get_mut(&id) {
                tree.visible = visible;
                if !visible { tree.focused = false; }
                tree.reset_requests();
            }
            if let Some(host) = &self.node_ext_host {
                host.request_tree(&id, if visible { "open" } else { "hide" }, None);
            }
        }
    }

    pub(super) fn open_tree(&mut self, view: &str) {
        self.ensure_lazy_node_ext_host();
        self.focus_tree_rows(view);
        let tree = self.extension_ui.trees.entry(view.into()).or_default();
        tree.visible = true;
        tree.focused = true;
        tree.reset_requests();
        if let Some(host) = &self.node_ext_host {
            tree.loading = true;
            host.request_tree(view, "open", None);
        } else {
            tree.error = "Extension host unavailable".into();
        }
    }

    pub(crate) fn receive_tree(&mut self, view: String, parent: Option<String>, data: Value) {
        if data["event"] == "$disposeTree" {
            self.extension_ui.trees.remove(&view);
            self.extension_ui.forget_meta(&view);
            return;
        }
        match data["event"].as_str() {
            Some("$setTitle") => {
                self.update_tree_meta(&view, "title", &data["payload"]);
                self.update_tree_meta(&view, "description", &data["options"]);
                return;
            }
            Some("$setDescription") => {
                self.update_tree_meta(&view, "description", &data["payload"]);
                return;
            }
            Some("$setBadge") => {
                self.update_tree_meta(&view, "badge", &data["payload"]);
                return;
            }
            _ => {}
        }
        if data["event"] == "$reveal" {
            if !self.focus_contributed_view(&format!("{view}.focus")) { return; }
            let Some(tree) = self.extension_ui.trees.get_mut(&view) else { return; };
            tree.reveal = None;
            let Some(target) = data["payload"]["item"]["handle"].as_str() else { return; };
            for parent in data["payload"]["parentChain"].as_array().into_iter().flatten() {
                if let Some(handle) = parent["handle"].as_str() { tree.collapsed.remove(handle); tree.expanded.insert(handle.to_owned()); }
            }
            let expand = &data["options"]["expand"];
            let levels = if expand == true { 1 } else { expand.as_u64().unwrap_or_default().min(3) as u8 };
            tree.expand_levels.clear();
            if levels > 0 {
                tree.expand_levels.insert(target.into(), levels);
                tree.collapsed.remove(target);
                tree.expanded.insert(target.to_owned());
            }
            tree.reveal = Some((target.to_owned(), data["options"]["select"] != false));
            return;
        }
        let tree = self.extension_ui.trees.entry(view.clone()).or_default();
        match data["event"].as_str() {
            Some("$options") => {
                tree.can_select_many = data["options"]["canSelectMany"] == true;
                tree.can_resolve = data["options"]["canResolve"] == true;
                tree.show_collapse_all = data["options"]["showCollapseAll"] == true;
                tree.accepts_drop = data["options"]["hasHandleDrop"] == true;
                tree.draggable = data["options"]["hasHandleDrag"] == true || tree.accepts_drop;
                tree.accepts_files = tree.accepts_drop && data["options"]["dropMimeTypes"].as_array().into_iter().flatten()
                    .filter_map(Value::as_str).any(|mime| matches!(mime.to_ascii_lowercase().as_str(), "files" | "text/uri-list" | "text/*" | "*/*"));
                if !tree.can_select_many { tree.selected.truncate(1); }
            }
            Some("$canResolve") => tree.can_resolve = true,
            Some("$resolveFailed") => {
                if let Some(id) = parent { tree.resolving.remove(&id); }
            }
            Some("$resolved") => {
                let Some(id) = parent else { return };
                if !tree.resolving.remove(&id) || data["payload"]["handle"] != id { return; }
                tree.resolved.insert(id.clone());
                if let Some(row) = tree.children.values_mut().flatten().find(|row| row["handle"] == id) {
                    for field in ["tooltip", "command"] {
                        if row[field].is_null() { row[field] = data["payload"][field].clone(); }
                    }
                }
            }
            Some("$refresh") if tree.visible => {
                tree.reset_requests();
                if let Some(host) = &self.node_ext_host {
                    host.request_tree(&view, "open", None);
                }
            }
            Some("$setMessage") => {
                tree.message = data["payload"]
                    .as_str()
                    .or_else(|| data["payload"]["value"].as_str())
                    .unwrap_or_default()
                    .to_owned()
            }
            Some("$collapse") => {
                tree.reset_requests();
                tree.expand_levels.clear();
                tree.collapsed.extend(tree.expanded.drain());
                tree.pending.clear();
                tree.fetching.clear();
                tree.reveal = None;
            }
            Some(_) => {}
            None => {
                if let Some(key) = parent.as_ref() {
                    if !tree.fetching.remove(key) || !tree.expanded.contains(key) { return; }
                } else {
                    tree.reset_requests();
                }
                tree.loading = false;
                if parent.is_none() { tree.error.clear(); }
                if let Some(error) = data["error"].as_str() {
                    tree.reveal = None;
                    tree.error = error.to_owned();
                }
                let mut seen = HashSet::new();
                if let Some(key) = parent.as_deref() {
                    seen.extend(tree.children.iter().filter(|(p, _)| p.as_str() != key)
                        .flat_map(|(_, rows)| rows).filter_map(|row| row["handle"].as_str()));
                }
                let rows: Vec<_> = data.as_array().into_iter().flatten()
                    .filter(|n| n["handle"].as_str().is_some_and(|key| !key.is_empty()
                        && parent.as_deref() != Some(key) && seen.insert(key)))
                    .cloned().collect();
                if data.as_array().is_some_and(|items| items.len() != rows.len()) {
                    tree.error = "Duplicate or invalid tree item handle".into();
                }
                let old_selection = tree.selected.len();
                let old_focus = tree.cursor.is_some();
                tree.replace_rows(parent.as_deref().unwrap_or_default(), &rows);
                if let Some(host) = &self.node_ext_host {
                    if old_selection != tree.selected.len() || old_focus != tree.cursor.is_some() {
                        host.sync_tree_selection(&view, tree.cursor.as_deref(), &tree.selected);
                    }
                }
                let levels = parent.as_ref().and_then(|key| tree.expand_levels.remove(key)).unwrap_or_default();
                if levels > 1 {
                    for child in rows.iter().filter(|r| r["collapsibleState"].as_u64().unwrap_or_default() > 0) {
                        if let Some(id) = child["handle"].as_str() {
                            tree.collapsed.remove(id);
                            tree.expanded.insert(id.to_owned());
                            tree.expand_levels.insert(id.to_owned(), levels - 1);
                        }
                    }
                }
                for row in &rows {
                    let Some(handle) = row["handle"].as_str() else { continue };
                    let state = row["collapsibleState"].as_u64().unwrap_or_default();
                    if state > 0 && ((state == 2 && !tree.collapsed.contains(handle)) || tree.expanded.contains(handle)) {
                        tree.expanded.insert(handle.to_owned());
                        tree.pending.push_back(handle.to_owned());
                    }
                }
                tree.children.insert(parent.unwrap_or_default(), rows);
                if let Some(host) = &self.node_ext_host { tree.fetch_next(host, &view); }
                if let Some((target, select)) = tree.reveal.as_ref() {
                    let mut visible = Vec::new();
                    tree.flatten("", 0, &mut visible);
                    let index = visible.iter().position(|(_, row)| row["handle"] == target.as_str());
                    if let Some(index) = index {
                        tree.scroll.scroll_to_item(index, gpui::ScrollStrategy::Center);
                        tree.cursor = Some(target.clone());
                        if *select && (tree.selected.len() != 1 || tree.selected.first() != Some(target)) {
                            tree.selected = vec![target.clone()];
                            tree.anchor = Some(target.clone());
                            if let Some(host) = &self.node_ext_host {
                                host.request_tree(&view, "select", Some(target));
                            }
                        }
                        tree.reveal = None;
                    }
                }
            }
        }
    }

    fn toggle_tree_checkbox(&mut self, view: &str, handle: &str) {
        let Some(tree) = self.extension_ui.trees.get_mut(view) else { return; };
        let Some(item) = tree.children.values_mut().flatten().find(|row| row["handle"] == handle) else { return; };
        let Some(checked) = item["checkbox"]["isChecked"].as_bool() else { return; };
        if let Some(host) = &self.node_ext_host {
            item["checkbox"]["isChecked"] = Value::Bool(!checked);
            host.request_tree(view, if checked { "uncheck" } else { "check" }, Some(handle));
        }
    }

    fn choose_tree_item(&mut self, view: &str, node: &Value, toggle: bool, extend: bool) {
        let Some(handle) = node["handle"].as_str() else {
            return;
        };
        let Some(tree) = self.extension_ui.trees.get_mut(view) else {
            return;
        };
        tree.reveal = None;
        tree.select(handle, toggle, extend);
        if let Some(host) = &self.node_ext_host {
            host.select_tree_items(view, handle, &tree.selected);
            if tree.can_select_many && (toggle || extend) { return; }
            if node["collapsibleState"].as_u64().unwrap_or_default() > 0 {
                tree.toggle_expansion(host, view, handle);
            }
        }
        if let Some(command) = node["command"]["id"].as_str() {
            self.execute_extension_command_args(
                command,
                node["command"]["arguments"]
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or_default(),
            );
        }
    }

    fn focus_tree_rows(&mut self, view: &str) {
        self.input_target = InputTarget::None;
        for (id, tree) in &mut self.extension_ui.trees {
            tree.focused = id == view;
            tree.context_menu = None;
        }
    }

    fn tree_actions(&self, view: &str, node: &Value) -> Vec<&vsix_ext::runtime::TreeAction> {
        let mut keys = self.extension_ui.context.clone();
        keys.insert("view".into(), Value::from(view));
        keys.remove("viewItem");
        if let Some(context) = node["contextValue"].as_str().filter(|s| !s.is_empty()) {
            keys.insert("viewItem".into(), Value::from(context));
        }
        let mut actions: Vec<_> = self.vsix_runtime.installed_metas.iter()
            .filter(|meta| !meta.js_disabled && meta.main_js.is_some())
            .flat_map(|meta| &meta.tree_actions)
            .filter(|action| matches_when(&action.when, &keys) && matches_when(&action.enablement, &keys)).collect();
        actions.sort_by_key(|action| action.order);
        actions
    }

    fn run_tree_action(&mut self, view: &str, target: &str, command: &str) {
        let Some(tree) = self.extension_ui.trees.get(view) else { return };
        let Some(node) = tree.children.values().flatten().find(|n| n["handle"] == target) else { return };
        if !self.tree_actions(view, node).iter().any(|action| action.command == command) { return; }
        let arg = |id: &str| serde_json::json!({"$treeViewId":view,"$treeItemHandle":id});
        let mut args = vec![arg(target)];
        if tree.can_select_many {
            let selected = if tree.selected.iter().any(|id| id == target) {
                tree.selected.iter().map(|id| arg(id)).collect()
            } else { vec![arg(target)] };
            args.push(Value::Array(selected));
        }
        self.focus_tree_rows(view);
        self.execute_extension_command_args(command, &args);
    }

    pub(crate) fn extension_tree_key(&mut self, key: &str, ctrl: bool, shift: bool, held: bool) -> bool {
        let Some((view, tree)) = self.extension_ui.trees.iter().find(|(view,tree)|
            tree.focused && tree.visible && self.view_is_selected(view)) else { return false };
        let view = view.clone();
        if key == "f5" && !ctrl && !shift {
            if !held { self.open_tree(&view); }
            return true;
        }
        if ctrl && !matches!(key, "a" | "space" | "up" | "down" | "home" | "end") { return false; }
        if let Some((target, index)) = tree.context_menu.clone() {
            let Some(node) = tree.children.values().flatten().find(|n| n["handle"] == target) else { return false };
            let actions = self.tree_actions(&view, node);
            if key == "enter" {
                if let Some(action) = actions.get(index).filter(|_| !held) {
                    let command = action.command.clone();
                    self.run_tree_action(&view, &target, &command);
                }
                return true;
            }
            let last = actions.len().saturating_sub(1);
            let menu = match key {
                "up" => Some((target, index.saturating_sub(1))),
                "down" => Some((target, (index+1).min(last))),
                "escape" => None,
                _ => return false,
            };
            if let Some(tree) = self.extension_ui.trees.get_mut(&view) { tree.context_menu = menu; }
            return true;
        }
        let mut rows = Vec::new();
        tree.flatten("", 0, &mut rows);
        if rows.is_empty() { return false; }
        let current = rows.iter().position(|(_, row)| row["handle"].as_str() == tree.cursor.as_deref());
        let index = current.unwrap_or(0);
        let (level, node) = rows[index];
        let Some(handle) = node["handle"].as_str() else { return false };
        let handle = handle.to_owned();
        let branch = node["collapsibleState"].as_u64().unwrap_or_default() > 0;
        let expanded = tree.expanded.contains(&handle);
        let next = match key {
            "up" => index.saturating_sub(1),
            "down" => current.map_or(0, |i| (i+1).min(rows.len()-1)),
            "home" => 0,
            "end" => rows.len()-1,
            "left" if !expanded => rows[..index].iter().rposition(|(depth,_)| *depth < level).unwrap_or(index),
            "right" if expanded => if rows.get(index+1).is_some_and(|(depth,_)| *depth > level) { index+1 } else { index },
            "left" | "right" => {
                if branch && !held {
                    if let (Some(host), Some(tree)) = (&self.node_ext_host, self.extension_ui.trees.get_mut(&view)) {
                        tree.toggle_expansion(host, &view, &handle);
                    }
                }
                return true;
            }
            "enter" => {
                let node = node.clone();
                if !held { self.choose_tree_item(&view, &node, false, false); }
                return true;
            }
            "space" if !ctrl && node["checkbox"]["isChecked"].is_boolean() => {
                if !held { self.toggle_tree_checkbox(&view, &handle); }
                return true;
            }
            "space" => index,
            "a" if ctrl && tree.can_select_many => {
                let selected = rows.iter().filter_map(|(_, n)| n["handle"].as_str().map(str::to_owned)).collect();
                if let Some(tree) = self.extension_ui.trees.get_mut(&view) {
                    tree.selected = selected;
                    tree.cursor = Some(handle.clone());
                    if let Some(host) = &self.node_ext_host { host.select_tree_items(&view, &handle, &tree.selected); }
                }
                return true;
            }
            "f10" if shift => {
                if !self.tree_actions(&view, node).is_empty() {
                    if let Some(tree) = self.extension_ui.trees.get_mut(&view) { tree.context_menu = Some((handle,0)); }
                }
                return true;
            }
            _ => return false,
        };
        let Some(id) = rows[next].1["handle"].as_str().map(str::to_owned) else { return false };
        if let Some(tree) = self.extension_ui.trees.get_mut(&view) {
            tree.reveal = None;
            if ctrl && !shift && key != "space" { tree.cursor = Some(id.clone()); }
            else { tree.select(&id, ctrl, shift); }
            tree.scroll.scroll_to_item(next, gpui::ScrollStrategy::Center);
            if let Some(host) = &self.node_ext_host { host.select_tree_items(&view, &id, &tree.selected); }
        }
        true
    }

    pub(super) fn render_tree(&self, view: &str, cx: &mut Context<Self>) -> Div {
        let blur = view.to_owned();
        let mut body = v_flex().size_full().min_h_0().relative()
            .on_mouse_down_out(cx.listener(move |ws, _, _, cx| {
                if let Some(tree) = ws.extension_ui.trees.get_mut(&blur) {
                    if tree.focused || tree.context_menu.is_some() {
                        tree.focused = false;
                        tree.context_menu = None;
                        cx.notify();
                    }
                }
            }));
        let id = view.to_string();
        body = body.child(
            div()
                .px(px(10.))
                .py(px(5.))
                .text_color(self.theme.text_secondary)
                .cursor_pointer()
                .child("Refresh")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |ws, _, _, cx| {
                        ws.open_tree(&id);
                        cx.notify();
                    }),
                ),
        );
        let Some(tree) = self.extension_ui.trees.get(view) else {
            return body;
        };
        if tree.show_collapse_all {
            let key = view.to_owned();
            body = body.child(div().px(px(10.)).py(px(4.)).cursor_pointer()
                .text_color(self.theme.text_secondary).child("Collapse All")
                .on_mouse_down(MouseButton::Left, cx.listener(move |ws, _, _, cx| {
                    if let Some(tree) = ws.extension_ui.trees.get_mut(&key) {
                        tree.reveal = None;
                        tree.pending.clear();
                        tree.fetching.clear();
                        tree.expand_levels.clear();
                        for handle in tree.expanded.drain() {
                            if let Some(host) = &ws.node_ext_host { host.request_tree(&key, "collapse", Some(&handle)); }
                            tree.collapsed.insert(handle);
                        }
                    }
                    cx.notify();
                })));
        }
        let mut rows = Vec::new();
        tree.flatten("", 0, &mut rows);
        if !tree.message.is_empty() {
            body = body.child(div().px(px(10.)).py(px(5.)).child(tree.message.clone()));
        }
        if !tree.error.is_empty() {
            body = body.child(div().px(px(10.)).py(px(5.)).child(tree.error.clone()));
        }
        if rows.is_empty() && tree.message.is_empty() && tree.error.is_empty() {
            body = body.child(div().px(px(10.)).child(if tree.loading {
                "Loading…"
            } else {
                "No items"
            }));
        }
        let destination = view.to_owned();
        let files_view = destination.clone();
        let list_view = destination.clone();
        let entity = cx.entity().downgrade();
        let list = gpui::uniform_list(gpui::SharedString::from(format!("tree-{view}")), rows.len(), move |range, _, app| {
            entity.update(app, |ws,cx| ws.render_tree_rows(&list_view, range, cx)).unwrap_or_default()
        }).track_scroll(tree.scroll.clone()).size_full();
        body = body.child(div().flex_1().min_h_0().overflow_hidden().child(list)
            .when(tree.accepts_drop, |el| el.on_drop(cx.listener(move |ws, drag: &DragItems, _, cx| {
                cx.stop_propagation();
                if let Some(host) = &ws.node_ext_host { host.drop_tree_items(&drag.source, &drag.handles, &destination, None); }
            })))
            .when(tree.accepts_files, |el| el.on_drop(cx.listener(move |ws, paths: &gpui::ExternalPaths, _, cx| {
                cx.stop_propagation();
                if let Some(host) = &ws.node_ext_host { host.drop_tree_files(paths.paths(), &files_view, None); }
            }))));
        if let Some((target, index)) = &tree.context_menu {
            if let Some((_, node)) = rows.iter().find(|(_, node)| node["handle"] == target.as_str()) {
                let actions = self.tree_actions(view, node);
                if !actions.is_empty() {
                    let menu = v_flex().absolute().top(px(28.)).right(px(6.)).occlude().p(px(4.))
                        .bg(self.theme.bg_popover).border_1().border_color(self.theme.border_hairline)
                        .children(actions.iter().enumerate().map(|(i, action)| {
                            let id = view.to_owned();
                            let handle = target.clone();
                            let command = action.command.clone();
                            div().px(px(8.)).py(px(5.)).cursor_pointer()
                                .when(i == *index, |button| button.bg(self.project_palette().subtle_bg))
                                .hover(|button| button.bg(self.theme.bg_elevated))
                                .child(action.title.clone())
                                .on_mouse_down(MouseButton::Left, cx.listener(move |ws, _, _, cx| {
                                    cx.stop_propagation();
                                    ws.run_tree_action(&id, &handle, &command);
                                    cx.notify();
                                }))
                        }));
                    body = body.child(menu);
                }
            }
        }
        body
    }

    fn render_tree_rows(&self, view: &str, range: std::ops::Range<usize>, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let Some(tree) = self.extension_ui.trees.get(view) else { return Vec::new() };
        let mut rows = Vec::new();
        tree.flatten("", 0, &mut rows);
        let mut list = Vec::with_capacity(range.len());
        let mut actions_by_context = HashMap::new();
        for &(depth, node) in rows.get(range).unwrap_or_default() {
            let Some(handle) = node["handle"].as_str() else {
                continue;
            };
            let name = node["label"]["label"]
                .as_str()
                .or_else(|| node["label"].as_str())
                .or_else(|| node["label"]["label"]["value"].as_str())
                .or_else(|| node["accessibilityInformation"]["label"].as_str())
                .or_else(|| node["resourceUri"]["path"].as_str().and_then(|s| s.rsplit('/').next()))
                .unwrap_or(handle);
            let indicator = if node["collapsibleState"].as_u64().unwrap_or(0) == 0 {
                ""
            } else if tree.expanded.contains(handle) {
                "⌄"
            } else {
                "›"
            };
            let context = node["contextValue"].as_str().unwrap_or_default();
            let visible = actions_by_context.entry(context).or_insert_with(|| self.tree_actions(view, node));
            let buttons = visible.iter().filter(|action| action.inline).map(|action| {
                let command = action.command.clone();
                let view_id = view.to_owned();
                let target_handle = handle.to_owned();
                div().id(gpui::SharedString::from(format!("action-{view}-{handle}-{command}")))
                    .flex_shrink_0().px(px(5.)).py(px(3.)).rounded(px(3.))
                    .text_size(px(11.)).text_color(self.theme.accent_primary)
                    .hover(|button| button.bg(self.theme.bg_popover))
                    .child(action.title.clone())
                    .on_click(cx.listener(move |ws, _, _, cx| {
                        cx.stop_propagation();
                        ws.run_tree_action(&view_id, &target_handle, &command);
                        cx.notify();
                    }))
            }).collect::<Vec<_>>();
            let tooltip = node["tooltip"].as_str().or_else(|| node["tooltip"]["value"].as_str())
                .or_else(|| node["accessibilityInformation"]["label"].as_str())
                .filter(|s| !s.is_empty()).map(|s| s.chars().take(1024).collect::<String>());
            let id = view.to_owned();
            let item = node.clone();
            let destination = view.to_owned();
            let target = handle.to_owned();
            let preview_bg = self.theme.bg_elevated;
            let preview_fg = self.theme.text_primary;
            let menu_id = view.to_owned();
            let menu_handle = handle.to_owned();
            let file_id = menu_id.clone();
            let file_target = menu_handle.clone();
            list.push(
                h_flex()
                    .id(gpui::SharedString::from(format!("tree-{view}-{handle}")))
                    .when(tree.can_resolve && (tooltip.is_none() || node["command"].is_null()), |row| {
                        let view_id = view.to_owned();
                        let key = handle.to_owned();
                        row.on_hover(cx.listener(move |ws, hovered: &bool, _, _| {
                            let Some(tree) = ws.extension_ui.trees.get_mut(&view_id) else { return };
                            if let Some(host) = &ws.node_ext_host {
                                if *hovered && !tree.resolved.contains(&key) && tree.resolving.insert(key.clone()) {
                                    host.request_tree(&view_id, "resolve", Some(&key));
                                } else if !*hovered && tree.resolving.remove(&key) {
                                    host.request_tree(&view_id, "cancelResolve", Some(&key));
                                }
                            }
                        }))
                    })
                    .when_some(tooltip, |row, tip| row.tooltip(self.extension_tip(tip)))
                    .when(tree.draggable, |row| {
                        let handles = if tree.selected.iter().any(|h| h == handle) { tree.selected.clone() } else { vec![handle.to_owned()] };
                        let label = if handles.len() > 1 { format!("{} items", handles.len()) } else { name.to_owned() };
                        row.on_drag(DragItems { source:view.to_owned(), handles, label }, move |drag, _, _, app| {
                            app.new(|_| Tip(drag.label.clone(), preview_bg, preview_fg))
                        })
                    })
                    .when(tree.accepts_drop, |row| row.on_drop(cx.listener(move |ws, drag: &DragItems, _, cx| {
                        cx.stop_propagation();
                        if drag.source == destination && drag.handles.contains(&target) { return; }
                        if let Some(host) = &ws.node_ext_host {
                            host.drop_tree_items(&drag.source, &drag.handles, &destination, Some(&target));
                        }
                    })))
                    .when(tree.accepts_files, |row| row.on_drop(cx.listener(move |ws, paths: &gpui::ExternalPaths, _, cx| {
                        cx.stop_propagation();
                        if let Some(host) = &ws.node_ext_host { host.drop_tree_files(paths.paths(), &file_id, Some(&file_target)); }
                    })))
                    .when(!visible.is_empty(), |row| row.on_mouse_down(MouseButton::Right, cx.listener(move |ws, _, _, cx| {
                        cx.stop_propagation();
                        ws.focus_tree_rows(&menu_id);
                        if let Some(tree) = ws.extension_ui.trees.get_mut(&menu_id) {
                            tree.cursor = Some(menu_handle.clone());
                            tree.context_menu = Some((menu_handle.clone(), 0));
                        }
                        cx.notify();
                    })))
                    .when(tree.focused && tree.cursor.as_deref() == Some(handle), |row| row.border_1().border_color(self.theme.border_focus))
                    .h(px(25.))
                    .w_full()
                    .flex_shrink_0()
                    .items_center()
                    .pl(px(6. + depth.min(10) as f32 * 13.))
                    .gap(px(5.))
                    .cursor_pointer()
                    .when(tree.selected.iter().any(|id| id == handle), |r| {
                        r.bg(self.project_palette().subtle_bg)
                    })
                    .hover(|r| r.bg(self.theme.bg_elevated))
                    .child(div().w(px(12.)).child(indicator))
                    .when_some(node["checkbox"]["isChecked"].as_bool(), |row, checked| {
                        let key = handle.to_owned();
                        let view_id = view.to_owned();
                        row.child(h_flex().id(gpui::SharedString::from(format!("check-{view}-{handle}")))
                            .w(px(24.)).h(px(24.)).items_center().justify_center()
                            .when_some(node["checkbox"]["tooltip"].as_str().or_else(|| node["checkbox"]["accessibilityInformation"]["label"].as_str()),
                                |el, tip| el.tooltip(self.extension_tip(tip.to_owned())))
                            .child(if checked { "\u{2611}" } else { "\u{2610}" })
                            .on_click(cx.listener(move |ws, _, _, cx| {
                                cx.stop_propagation();
                                ws.focus_tree_rows(&view_id);
                                if let Some(tree) = ws.extension_ui.trees.get_mut(&view_id) { tree.cursor = Some(key.clone()); }
                                ws.toggle_tree_checkbox(&view_id, &key);
                                cx.notify();
                            })))
                    })
                    .child(div().truncate().child(name.to_owned()))
                    .child(
                        div()
                            .truncate()
                            .flex_1().min_w_0()
                            .text_color(self.theme.text_secondary)
                            .child(node["description"].as_str().unwrap_or_default().to_owned()),
                    )
                    .children(buttons)
                    .on_click(cx.listener(move |ws, event: &gpui::ClickEvent, _, cx| {
                        ws.focus_tree_rows(&id);
                        let modifiers = event.modifiers();
                        ws.choose_tree_item(&id, &item, modifiers.control || modifiers.platform, modifiers.shift);
                        cx.notify();
                    })).into_any_element(),
            );
        }
        list
    }
}
