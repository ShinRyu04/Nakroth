use crate::{
    center_views, panels::LeftRailActivity, InputTarget, NakrothRootWindow as Workspace,
    OpenDocumentKind, OpenTab, StandalonePage,
};
use gpui::{div, img, prelude::*, px, svg, AnyView, App, Context, Div, MouseButton, Rgba, Window};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use theme_core::WorkspaceMode;
use ui::{h_flex, v_flex};
use vsix_ext::runtime::SideView;

#[cfg(all(test, windows))]
mod gpui_probe;
mod tree;
mod files;
mod dialogs;
mod tabs;
mod edits;
mod tasks;
mod terminals;
mod panel;

#[derive(Clone)]
pub(super) struct StatusItem {
    pub text: String,
    pub tooltip: String,
    pub command: String,
    pub args: Vec<Value>,
    pub owner: String,
    pub priority: i64,
    pub left: bool,
    pub color: String,
    pub background: String,
    pub cancellation: Option<u64>,
    pub selector: Option<Value>,
}

struct Tip(String, Rgba, Rgba);
impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(9.))
            .py(px(5.))
            .max_w(px(360.))
            .rounded(px(4.))
            .bg(self.1)
            .text_color(self.2)
            .text_size(px(12.))
            .child(self.0.clone())
    }
}

struct Docked {
    id: String,
    title: String,
    owner: String,
    url: String,
    preview: String,
}

#[derive(Default)]
pub(super) struct ExtensionUi {
    pub context: HashMap<String, Value>,
    active_resource: Option<PathBuf>,
    pub(super) virtual_resources: HashMap<PathBuf, Value>,
    trees: HashMap<String, tree::Tree>,
    file_decorations: files::FileDecorations,
    dialogs: dialogs::Dialogs,
    tabs: tabs::TabState,
    edit_prompt: Option<edits::EditPrompt>,
    task: Option<tasks::ExtensionTask>,
    terminals: terminals::Terminals,
    selected: [Option<String>; 2],
    previous_left: Option<(LeftRailActivity, bool)>,
    previous_right: Option<bool>,
    bottom: Option<String>,
    previous_bottom: Option<(crate::panels::BottomPanelTab, bool)>,
    metadata: HashMap<String,panel::PanelMetadata>,
    panels: HashMap<String, Docked>,
    pending: HashMap<String, Instant>,
    failed: HashSet<String>,
    icons: HashMap<PathBuf, Arc<gpui::Image>>,

    pub(super) effects: crate::editor_decorations::EffectCache,
}

impl ExtensionUi {
    pub(super) fn invalidate_resource(&mut self) { self.active_resource = None; }
    pub(super) fn fail_request(&mut self,view:&str) {
        if self.pending.remove(view).is_some() {self.failed.insert(view.into());}
    }

}

mod conditions;
use conditions::matches_when;

/// Renders an SVG at 2x scale with corrected channel order (resvg's premultiplied output fix).
fn rasterize_svg(bytes: &[u8]) -> Option<image::RgbaImage> {
    let tree = resvg::usvg::Tree::from_data(bytes, &resvg::usvg::Options::default()).ok()?;
    let size = tree.size();
    let scale = 2.0f32.min(64.0 / size.width().max(1.0)).max(1.0);
    let width = ((size.width() * scale) as u32).max(1);
    let height = ((size.height() * scale) as u32).max(1);
    let mut pixmap = resvg::tiny_skia::Pixmap::new(width, height)?;
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    let mut buffer = image::RgbaImage::new(width, height);
    for (target, pixel) in buffer.pixels_mut().into_iter().zip(pixmap.pixels()) {
        let (r, g, b, a) = (pixel.red(), pixel.green(), pixel.blue(), pixel.alpha());
        // premultiplied -> straight alpha
        let un = |c: u8| if a == 0 { 0 } else { u8::try_from((u16::from(c) * 255 + u16::from(a) / 2) / u16::from(a)).unwrap_or(255) };
        *target = image::Rgba([un(r), un(g), un(b), a]);
    }
    Some(buffer)
}

impl Workspace {
    pub(super) fn webview_theme(&self) -> vsix_ext::webview_host::WebviewTheme {
        let t = &self.theme;
        let channel = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
        let colors = [
            ("editor-background", t.bg_editor), ("editor-foreground", t.text_primary),
            ("sideBar-background", t.bg_panel), ("sideBar-foreground", t.text_primary),
            ("panel-background", t.bg_panel), ("panel-border", t.border_subtle),
            ("foreground", t.text_primary), ("descriptionForeground", t.text_secondary),
            ("button-background", t.accent_button), ("button-foreground", t.text_on_accent),
            ("button-hoverBackground", t.accent_button_hover), ("focusBorder", t.border_focus),
            ("input-background", t.bg_elevated), ("input-foreground", t.text_primary),
            ("input-border", t.border_subtle), ("input-placeholderForeground", t.text_secondary),
            ("textLink-foreground", t.accent_primary), ("widget-border", t.border_subtle),
            ("list-hoverBackground", t.bg_elevated), ("editorWidget-background", t.bg_popover),
            ("errorForeground", t.accent_danger), ("scrollbarSlider-background", t.text_muted),
        ].into_iter().map(|(key, c)| (key, format!("#{:02x}{:02x}{:02x}",
            channel(c.r), channel(c.g), channel(c.b)))).collect();
        vsix_ext::webview_host::WebviewTheme { id: t.id.clone(), light: t.is_light, colors }
    }

