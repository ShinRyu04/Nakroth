use super::*;
use crate::panels::{BottomPanelTab, DockLayoutState};

#[derive(Default)]
pub(super) struct PanelMetadata {
    title: String,
    description: String,
    badge: Option<u64>,
    tooltip: String,
}

impl PanelMetadata {
    fn update(&mut self, field: &str, value: &Value) {
        let text = |v: &Value| v.as_str().unwrap_or_default().chars().filter(|c| !c.is_control()).take(180).collect::<String>();
        match field {
            "title" => self.title = text(value),
            "description" => self.description = text(value),
            "badge" => {
                self.badge = value["value"].as_u64().filter(|n| *n > 0);
                self.tooltip = text(&value["tooltip"]);
            }
            _ => {}
        }
    }
}

impl ExtensionUi {
    pub(crate) fn forget_meta(&mut self, id:&str) {self.metadata.remove(id);}

    pub(crate) fn restore_native_layout(&self, saved:&mut DockLayoutState) {
        if saved.active_activity == LeftRailActivity::Extensions {
            if let Some((previous,visible))=self.previous_left {
                saved.active_activity=previous;
                saved.left_visible=visible;
            }
        }
        if saved.active_bottom_tab==BottomPanelTab::Extension {
            let (tab,visible)=self.previous_bottom.unwrap_or((BottomPanelTab::Terminal,false));
            saved.active_bottom_tab=tab;
            saved.bottom_visible=visible;
        }
        if let Some(visible)=self.previous_right {saved.right_visible=visible;}
    }
}

impl Workspace {
    pub(crate) fn update_panel_title(&mut self, id:&str, field:&str, value:&Value) {
        if !self.webview_servers.iter().any(|s|s.panel_id==id) {return;}
        let meta=self.extension_ui.metadata.entry(id.to_owned()).or_default();
        meta.update(field,value);
        if field!="title" || meta.title.is_empty(){return;}
        if let Some(panel)=self.extension_ui.panels.values_mut().find(|p|p.id==id){panel.title.clone_from(&meta.title);}
        for tab in &mut self.open_tabs {
            if let OpenDocumentKind::ExtensionWebview { panel_id, title, .. }=&mut tab.kind {
                if panel_id.as_str()==id {
                    tab.title.clone_from(&meta.title);
                    title.clone_from(&meta.title);
                    break;
                }
            }
        }
    }

    pub(super) fn update_tree_meta(&mut self, view:&str, field:&str, value:&Value) {
        self.extension_ui.metadata.entry(view.into()).or_default().update(field,value);
    }

    fn view_meta(&self, kind:&str)->Option<&PanelMetadata> {
        let key=self.extension_ui.panels.get(kind).map(|p|p.id.as_str()).unwrap_or(kind);
        self.extension_ui.metadata.get(key)
    }

    pub(super) fn extension_heading(&self,view:&SideView)->String {
        let Some(meta)=self.view_meta(&view.view) else {return view.title.clone()};
        let title=if meta.title.is_empty(){&view.title}else{&meta.title};
        if meta.description.is_empty() {title.clone()} else {format!("{title} · {}",meta.description)}
    }

    pub(super) fn extension_tooltip(&self,view:&SideView)->String {
        let heading=self.extension_heading(view);
        if let Some(meta)=self.view_meta(&view.view).filter(|m|m.badge.is_some() && !m.tooltip.is_empty()) {
            return format!("{heading} · {}",meta.tooltip);
        }
        heading
    }

    pub(super) fn extension_badge(&self,kind:&str)->Option<String> {
        let n=self.view_meta(kind)?.badge?;
        Some(if n>99 {"99+".into()} else {n.to_string()})
    }

    pub(super) fn bottom_extension_active(&self)->bool {
        self.docks.bottom_visible && self.docks.active_bottom_tab==BottomPanelTab::Extension && self.extension_ui.bottom.is_some()
    }

