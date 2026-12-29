use anyhow::Result;
use serde::{Deserialize, Serialize};
use storage::StateDb;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LeftRailActivity {
    Inbox,
    Explorer,
    Search,
    SourceControl,
    DebugAndTests,
    TodoBoard,
    Analytics,
    FleetJump,
    ChatJump,
    SkillsAndMcp,
    Extensions,
    RemoteVps,
    TerminalToggle,
    Settings,
}

impl LeftRailActivity {
    pub fn all_bottom_icons() -> &'static [(Self, &'static str, &'static str)] {
        &[
            (Self::Inbox, "Inbox & Approvals", "fluxicon/inbox.svg"),
            (Self::Explorer, "Explorer (Ctrl+Shift+E)", "fluxicon/folder-tree.svg"),
            (Self::Search, "Global Search (Ctrl+Shift+F)", "fluxicon/search.svg"),
            (Self::SourceControl, "Source Control & Git Graph", "fluxicon/git-branch.svg"),
            (Self::DebugAndTests, "Run, Debug & Tests", "fluxicon/play.svg"),
            (Self::TodoBoard, "AI Agent Todos", "fluxicon/square-check.svg"),
            (Self::Analytics, "Usage & Analytics", "fluxicon/bar-chart-2.svg"),
            (Self::RemoteVps, "Remote VPS / SSH", "fluxicon/server.svg"),
            (Self::Extensions, "Extensions (.vsix Marketplace)", "fluxicon/extensions.svg"),
            (Self::TerminalToggle, "Toggle Terminal (Ctrl+J)", "fluxicon/square-terminal.svg"),
            (Self::Settings, "Settings (Ctrl+,)", "fluxicon/settings.svg"),
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BottomPanelTab {
    Problems,
    Output,
    DebugConsole,
    Terminal,
    Ports,
    Comments,
    Extension,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DockLayoutState {
    pub left_visible: bool,
    pub bottom_visible: bool,
    pub right_visible: bool,
    pub left_width: f32,
    #[serde(default = "default_extensions_width")]
    pub extensions_width: f32,
    pub right_width: f32,
    pub bottom_height: f32,
    pub active_activity: LeftRailActivity,
    pub active_bottom_tab: BottomPanelTab,
}

fn default_extensions_width() -> f32 { 360.0 }

impl Default for DockLayoutState {
    fn default() -> Self {
        Self {
            left_visible: true,
            bottom_visible: true,
            right_visible: true,
            left_width: 268.0,
            extensions_width: default_extensions_width(),
            right_width: 400.0,
            bottom_height: 230.0,
            active_activity: LeftRailActivity::Explorer,
            active_bottom_tab: BottomPanelTab::Terminal,
        }
    }
}

impl DockLayoutState {
    pub fn extensions_width_for(&self, window_width: f32) -> f32 {
        let room = (window_width - 58.0).max(0.0);
        self.extensions_width.clamp(240.0, 760.0).min((room - 220.0).max(room.min(240.0)))
    }

    pub fn clamp_dimensions(&mut self) {
        self.extensions_width = self.extensions_width.clamp(240.0, 760.0);
        self.left_width = self.left_width.clamp(170.0, 720.0);
        self.right_width = self.right_width.clamp(320.0, 680.0);
        self.bottom_height = self.bottom_height.clamp(140.0, 540.0);
    }

    pub fn resize_left(&mut self, delta: f32) {
        self.left_width += delta;
        self.clamp_dimensions();
    }

    pub fn resize_right(&mut self, delta: f32) {
        self.right_width += delta;
        self.clamp_dimensions();
    }

    pub fn resize_bottom(&mut self, delta: f32) {
        self.bottom_height += delta;
        self.clamp_dimensions();
    }

    pub fn save(&self, db: &StateDb, project_key: &str) -> Result<()> {
        let key = format!("dock_layout:{project_key}");
        let json = serde_json::to_string(self)?;
        db.kv_set(&key, &json)
    }

    pub fn load(db: &StateDb, project_key: &str) -> Self {
        let key = format!("dock_layout:{project_key}");
        if let Ok(Some(raw)) = db.kv_get(&key) {
            if let Ok(mut parsed) = serde_json::from_str::<Self>(&raw) {
                if parsed.active_bottom_tab == BottomPanelTab::Extension {parsed.active_bottom_tab = BottomPanelTab::Terminal;}
                parsed.clamp_dimensions();
                return parsed;
            }
        }
        Self::default()
    }
}