    pub(super) fn extension_tip(
        &self,
        text: String,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let bg = self.theme.bg_elevated;
        let fg = self.theme.text_primary;
        move |_, cx| cx.new(|_| Tip(text.clone(), bg, fg)).into()
    }

    pub(super) fn refresh_extension_catalog(&mut self) {
        let items = crate::scan_installed_extensions_detailed(&paths::vscode_extensions_dir());
        if items.len() != self.installed_ext_infos.len()
            || items.iter().any(|item| {
                !self.installed_ext_infos.iter().any(|old| {
                    (old.install_dir == item.install_dir)
                        && old.version == item.version
                        && old.id == item.id
                })
            })
        {
            self.refresh_installed_extensions();
        }
    }

    pub(super) fn load_view_icons(&mut self) {
        self.extension_ui.icons.clear();
        for path in self
            .vsix_runtime
            .installed_metas
            .iter()
            .flat_map(|m| &m.side_views)
            .filter_map(|v| v.icon.as_ref())
        {
            if self.extension_ui.icons.contains_key(path)
                || !path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("svg"))
            {
                continue;
            }
            // Rasterize the SVG ourselves in the colors the extension drew: gpui's own SVG path
            // skips the RGBA->BGRA swap and renders red/blue channels swapped.
            if let Ok(svg) = std::fs::read_to_string(path) {
                let color = if self.theme.bg_panel.r > 0.5 {
                    "#282832"
                } else {
                    "#d6d6df"
                };
                let bytes = svg
                    .replace("currentColor", color)
                    .replace("1em\"", "32\"")
                    .into_bytes();
                if let Some(buffer) = rasterize_svg(&bytes) {
                    let mut png = std::io::Cursor::new(Vec::new());
                    if buffer.write_to(&mut png, image::ImageFormat::Png).is_ok() {
                        self.extension_ui.icons.insert(
                            path.clone(),
                            Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Png, png.into_inner())),
                        );
                    }
                }
            }
        }
    }

    pub(super) fn sync_view_context(&mut self) -> bool {
        let path = self.active_tab_idx.and_then(|i| self.open_tabs.get(i))
            .filter(|tab| matches!(&tab.kind, OpenDocumentKind::Code(_))).map(|tab| &tab.path);
        let folders = u64::from(!self.project_path.is_empty());
        let ui = &mut self.extension_ui;
        if ui.active_resource.as_ref() == path
            && ui.context.get("workspaceFolderCount").and_then(Value::as_u64) == Some(folders) {
            return false;
        }
        ui.active_resource = path.cloned();
        let keys = &mut ui.context;
        keys.insert("workspaceFolderCount".into(), Value::from(folders));
        keys.insert("workbenchState".into(), Value::from(if folders == 0 { "empty" } else { "folder" }));
        keys.insert("isWeb".into(), Value::Bool(false));
        keys.insert("isWindows".into(), Value::Bool(cfg!(windows)));
        keys.insert("isLinux".into(), Value::Bool(cfg!(target_os = "linux")));
        keys.insert("isMac".into(), Value::Bool(cfg!(target_os = "macos")));
        if let Some(path) = path {
            let name = path.file_name().and_then(|s| s.to_str()).unwrap_or_default();
            let ext = path.extension().and_then(|s| s.to_str()).unwrap_or_default();
            let language = self.vsix_runtime.language_for_path(path)
                .unwrap_or(if ext.is_empty() { "plaintext" } else { ext });
            keys.insert("editorLangId".into(), Value::from(language));
            keys.insert("resourceLangId".into(), Value::from(language));
            keys.insert("resourceFilename".into(), Value::from(name));
            keys.insert("resourceExtname".into(), Value::String(if ext.is_empty() { String::new() } else { format!(".{ext}") }));
            let scheme = ui.virtual_resources.get(path).and_then(|uri| uri["scheme"].as_str())
                .unwrap_or(if path.is_absolute() { "file" } else { "untitled" });
            keys.insert("resourceScheme".into(), Value::from(scheme));
            keys.insert("resourcePath".into(), Value::String(path.to_string_lossy().into_owned()));
            keys.insert("resourceDirname".into(), Value::String(path.parent().map(|p|p.to_string_lossy().into_owned()).unwrap_or_default()));
        } else {
            for name in ["editorLangId", "resourceLangId", "resourceFilename", "resourceExtname", "resourceScheme", "resourcePath", "resourceDirname"] {
                keys.remove(name);
            }
        }
        self.dismiss_hidden_views();
        true
    }

    pub(super) fn dismiss_hidden_views(&mut self) {
        for right in [false, true] {
            let Some(id) = self.extension_ui.selected[usize::from(right)].as_deref() else { continue };
            if self.side_views().any(|(_, v)| v.view == id) { continue; }
            let replacement = self.vsix_runtime.installed_metas.iter().find_map(|meta| {
                let hidden = meta.side_views.iter().find(|v| v.view == id)?;
                self.side_views().find(|(owner, candidate)| *owner == meta.id && !candidate.bottom
                    && candidate.container == hidden.container
                    && !self.extension_ui.selected.iter().flatten().any(|id| id == &candidate.view)
                    && self.extension_ui.bottom.as_ref() != Some(&candidate.view)
                    && !self.open_tabs.iter().any(|tab| matches!(&tab.kind,
                        OpenDocumentKind::ExtensionWebview { view_type, .. } if view_type == &candidate.view)))
                    .map(|(_, candidate)| candidate.clone())
            });
            if let Some(view) = replacement {
                let focus = self.input_target;
                let focused_trees: Vec<_> = self.extension_ui.trees.iter()
                    .filter(|(_, tree)| tree.focused)
                    .map(|(id, _)| id.clone())
                    .collect();
                self.extension_ui.selected[usize::from(right)] = Some(view.view.clone());
                self.load_view(&view);
                self.input_target = focus;
                for (id, tree) in &mut self.extension_ui.trees {
                    tree.focused = focused_trees.contains(id);
                }
            } else {
                let visible = if right { self.docks.right_visible } else { self.docks.left_visible };
                self.dismiss_side_view(right);
                if right { self.docks.right_visible &= visible; }
                else { self.docks.left_visible &= visible; }
            }
        }
        if self.extension_ui.bottom.as_deref().is_some_and(|id| !self.side_views().any(|(_, v)| v.view == id)) {
            self.dismiss_bottom();
        }
    }

    fn side_views(&self) -> impl Iterator<Item = (&str, &SideView)> {
        self.vsix_runtime
            .installed_metas
            .iter()
            .filter(|m| !m.js_disabled)
            .flat_map(|m| m.side_views.iter().map(move |v| (m.id.as_str(), v)))
            .filter(|(_, v)| {
                v.conditions
                    .iter()
                    .all(|expr| matches_when(expr, &self.extension_ui.context))
            })
    }

    pub(super) fn focus_extension_tree(&mut self, owner: &str) {
        let tree = self.side_views().find(|(id, v)| id.eq_ignore_ascii_case(owner) && v.tree)
            .map(|(_, v)| v.clone());
        if let Some(view) = tree { self.select_default_view(&view); }
    }

    pub(super) fn focus_contributed_view(&mut self, command: &str) -> bool {
        let container = command.strip_prefix("workbench.view.extension.");
        let view_id = command.strip_suffix(".focus");
        let view = self
            .side_views()
            .filter(|(_, v)| {
                Some(v.container.as_str()) == container || Some(v.view.as_str()) == view_id
            })
            .min_by_key(|(_, v)| (!self.view_is_selected(&v.view), !v.label.eq_ignore_ascii_case(&v.title)))
            .map(|(_, v)| v.clone());
        if let Some(view) = view {
            self.select_default_view(&view);
            return true;
        }
        false
    }

    pub(super) fn language_status(&mut self, handle: u64, value: &Value) {
        let id = format!("language-status:{handle}");
        let text = value["label"].as_str().or_else(|| value["label"]["value"].as_str()).unwrap_or_default();
        if text.is_empty() { self.ext_status_items.remove(&id); return; }
        let mut text: String = text.chars().take(256).collect();
        if value["busy"] == true { text.push_str("..."); }
        let severity = value["severity"].as_u64().unwrap_or(1);
        let color = match severity { 3 => "errorForeground", 2 => "editorWarning.foreground", _ => "foreground" };
        let tooltip = ["name", "detail"].into_iter().filter_map(|key| value[key].as_str())
            .filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" - ");
        self.ext_status_items.insert(id, StatusItem {
            text, tooltip, command:value["command"]["id"].as_str().unwrap_or_default().to_owned(),
            args:value["command"]["arguments"].as_array().cloned().unwrap_or_default(),
            owner:String::new(), priority:severity.min(3) as i64, left:false, color:color.into(),
            background:String::new(), cancellation:None, selector:Some(value["selector"].clone()),
        });
    }

    pub(super) fn status_visible(&self, item: &StatusItem) -> bool {
        let Some(selector) = &item.selector else { return true };
        let Some(path) = self.extension_ui.active_resource.as_ref() else { return false };
        let keys = &self.extension_ui.context;
        let language = keys.get("editorLangId").and_then(Value::as_str).unwrap_or_default();
        let scheme = keys.get("resourceScheme").and_then(Value::as_str).unwrap_or_default();
        let path = self.extension_ui.virtual_resources.get(path).and_then(|v| v["path"].as_str())
            .map(std::path::Path::new).unwrap_or(path.as_path());
        vsix_ext::runtime::matches_document_selector(selector, language, scheme, path)
    }

    pub(super) fn run_status_item(&mut self, key: &str) {
        let Some(item) = self.ext_status_items.get(key).cloned() else {
            return;
        };
        if let Some(handle) = item.cancellation {
            if let Some(host) = &self.node_ext_host {
                host.cancel_progress(handle);
            }
        } else if !item.command.is_empty() {
            self.execute_extension_command_args(&item.command, &item.args);
        } else {
            let view = self
                .side_views()
                .find(|(id, _)| id.eq_ignore_ascii_case(&item.owner))
                .map(|(_, v)| v.clone());
            if let Some(view) = view {
                self.select_default_view(&view);
            }
        }
    }

    pub(super) fn status_has_action(&self, item: &StatusItem) -> bool {
        item.cancellation.is_some()
            || !item.command.is_empty()
            || self
                .side_views()
                .any(|(id, _)| id.eq_ignore_ascii_case(&item.owner))
    }

    fn show_dock(&mut self, view: &str, right: bool) {
        self.mode = WorkspaceMode::Editor;
        self.settings_open = false;
        self.standalone_page = StandalonePage::None;
        self.ai_panel_fullscreen = false;
        self.terminal_maximized = false;
        self.input_target = InputTarget::None;
        if self.extension_ui.bottom.as_deref()==Some(view) {self.dismiss_bottom();}
        let i = usize::from(right);
        if self.extension_ui.selected[1 - i].as_deref() == Some(view) {
            self.dismiss_side_view(!right);
        }
        self.extension_ui.selected[i] = Some(view.to_owned());
        if right {
            self.extension_ui
                .previous_right
                .get_or_insert(self.docks.right_visible);
            self.docks.right_visible = true;
        } else {
            if self.docks.active_activity != LeftRailActivity::Extensions {
                self.extension_ui.previous_left =
                    Some((self.docks.active_activity, self.docks.left_visible));
            }
            self.docks.active_activity = LeftRailActivity::Extensions;
            self.docks.left_visible = true;
        }
        self.performance.host_touched = Some(Instant::now());
    }

    fn dismiss_side_view(&mut self, right: bool) {
        self.extension_ui.selected[usize::from(right)] = None;
        if right {
            if let Some(visible) = self.extension_ui.previous_right.take() {
                self.docks.right_visible = visible;
            }
        } else if self.docks.active_activity == LeftRailActivity::Extensions {
            let (activity, visible) = self
                .extension_ui
                .previous_left
                .take()
                .unwrap_or((LeftRailActivity::Explorer, true));
            self.docks.active_activity = activity;
            self.docks.left_visible = visible;
        }
    }

    fn select_side_view(&mut self, view: &SideView, right: bool) {
        self.show_dock(&view.view, right);
        self.load_view(view);
    }

    fn load_view(&mut self, view:&SideView) {
        if view.tree {
            self.open_tree(&view.view);
            return;
        }
        if self.extension_ui.panels.contains_key(&view.view)
            || self.extension_ui.pending.contains_key(&view.view)
        {
            return;
        }
        if let Some((idx, panel)) =
            self.open_tabs
                .iter()
                .enumerate()
                .find_map(|(idx, tab)| match &tab.kind {
                    OpenDocumentKind::ExtensionWebview {
                        panel_id,
                        title,
                        view_type,
                        owner,
                        url,
                        html_preview,
                        ..
                    } if *view_type == view.view => Some((
                        idx,
                        Docked {
                            id: panel_id.clone(),
                            title: title.clone(),
                            owner: owner.clone(),
                            url: url.clone(),
                            preview: html_preview.clone(),
                        },
                    )),
                    _ => None,
                })
        {
            self.extension_ui.panels.insert(view.view.clone(), panel);
            self.remove_closed_tab(idx);
            return;
        }
        self.extension_ui.failed.remove(&view.view);
        self.ensure_lazy_node_ext_host();
        if let Some(host) = &self.node_ext_host {
            self.extension_ui
                .pending
                .insert(view.view.clone(), Instant::now());
            host.open_webview_view(&view.view, &view.label);
        } else {
            self.extension_ui.failed.insert(view.view.clone());
        }
    }

    pub(super) fn dock_event(
        &mut self,
        id: &str,
        kind: &str,
        title: &str,
        url: &str,
        preview: &str,
    ) -> bool {
        if let Some(p) = self.extension_ui.panels.values_mut().find(|p| p.id == id) {
            title.clone_into(&mut p.title);
            preview.clone_into(&mut p.preview);
            return true;
        }
        if kind.is_empty()
            || (self.extension_ui.pending.remove(kind).is_none()
                && !self.extension_ui.failed.remove(kind))
        {
            return false;
        }
        self.extension_ui.panels.insert(
            kind.into(),
            Docked {
                id: id.into(),
                title: title.into(),
                owner: String::new(),
                url: url.into(),
                preview: preview.into(),
            },
        );
        #[cfg(windows)]
        self.embedded_panels.entry(id.to_owned()).or_default();
        true
    }

    pub(super) fn dock_kind(&self, id: &str) -> Option<&str> {
        self.extension_ui
            .panels
            .iter()
            .find(|(_, p)| p.id == id)
            .map(|(k, _)| k.as_str())
    }

    pub(super) fn reveal_docked(&mut self, id: &str) -> bool {
        let Some(kind) = self.dock_kind(id).map(str::to_owned) else {
            return false;
        };
        let Some((bottom, right_default)) = self.side_views().find(|(_, v)| v.view == kind)
            .map(|(_, v)| (v.bottom, v.right)) else { return true; };
        let in_side = self.extension_ui.selected.iter().flatten().any(|id| id == &kind);
        if self.extension_ui.bottom.as_deref() == Some(kind.as_str()) || (bottom && !in_side) {
            self.show_bottom(&kind);
            return true;
        }
        let right = self.extension_ui.selected[1].as_deref() == Some(&kind)
            || (self.extension_ui.selected[0].as_deref() != Some(&kind)
                && right_default);
        self.show_dock(&kind, right);
        true
    }

    pub(super) fn show_extension_tab(&mut self, ext_id: &str) -> bool {
        let view = self
            .side_views()
            .filter(|(id, v)| !v.tree && id.eq_ignore_ascii_case(ext_id))
            .max_by_key(|(_, v)| {
                (
                    self.view_is_selected(&v.view),
                    self.extension_ui.panels.contains_key(&v.view),
                    v.label == v.title,
                )
            })
            .map(|(_, v)| v.clone());
        let Some(view) = view else { return false };
        if self.extension_ui.panels.contains_key(&view.view) {
            let right = self.extension_ui.selected[1].as_deref() == Some(view.view.as_str());
            self.open_in_editor(&view.view, right);
        } else if let Some(host) = &self.node_ext_host {
            host.open_webview_view(&view.view, &view.label);
        } else {
            return false;
        }
        true
    }

    fn open_in_editor(&mut self, kind: &str, right: bool) {
        let Some(p) = self.extension_ui.panels.remove(kind) else {
            return;
        };
        if self.extension_ui.selected[usize::from(right)].as_deref() == Some(kind) {
            self.dismiss_side_view(right);
        }
        if self.extension_ui.bottom.as_deref()==Some(kind){self.dismiss_bottom();}
        self.open_tabs.push(OpenTab {
            path: PathBuf::from(format!("nakroth://webview/{}", p.id)),
            title: p.title.clone(),
            is_dirty: false,
            kind: OpenDocumentKind::ExtensionWebview {
                panel_id: p.id.clone(),
                view_type: kind.into(),
                title: p.title,
                owner: p.owner.clone(),
                url: p.url,
                html_preview: p.preview,
                edge_launched: false,
            },
        });
        self.launch_extension_webview(&p.id);
    }

    pub(super) fn forget_side_panel(&mut self, id: &str) {
        self.extension_ui.forget_meta(id);
        let Some(kind) = self.dock_kind(id).map(str::to_owned) else {
            return;
        };
        self.extension_ui.panels.remove(&kind);
        if self.extension_ui.bottom.as_deref()==Some(kind.as_str()){self.dismiss_bottom();}
        for i in 0..2 {
            if self.extension_ui.selected[i].as_deref() == Some(&kind) {
                self.dismiss_side_view(i == 1);
            }
        }
        #[cfg(windows)]
        self.embedded_panels.remove(id);
    }

    pub(super) fn reset_side_views(&mut self) {
        self.reset_extension_terminals();
        if self.extension_task_cancel().is_some() { self.kill_running_terminal_process(); }
        if self.ext_quick_pick.take().is_some() || self.ext_input_box.is_some() {
            self.ext_input_box = None;
            self.input_target = InputTarget::None;
        }
        for p in self.extension_ui.panels.values() {
            self.webview_servers.retain(|s| s.panel_id != p.id);
            #[cfg(windows)]
            self.embedded_panels.remove(&p.id);
        }
        if self.extension_ui.selected[0].is_some() {
            self.dismiss_side_view(false);
        }
        self.dismiss_side_view(true);
        self.dismiss_bottom();
        for index in (0..self.open_tabs.len()).rev() {
            if self.extension_ui.virtual_resources.contains_key(&self.open_tabs[index].path) {
                self.remove_closed_tab(index);
            }
        }
        for tab in &mut self.open_tabs {
            if let OpenDocumentKind::Code(editor) = &mut tab.kind {
                editor.extension_tab_size = None;
                editor.extension_indent_size = None;
                editor.extension_insert_spaces = None;
                editor.extension_line_numbers = None;
                editor.extension_cursor_style = None;
                editor.tab_size = editor.tab_width(self.settings.tab_size);
            }
        }
        self.last_editor_position = None;
        self.vsix_runtime.reset_host_languages();
        self.extension_ui.effects.invalidate(None, None, &mut self.retired_previews);
        self.extension_ui = ExtensionUi::default();
        self.sync_view_context();
        self.load_view_icons();
    }

    #[cfg(windows)]
    pub(super) fn retry_docked(&mut self, id: &str) -> bool {
        let Some(kind) = self.dock_kind(id).map(str::to_owned) else {
            return false;
        };
        let view = self
            .side_views()
            .find(|(_, v)| v.view == kind)
            .map(|(_, v)| v.clone());
        let Some(view) = view else { return false };
        let right = self.extension_ui.selected[1].as_deref() == Some(&kind);
        let bottom=self.extension_ui.bottom.as_deref()==Some(kind.as_str());
        if let Some(host) = &self.node_ext_host {
            host.close_webview(id);
        }
        self.stop_extension_webview(id);
        if bottom {self.select_bottom_view(&view);} else {self.select_side_view(&view, right);}
        true
    }

    pub(super) fn has_active_extension_view(&self) -> bool {
        !self.webview_servers.is_empty() || self.bottom_extension_active() || !self.extension_ui.pending.is_empty()
            || self
                .extension_ui
                .selected
                .iter()
                .flatten()
                .any(|v| self.view_is_selected(v))
    }

    pub(super) fn expire_view_requests(&mut self) -> bool {
        let ui = &mut self.extension_ui;
        let n = ui.pending.len();
        ui.pending.retain(|view, since| {
            if since.elapsed() < Duration::from_secs(15) {
                return true;
            }
            ui.failed.insert(view.clone());
            false
        });
        n != ui.pending.len()
    }

    #[cfg(windows)]
    pub(super) fn extension_panel_visible(&self, id: &str) -> bool {
        if self.embedded_panel_obscured() {
            return false;
        }
        if self.visible_extension_panel_id() == Some(id) {
            return true;
        }
        let Some(kind) = self.dock_kind(id) else {
            return false;
        };
        self.view_is_selected(kind) && self.side_views().any(|(_, v)| v.view == kind)
    }
}