    pub(super) fn dismiss_bottom(&mut self) {
        self.extension_ui.bottom=None;
        let prev=self.extension_ui.previous_bottom.take();
        if self.docks.active_bottom_tab==BottomPanelTab::Extension {
            let (tab,visible)=prev.unwrap_or((BottomPanelTab::Terminal,false));
            self.docks.active_bottom_tab=tab;
            self.docks.bottom_visible=visible;
        }
    }

    pub(super) fn show_bottom(&mut self,kind:&str) {
        for side in [false,true] {
            if self.extension_ui.selected[usize::from(side)].as_deref()==Some(kind) {self.dismiss_side_view(side);}
        }
        if self.docks.active_bottom_tab!=BottomPanelTab::Extension {
            self.extension_ui.previous_bottom=Some((self.docks.active_bottom_tab,self.docks.bottom_visible));
        }
        self.mode=WorkspaceMode::Editor;
        self.standalone_page=StandalonePage::None;
        self.settings_open=false;
        self.ai_panel_fullscreen=false;
        self.input_target=InputTarget::None;
        self.docks.bottom_visible=true;
        self.docks.active_bottom_tab=BottomPanelTab::Extension;
        self.extension_ui.bottom=Some(kind.into());
        self.performance.host_touched=Some(Instant::now());
    }

    pub(super) fn select_default_view(&mut self,view:&SideView) {
        if view.bottom {self.select_bottom_view(view);} else {self.select_side_view(view,view.right);}
    }

    pub(super) fn select_bottom_view(&mut self,view:&SideView) {
        self.show_bottom(&view.view);
        self.load_view(view);
    }

    pub(crate) fn extension_panel_tabs(&self,cx:&mut Context<Self>)->Vec<Div> {
        self.side_views().filter(|(_,v)|v.bottom).map(|(_,v)|{
            let view=v.clone();
            let active=self.bottom_extension_active() && self.extension_ui.bottom.as_deref()==Some(v.view.as_str());
            let label=if v.title==v.label {self.extension_heading(v)} else {format!("{} · {}",self.extension_heading(v),v.label)};
            let badge=self.extension_badge(&v.view);
            h_flex().h(px(26.)).px(px(9.)).flex_shrink_0().items_center().gap(px(4.)).text_size(px(12.))
                .text_color(self.theme.text_secondary).cursor_pointer().hover(|s|s.bg(self.theme.bg_elevated))
                .when(active,|el|el.border_b_2().border_color(self.project_palette().primary).text_color(self.theme.text_primary))
                .on_mouse_down(MouseButton::Left,cx.listener(move |ws,_,_,cx|{ws.select_bottom_view(&view);cx.notify();}))
                .child(label).when_some(badge,|el,n|el.child(n))
        }).collect()
    }

    pub(crate) fn render_extension_bottom(&self,cx:&mut Context<Self>)->Option<Div> {
        let kind=self.extension_ui.bottom.as_deref()?;
        let (_,view)=self.side_views().find(|(_,v)|v.view==kind)?;
        Some(self.extension_body(view,None,cx).flex_1().w_full().min_h_0().overflow_hidden())
    }
}

#[test]
fn badge_removal_and_transient_layout_are_independent() {
    let mut meta=PanelMetadata::default();
    meta.update("title",&serde_json::json!("Sessions"));
    meta.update("badge",&serde_json::json!({"value":4,"tooltip":"Unread"}));
    assert_eq!(meta.badge,Some(4));
    meta.update("badge",&Value::Null);
    assert_eq!(meta.badge,None);
    assert_eq!(meta.title,"Sessions");
    let mut layout=DockLayoutState::default();
    layout.active_bottom_tab=BottomPanelTab::Extension;
    let ui=ExtensionUi{previous_bottom:Some((BottomPanelTab::Output,false)),..Default::default()};
    ui.restore_native_layout(&mut layout);
    assert_eq!(layout.active_bottom_tab,BottomPanelTab::Output);
    assert!(!layout.bottom_visible);
}