impl Workspace {
    pub(super) fn rail_extensions(&self, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let mut seen = HashSet::new();
        self.side_views()
            .filter(|(id, view)| !view.bottom && seen.insert((*id, view.container.as_str())))
            .map(|(owner, view)| {
                let view = self.side_views()
                    .filter(|(id, v)| *id == owner && !v.bottom && v.container == view.container)
                    .min_by_key(|(_, v)| (
                        !self.view_is_selected(&v.view),
                        !v.label.eq_ignore_ascii_case(&v.title),
                        v.tree,
                    ))
                    .map_or(view, |(_, v)| v).clone();
                let active = self.view_is_selected(&view.view);
                let tip = self.extension_tooltip(&view);
                let badge = self.extension_badge(&view.view);
                let icon = match view.icon.as_ref() {
                    Some(path) if self.extension_ui.icons.contains_key(path) => {
                        img(self.extension_ui.icons[path].clone())
                            .size(px(19.))
                            .into_any_element()
                    }
                    Some(path) => img(path.clone())
                        .size(px(19.))
                        .object_fit(gpui::ObjectFit::Contain)
                        .into_any_element(),
                    None => svg()
                        .path("fluxicon/extensions.svg")
                        .size(px(18.))
                        .text_color(self.theme.text_primary)
                        .into_any_element(),
                };
                let t = &self.theme;
                let palette = self.project_palette();
                let selected_side =
                    self.extension_ui.selected[1].as_deref() == Some(view.view.as_str());
                h_flex()
                    .id(gpui::SharedString::from(format!(
                        "ext-view-{}-{}-{}",
                        owner, view.container, view.view
                    )))
                    .size(px(32.))
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .when(active, |el| {
                        el.bg(palette.subtle_bg)
                            .border_l_2()
                            .border_color(palette.primary)
                    })
                    .hover(|el| el.bg(t.bg_elevated))
                    .tooltip(self.extension_tip(tip))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |ws, _, _, cx| {
                            ws.hovered_rail_tooltip = None;
                            if active {
                                ws.dismiss_side_view(selected_side);
                            } else {
                                ws.select_side_view(&view, view.right);
                            }
                            cx.notify();
                        }),
                    )
                    .relative().child(icon)
                    .when_some(badge,|el,number|el.child(div().absolute().right_0().bottom_0().px(px(3.)).rounded(px(4.))
                        .text_size(px(10.)).text_color(t.text_on_accent).bg(t.accent_button).child(number)))
                    .into_any_element()
            })
            .collect()
    }

    fn view_is_selected(&self, kind: &str) -> bool {
        self.mode == WorkspaceMode::Editor
            && !self.settings_open
            && self.standalone_page == StandalonePage::None
            && !self.ai_panel_fullscreen
            && ((self.bottom_extension_active() && self.extension_ui.bottom.as_deref()==Some(kind)) || (self.docks.left_visible
                && self.docks.active_activity == LeftRailActivity::Extensions
                && self.extension_ui.selected[0].as_deref() == Some(kind))
                || (self.docks.right_visible
                    && self.extension_ui.selected[1].as_deref() == Some(kind)))
    }

    pub(super) fn render_extension_side(&self, right: bool, cx: &mut Context<Self>) -> Option<Div> {
        if !right && self.docks.active_activity != LeftRailActivity::Extensions {
            return None;
        }
        let kind = self.extension_ui.selected[usize::from(right)].as_deref()?;
        let (owner, view) = self.side_views().find(|(_, v)| v.view == kind)?;
        let t = &self.theme;
        let width = if right {
            self.docks.right_width * self.right_slide.progress
        } else {
            self.docks.left_width * self.left_slide.progress
        };
        let mut sidebar = v_flex()
            .w(px(width))
            .h_full()
            .flex_shrink_0()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .bg(t.bg_panel)
            .text_color(t.text_primary)
            .text_size(px(12.));
        let button = |id: &'static str, icon: &'static str, tip: &str| {
            h_flex()
                .id(gpui::SharedString::from(format!("side-{right}-{id}")))
                .size(px(26.))
                .flex_shrink_0()
                .justify_center()
                .items_center()
                .rounded(px(4.))
                .cursor_pointer()
                .hover(|b| b.bg(t.bg_elevated))
                .tooltip(self.extension_tip(tip.into()))
                .child(svg().path(icon).size(px(15.)).text_color(t.text_primary))
        };
        let to_move = view.clone();
        let name = kind.to_owned();
        sidebar = sidebar.child(
            h_flex()
                .h(px(34.))
                .flex_shrink_0()
                .items_center()
                .pl(px(10.))
                .pr(px(4.))
                .border_b_1()
                .border_color(t.border_hairline)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(self.extension_heading(view)),
                )
                .when(self.extension_ui.panels.contains_key(kind), |row| {
                    row.child(
                        button("editor", "fluxicon/columns-3.svg", "Open in editor").on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |ws, _, _, cx| {
                                ws.open_in_editor(&name, right);
                                cx.notify();
                            }),
                        ),
                    )
                })
                .child(
                    button(
                        "move",
                        if right {
                            "fluxicon/panel-left.svg"
                        } else {
                            "fluxicon/panel-right.svg"
                        },
                        if right {
                            "Move to left sidebar"
                        } else {
                            "Move to right sidebar"
                        },
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |ws, _, _, cx| {
                            ws.select_side_view(&to_move, !right);
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    button("close", "fluxicon/x.svg", "Close extension view").on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |ws, _, _, cx| {
                            ws.dismiss_side_view(right);
                            cx.notify();
                        }),
                    ),
                ),
        );
        let siblings: Vec<_> = self
            .side_views()
            .filter(|(id, v)| *id == owner && v.container == view.container && !v.bottom)
            .collect();
        if siblings.len() > 1 {
            let mut strip = h_flex()
                .id(if right {
                    "right-ext-views"
                } else {
                    "left-ext-views"
                })
                .px(px(6.))
                .h(px(30.))
                .flex_shrink_0()
                .overflow_x_scroll();
            for (_, option) in siblings {
                let choice = option.clone();
                strip = strip.child(
                    div()
                        .px(px(7.))
                        .py(px(5.))
                        .flex_shrink_0()
                        .cursor_pointer()
                        .text_color(t.text_secondary)
                        .when(option.view == kind, |el| {
                            el.text_color(t.text_primary)
                                .border_b_2()
                                .border_color(self.project_palette().primary)
                        })
                        .hover(|el| el.bg(t.bg_elevated))
                        .child(option.label.clone())
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |ws, _, _, cx| {
                                ws.select_side_view(&choice, right);
                                cx.notify();
                            }),
                        ),
                );
            }
            sidebar = sidebar.child(strip);
        }
        let inner = self.extension_body(view,Some(right),cx);
        Some(sidebar.child(inner.flex_1().min_h_0().w_full().overflow_hidden()))
    }

    fn extension_body(&self,view:&SideView,side:Option<bool>,cx:&mut Context<Self>)->Div {
        let kind=view.view.as_str();
        let t=&self.theme;
        if view.tree {
            self.render_tree(kind, cx)
        } else if let Some(p) = self.extension_ui.panels.get(kind) {
            center_views::render_extension_webview_viewer(
                self, &p.id, &p.title, &p.url, &p.preview, false, cx,
            )
        } else if self.extension_ui.failed.contains(kind) {
            let view = view.clone();
            v_flex()
                .p(px(12.))
                .gap(px(10.))
                .items_start()
                .child(format!(
                    "Could not open {}. Check Extensions in Output.",
                    view.label
                ))
                .child(
                    div()
                        .px(px(10.))
                        .py(px(5.))
                        .bg(t.bg_elevated)
                        .cursor_pointer()
                        .child("Retry")
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |ws, _, _, cx| {
                                if let Some(right)=side {ws.select_side_view(&view, right);} else {ws.select_bottom_view(&view);}
                                cx.notify();
                            }),
                        ),
                )
        } else {
            div()
                .p(px(12.))
                .text_color(t.text_secondary)
                .child(format!("Opening {}…", view.label))
        }
    }
}

// RSCode translations use a module and key, while Nakroth uses English action names.
fn extension_translations(locale: &str) -> HashMap<&'static str, String> {
    let Some(root) = vsix_ext::builtin_root() else {
        return HashMap::new();
    };
    let path = root.join(format!(
        "language-pack-{locale}/translations/main.i18n.json"
    ));
    let Some(data) = std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
    else {
        return HashMap::new();
    };
    let sections = &data["contents"];
    let actions = &sections["vs/workbench/contrib/extensions/browser/extensionsActions"];
    let contributions =
        &sections["vs/workbench/contrib/extensions/browser/extensions.contribution"];
    [
        ("Check updates", &contributions["checkForUpdates"]),
        ("Update all", &contributions["updateAll"]),
        ("Installed", &contributions["installed filter"]),
        ("Built-in", &contributions["builtin filter"]),
        ("Update", &actions["update"]),
        ("Install", &actions["install"]),
        ("Auto-update", &actions["enableAutoUpdateLabel"]),
        ("Enable", &actions["enableGloballyAction"]),
        ("Disable", &actions["disableGloballyAction"]),
    ]
    .into_iter()
    .filter_map(|(key, value)| Some((key, value.as_str()?.to_owned())))
    .collect()
}

pub(super) fn extension_label(en: &str) -> String {
    use std::sync::LazyLock;
    static ID: LazyLock<HashMap<&str, String>> = LazyLock::new(|| extension_translations("id"));
    static NB: LazyLock<HashMap<&str, String>> = LazyLock::new(|| extension_translations("nb"));
    static VI: LazyLock<HashMap<&str, String>> = LazyLock::new(|| extension_translations("vi"));
    let labels = match i18n::current_locale() {
        i18n::Locale::Id => &ID,
        i18n::Locale::Nb => &NB,
        i18n::Locale::Vi => &VI,
        _ => return i18n::tr(en),
    };
    labels.get(en).cloned().unwrap_or_else(|| i18n::tr(en))
}

#[test]
#[ignore = "bundled RSCode language packs were removed in v1.1.16 Lite"]
fn bundled_translations_have_extension_actions() {
    for lang in ["id", "nb", "vi"] {
        assert_eq!(extension_translations(lang).len(), 9);
    }
}

pub(super) fn read_extension_theme(path: &std::path::Path) -> std::io::Result<String> {
    use std::{fs, io, path::Path};
    fn resolve(path: &Path, root: &Path, depth: usize) -> io::Result<Value> {
        let path = path.canonicalize()?;
        if depth > 8 || !path.starts_with(root) || fs::metadata(&path)?.len() > 8 * 1024 * 1024 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Invalid theme include",
            ));
        }
        let raw = fs::read_to_string(&path)?;
        let mut local: Value =
            serde_json::from_str(&theme_core::strip_jsonc(&raw)).map_err(io::Error::other)?;
        let Some(include) = local.get("include").and_then(Value::as_str) else {
            return Ok(local);
        };
        if std::path::Path::new(include).components().any(|c| {
            matches!(
                c,
                std::path::Component::Prefix(_) | std::path::Component::RootDir
            )
        }) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Theme includes must be local",
            ));
        }
        let mut parent = resolve(
            &path.parent().unwrap_or(root).join(include),
            root,
            depth + 1,
        )?;
        if let Some(map) = local.as_object_mut() {
            map.remove("include");
            for key in ["colors", "semanticTokenColors"] {
                if let Some(base) = parent.get_mut(key).and_then(Value::as_object_mut) {
                    if let Some(Value::Object(overrides)) = map.remove(key) {
                        base.extend(overrides);
                    }
                }
            }
            if let Some(tokens) = parent.get_mut("tokenColors").and_then(Value::as_array_mut) {
                if let Some(Value::Array(more)) = map.remove("tokenColors") {
                    tokens.extend(more);
                }
            }
            if let Some(base) = parent.as_object_mut() {
                base.extend(std::mem::take(map));
            }
        }
        Ok(parent)
    }
    let raw = fs::read_to_string(path)?;
    if !raw.contains("\"include\"") {
        return Ok(raw);
    }
    let Some(parent) = path.parent() else {
        return Ok(raw);
    };
    let root = parent
        .ancestors()
        .take(6)
        .find(|p| p.join("package.json").is_file())
        .unwrap_or(parent)
        .canonicalize()?;
    match resolve(path, &root, 0) {
        Ok(value) => Ok(value.to_string()),
        Err(_) => Ok(raw),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "bundled RSCode theme was removed in v1.1.16 Lite"]
fn rscode_theme_inherits_palette_and_token_rules() {
        let dir = vsix_ext::builtin_root()
            .unwrap()
            .join("rscode-theme/themes");
        let raw = read_extension_theme(&dir.join("better-v-graphite-theme.json")).unwrap();
        let merged: Value = serde_json::from_str(&raw).unwrap();
        assert!(merged["colors"]["editor.background"].is_string());
        assert!(merged["tokenColors"].as_array().unwrap().len() > 228);
        assert_eq!(
            theme_core::parse_external_theme_jsonc(&raw).unwrap().name,
            "Better V Graphite"
        );
    }

    #[test]
    fn sidebar_conditions_follow_extension_context() {
        let mut keys = HashMap::new();
        assert!(matches_when("!sample:primaryOnly", &keys));
        keys.insert("sample:primaryOnly".into(), Value::Bool(true));
        assert!(!matches_when("!sample:primaryOnly", &keys));
        assert!(matches_when("sample:primaryOnly && !hidden", &keys));
        assert!(matches_when(
            "unavailable || sample:primaryOnly == true",
            &keys
        ));
    }
}
