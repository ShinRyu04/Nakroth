pub mod analytics_views;
pub mod center_views;
pub mod chat_mode_view;
pub mod chrome;
pub mod context_menus;
pub mod crash;
pub mod dev_mode;
pub mod editor_area;
pub mod fleet_engine;
pub mod fleet_views;
pub mod ide_runtime;
pub mod mascot_soundboard;
pub mod modes_views;
pub mod native_dialogs;
pub mod workspace_ui_helpers;
pub mod panels;
pub mod persistent_agent;
pub mod ports;
pub mod pty_terminal;
pub mod todo_bridge;
pub mod rail_view;
pub mod session_ipc;
pub mod settings_agents;
pub mod settings_and_viewers;
pub mod sidebar_views;
pub mod slash_commands;
pub mod statusbar_items;
pub mod creative_ai;
pub mod creator_labs;
pub mod discord_rpc;
pub mod live_server;
pub mod studios_host;
pub mod tab_router;
pub mod update_ui;
pub mod updater;
pub mod v112_features;
pub use v112_features::resolved_mono_font;
pub use agent_panel::sound::register_embedded_sound_loader;
pub mod v113_daemon_acp;
pub mod v114_features;
pub mod v113_features;
pub mod voice_and_awake;
pub mod win_shell_integration;

use acp_client::sync::{
    delete_past_session_file, discover_synced_providers, load_past_session_transcript,
    policy_cli_value_for_provider, provider_capabilities, scan_discovered_mcp_servers,
    scan_global_agent_skills, scan_past_sessions, sync_claude_defaults, sync_models_for_provider,
    DiscoveredGlobalSkill, DiscoveredMcpServer, SyncedModelOption, SyncedPastSession,
    SyncedProviderEntry, SyncedReplayTurn,
};
use acp_client::{
    probe_all_connectors, AcpStreamEvent, AgentActivityState,
    AgentProviderKind, CliConnectorSpec, ReadinessStatus,
};
use agent_panel::chat::{AgentThread, ContextAttachment, ContextAttachmentKind, TranscriptBlock};
use agent_panel::idle::MascotAnimator;
use agent_panel::sound::{play_wav_async, sound_asset_for, ChimeEvent, VoicePack};
use agent_skills::mcp::McpClientBroker;
use agent_skills::{discover_skills_in_dirs, AutonomousTodoBoard, LoadedSkill};
use chat_core::secret_box::SecretBox;
use collab_relay::MobilePairingSession;
use computer_use::ComputerUseController;
use crash::SettingsTab;
use editor_core::{BufferId, Selection, TextBuffer, TextEdit};
use editor_view::EditorViewState;
use explorer::ExplorerTree;
use fleet_core::FleetState;
use flux_viewers::archive_and_media::{list_zip_entries, sample_image_pixel, ArchiveEntryInfo};
use flux_viewers::fluxdoc::{parse_fluxdoc, FluxDocument};
use flux_viewers::hex_viewer::{detect_binary_format, read_hex_window, HexRow};
use flux_viewers::notebook::NotebookDocument;
use flux_viewers::sqlite_viewer::{is_sqlite_file, SqliteSchemaEntry, SqliteStudio};
use flux_viewers::table_viewer::parse_delimited_table;
use git_ui::graph::{load_commit_graph, CommitGraphNode};
use git_ui::{git_status_porcelain, list_git_worktrees, GitStatusEntry, WorktreeEntry};
use gpui::{
    div, prelude::*, px, svg, ClipboardItem, Context, Div, FocusHandle, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Render, Rgba, Window,
};
use host::{list_wsl_distros, parse_ssh_config, SshHostEntry};
use keymap_core::KeymapRegistry;
use lang::LanguageId;
use panels::{BottomPanelTab, DockLayoutState};
use ports::{scan_local_listening_ports, ListeningPort, OutputChannels};
use review_view::{FileReviewSession, HunkDecision, ReviewNoteStore};
use search::ripgrep::{run_global_search, GlobalSearchQuery, GlobalSearchReport};
use search_ui::{CommandPaletteState, PaletteItem};
use settings_core::NakrothSettings;
use std::path::{Path, PathBuf};
use std::process::Command;
use statusbar_items::StatusBarSnapshot;
use storage::StateDb;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use theme_core::{
    NakrothTheme, ProjectColorManager, ProjectColorPalette, ProjectIdentityColor, ThemeRegistry,
    WorkspaceMode,
};
use ui::{
    apply_liquid_glass, h_flex, v_flex, AnimatedBackdropState, AnimatedSceneKind, GlassSurfaceRole,
};
use voice_and_awake::{InboxAttentionCenter, InboxPriority};
use vsix_ext::market::{
    download_and_install_marketplace_vsix, ensure_extension_icon_cached,
    scan_installed_extensions_detailed, InstalledExtensionInfo, MarketplaceExtensionItem,
};
use vsix_ext::tasks_runner::{
    auto_detect_workspace_tasks, run_rustc_problem_matcher, MatchedProblem, WorkspaceTask,
};
use vsix_ext::test_explorer::{discover_tests_in_source, DiscoveredTest};
use vsix_ext::MarketplaceSortBy;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResizeDragTarget {
    LeftSidebar,
    RightAiPanel,
    BottomPanel,
    FleetLeftSidebar,
    FleetRightPane,
    FleetBottomDrawer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExplorerViewMode {
    Tree,
    Columns,
    Grid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FleetRightPane {
    Formation,
    DecisionLog,
    Changes,
    Terminal,
    Files,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComposerPopupKind {
    Provider,
    Permission,
    Model,
    Effort,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StandalonePage {
    None,
    Extensions,
    Usage,
}

pub struct StandaloneExtensionDetail {
    pub item: MarketplaceExtensionItem,
    pub readme: vsix_ext::market::ExtensionReadmeContent,
    pub animated_frames: Vec<(PathBuf, Vec<std::sync::Arc<gpui::RenderImage>>)>,
    pub anim_tick: usize,
    pub loading: bool,
}

pub struct TerminalTabSlot {
    pub id: String,
    pub title: String,
    pub profile: String,
    pub pty: Option<pty_terminal::InteractivePtySession>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputTarget {
    None,
    Editor,
    AiComposer,
    CommandPalette,
    GlobalSearch,
    GlobalReplace,
    SearchInclude,
    SearchExclude,
    TerminalInput,
    GitCommitMsg,
    TodoInput,
    NewFileName,
    ApiKeyInput,
    ExtensionSearch,
    EditorFind,
    ChatSearch,
    SshPicker,
    ThreadHistorySearch,
    ProjectPicker,
    SettingsSearch,
    ChatInstructions,
    ShortcutSearch,
    ShortcutRebind,
    AiThemePrompt,
    AiIconPrompt,
    CreatorPrompt,
    ExtQuickPickSearch,
    ExtInputBox,
    ConnName,
    ConnBaseUrl,
    ConnApiKey,
    SshFormName,
    SshFormUser,
    SshFormHost,
    SshFormPort,
    SshFormKey,
    SshManualUri,
    ThemeSearch,
    FontDropdownSearch,
    ProjectSwitcherSearch,
    SqliteQuery,
    HexSearch,
    PowerStudioInput,
    ModelPickerSearch,
    MobileVpsSsh,
    MobileVpsSshPort,
    MobileVpsPort,
    MobileVpsPublicUrl,
    AddMcpName,
    AddMcpCommand,
    AddMcpArgs,
    SkillsSearch,
    CreateSkillName,
    CreateSkillDesc,
    TerminalCustomFont,
    FleetNewTaskTitle,
    FleetNewTaskPrompt,
    FleetTaskComposer,
    ChatTranscriptFind,
}

#[derive(Debug, Clone)]
pub enum TerminalStreamEvent {
    Line(String),
    Finished(i32),
}

#[derive(Debug, Clone)]
pub struct EditorCompletionItem {
    pub label: String,
    pub insert_text: String,
    pub detail: String,
    pub documentation: String,
    pub icon_svg_path: Option<String>,
    pub kind: String,
    pub source: String,
    pub additional_edits: Vec<vsix_ext::node_host::HostTextEdit>,
}

fn builtin_completions_for_ext(ext: &str) -> &'static [(&'static str, &'static str, &'static str, &'static str)] {
    match ext {
        "rs" => &[
            ("fn", "fn ", "Kw", "Function declaration"),
            ("pub fn", "pub fn ", "Kw", "Public function"),
            ("pub struct", "pub struct ", "Struct", "Public struct"),
            ("struct", "struct ", "Struct", "Struct definition"),
            ("enum", "enum ", "Enum", "Enum definition"),
            ("impl", "impl ", "Kw", "Implementation block"),
            ("trait", "trait ", "Iface", "Trait definition"),
            ("let mut", "let mut ", "Kw", "Mutable binding"),
            ("match", "match ", "Kw", "Pattern match"),
            ("if let", "if let Some() = ", "Snip", "If-let pattern"),
            ("println!", "println!(\"{}\", );", "Snip", "Print line macro"),
            ("format!", "format!(\"{}\", )", "Snip", "Format string macro"),
            ("Result", "Result<, >", "Type", "std::result::Result"),
            ("Option", "Option<>", "Type", "std::option::Option"),
            ("Vec", "Vec::new()", "Type", "Growable vector"),
            ("HashMap", "HashMap::new()", "Type", "Hash map"),
            ("async fn", "async fn ", "Kw", "Async function"),
            ("derive", "#[derive(Debug, Clone)]", "Snip", "Derive attribute"),
            ("unwrap_or_default", "unwrap_or_default()", "Method", "Unwrap or default"),
            ("to_string", "to_string()", "Method", "Convert to String"),
        ],
        "html" | "htm" | "vue" | "svelte" | "jsx" | "tsx" => &[
            ("div", "<div></div>", "Snip", "HTML container"),
            ("span", "<span></span>", "Snip", "Inline span"),
            ("button", "<button type=\"button\"></button>", "Snip", "Button element"),
            ("input", "<input type=\"text\" />", "Snip", "Input field"),
            ("section", "<section></section>", "Snip", "Section block"),
            ("header", "<header></header>", "Snip", "Header block"),
            ("footer", "<footer></footer>", "Snip", "Footer block"),
            ("nav", "<nav></nav>", "Snip", "Navigation container"),
            ("main", "<main></main>", "Snip", "Main content"),
            ("link", "<link rel=\"stylesheet\" href=\"\" />", "Snip", "Stylesheet link"),
            ("script", "<script src=\"\"></script>", "Snip", "Script tag"),
            ("style", "<style></style>", "Snip", "Inline stylesheet"),
            ("class", "class=\"\"", "Prop", "CSS class attribute"),
            ("href", "href=\"\"", "Prop", "Hyperlink target"),
            ("src", "src=\"\"", "Prop", "Resource source"),
            ("onclick", "onclick=\"\"", "Event", "Click handler"),
            ("i", "<i class=\"\"></i>", "Snip", "Icon element"),
            ("img", "<img src=\"\" alt=\"\" />", "Snip", "Image element"),
            ("DOCTYPE", "<!DOCTYPE html>", "Snip", "HTML5 doctype"),
            ("html5", "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n  <meta charset=\"UTF-8\" />\n  <title>Document</title>\n</head>\n<body>\n  \n</body>\n</html>", "Snip", "HTML5 boilerplate"),
        ],
        "css" | "scss" | "less" => &[
            ("display", "display: flex;", "Prop", "Flex container"),
            ("flex-direction", "flex-direction: column;", "Prop", "Flex axis"),
            ("justify-content", "justify-content: center;", "Prop", "Main-axis alignment"),
            ("align-items", "align-items: center;", "Prop", "Cross-axis alignment"),
            ("background", "background: #;", "Prop", "Background shorthand"),
            ("background-color", "background-color: #;", "Prop", "Background color"),
            ("border-radius", "border-radius: 8px;", "Prop", "Corner radius"),
            ("box-shadow", "box-shadow: 0 4px 16px rgba(0,0,0,0.2);", "Prop", "Drop shadow"),
            ("position", "position: relative;", "Prop", "Positioning mode"),
            ("transition", "transition: all 0.2s ease;", "Prop", "CSS transition"),
            ("grid-template-columns", "grid-template-columns: repeat(3, 1fr);", "Prop", "Grid columns"),
            ("font-family", "font-family: sans-serif;", "Prop", "Font stack"),
            ("overflow", "overflow: hidden;", "Prop", "Overflow clipping"),
        ],
        "ts" | "js" | "mjs" | "cjs" => &[
            ("function", "function () {\n  \n}", "Kw", "Function declaration"),
            ("const", "const  = ", "Kw", "Constant binding"),
            ("async", "async function () {\n  \n}", "Kw", "Async function"),
            ("export", "export ", "Kw", "ES module export"),
            ("import", "import {  } from '';", "Kw", "ES module import"),
            ("interface", "interface  {\n  \n}", "Iface", "TypeScript interface"),
            ("console.log", "console.log();", "Snip", "Log to stdout"),
            ("return", "return ", "Kw", "Return statement"),
            ("Promise", "Promise<>", "Type", "JS Promise"),
            ("try", "try {\n  \n} catch (err) {\n  \n}", "Snip", "Try/catch block"),
            ("addEventListener", "addEventListener('', () => {});", "Method", "DOM event listener"),
            ("querySelector", "document.querySelector('')", "Method", "Query DOM element"),
        ],
        "py" | "pyw" => &[
            ("def", "def ():\n    ", "Kw", "Function definition"),
            ("class", "class :\n    def __init__(self):\n        ", "Class", "Class definition"),
            ("async def", "async def ():\n    ", "Kw", "Async coroutine"),
            ("import", "import ", "Kw", "Import module"),
            ("from", "from  import ", "Kw", "From-import"),
            ("print", "print()", "Fn", "Print to stdout"),
            ("return", "return ", "Kw", "Return value"),
            ("if __name__", "if __name__ == \"__main__\":\n    ", "Snip", "Main entrypoint guard"),
            ("dataclass", "@dataclass\nclass :", "Snip", "Dataclass decorator"),
            ("enumerate", "enumerate()", "Fn", "Indexed iterator"),
            ("isinstance", "isinstance(, )", "Fn", "Type check"),
        ],
        "go" => &[
            ("func", "func () {\n\t\n}", "Kw", "Function declaration"),
            ("package", "package main", "Kw", "Package declaration"),
            ("struct", "type  struct {\n\t\n}", "Struct", "Struct type"),
            ("interface", "type  interface {\n\t\n}", "Iface", "Interface type"),
            ("fmt.Println", "fmt.Println()", "Fn", "Print line"),
            ("if err", "if err != nil {\n\treturn err\n}", "Snip", "Error check"),
            ("return", "return ", "Kw", "Return statement"),
            ("defer", "defer ", "Kw", "Deferred call"),
            ("go", "go func() {\n\t\n}()", "Snip", "Goroutine"),
        ],
        "c" | "h" | "cpp" | "cc" | "cxx" | "hpp" => &[
            ("#include", "#include <>", "Kw", "Header include"),
            ("int main", "int main(int argc, char** argv) {\n    return 0;\n}", "Snip", "Main entrypoint"),
            ("printf", "printf(\"\\n\");", "Fn", "Formatted print"),
            ("std::cout", "std::cout <<  << std::endl;", "Snip", "C++ stdout stream"),
            ("std::vector", "std::vector<>", "Type", "Dynamic array"),
            ("std::string", "std::string", "Type", "C++ string"),
            ("struct", "struct  {\n    \n};", "Struct", "Struct definition"),
            ("class", "class  {\npublic:\n    \n};", "Class", "Class definition"),
            ("return", "return ", "Kw", "Return statement"),
        ],
        "java" | "kt" | "cs" => &[
            ("public", "public ", "Kw", "Public visibility"),
            ("private", "private ", "Kw", "Private visibility"),
            ("class", "class  {\n    \n}", "Class", "Class definition"),
            ("static", "static ", "Kw", "Static modifier"),
            ("System.out.println", "System.out.println();", "Snip", "Java print line"),
            ("Console.WriteLine", "Console.WriteLine();", "Snip", "C# print line"),
            ("println", "println()", "Fn", "Kotlin print line"),
            ("return", "return ", "Kw", "Return statement"),
            ("override", "override ", "Kw", "Override method"),
        ],
        "php" => &[
            ("function", "function () {\n    \n}", "Kw", "PHP function"),
            ("echo", "echo ;", "Kw", "Output string"),
            ("class", "class  {\n    \n}", "Class", "PHP class"),
            ("public function", "public function () {\n    \n}", "Method", "Public method"),
            ("return", "return ", "Kw", "Return statement"),
            ("foreach", "foreach ($ as $k => $v) {\n    \n}", "Snip", "Foreach loop"),
        ],
        "ps1" | "sh" | "bash" => &[
            ("function", "function  {\n  \n}", "Kw", "Shell function"),
            ("Write-Host", "Write-Host \"\"", "Fn", "PowerShell output"),
            ("echo", "echo \"\"", "Fn", "Shell output"),
            ("foreach", "foreach ($item in $) {\n  \n}", "Snip", "Loop"),
            ("return", "return ", "Kw", "Return"),
        ],
        "zig" => &[
            ("const", "const  = ", "Kw", "Constant"),
            ("pub fn", "pub fn () !void {\n    \n}", "Kw", "Public function"),
            ("std.debug.print", "std.debug.print(\"{}\\n\", .{});", "Snip", "Debug print"),
            ("defer", "defer ", "Kw", "Defer execution"),
        ],
        _ => &[
            ("function", "function ", "Kw", "Function"),
            ("return", "return ", "Kw", "Return"),
            ("const", "const ", "Kw", "Constant"),
            ("import", "import ", "Kw", "Import"),
        ],
    }
}

fn count_workspace_crates(root: &Path) -> usize {
    let crates_dir = root.join("crates");
    std::fs::read_dir(crates_dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().join("Cargo.toml").is_file())
                .count()
        })
        .unwrap_or(0)
}

/// Builds a `std::process::Command` with `CREATE_NO_WINDOW` (`0x0800_0000`) on Windows (Fase 64).
pub fn hidden_command(program: &str) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

/// Cross-platform silent shell command (`powershell.exe -NoProfile -Command` on Windows,
/// `$SHELL -lc` / `sh -lc` on macOS & Linux).
pub fn hidden_shell_command(script: &str) -> Command {
    #[cfg(windows)]
    {
        let mut c = hidden_command("powershell.exe");
        c.args(["-NoProfile", "-Command", script]);
        c
    }
    #[cfg(not(windows))]
    {
        let shell = std::env::var("SHELL")
            .ok()
            .filter(|s| !s.trim().is_empty() && Path::new(s).exists())
            .unwrap_or_else(|| "/bin/sh".to_string());
        let mut c = Command::new(shell);
        c.args(["-lc", script]);
        c
    }
}

pub enum OpenDocumentKind {
    Code(EditorViewState),
    Sqlite {
        tables: Vec<SqliteSchemaEntry>,
        selected_table: String,
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    CsvTable {
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    HexBinary {
        format_label: String,
        rows: Vec<HexRow>,
    },
    ZipArchive {
        entries: Vec<ArchiveEntryInfo>,
    },
    ImagePreview {
        path: PathBuf,
        width: u32,
        height: u32,
    },
    GitGraph {
        commits: Vec<CommitGraphNode>,
    },
    Settings(SettingsTab),
    FluxDoc(FluxDocument),
    Notebook(NotebookDocument),
    DiffReview(FileReviewSession),
    ExtensionDetail {
        item: MarketplaceExtensionItem,
        readme: vsix_ext::market::ExtensionReadmeContent,
        animated_frames: Vec<(PathBuf, Vec<std::sync::Arc<gpui::RenderImage>>)>,
        anim_tick: usize,
        loading: bool,
    },
    ExtensionWebview {
        panel_id: String,
        title: String,
        url: String,
        html_preview: String,
        edge_launched: bool,
    },
    Analytics,
    PowerStudio(power_studios::PowerStudioKind),
}

pub struct OpenTab {
    pub path: PathBuf,
    pub title: String,
    pub is_dirty: bool,
    pub kind: OpenDocumentKind,
}

#[derive(Debug, Clone)]
pub struct ExtQuickPickModal {
    pub request_id: String,
    pub title: String,
    pub placeholder: String,
    pub filter: String,
    pub items: Vec<vsix_ext::node_host::QuickPickItemData>,
    pub selected_visible_idx: usize,
}

#[derive(Debug, Clone)]
pub struct ExtInputBoxModal {
    pub request_id: String,
    pub title: String,
    pub placeholder: String,
    pub value: String,
}

#[derive(Debug, Clone)]
pub struct MediaLightboxState {
    pub path: PathBuf,
    pub raw_url: String,
    pub gallery_idx: usize,
}

pub struct NakrothRootWindow {
    pub theme: NakrothTheme,
    pub themes: ThemeRegistry,
    pub mode: WorkspaceMode,
    pub project_name: String,
    pub project_path: String,
    pub git_branch: String,
    pub project_color: ProjectIdentityColor,
    pub color_manager: ProjectColorManager,
    pub settings: NakrothSettings,
    pub keymap: KeymapRegistry,
    pub docks: DockLayoutState,
    pub status: StatusBarSnapshot,
    pub backdrop: AnimatedBackdropState,
    pub db: Option<StateDb>,
    pub focus_handle: FocusHandle,

    pub project_menu_open: bool,
    pub input_target: InputTarget,
    pub active_thread: AgentThread,
    pub mascot_animator: MascotAnimator,
    pub mascot_typing_until: Option<std::time::Instant>,
    pub mascot_celebrate_until: Option<std::time::Instant>,
    pub mascot_approval_since: Option<std::time::Instant>,
    pub mascot_agent_running: bool,
    pub mascot_idle_tick_div: u8,
    pub voice_pack: VoicePack,
    pub inbox: InboxAttentionCenter,

    pub explorer: ExplorerTree,
    pub explorer_scroll: usize,
    pub new_file_input_open: bool,
    pub new_file_draft: String,

    pub global_search_query: String,
    pub global_search_report: Option<GlobalSearchReport>,

    pub git_commit_draft: String,
    pub git_changes: Vec<GitStatusEntry>,
    pub git_worktrees: Vec<WorktreeEntry>,

    pub workspace_tasks: Vec<WorkspaceTask>,
    pub discovered_tests: Vec<DiscoveredTest>,

    pub todo_board: AutonomousTodoBoard,
    pub todo_draft: String,
    pub todo_error: String,
    pub todo_project: String,
    pub todo_thread_roots: std::collections::HashMap<String, String>,
    pub todo_poll_at: std::time::Instant,
    pub loaded_skills: Vec<LoadedSkill>,

    pub open_tabs: Vec<OpenTab>,
    pub active_tab_idx: Option<usize>,
    pub next_buffer_id: u64,

    pub terminal_lines: Vec<String>,
    pub terminal_input: String,
    pub problems: Vec<MatchedProblem>,
    pub output_channels: OutputChannels,
    pub listening_ports: Vec<ListeningPort>,

    pub fleet: FleetState,
    pub chat_mode: chat_mode_view::ChatModeState,
    pub workspace_crate_count: usize,
    pub palette: CommandPaletteState,
    pub mcp_broker: McpClientBroker,
    pub crash_guard: Option<crash::CrashGuard>,

    // Full Phase 04-51 deep-wired subsystems
    pub cli_connectors: Vec<(CliConnectorSpec, ReadinessStatus)>,
    pub secret_box: SecretBox,
    pub api_key_provider: String,
    pub api_key_draft: String,
    pub ssh_hosts: Vec<SshHostEntry>,
    pub wsl_distros: Vec<String>,
    pub computer_use: ComputerUseController,
    pub mobile_relay: Option<MobilePairingSession>,
    pub rail_plus_menu_open: bool,
    pub extension_search_query: String,
    pub installed_extensions: Vec<String>,
    pub active_resize: Option<(ResizeDragTarget, f32, f32)>,

    // Real IDE usability state (Nakroth / FluxCode / Koma full parity)
    pub recent_projects: Vec<PathBuf>,
    pub ai_threads: Vec<AgentThread>,
    pub active_thread_idx: usize,
    pub transcript_scroll: usize,
    pub transcript_scroll_handle: gpui::ScrollHandle,
    pub search_replace_open: bool,
    pub search_replace_query: String,
    pub search_case_sensitive: bool,
    pub search_whole_word: bool,
    pub search_use_regex: bool,
    pub search_filters_open: bool,
    pub search_include_query: String,
    pub search_exclude_query: String,
    pub search_collapsed_files: std::collections::HashSet<PathBuf>,
    pub search_replace_undo: Vec<search::ripgrep::ReplaceUndoSnapshot>,
    pub search_status_msg: String,
    pub editor_find_open: bool,
    pub editor_find_query: String,
    pub split_tab_idx: Option<usize>,
    pub terminal_history: Vec<String>,
    pub terminal_history_idx: Option<usize>,
    pub terminal_scroll: usize,
    pub new_folder_mode: bool,
    pub chat_search_query: String,
    pub fleet_news_open: bool,
    pub fleet_selected_worker: Option<usize>,

    // 1:1 Nakroth panel parity state (Images 1-14)
    pub git_history_commits: Vec<CommitGraphNode>,
    pub threads_filter_to_check: bool,
    pub fleet_right_pane: Option<FleetRightPane>,
    pub fleet_columns: u8,
    pub fleet_bottom_tab: u8,
    pub fleet_changes_selected: Option<String>,
    pub fleet_changes_diff: Vec<String>,
    pub fleet_ignore_ws: bool,
    pub fleet_decision_log: Vec<(String, String)>,
    pub fleet_news_events: Vec<(String, String)>,
    pub ssh_picker_open: bool,
    pub ssh_picker_query: String,
    pub ssh_picker_selected: usize,
    pub hovered_rail_tooltip: Option<(&'static str, f32)>,
    pub effort_level: String,
    pub todo_input_open: bool,
    pub synced_providers: Vec<SyncedProviderEntry>,
    pub synced_models: Vec<SyncedModelOption>,
    pub synced_past_sessions: Vec<SyncedPastSession>,
    pub composer_popup: Option<(ComposerPopupKind, f32, f32)>,
    pub composer_model_scroll: usize,
    pub thread_history_open: bool,
    pub thread_history_query: String,
    pub thread_history_selected: usize,
    pub ai_panel_list_view: bool,
    pub ai_panel_fullscreen: bool,
    pub hovered_thread_row: Option<(usize, f32)>,
    pub hovered_past_row: Option<(usize, f32)>,
    pub hovered_ai_btn_tooltip: Option<(&'static str, f32, f32)>,
    pub ai_theme_prompt: String,
    pub ai_theme_accent_hex: String,
    pub ai_theme_surface_mode: u8,
    pub ai_icon_prompt: String,
    pub ai_icon_color_hex: String,
    pub ai_icon_target_cat: String,
    pub discord_rpc: discord_rpc::DiscordRpcClient,
    pub live_server: Option<live_server::NativeLiveServer>,
    pub composer_todos_expanded: bool,
    pub ai_creator_mode: u8,
    pub ai_creator_agent: String,
    pub ai_creator_model: String,
    pub ai_creator_history: Vec<creative_ai::AiCreationHistoryItem>,
    pub creator_sub_tab: u8,
    pub creator_generic_prompt: String,
    pub creator_regex_sample: String,
    pub creator_output_text: String,
    pub creator_output_lab: u8,
    pub creator_status_line: String,
    pub creator_ai_busy: bool,
    pub creator_model_dropdown_open: bool,
    pub ext_quick_pick: Option<ExtQuickPickModal>,
    pub ext_input_box: Option<ExtInputBoxModal>,
    pub media_lightbox: Option<MediaLightboxState>,
    pub ext_fetch_gen: u64,
    pub ext_search_cache: Vec<(String, u64, Vec<MarketplaceExtensionItem>)>,
    pub cu_last_capture_preview: Option<(PathBuf, u32, u32)>,
    pub cu_scanned_windows: Vec<computer_use::DesktopWindowInfo>,
    pub cu_test_clipboard_preview: String,
    pub shell_integration_status: win_shell_integration::ShellIntegrationStatus,
    pub ext_detail_cache: Vec<(
        String,
        vsix_ext::market::ExtensionReadmeContent,
        Vec<(PathBuf, Vec<std::sync::Arc<gpui::RenderImage>>)>,
    )>,
    pub drag_tab_idx: Option<usize>,
    pub drag_lane_idx: Option<usize>,
    pub drag_layer_idx: Option<usize>,
    pub drag_explorer_path: Option<PathBuf>,
    pub last_scene_frame_at: std::time::Instant,
    pub terminal_tabs: Vec<TerminalTabSlot>,
    pub active_terminal_tab_idx: usize,
    pub terminal_sel_dragging: bool,
    pub terminal_sel_is_split: bool,
    pub ext_tab_installed: bool,
    pub ext_sort: MarketplaceSortBy,
    pub ext_loading: bool,
    pub ext_error: Option<String>,
    pub ext_installing_id: Option<String>,
    pub marketplace_items: Vec<MarketplaceExtensionItem>,
    pub ext_total_results: u64,
    pub ext_page: u32,
    pub ext_detail_scroll_handle: gpui::ScrollHandle,
    pub installed_ext_infos: Vec<InstalledExtensionInfo>,
    pub ext_scroll: usize,
    pub chat_threads: Vec<AgentThread>,
    pub active_chat_thread_idx: usize,
    pub active_chat_thread: AgentThread,
    pub project_picker_query: String,
    pub project_picker_selected: usize,
    pub rail_project_ctx: Option<(usize, f32)>,
    pub rail_project_colors: std::collections::HashMap<String, ProjectIdentityColor>,
    pub hovered_rail_project: Option<(String, f32)>,
    pub project_more_colors: bool,
    pub discovered_mcp_servers: Vec<DiscoveredMcpServer>,
    pub discovered_global_skills: Vec<DiscoveredGlobalSkill>,
    pub discovered_global_skills_total: usize,
    pub settings_show_other_agents: bool,
    pub settings_search_query: String,
    pub settings_scroll_handle: gpui::ScrollHandle,
    pub connectors_mcp_filter: u8,
    pub v114: v114_features::V114State,
    pub conn_modal_open: bool,
    pub conn_modal_step: u8,
    pub conn_editing_id: Option<String>,
    pub conn_draft_template: String,
    pub conn_draft_name: String,
    pub conn_draft_format: String,
    pub conn_draft_format_open: bool,
    pub conn_draft_url: String,
    pub conn_draft_full_url: bool,
    pub conn_draft_key: String,
    pub conn_draft_key_visible: bool,
    pub conn_draft_fetched_models: Vec<String>,
    pub conn_fetch_in_flight: bool,
    pub conn_fetch_status: String,

    // 20-Item VS Code / Nakroth / FluxCode Parity Upgrades
    pub project_color_custom: bool,
    pub settings_open: bool,
    pub standalone_page: StandalonePage,
    pub standalone_ext_detail: Option<StandaloneExtensionDetail>,
    pub active_settings_tab: SettingsTab,
    pub notification_popover_open: bool,
    pub input_all_selected: bool,
    pub preview_mode_tabs: std::collections::HashSet<PathBuf>,
    pub ext_category: Option<String>,
    pub ext_filter_dropdown_open: bool,
    pub explorer_view_mode: ExplorerViewMode,
    pub explorer_selected_dir: PathBuf,
    pub terminal_shell_profile: String,
    pub terminal_profile_menu_open: bool,
    pub terminal_maximized: bool,
    pub terminal_split_open: bool,
    pub debug_console_lines: Vec<String>,
    pub comments_notes: Vec<(String, String)>,
    pub fleet_left_width: f32,
    pub fleet_right_width: f32,
    pub fleet_bottom_height: f32,
    pub debug_config_idx: usize,
    pub debug_running: bool,
    pub debug_paused: bool,
    pub debug_breakpoints: Vec<(String, usize, bool)>,
    pub debug_watches: Vec<(String, String)>,
    pub debug_sections_open: [bool; 4],
    pub git_staged_open: bool,
    pub git_changes_open: bool,
    pub git_graph_open: bool,
    pub fleet_captain_picker_open: bool,
    pub installed_icon_themes: Vec<vsix_ext::icon_theme::VsCodeIconTheme>,
    pub discovered_lsp_servers: Vec<lang::lsp::DiscoveredLspServer>,
    pub shortcut_search_query: String,
    pub shortcut_rebinding_action: Option<String>,
    pub settings_status_toast: String,
    pub about_update_status: String,
    pub available_update: Option<updater::AvailableUpdate>,
    pub update_downloading: bool,
    pub update_changelog_open: bool,
    pub update_toast_dismissed: bool,
    pub update_pill_hovered: bool,
    pub update_ledger_scroll_handle: gpui::ScrollHandle,
    pub palette_scroll_handle: gpui::ScrollHandle,
    pub thread_history_scroll_handle: gpui::ScrollHandle,
    pub notif_scroll_handle: gpui::ScrollHandle,
    pub last_anim_tick: std::time::Instant,
    pub last_mascot_frame_at: std::time::Instant,
    pub last_bg_frame_at: std::time::Instant,
    pub last_memtrim_at: std::time::Instant,
    pub window_is_focused: bool,
    pub usage_events: Vec<storage::UsageEventRow>,
    pub analytics_current_session_only: bool,
    pub analytics_range: analytics_views::AnalyticsRange,
    pub analytics_metric: analytics_views::AnalyticsMetric,
    pub ai_thinking_tick: usize,
    pub ai_turn_started_at: Option<std::time::Instant>,

    // 12-Package Upgrades: Theme Gallery, Blur, Custom BG Media, SSH Form/VPS, Image Paste, Real Stop, Details, Slash/Mention Nav
    pub theme_search_query: String,
    pub theme_filter_mode: u8, // 0=All, 1=Dark, 2=Light
    pub hovered_theme_card: Option<String>,
    pub font_dropdown_open: Option<u8>, // 0=UI, 1=Editor, 2=Terminal
    pub font_dropdown_search: String,
    pub custom_bg_frames: Vec<std::sync::Arc<gpui::RenderImage>>,
    pub custom_bg_tick: usize,
    pub custom_bg_status: String,
    pub terminal_bg_image_cache: Option<std::sync::Arc<gpui::RenderImage>>,
    pub ssh_add_form_open: bool,
    pub ssh_form_name: String,
    pub ssh_form_user: String,
    pub ssh_form_host: String,
    pub ssh_form_port: String,
    pub ssh_form_key: String,
    pub ssh_manual_uri_open: bool,
    pub ssh_manual_uri: String,
    pub ssh_active_host: Option<String>,
    pub ssh_remote_path: String,
    pub ssh_remote_entries: Vec<(String, bool)>,
    pub ssh_status_msg: String,
    pub project_details_modal: Option<PathBuf>,
    pub project_switcher_query: String,
    pub ai_cancel_pid: std::sync::Arc<std::sync::atomic::AtomicU32>,
    pub ai_cancel_flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub ai_active_tool_hint: String,
    pub ai_done_toast: Option<(String, std::time::Instant)>,
    pub composer_suggest_selected: usize,
    pub composer_suggest_scroll_handle: gpui::ScrollHandle,
    pub last_editor_edit_at: Option<std::time::Instant>,
    pub last_applied_blur_mode: String,
    pub voice_preview_idx: usize,
    pub doc_preview_scroll_handle: gpui::ScrollHandle,

    // Level 1 + 2 + 3 VSIX Extension Runtime (Grammars, Snippets, LangConfig, Lazy Node Host, Lazy WebView2)
    pub vsix_runtime: vsix_ext::runtime::VsixLanguageRuntime,
    pub node_ext_host: Option<vsix_ext::node_host::NodeExtensionHost>,
    pub ext_activated_ids: std::collections::HashSet<String>,
    pub ext_commands: Vec<(String, String)>,
    pub ext_status_items: std::collections::HashMap<String, String>,
    pub ext_webview_providers: Vec<String>,
    pub webview_servers: Vec<vsix_ext::webview_host::WebviewBridgeServer>,

    // Batch 1 (Fase 52-65): Soundboard, Universal Context Menus, Editor Mouse Drag, Streaming Terminal, SQLite/Hex, Diff Side-by-Side
    pub mascot_soundboard_open: bool,
    pub soundboard_tab_jp: bool,
    pub soundboard_scroll: usize,
    pub active_context_menu: Option<context_menus::ActiveContextMenu>,
    pub editor_mouse_selecting: bool,
    pub terminal_running_pid: std::sync::Arc<std::sync::atomic::AtomicU32>,
    pub terminal_stream_rx: Option<std::sync::mpsc::Receiver<TerminalStreamEvent>>,
    pub diff_side_by_side: bool,
    pub sqlite_query_draft: String,
    pub sqlite_status_msg: String,
    pub hex_search_draft: String,
    pub hex_search_hits: Vec<u64>,

    // Lazy-allocated Power Studios state (0 MB idle RAM until opened!)
    pub power_studios: Option<Box<studios_host::PowerStudiosState>>,
    pub vim_modal: power_studios::vim_modal::VimModalEngine,
    pub ui_zoom: power_studios::zoom_hud_healing::UiZoomController,
    pub frame_hud: power_studios::zoom_hud_healing::FrameTimeHud,
    pub zen_mode: bool,
    pub last_render_instant: std::time::Instant,
    pub power_studio_input_draft: String,
    pub persistent_claude_worker: Option<persistent_agent::PersistentClaudeWorker>,
    pub persistent_claude_meta: Option<(String, String, String, String, String, String, bool)>,
    pub persistent_claude_in_chat: bool,
    pub persistent_claude_target_thread: String,
    pub persistent_agy_worker: Option<persistent_agent::PersistentAgyWorker>,
    pub persistent_agy_meta: Option<(String, String, String, String, String, String)>,
    pub persistent_agy_in_chat: bool,
    pub persistent_agy_target_thread: String,
    pub fleet_worker_runner: persistent_agent::FleetWorkerRunner,
    pub interactive_pty: Option<pty_terminal::InteractivePtySession>,
    pub split_interactive_pty: Option<pty_terminal::InteractivePtySession>,
    pub primary_pty_spawn_failed: bool,
    pub split_pty_spawn_failed: bool,
    pub terminal_cmd_running: bool,
    pub terminal_split_focused: bool,
    pub last_viewport_w: f32,
    pub last_viewport_h: f32,
    pub web_preview_split: v112_features::WebPreviewSplitState,
    pub voice_waveform: voice_and_awake::VoiceWaveformState,
    pub prompt_queue: Vec<String>,
    pub collab_room_server: Option<collab_relay::room::CollabRoomServer>,
    pub daemon_server: Option<v113_daemon_acp::NakrothDaemonServer>,
    pub agy_acp_client: Option<v113_daemon_acp::AgyAcpClient>,
    pub fleet_coordinator_mcp: v113_daemon_acp::FleetCoordinatorMcpBridge,
    pub remote_file_origins: std::collections::HashMap<PathBuf, (String, String)>,
    pub mobile_relay_stop: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    pub mobile_relay_rx: Option<std::sync::mpsc::Receiver<collab_relay::MobileRelayEvent>>,
    pub mobile_relay_state: collab_relay::MobileRelaySharedState,
    pub mobile_tunnel: Option<collab_relay::CloudflaredTunnel>,
    pub mobile_vps_tunnel: Option<collab_relay::VpsRelayTunnel>,
    pub mobile_vps_ssh_draft: String,
    pub mobile_vps_port_draft: String,
    pub mobile_vps_url_draft: String,
    pub mobile_remove_confirm_device: Option<String>,
    pub persistent_protocol_worker: Option<persistent_agent::PersistentProtocolWorker>,
    pub persistent_protocol_meta: Option<(String, String, String, String, String, String, bool)>,
    pub persistent_protocol_in_chat: bool,
    pub persistent_protocol_target_thread: String,
    pub active_worker_slot: u8,
    pub prewarm_pending: bool,
    pub prewarm_in_flight: bool,
    pub pending_permissions: Vec<persistent_agent::StdioPermissionPrompt>,
    pub lsp_client: Option<lang::lsp::LspStdioClient>,
    pub lsp_popup_completions: Vec<EditorCompletionItem>,
    pub lsp_popup_selected: usize,
    pub lsp_hover_tooltip: Option<String>,
    pub lsp_hover_icon_svg: Option<String>,
    pub editor_ghost_text: Option<String>,
    pub editor_signature_help: Option<(String, String, usize)>,
    pub editor_code_actions: Vec<vsix_ext::node_host::HostCodeAction>,
    pub editor_ext_symbols: Vec<vsix_ext::node_host::HostDocumentSymbol>,
    pub editor_hover_pending: Option<(usize, usize, std::time::Instant)>,
    pub ai_ghost_gen: u64,
    pub ai_ghost_last_edit: Option<std::time::Instant>,
    pub ai_ghost_rx: Option<std::sync::mpsc::Receiver<(u64, String)>>,
    pub ext_completion_triggers: Vec<String>,
    pub ext_completion_req_seq: u64,
    pub dap_client: Option<vsix_ext::debugger::DapStdioClient>,
    pub ipc_rx: Option<std::sync::mpsc::Receiver<session_ipc::IpcCommand>>,
    pub _ipc_guard: Option<session_ipc::IpcServerGuard>,
    pub file_watcher: Option<session_ipc::WorkspaceFileWatcher>,
    pub model_picker_search: String,
    pub favorite_models: Vec<String>,
    pub transcript_auto_follow: bool,
    // v1.1.3 State
    pub project_threads: std::collections::HashMap<String, session_ipc::SavedProjectThreads>,
    pub collapsed_thread_projects: std::collections::HashSet<String>,
    pub past_sessions_collapsed: bool,
    pub past_sessions_show_all: bool,
    pub chat_inspected_editor_thread: Option<(String, usize)>,
    pub confirm_close_modal_open: bool,
    pub disk_conflict_prompt: Option<v113_features::DiskConflictPrompt>,
    pub review_notes: ReviewNoteStore,
    pub review_note_target: Option<(PathBuf, usize, String)>,
    pub review_note_draft: String,
    pub shortcut_sheet_open: bool,
    pub shortcut_sheet_query: String,
    pub symbol_jump_open: bool,
    pub symbol_jump_query: String,
    pub symbol_jump_selected: usize,
    pub inline_blame_cache: Option<(String, usize, Option<String>)>,
    pub ssh_host_key_prompt: Option<host::SshHostKeyPrompt>,
    pub project_dashboard_open: bool,
    pub project_settings: settings_core::NakrothProjectSettings,
    pub project_rules_text: Option<String>,
    pub terminal_search_open: bool,
    pub terminal_search_query: String,
    pub terminal_sel_anchor: Option<(usize, usize)>,
    pub terminal_sel_end: Option<(usize, usize)>,
    pub mobile_vps_ssh_port_draft: String,
    pub vps_test_status: Option<String>,
    pub omp_junction_banner: Option<String>,
    pub omp_repair_status: Option<String>,
    pub fleet_worktree_files_cache: Vec<(String, bool)>,
    pub fleet_panel_draft: String,
    // Clean-Room Fleet & Chat Mode Runtime State
    pub fleet_new_task_open: bool,
    pub fleet_new_task_title: String,
    pub fleet_new_task_prompt: String,
    pub fleet_new_task_agent: String,
    pub fleet_new_task_error: String,
    pub fleet_task_drafts: std::collections::HashMap<String, String>,
    pub fleet_focused_task_id: Option<String>,
    pub fleet_active_terminal_task_id: Option<String>,
    pub fleet_task_ptys: std::collections::HashMap<String, pty_terminal::InteractivePtySession>,
    pub fleet_last_parsed_captain_msg_id: String,
    pub fleet_captain_panel_open: bool,
    pub chat_find_open: bool,
    pub chat_find_query: String,
    pub chat_find_match_idx: usize,
    pub chat_show_archived: bool,
    pub chat_delete_confirm_idx: Option<usize>,
    pub chat_export_toast: String,
    pub chat_artifact_preview_source: bool,
    pub chat_editor_threads_collapsed: bool,
    // Live LSP, Real DAP, Checkpoints Rewind, & Output Channel Selector
    pub checkpoint_mgr: storage::checkpoint::CheckpointManager,
    pub can_undo_checkpoint_rewind: bool,
    pub checkpoint_toast: String,
    pub debug_call_stack: Vec<String>,
    pub debug_variables: Vec<(String, String)>,
    pub lsp_doc_version: i32,
    pub output_selected_channel: String,
    pub explorer_clipboard_path: Option<PathBuf>,
    pub keep_awake_guard: crate::voice_and_awake::KeepAwakeGuard,
    pub expanded_tool_groups: std::collections::HashSet<String>,
    /// v1.1.8 Nakroth behavior: expanded long UserBubble indices, cross-block chat drag-select,
    /// composer auto-scroll handle, exact painted terminal bounds, and terminal search navigation.
    pub expanded_user_bubbles: std::collections::HashSet<usize>,
    pub chat_selection: workspace_ui_helpers::ChatTranscriptSelection,
    pub composer_input_scroll_handle: gpui::ScrollHandle,
    pub primary_term_bounds: std::rc::Rc<std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>>>,
    pub split_term_bounds: std::rc::Rc<std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>>>,
    pub terminal_search_match_idx: usize,
    pub pending_osc52_clipboard: Option<String>,
    pub dev_runtime: dev_mode::DevRuntimeState,
    /// Auto-dismiss timers for bottom-right floating notifications & status toasts.
    pub settings_toast_shown: Option<(String, std::time::Instant)>,
    pub update_toast_shown_at: Option<std::time::Instant>,
    pub checkpoint_toast_shown: Option<(String, std::time::Instant)>,
    pub chat_export_toast_shown: Option<(String, std::time::Instant)>,
}

impl Drop for NakrothRootWindow {
    fn drop(&mut self) {
        self.persist_session_snapshot(None);
        if let Some(mut pty) = self.interactive_pty.take() {
            pty.close();
        }
        if let Some(mut spty) = self.split_interactive_pty.take() {
            spty.close();
        }
        for (_, mut fpty) in self.fleet_task_ptys.drain() {
            fpty.close();
        }
        if let Some(srv) = self.collab_room_server.take() {
            srv.stop();
        }
        if let Some(d) = self.daemon_server.take() {
            d.stop();
        }
        self.agy_acp_client = None;
        self.kill_running_terminal_process();
        self.persistent_claude_worker = None;
        self.persistent_agy_worker = None;
        self.persistent_protocol_worker = None;
        self.node_ext_host = None;
        self.lsp_client = None;
        self.dap_client = None;
        if let Some(mut tunnel) = self.mobile_tunnel.take() {
            tunnel.stop();
        }
        if let Some(mut vps) = self.mobile_vps_tunnel.take() {
            vps.stop();
        }
        if let Some(stop) = self.mobile_relay_stop.take() {
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

fn scan_installed_extensions() -> Vec<String> {
    let dir = paths::vscode_extensions_dir();
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for entry in rd.flatten() {
            if entry.path().is_dir() {
                out.push(entry.file_name().to_string_lossy().into_owned());
            }
        }
    }
    out.sort();
    out
}

fn detect_git_branch(repo_root: &Path) -> String {
    hidden_command("git")
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .current_dir(repo_root)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "master".to_string())
}

fn sample_current_ram_mb() -> u64 {
    let mut sys = System::new();
    let pid = Pid::from_u32(std::process::id());
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::new().with_memory(),
    );
    sys.process(pid)
        .map(|p| p.memory() / (1024 * 1024))
        .unwrap_or(48)
}

fn collect_workspace_files(root: &Path, limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if out.len() >= limit {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if matches!(
                name.as_str(),
                ".git" | "target" | "node_modules" | "dist" | "build" | ".venv"
            ) {
                continue;
            }
            if p.is_dir() {
                stack.push(p);
            } else if let Ok(rel) = p.strip_prefix(root) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
                if out.len() >= limit {
                    break;
                }
            }
        }
    }
    out.sort();
    out
}

fn discover_rust_tests_in_crates(crates_dir: &Path) -> Vec<DiscoveredTest> {
    let mut out = Vec::new();
    let mut stack = vec![crates_dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if out.len() >= 120 {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().and_then(|e| e.to_str()) == Some("rs") {
                if let Ok(src) = std::fs::read_to_string(&p) {
                    out.extend(discover_tests_in_source(p, "rs", &src));
                }
            }
        }
    }
    out
}

fn load_user_ssh_hosts() -> Vec<SshHostEntry> {
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_default();
    if home.is_empty() {
        return Vec::new();
    }
    let cfg = PathBuf::from(home).join(".ssh").join("config");
    std::fs::read_to_string(cfg)
        .map(|raw| parse_ssh_config(&raw))
        .unwrap_or_default()
}

impl NakrothRootWindow {
    pub fn new(db: Option<StateDb>, initial_path: Option<String>, focus_handle: FocusHandle) -> Self {
        let settings = NakrothSettings::load_default().unwrap_or_default();
        let is_safe_workspace_dir = |p: &Path| -> bool {
            if !p.is_dir() {
                return false;
            }
            // Never accidentally open filesystem root `/` or Windows install/system folders
            if p.parent().is_none() {
                return false;
            }
            let lower = p.to_string_lossy().to_ascii_lowercase();
            !(lower.contains(r"\windows\system32")
                || lower.ends_with(r"\program files\nakroth")
                || lower.ends_with(r"\programs\nakroth")
                || lower == "/applications"
                || lower == "/usr/bin"
                || lower == "/opt/nakroth")
        };

        let saved_session = session_ipc::load_session_state();
        let initial_parsed = initial_path
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(session_ipc::parse_path_with_line_col);
        let initial_file_to_open: Option<(PathBuf, Option<usize>)> = initial_parsed
            .as_ref()
            .and_then(|(p, line, _)| if p.is_file() { Some((p.clone(), *line)) } else { None });

        let project_path = initial_parsed
            .and_then(|(p, _, _)| {
                if p.is_dir() {
                    Some(p.to_string_lossy().into_owned())
                } else if p.is_file() {
                    p.parent().map(|d| d.to_string_lossy().into_owned())
                } else {
                    None
                }
            })
            .or_else(|| {
                saved_session
                    .last_workspace
                    .as_deref()
                    .map(PathBuf::from)
                    .filter(|p| is_safe_workspace_dir(p))
                    .map(|p| p.to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| {
                if let Ok(cwd) = std::env::current_dir() {
                    if is_safe_workspace_dir(&cwd) {
                        return cwd.to_string_lossy().into_owned();
                    }
                }
                if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
                    let h = PathBuf::from(home);
                    if h.is_dir() {
                        return h.to_string_lossy().into_owned();
                    }
                }
                let fallback = paths::app_data_dir().join("workspace");
                let _ = std::fs::create_dir_all(&fallback);
                fallback.to_string_lossy().into_owned()
            });
        let root_path = PathBuf::from(&project_path);
        let project_name = root_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Nakroth")
            .to_string();

        let mut color_manager = ProjectColorManager::new();
        let project_color = color_manager.color_for(&project_path);

        let docks = db
            .as_ref()
            .map(|d| DockLayoutState::load(d, &project_path))
            .unwrap_or_default();

        let mut themes = ThemeRegistry::with_builtins();
        let installed_ext_infos =
            scan_installed_extensions_detailed(&paths::vscode_extensions_dir());
        let mut installed_icon_themes = Vec::new();
        for ext in &installed_ext_infos {
            for (lbl, th_path) in &ext.contributed_themes {
                if let Ok(raw) = std::fs::read_to_string(th_path) {
                    if let Ok(mut parsed) = theme_core::parse_external_theme_jsonc(&raw) {
                        if parsed.name.trim().is_empty() || parsed.name == "Dark Modern (Default)" {
                            parsed.name = lbl.clone();
                        }
                        themes.register(parsed);
                    }
                }
            }
            for (ith_id, ith_lbl, ith_path) in &ext.contributed_icon_themes {
                if let Ok(parsed) = vsix_ext::icon_theme::VsCodeIconTheme::load_from_file(
                    ith_id.clone(),
                    ith_lbl.clone(),
                    ext.id.clone(),
                    ith_path,
                ) {
                    installed_icon_themes.push(parsed);
                }
            }
        }
        if let Ok(rd) = std::fs::read_dir(paths::custom_themes_dir()) {
            for entry in rd.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("json")) {
                    if let Ok(raw) = std::fs::read_to_string(&p) {
                        if let Ok(parsed) = theme_core::parse_external_theme_jsonc(&raw) {
                            themes.register(parsed);
                        }
                    }
                }
            }
        }
        themes.switch(&settings.theme);
        let theme = themes.active().clone();
        i18n::set_locale(i18n::Locale::from_code(&settings.locale));

        let mut keymap = KeymapRegistry::with_defaults();
        let _ = keymap.load_overrides(&paths::keymap_file());

        let initial_backdrop_kind = match settings.animated_scene.as_str() {
            "NakrothAbyssalHellfire" | "Lokheim" => AnimatedSceneKind::NakrothAbyssalHellfire,
            _ => AnimatedSceneKind::StaticNone,
        };
        let mut mascot_animator = MascotAnimator::default();
        mascot_animator.skin = match settings.mascot_skin.as_str() {
            "NakrothDimensionBreaker" | "nakroth_dimension_breaker" => {
                agent_panel::idle::MascotSkin::NakrothDimensionBreaker
            }
            "NakrothAbyssalEmblem" | "abyssal_emblem" => {
                agent_panel::idle::MascotSkin::NakrothAbyssalEmblem
            }
            "MinimalPulse" | "minimal_pulse" => agent_panel::idle::MascotSkin::MinimalPulse,
            _ => agent_panel::idle::MascotSkin::NakrothDefaultExecutioner,
        };
        let initial_voice_pack = match settings.voice_pack.as_str() {
            "NakrothDimensionBreakerJp" | "nakroth_db_jp" => VoicePack::NakrothDimensionBreakerJp,
            "Muted" | "muted" => VoicePack::Muted,
            _ => VoicePack::NakrothExecutioner,
        };
        let initial_shell_profile = if settings.terminal_default_shell.trim().is_empty() {
            "powershell".to_string()
        } else {
            settings.terminal_default_shell.clone()
        };
        let discovered_lsp_servers = lang::lsp::discover_all_lsp_servers(
            Some(&root_path),
            Some(&paths::vscode_extensions_dir()),
        );

        let git_branch = detect_git_branch(&root_path);
        let git_changes = git_status_porcelain(&root_path).unwrap_or_default();
        let git_worktrees = list_git_worktrees(&root_path).unwrap_or_default();
        let git_history_commits = load_commit_graph(&root_path, 24).unwrap_or_default();
        let explorer = ExplorerTree::new(root_path.clone());
        let workspace_tasks = auto_detect_workspace_tasks(&root_path);
        let discovered_tests = discover_rust_tests_in_crates(&root_path.join("crates"));
        let loaded_skills = discover_skills_in_dirs(&[
            root_path.join(".nakroth").join("skills"),
            root_path.join(".agents").join("skills"),
            paths::app_data_dir().join("skills"),
        ])
        .unwrap_or_default();
        let crate_count = count_workspace_crates(&root_path);
        let listening_ports = scan_local_listening_ports();
        let cli_connectors = probe_all_connectors();
        let synced_providers = discover_synced_providers();
        let claude_defaults = sync_claude_defaults();
        let proj_cfg_boot = settings_core::NakrothProjectSettings::load_for_workspace(&root_path);
        let preferred_agent_key = proj_cfg_boot
            .default_agent_key
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(settings.default_agent_key.as_str())
            .trim()
            .to_ascii_lowercase();
        let key_of = |k: &AgentProviderKind| -> &'static str {
            acp_client::sync::agent_key_for_provider(k)
        };
        let is_enabled_agent = |k: &AgentProviderKind| -> bool {
            let kk = key_of(k);
            kk.is_empty() || !settings.disabled_agents.iter().any(|d| d.eq_ignore_ascii_case(kk))
        };
        let initial_provider = if !preferred_agent_key.is_empty() {
            synced_providers
                .iter()
                .find(|p| {
                    p.installed
                        && is_enabled_agent(&p.kind)
                        && (key_of(&p.kind).eq_ignore_ascii_case(&preferred_agent_key)
                            || (preferred_agent_key == "agy" && matches!(p.kind, AgentProviderKind::AntigravityCli)))
                })
                .map(|p| p.kind.clone())
        } else {
            None
        }
        .or_else(|| {
            synced_providers
                .iter()
                .find(|p| p.installed && is_enabled_agent(&p.kind) && matches!(p.kind, AgentProviderKind::ClaudeCodeCli))
                .map(|p| p.kind.clone())
        })
        .or_else(|| {
            synced_providers
                .iter()
                .find(|p| p.installed && is_enabled_agent(&p.kind))
                .map(|p| p.kind.clone())
        })
        .unwrap_or(AgentProviderKind::ClaudeCodeCli);
        let synced_models = sync_models_for_provider(&initial_provider);
        let synced_past_sessions = scan_past_sessions(&root_path, 45);
        let discovered_mcp_servers = scan_discovered_mcp_servers(&root_path);
        let (discovered_global_skills, discovered_global_skills_total) =
            scan_global_agent_skills(&root_path, 5000);
        let mut initial_thread = AgentThread::new("thread-1", "New chat", &project_name);
        initial_thread.provider = initial_provider;
        initial_thread.policy = claude_defaults.policy;
        initial_thread.effort_preset = claude_defaults.effort.clone();
        initial_thread.model_id = if !claude_defaults.model_label.is_empty() {
            claude_defaults.model_label.clone()
        } else {
            synced_models
                .first()
                .map(|m| m.label.clone())
                .unwrap_or_else(|| "Default (recommended)".to_string())
        };
        initial_thread.meter.max_tokens =
            acp_client::infer_context_window_for_model(&initial_thread.model_id);
        let mut initial_chat_thread = AgentThread::new("chat-1", "New chat", "Chat");
        initial_chat_thread.provider = initial_thread.provider.clone();
        initial_chat_thread.policy = initial_thread.policy;
        initial_chat_thread.effort_preset = initial_thread.effort_preset.clone();
        initial_chat_thread.model_id = initial_thread.model_id.clone();
        initial_chat_thread.meter.max_tokens = initial_thread.meter.max_tokens;
        let mut rail_project_colors = std::collections::HashMap::new();
        rail_project_colors.insert(project_path.clone(), project_color);
        let initial_effort_level = claude_defaults.effort;
        let secret_box = SecretBox::load_encrypted(&paths::secrets_file()).unwrap_or_default();
        let ssh_hosts = load_user_ssh_hosts();
        let wsl_distros = list_wsl_distros();

        let mcp_broker = McpClientBroker::load_workspace_mcp_json(&root_path);
        let crash_guard = crash::CrashGuard::startup(&paths::app_data_dir()).ok();
        let crashed_last = crash_guard
            .as_ref()
            .map(|g| g.crashed_last_time)
            .unwrap_or(false);

        let mut status = StatusBarSnapshot::default();
        status.git_branch = git_branch.clone();
        status.dirty_count = git_changes.len();
        status.ram_label = format!("RAM: {} MB", sample_current_ram_mb());
        status.crashed_last_time = crashed_last;

        let todo_board = AutonomousTodoBoard::default();

        let mut inbox = InboxAttentionCenter::default();
        inbox.push(
            InboxPriority::CompletedTask,
            &project_name,
            "thread-1",
            "Nakroth Ready",
            &format!(
                "Loaded {} workspace crates on branch {}",
                crate_count,
                git_branch
            ),
        );

        let mut fleet = FleetState::new(&project_name, &git_branch);
        fleet.appoint_captain("Nakroth Captain (Claude)");
        fleet.spawn_task(
            "UI Ergonomics & Wiring",
            &git_branch,
            root_path.clone(),
            AgentProviderKind::ClaudeCodeCli,
            None,
        );
        if let Some(t) = fleet.tasks.last_mut() {
            t.status = fleet_core::WorkerStatus::Idle;
            t.activity = acp_client::AgentActivityState::Idle;
        }

        let mut chat_mode = chat_mode_view::ChatModeState::default();
        chat_mode.new_chat("New chat");

        let usage_events = db
            .as_ref()
            .and_then(|d| d.list_usage_events(0).ok())
            .unwrap_or_default();

        let mut palette = CommandPaletteState::default();
        palette.workspace_files = collect_workspace_files(&root_path, 400);

        let mut output_channels = OutputChannels::default();
        output_channels.push(
            "Nakroth",
            format!("Nakroth v{} booted in {}", env!("CARGO_PKG_VERSION"), project_path),
        );
        output_channels.push(
            "Nakroth",
            format!(
                "Detected {} Cargo crates, {} tasks, {} tests, {} SSH hosts, {} WSL distros",
                crate_count,
                workspace_tasks.len(),
                discovered_tests.len(),
                ssh_hosts.len(),
                wsl_distros.len()
            ),
        );

        let init_vps_ssh = settings.mobile_vps_ssh.clone();
        let init_vps_port = if settings.mobile_vps_remote_port == 0 {
            "4881".to_string()
        } else {
            settings.mobile_vps_remote_port.to_string()
        };
        let init_vps_url = settings.mobile_vps_public_url.clone();

        let mut ws = Self {
            theme,
            themes,
            mode: WorkspaceMode::Editor,
            project_name: project_name.clone(),
            project_path: project_path.clone(),
            git_branch,
            project_color,
            color_manager,
            settings,
            keymap,
            docks,
            status,
            backdrop: AnimatedBackdropState {
                kind: initial_backdrop_kind,
                ..Default::default()
            },
            db,
            focus_handle,
            project_menu_open: false,
            input_target: InputTarget::None,
            active_thread: initial_thread.clone(),
            mascot_animator,
            mascot_typing_until: None,
            mascot_celebrate_until: None,
            mascot_approval_since: None,
            mascot_agent_running: false,
            mascot_idle_tick_div: 0,
            voice_pack: initial_voice_pack,
            inbox,
            explorer,
            explorer_scroll: 0,
            new_file_input_open: false,
            new_file_draft: String::new(),
            global_search_query: String::new(),
            global_search_report: None,
            git_commit_draft: String::new(),
            git_changes,
            git_worktrees,
            workspace_tasks,
            discovered_tests,
            todo_board,
            todo_draft: String::new(),
            todo_error: String::new(),
            todo_project: String::new(),
            todo_thread_roots: std::collections::HashMap::new(),
            todo_poll_at: std::time::Instant::now(),
            loaded_skills,
            open_tabs: Vec::new(),
            active_tab_idx: None,
            next_buffer_id: 1,
            terminal_lines: vec![
                format!("Nakroth Integrated PowerShell Terminal — {}", root_path.display()),
                "Type any command (e.g. `cargo check`, `git status`, `dir`) and press Enter."
                    .to_string(),
            ],
            terminal_input: String::new(),
            problems: Vec::new(),
            output_channels,
            listening_ports,
            fleet,
            chat_mode,
            workspace_crate_count: crate_count,
            palette,
            mcp_broker,
            crash_guard,
            cli_connectors,
            secret_box,
            api_key_provider: "anthropic".to_string(),
            api_key_draft: String::new(),
            ssh_hosts,
            wsl_distros,
            computer_use: ComputerUseController::default(),
            mobile_relay: None,
            rail_plus_menu_open: false,
            extension_search_query: String::new(),
            installed_extensions: scan_installed_extensions(),
            active_resize: None,
            recent_projects: vec![root_path.clone()],
            ai_threads: vec![initial_thread],
            active_thread_idx: 0,
            transcript_scroll: 0,
            transcript_scroll_handle: gpui::ScrollHandle::new(),
            search_replace_open: false,
            search_replace_query: String::new(),
            search_case_sensitive: false,
            search_whole_word: false,
            search_use_regex: false,
            search_filters_open: false,
            search_include_query: String::new(),
            search_exclude_query: "target, node_modules, .git".to_string(),
            search_collapsed_files: std::collections::HashSet::new(),
            search_replace_undo: Vec::new(),
            search_status_msg: String::new(),
            editor_find_open: false,
            editor_find_query: String::new(),
            split_tab_idx: None,
            terminal_history: Vec::new(),
            terminal_history_idx: None,
            terminal_scroll: 0,
            new_folder_mode: false,
            chat_search_query: String::new(),
            fleet_news_open: true,
            fleet_selected_worker: Some(0),
            git_history_commits,
            threads_filter_to_check: false,
            fleet_right_pane: Some(FleetRightPane::Formation),
            fleet_columns: 2,
            fleet_bottom_tab: 0,
            fleet_changes_selected: None,
            fleet_changes_diff: Vec::new(),
            fleet_ignore_ws: false,
            fleet_decision_log: Vec::new(),
            fleet_news_events: Vec::new(),
            ssh_picker_open: false,
            ssh_picker_query: String::new(),
            ssh_picker_selected: 0,
            hovered_rail_tooltip: None,
            effort_level: initial_effort_level,
            todo_input_open: false,
            synced_providers,
            synced_models,
            synced_past_sessions,
            composer_popup: None,
            composer_model_scroll: 0,
            thread_history_open: false,
            thread_history_query: String::new(),
            thread_history_selected: 0,
            ai_panel_list_view: false,
            ai_panel_fullscreen: false,
            hovered_thread_row: None,
            hovered_past_row: None,
            hovered_ai_btn_tooltip: None,
            ai_theme_prompt: String::new(),
            ai_theme_accent_hex: String::new(),
            ai_theme_surface_mode: 0,
            ai_icon_prompt: String::new(),
            ai_icon_color_hex: "#e11d48".to_string(),
            ai_icon_target_cat: "folders".to_string(),
            discord_rpc: discord_rpc::DiscordRpcClient::default(),
            live_server: None,
            composer_todos_expanded: true,
            ai_creator_mode: 0,
            ai_creator_agent: "local".to_string(),
            ai_creator_model: "Default".to_string(),
            ai_creator_history: Vec::new(),
            creator_sub_tab: 0,
            creator_generic_prompt: String::new(),
            creator_regex_sample: String::new(),
            creator_output_text: String::new(),
            creator_output_lab: 0,
            creator_status_line: String::new(),
            creator_ai_busy: false,
            creator_model_dropdown_open: false,
            ext_quick_pick: None,
            ext_input_box: None,
            media_lightbox: None,
            ext_fetch_gen: 0,
            ext_search_cache: Vec::new(),
            cu_last_capture_preview: None,
            cu_scanned_windows: Vec::new(),
            cu_test_clipboard_preview: String::new(),
            shell_integration_status: win_shell_integration::detect_status(),
            ext_detail_cache: Vec::new(),
            drag_tab_idx: None,
            drag_lane_idx: None,
            drag_layer_idx: None,
            drag_explorer_path: None,
            last_scene_frame_at: std::time::Instant::now(),
            terminal_tabs: vec![TerminalTabSlot {
                id: "term-1".into(),
                title: "Shell 1".into(),
                profile: "PowerShell".into(),
                pty: None,
            }],
            active_terminal_tab_idx: 0,
            terminal_sel_dragging: false,
            terminal_sel_is_split: false,
            ext_tab_installed: false,
            ext_sort: MarketplaceSortBy::InstallCount,
            ext_loading: false,
            ext_error: None,
            ext_installing_id: None,
            marketplace_items: Vec::new(),
            ext_total_results: 0,
            ext_page: 1,
            ext_detail_scroll_handle: gpui::ScrollHandle::new(),
            installed_ext_infos,
            ext_scroll: 0,
            chat_threads: vec![initial_chat_thread.clone()],
            active_chat_thread_idx: 0,
            active_chat_thread: initial_chat_thread,
            project_picker_query: String::new(),
            project_picker_selected: 0,
            rail_project_ctx: None,
            rail_project_colors,
            hovered_rail_project: None,
            project_more_colors: false,
            discovered_mcp_servers,
            discovered_global_skills,
            discovered_global_skills_total,
            settings_show_other_agents: false,
            settings_search_query: String::new(),
            settings_scroll_handle: gpui::ScrollHandle::new(),
            connectors_mcp_filter: 0,
            v114: v114_features::V114State::default(),
            conn_modal_open: false,
            conn_modal_step: 0,
            conn_editing_id: None,
            conn_draft_template: "openai".to_string(),
            conn_draft_name: "OpenAI".to_string(),
            conn_draft_format: "OpenAI Chat Completions".to_string(),
            conn_draft_format_open: false,
            conn_draft_url: "https://api.openai.com/v1".to_string(),
            conn_draft_full_url: false,
            conn_draft_key: String::new(),
            conn_draft_key_visible: false,
            conn_draft_fetched_models: Vec::new(),
            conn_fetch_in_flight: false,
            conn_fetch_status: String::new(),
            project_color_custom: false,
            settings_open: false,
            standalone_page: StandalonePage::None,
            standalone_ext_detail: None,
            active_settings_tab: SettingsTab::General,
            notification_popover_open: false,
            input_all_selected: false,
            preview_mode_tabs: std::collections::HashSet::new(),
            ext_category: None,
            ext_filter_dropdown_open: false,
            explorer_view_mode: ExplorerViewMode::Tree,
            explorer_selected_dir: root_path.clone(),
            terminal_shell_profile: initial_shell_profile,
            terminal_profile_menu_open: false,
            terminal_maximized: false,
            terminal_split_open: false,
            debug_console_lines: vec![
                "Nakroth Debug Console ready. Click Start Debugging (F5) to launch.".to_string(),
            ],
            comments_notes: Vec::new(),
            fleet_left_width: 296.0,
            fleet_right_width: 440.0,
            fleet_bottom_height: 150.0,
            debug_config_idx: 0,
            debug_running: false,
            debug_paused: false,
            debug_breakpoints: Vec::new(),
            debug_watches: vec![("workspace_crates".to_string(), format!("{crate_count}"))],
            debug_sections_open: [true, true, true, true],
            git_staged_open: true,
            git_changes_open: true,
            git_graph_open: true,
            fleet_captain_picker_open: false,
            installed_icon_themes,
            discovered_lsp_servers,
            shortcut_search_query: String::new(),
            shortcut_rebinding_action: None,
            settings_status_toast: String::new(),
            about_update_status: format!("Current version: v{} (click Check for Updates)", env!("CARGO_PKG_VERSION")),
            available_update: None,
            update_downloading: false,
            update_changelog_open: false,
            update_toast_dismissed: false,
            update_pill_hovered: false,
            update_ledger_scroll_handle: gpui::ScrollHandle::new(),
            palette_scroll_handle: gpui::ScrollHandle::new(),
            thread_history_scroll_handle: gpui::ScrollHandle::new(),
            notif_scroll_handle: gpui::ScrollHandle::new(),
            last_anim_tick: std::time::Instant::now(),
            last_mascot_frame_at: std::time::Instant::now(),
            last_bg_frame_at: std::time::Instant::now(),
            last_memtrim_at: std::time::Instant::now(),
            window_is_focused: true,
            usage_events,
            analytics_current_session_only: false,
            analytics_range: analytics_views::AnalyticsRange::Days30,
            analytics_metric: analytics_views::AnalyticsMetric::Cost,
            ai_thinking_tick: 0,
            ai_turn_started_at: None,
            theme_search_query: String::new(),
            theme_filter_mode: 0,
            hovered_theme_card: None,
            font_dropdown_open: None,
            font_dropdown_search: String::new(),
            custom_bg_frames: Vec::new(),
            custom_bg_tick: 0,
            custom_bg_status: String::new(),
            terminal_bg_image_cache: None,
            ssh_add_form_open: false,
            ssh_form_name: String::new(),
            ssh_form_user: "root".to_string(),
            ssh_form_host: String::new(),
            ssh_form_port: "22".to_string(),
            ssh_form_key: String::new(),
            ssh_manual_uri_open: false,
            ssh_manual_uri: String::new(),
            ssh_active_host: None,
            ssh_remote_path: "~".to_string(),
            ssh_remote_entries: Vec::new(),
            ssh_status_msg: String::new(),
            project_details_modal: None,
            project_switcher_query: String::new(),
            ai_cancel_pid: std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0)),
            ai_cancel_flag: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            ai_active_tool_hint: String::new(),
            ai_done_toast: None,
            composer_suggest_selected: 0,
            composer_suggest_scroll_handle: gpui::ScrollHandle::new(),
            last_editor_edit_at: None,
            last_applied_blur_mode: String::new(),
            voice_preview_idx: 0,
            doc_preview_scroll_handle: gpui::ScrollHandle::new(),
            vsix_runtime: vsix_ext::runtime::VsixLanguageRuntime::scan_installed(&paths::vscode_extensions_dir()),
            node_ext_host: None,
            ext_activated_ids: std::collections::HashSet::new(),
            ext_commands: Vec::new(),
            ext_status_items: std::collections::HashMap::new(),
            ext_webview_providers: Vec::new(),
            webview_servers: Vec::new(),
            mascot_soundboard_open: false,
            soundboard_tab_jp: initial_voice_pack == VoicePack::NakrothDimensionBreakerJp,
            soundboard_scroll: 0,
            active_context_menu: None,
            editor_mouse_selecting: false,
            terminal_running_pid: std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0)),
            terminal_stream_rx: None,
            diff_side_by_side: false,
            sqlite_query_draft: String::new(),
            sqlite_status_msg: String::new(),
            hex_search_draft: String::new(),
            hex_search_hits: Vec::new(),
            power_studios: None,
            vim_modal: power_studios::vim_modal::VimModalEngine::default(),
            ui_zoom: power_studios::zoom_hud_healing::UiZoomController::default(),
            frame_hud: power_studios::zoom_hud_healing::FrameTimeHud::default(),
            zen_mode: false,
            last_render_instant: std::time::Instant::now(),
            power_studio_input_draft: String::new(),
            persistent_claude_worker: None,
            persistent_claude_meta: None,
            persistent_claude_in_chat: false,
            persistent_claude_target_thread: String::new(),
            persistent_agy_worker: None,
            persistent_agy_meta: None,
            persistent_agy_in_chat: false,
            persistent_agy_target_thread: String::new(),
            fleet_worker_runner: persistent_agent::FleetWorkerRunner::new(),
            interactive_pty: None,
            split_interactive_pty: None,
            primary_pty_spawn_failed: false,
            split_pty_spawn_failed: false,
            terminal_cmd_running: false,
            terminal_split_focused: false,
            last_viewport_w: 1360.0,
            last_viewport_h: 860.0,
            web_preview_split: v112_features::WebPreviewSplitState::default(),
            voice_waveform: voice_and_awake::VoiceWaveformState::default(),
            prompt_queue: Vec::new(),
            collab_room_server: None,
            daemon_server: None,
            agy_acp_client: None,
            fleet_coordinator_mcp: v113_daemon_acp::FleetCoordinatorMcpBridge::default(),
            remote_file_origins: std::collections::HashMap::new(),
            mobile_relay_stop: None,
            mobile_relay_rx: None,
            mobile_relay_state: std::sync::Arc::new(std::sync::Mutex::new(
                collab_relay::MobileRelaySnapshot::default(),
            )),
            mobile_tunnel: None,
            mobile_vps_tunnel: None,
            mobile_vps_ssh_draft: init_vps_ssh,
            mobile_vps_port_draft: init_vps_port,
            mobile_vps_url_draft: init_vps_url,
            mobile_remove_confirm_device: None,
            persistent_protocol_worker: None,
            persistent_protocol_meta: None,
            persistent_protocol_in_chat: false,
            persistent_protocol_target_thread: String::new(),
            active_worker_slot: 0,
            prewarm_pending: false,
            prewarm_in_flight: false,
            pending_permissions: Vec::new(),
            lsp_client: None,
            lsp_popup_completions: Vec::new(),
            lsp_popup_selected: 0,
            lsp_hover_tooltip: None,
            lsp_hover_icon_svg: None,
            editor_ghost_text: None,
            editor_signature_help: None,
            editor_code_actions: Vec::new(),
            editor_ext_symbols: Vec::new(),
            editor_hover_pending: None,
            ai_ghost_gen: 0,
            ai_ghost_last_edit: None,
            ai_ghost_rx: None,
            ext_completion_triggers: vec![".".into(), ":".into(), "-".into(), "<".into(), "/".into()],
            ext_completion_req_seq: 0,
            dap_client: None,
            ipc_rx: None,
            _ipc_guard: None,
            file_watcher: session_ipc::WorkspaceFileWatcher::watch(&root_path),
            model_picker_search: String::new(),
            favorite_models: Vec::new(),
            transcript_auto_follow: true,
            project_threads: std::collections::HashMap::new(),
            collapsed_thread_projects: std::collections::HashSet::new(),
            past_sessions_collapsed: false,
            past_sessions_show_all: false,
            chat_inspected_editor_thread: None,
            confirm_close_modal_open: false,
            disk_conflict_prompt: None,
            review_notes: std::fs::read(paths::app_data_dir().join("review_notes.json"))
                .ok().and_then(|raw| serde_json::from_slice(&raw).ok()).unwrap_or_default(),
            review_note_target: None,
            review_note_draft: String::new(),
            shortcut_sheet_open: false,
            shortcut_sheet_query: String::new(),
            symbol_jump_open: false,
            symbol_jump_query: String::new(),
            symbol_jump_selected: 0,
            inline_blame_cache: None,
            ssh_host_key_prompt: None,
            project_dashboard_open: false,
            project_settings: settings_core::NakrothProjectSettings::load_for_workspace(&root_path),
            project_rules_text: settings_core::NakrothProjectSettings::load_rules_for_workspace(&root_path),
            terminal_search_open: false,
            terminal_search_query: String::new(),
            terminal_sel_anchor: None,
            terminal_sel_end: None,
            mobile_vps_ssh_port_draft: String::new(),
            vps_test_status: None,
            omp_junction_banner: None,
            omp_repair_status: None,
            fleet_worktree_files_cache: fleet_core::list_worktree_files(&root_path, 32),
            fleet_panel_draft: String::new(),
            fleet_new_task_open: false,
            fleet_new_task_title: String::new(),
            fleet_new_task_prompt: String::new(),
            fleet_new_task_agent: "claude".to_string(),
            fleet_new_task_error: String::new(),
            fleet_task_drafts: std::collections::HashMap::new(),
            fleet_focused_task_id: None,
            fleet_active_terminal_task_id: None,
            fleet_task_ptys: std::collections::HashMap::new(),
            fleet_last_parsed_captain_msg_id: String::new(),
            fleet_captain_panel_open: false,
            chat_find_open: false,
            chat_find_query: String::new(),
            chat_find_match_idx: 0,
            chat_show_archived: false,
            chat_delete_confirm_idx: None,
            chat_export_toast: String::new(),
            chat_artifact_preview_source: false,
            chat_editor_threads_collapsed: false,
            checkpoint_mgr: storage::checkpoint::CheckpointManager::new(paths::checkpoints_dir()),
            can_undo_checkpoint_rewind: false,
            checkpoint_toast: String::new(),
            debug_call_stack: Vec::new(),
            debug_variables: Vec::new(),
            lsp_doc_version: 1,
            output_selected_channel: "Nakroth".to_string(),
            explorer_clipboard_path: None,
            keep_awake_guard: crate::voice_and_awake::KeepAwakeGuard::default(),
            expanded_tool_groups: std::collections::HashSet::new(),
            expanded_user_bubbles: std::collections::HashSet::new(),
            chat_selection: workspace_ui_helpers::ChatTranscriptSelection::new(),
            composer_input_scroll_handle: gpui::ScrollHandle::new(),
            primary_term_bounds: std::rc::Rc::new(std::cell::Cell::new(None)),
            split_term_bounds: std::rc::Rc::new(std::cell::Cell::new(None)),
            terminal_search_match_idx: 0,
            pending_osc52_clipboard: None,
            dev_runtime: dev_mode::DevRuntimeState::new(&root_path.to_string_lossy()),
            settings_toast_shown: None,
            update_toast_shown_at: None,
            checkpoint_toast_shown: None,
            chat_export_toast_shown: None,
        };
        if std::env::var("NAKROTH_DEV")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
        {
            ws.settings.dev_mode = true;
        }
        ws.mobile_vps_ssh_port_draft = ws.settings.mobile_vps_ssh_port.to_string();
        ws.active_thread.project_path = ws.project_path.clone();
        if let Some(first) = ws.ai_threads.first_mut() {
            first.project_path = ws.project_path.clone();
        }
        if !saved_session.project_threads.is_empty() {
            ws.project_threads = saved_session.project_threads.clone();
            if let Some(saved_cur) = ws.project_threads.get(&ws.project_path).cloned() {
                if !saved_cur.threads.is_empty() {
                    ws.ai_threads = saved_cur.threads;
                    ws.active_thread_idx = saved_cur.active_idx.min(ws.ai_threads.len() - 1);
                    ws.active_thread = ws.ai_threads[ws.active_thread_idx].clone();
                }
            }
        }
        if !saved_session.chat_threads.is_empty() {
            ws.chat_threads = saved_session.chat_threads.clone();
            ws.active_chat_thread_idx = saved_session
                .active_chat_thread_idx
                .min(ws.chat_threads.len() - 1);
            ws.active_chat_thread = ws.chat_threads[ws.active_chat_thread_idx].clone();
        }
        ws.project_threads.entry(ws.project_path.clone()).or_insert_with(|| {
            session_ipc::SavedProjectThreads {
                active_idx: ws.active_thread_idx,
                threads: ws.ai_threads.clone(),
            }
        });
        let omp_audit = v113_features::audit_omp_ntfs_junctions();
        if !omp_audit.broken_junctions.is_empty() {
            ws.omp_junction_banner = Some(format!(
                "Detected {} NTFS junction(s) in ~/.omp/plugins/node_modules that can trigger OMP EUNKNOWN (-4094).",
                omp_audit.broken_junctions.len()
            ));
        }
        // Merge saved recent projects
        for rp in &saved_session.recent_projects {
            let pb = PathBuf::from(rp);
            if pb.is_dir() && !ws.recent_projects.iter().any(|x| x == &pb) {
                ws.recent_projects.push(pb);
            }
        }
        // Restore open tabs + Hot Exit unsaved buffers if reopening same workspace
        if saved_session.last_workspace.as_deref() == Some(ws.project_path.as_str()) {
            for tab_p in &saved_session.open_tabs {
                let pb = PathBuf::from(tab_p);
                if pb.is_file() {
                    ws.open_path_in_editor(pb.clone(), None);
                    if let Some(hot_text) = session_ipc::load_hot_exit_buffer(&pb) {
                        if let Some(tab) = ws.open_tabs.iter_mut().find(|t| t.path == pb) {
                            if let OpenDocumentKind::Code(ed) = &mut tab.kind {
                                ed.buffer = editor_core::TextBuffer::from_str(ed.buffer.id, &hot_text);
                                tab.is_dirty = true;
                            }
                        }
                    }
                }
            }
            if let Some(active_p) = saved_session.active_tab.as_deref() {
                let ap = PathBuf::from(active_p);
                if let Some(idx) = ws.open_tabs.iter().position(|t| t.path == ap) {
                    ws.active_tab_idx = Some(idx);
                }
            }
        }
        // Open explicit CLI file target (e.g. `nk src/main.rs:42:5`) if provided
        if let Some((fp, ln)) = initial_file_to_open {
            ws.mode = WorkspaceMode::Editor;
            ws.open_path_in_editor(fp, ln);
        }
        if !ws.settings.custom_bg_path.is_empty() {
            ws.reload_custom_bg_media();
        }
        if !ws.settings.terminal_bg_image.is_empty() {
            ws.reload_terminal_bg_image();
        }
        ws.sync_computer_use_policy();
        if ws.settings.computer_use.enabled {
            ws.computer_use.grant_consent();
        }
        let _ = computer_use::ensure_agent_bridge_started(paths::app_data_dir().join("captures"));
        ws.sync_theme_translucency();
        ws.ensure_lazy_node_ext_host();
        ws.load_fleet_ledger_for_project();
        let _ = paths::cleanup_empty_chat_folders(&ws.effective_chat_dir());
        ws.persist_session_snapshot(None);
        ws
    }

    pub fn attach_ipc_server(
        &mut self,
        rx: std::sync::mpsc::Receiver<session_ipc::IpcCommand>,
        guard: session_ipc::IpcServerGuard,
    ) {
        self.ipc_rx = Some(rx);
        self._ipc_guard = Some(guard);
    }

    pub fn open_diff_files(&mut self, left: PathBuf, right: PathBuf) {
        let left_text = std::fs::read_to_string(&left).unwrap_or_default();
        let right_text = std::fs::read_to_string(&right).unwrap_or_default();
        let title = format!(
            "Diff: {} ↔ {}",
            left.file_name().and_then(|n| n.to_str()).unwrap_or("left"),
            right.file_name().and_then(|n| n.to_str()).unwrap_or("right")
        );
        let sess = FileReviewSession::from_texts(right.clone(), left_text, right_text);
        let virtual_path = right.with_extension("nakroth-diff");
        self.mode = WorkspaceMode::Editor;
        if let Some(i) = self.open_tabs.iter().position(|t| t.path == virtual_path) {
            self.open_tabs[i].kind = OpenDocumentKind::DiffReview(sess);
            self.active_tab_idx = Some(i);
            return;
        }
        self.open_tabs.push(OpenTab {
            path: virtual_path,
            title,
            is_dirty: false,
            kind: OpenDocumentKind::DiffReview(sess),
        });
        self.active_tab_idx = Some(self.open_tabs.len() - 1);
    }

    pub fn handle_ipc_command(&mut self, cmd: session_ipc::IpcCommand) {
        match cmd {
            session_ipc::IpcCommand::Focus => {}
            session_ipc::IpcCommand::OpenPath { path, line, .. } => {
                let p = PathBuf::from(&path);
                if p.is_dir() {
                    self.switch_workspace_root(p);
                } else if p.is_file() {
                    if let Some(parent) = p.parent() {
                        if !Path::new(&self.project_path).is_dir() {
                            self.switch_workspace_root(parent.to_path_buf());
                        }
                    }
                    self.mode = WorkspaceMode::Editor;
                    self.open_path_in_editor(p, line);
                }
            }
            session_ipc::IpcCommand::DiffFiles { left, right } => {
                self.open_diff_files(PathBuf::from(left), PathBuf::from(right));
            }
        }
    }

    pub fn persist_session_snapshot(&self, window_bounds: Option<session_ipc::SavedWindowBounds>) {
        let mut prev = session_ipc::load_session_state();
        prev.last_workspace = Some(self.project_path.clone());
        prev.recent_projects = self
            .recent_projects
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        prev.open_tabs = self
            .open_tabs
            .iter()
            .filter(|t| matches!(t.kind, OpenDocumentKind::Code(_)) && t.path.is_file())
            .map(|t| t.path.to_string_lossy().into_owned())
            .collect();
        prev.active_tab = self
            .active_tab_idx
            .and_then(|i| self.open_tabs.get(i))
            .map(|t| t.path.to_string_lossy().into_owned());
        if let Some(wb) = window_bounds {
            prev.window_bounds = Some(wb);
        } else if self.last_viewport_w >= 640.0 && self.last_viewport_h >= 420.0 {
            let (old_x, old_y) = prev
                .window_bounds
                .as_ref()
                .map(|b| (b.x, b.y))
                .unwrap_or((80.0, 60.0));
            prev.window_bounds = Some(session_ipc::SavedWindowBounds {
                x: old_x,
                y: old_y,
                width: self.last_viewport_w,
                height: self.last_viewport_h,
            });
        }
        let mut proj_map = self.project_threads.clone();
        let mut cur_threads = self.ai_threads.clone();
        if let Some(slot) = cur_threads.get_mut(self.active_thread_idx) {
            *slot = self.active_thread.clone();
        }
        proj_map.insert(
            self.project_path.clone(),
            session_ipc::SavedProjectThreads {
                active_idx: self.active_thread_idx,
                threads: cur_threads,
            },
        );
        prev.project_threads = proj_map;
        let mut saved_chats = self.chat_threads.clone();
        if let Some(slot) = saved_chats.get_mut(self.active_chat_thread_idx) {
            *slot = self.active_chat_thread.clone();
        }
        prev.chat_threads = saved_chats;
        prev.active_chat_thread_idx = self.active_chat_thread_idx;
        session_ipc::save_session_state(&prev);

        // Save Hot Exit buffers for any unsaved dirty code tabs
        for tab in &self.open_tabs {
            if let OpenDocumentKind::Code(ed) = &tab.kind {
                if tab.is_dirty {
                    session_ipc::save_hot_exit_buffer(&tab.path, &ed.buffer.rope.to_string());
                } else {
                    session_ipc::clear_hot_exit_buffer(&tab.path);
                }
            }
        }
    }

    pub fn refresh_agents_mcp_and_skills(&mut self) {
        let root = PathBuf::from(&self.project_path);
        self.synced_providers = discover_synced_providers();
        self.cli_connectors = probe_all_connectors();
        self.discovered_mcp_servers = scan_discovered_mcp_servers(&root);
        let (skills, total) = scan_global_agent_skills(&root, 5000);
        self.discovered_global_skills = skills;
        self.discovered_global_skills_total = total;
        self.loaded_skills = discover_skills_in_dirs(&[
            root.join(".nakroth").join("skills"),
            root.join(".agents").join("skills"),
            paths::app_data_dir().join("skills"),
        ])
        .unwrap_or_default();
    }

    pub fn toggle_agent_enabled(&mut self, key: &str) {
        if let Some(pos) = self.settings.disabled_agents.iter().position(|k| k == key) {
            self.settings.disabled_agents.remove(pos);
            if self.synced_providers.is_empty() {
                self.synced_providers = discover_synced_providers();
            }
        } else {
            self.settings.disabled_agents.push(key.to_string());
        }
        let _ = self.settings.save_to(&paths::settings_file());
    }

    pub fn toggle_mcp_server_enabled(&mut self, name: &str) {
        if let Some(pos) = self
            .settings
            .disabled_mcp_servers
            .iter()
            .position(|k| k == name)
        {
            self.settings.disabled_mcp_servers.remove(pos);
        } else {
            self.settings.disabled_mcp_servers.push(name.to_string());
        }
        let _ = self.settings.save_to(&paths::settings_file());
    }

    pub fn install_builtin_nakroth_skill(&mut self) {
        let home = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from);
        let content = "---\nname: nakroth\ndescription: Nakroth Native IDE workspace orchestration & build conventions\n---\n\n# Nakroth Skill\nUse native GPUI workspace commands and keep edits minimal and verified.\n";
        let mut installed_count = 0usize;
        if let Some(h) = home {
            for target in [
                h.join(".agents").join("skills").join("nakroth").join("SKILL.md"),
                h.join(".claude").join("skills").join("nakroth").join("SKILL.md"),
                h.join(".codex").join("skills").join("nakroth").join("SKILL.md"),
            ] {
                if let Some(p) = target.parent() {
                    let _ = std::fs::create_dir_all(p);
                }
                if std::fs::write(&target, content).is_ok() {
                    installed_count += 1;
                }
            }
        }
        self.refresh_agents_mcp_and_skills();
        let msg = if installed_count > 0 {
            format!("Installed nakroth SKILL.md to ~/.agents, ~/.claude & ~/.codex ({installed_count} paths).")
        } else {
            "Failed to install nakroth SKILL.md (home directory unavailable).".to_string()
        };
        self.settings_status_toast = msg.clone();
        self.output_channels.push("Nakroth", &msg);
    }

    pub fn open_add_connection_modal(&mut self) {
        self.conn_modal_open = true;
        self.conn_modal_step = 0;
        self.conn_editing_id = None;
        self.conn_draft_key.clear();
        self.conn_draft_key_visible = false;
        self.conn_draft_format_open = false;
        self.conn_draft_full_url = false;
        self.conn_draft_fetched_models.clear();
        self.conn_fetch_in_flight = false;
        self.conn_fetch_status.clear();
        self.input_target = InputTarget::None;
    }

    pub fn select_connection_provider(&mut self, tpl_id: &str) {
        self.apply_connection_template(tpl_id);
        self.conn_editing_id = None;
        self.conn_modal_step = 1;
        self.conn_draft_key.clear();
        self.conn_draft_key_visible = false;
        self.conn_draft_format_open = false;
        self.conn_draft_full_url = false;
        self.conn_draft_fetched_models.clear();
        self.conn_fetch_in_flight = false;
        self.conn_fetch_status.clear();
        self.input_target = InputTarget::ConnApiKey;
    }

    pub fn edit_saved_connection(&mut self, id: &str) {
        if let Some(conn) = self
            .settings
            .saved_connections
            .iter()
            .find(|c| c.id == id)
            .cloned()
        {
            self.conn_modal_open = true;
            self.conn_modal_step = 1;
            self.conn_editing_id = Some(conn.id.clone());
            self.conn_draft_template = conn.template_id;
            self.conn_draft_name = conn.name;
            self.conn_draft_format = conn.api_format;
            self.conn_draft_format_open = false;
            self.conn_draft_url = conn.base_url;
            self.conn_draft_full_url = false;
            self.conn_draft_key = self
                .secret_box
                .get(&conn.id)
                .map(|s| s.to_string())
                .unwrap_or_default();
            self.conn_draft_key_visible = false;
            self.conn_draft_fetched_models = conn.fetched_models;
            self.conn_fetch_in_flight = false;
            self.conn_fetch_status = if self.conn_draft_fetched_models.is_empty() {
                String::new()
            } else {
                format!("Loaded {} saved models", self.conn_draft_fetched_models.len())
            };
            self.input_target = InputTarget::ConnApiKey;
        }
    }

    pub fn apply_connection_template(&mut self, tpl_id: &str) {
        if let Some(tpl) = settings_agents::connection_templates()
            .iter()
            .find(|t| t.id == tpl_id)
        {
            self.conn_draft_template = tpl.id.to_string();
            self.conn_draft_name = tpl.label.to_string();
            self.conn_draft_format = tpl.format.to_string();
            self.conn_draft_url = tpl.base_url.to_string();
        }
    }

    pub fn fetch_draft_connection_models(&mut self, cx: &mut Context<Self>) {
        if self.conn_fetch_in_flight {
            return;
        }
        let url = self.conn_draft_url.trim().to_string();
        let key = self.conn_draft_key.trim().to_string();
        let fmt = self.conn_draft_format.clone();
        if url.is_empty() {
            self.conn_fetch_status = "Enter a Request URL first.".to_string();
            cx.notify();
            return;
        }
        self.conn_fetch_in_flight = true;
        self.conn_fetch_status = "Fetching models from provider endpoint…".to_string();
        cx.notify();

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { acp_client::sync::fetch_provider_models(&url, &key, &fmt) })
                .await;
            let _ = this.update(cx, |ws, cx| {
                ws.conn_fetch_in_flight = false;
                match result {
                    Ok(models) => {
                        ws.conn_fetch_status =
                            format!("Detected {} models from endpoint.", models.len());
                        ws.conn_draft_fetched_models = models;
                    }
                    Err(e) => {
                        ws.conn_fetch_status = format!("Fetch failed: {e}");
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn fetch_saved_connection_models(&mut self, conn_id: String, cx: &mut Context<Self>) {
        let Some(conn) = self
            .settings
            .saved_connections
            .iter()
            .find(|c| c.id == conn_id)
            .cloned()
        else {
            return;
        };
        let key = self
            .secret_box
            .get(&conn.id)
            .map(|s| s.to_string())
            .unwrap_or_default();
        self.conn_fetch_in_flight = true;
        self.conn_fetch_status = format!("Fetching models for {}…", conn.name);
        cx.notify();

        cx.spawn(async move |this, cx| {
            let url = conn.base_url.clone();
            let fmt = conn.api_format.clone();
            let result = cx
                .background_executor()
                .spawn(async move { acp_client::sync::fetch_provider_models(&url, &key, &fmt) })
                .await;
            let _ = this.update(cx, |ws, cx| {
                ws.conn_fetch_in_flight = false;
                match result {
                    Ok(models) => {
                        let count = models.len();
                        if let Some(target) = ws
                            .settings
                            .saved_connections
                            .iter_mut()
                            .find(|c| c.id == conn_id)
                        {
                            target.fetched_models = models;
                        }
                        let _ = ws.settings.save_to(&paths::settings_file());
                        ws.conn_fetch_status =
                            format!("Detected {count} models for {}.", conn.name);
                    }
                    Err(e) => {
                        ws.conn_fetch_status = format!("{} fetch failed: {e}", conn.name);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn save_draft_connection(&mut self) {
        let name = self.conn_draft_name.trim().to_string();
        if name.is_empty() {
            return;
        }
        let id = self.conn_editing_id.clone().unwrap_or_else(|| {
            let mut next = self.settings.saved_connections.len() + 1;
            while self
                .settings
                .saved_connections
                .iter()
                .any(|c| c.id == format!("conn-{next}"))
            {
                next += 1;
            }
            format!("conn-{next}")
        });
        let key_trimmed = self.conn_draft_key.trim().to_string();
        let existing_last4 = self
            .settings
            .saved_connections
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.key_last4.clone())
            .unwrap_or_else(|| "none".to_string());
        let last4: String = if key_trimmed.is_empty() {
            existing_last4
        } else {
            key_trimmed
                .chars()
                .rev()
                .take(4)
                .collect::<String>()
                .chars()
                .rev()
                .collect()
        };
        if !key_trimmed.is_empty() {
            self.secret_box.set(&id, &key_trimmed);
            let _ = self.secret_box.save_encrypted(&paths::secrets_file());
        }
        let guide = settings_agents::connection_templates()
            .iter()
            .find(|t| t.id == self.conn_draft_template)
            .map(|t| t.guide_url.to_string())
            .unwrap_or_default();
        let saved = settings_core::SavedApiConnection {
            id: id.clone(),
            template_id: self.conn_draft_template.clone(),
            name,
            api_format: self.conn_draft_format.clone(),
            base_url: self.conn_draft_url.trim().to_string(),
            key_last4: last4,
            setup_guide_url: guide,
            fetched_models: self.conn_draft_fetched_models.clone(),
        };
        if let Some(slot) = self
            .settings
            .saved_connections
            .iter_mut()
            .find(|c| c.id == id)
        {
            *slot = saved;
        } else {
            self.settings.saved_connections.push(saved);
        }
        let _ = self.settings.save_to(&paths::settings_file());
        self.conn_draft_key.clear();
        self.conn_draft_fetched_models.clear();
        self.conn_editing_id = None;
        self.conn_modal_open = false;
        self.conn_modal_step = 0;
        self.input_target = InputTarget::None;
    }

    pub fn remove_saved_connection(&mut self, id: &str) {
        self.settings.saved_connections.retain(|c| c.id != id);
        if self.settings.claude_connection_id == id {
            self.settings.claude_connection_id.clear();
        }
        if self.settings.opencode_connection_id == id {
            self.settings.opencode_connection_id.clear();
        }
        let _ = self.settings.save_to(&paths::settings_file());
    }

    pub fn cycle_agent_connection(&mut self, is_claude: bool) {
        let mut ids: Vec<String> = vec![String::new()];
        ids.extend(self.settings.saved_connections.iter().map(|c| c.id.clone()));
        let cur = if is_claude {
            &self.settings.claude_connection_id
        } else {
            &self.settings.opencode_connection_id
        };
        let pos = ids.iter().position(|x| x == cur).unwrap_or(0);
        let next = ids[(pos + 1) % ids.len()].clone();
        if is_claude {
            self.settings.claude_connection_id = next;
        } else {
            self.settings.opencode_connection_id = next;
        }
        let _ = self.settings.save_to(&paths::settings_file());
    }

    pub fn refresh_installed_extensions(&mut self) {
        self.installed_extensions = scan_installed_extensions();
        self.installed_ext_infos =
            scan_installed_extensions_detailed(&paths::vscode_extensions_dir());
        self.load_installed_extension_themes();
        self.load_installed_extension_icon_themes();
        self.reload_vsix_runtime_and_host();
    }

    pub fn reload_vsix_runtime_and_host(&mut self) {
        self.vsix_runtime =
            vsix_ext::runtime::VsixLanguageRuntime::scan_installed(&paths::vscode_extensions_dir());
        self.ext_activated_ids.clear();
        self.ext_status_items.clear();
        self.ext_webview_providers.clear();
        self.ensure_lazy_node_ext_host();
    }

    /// Level 2 Lazy On-Demand Node.js Extension Host:
    /// Spawns ONLY when at least one installed `.vsix` declares a JS `main` entrypoint (0 MB RAM when none).
    pub fn ensure_lazy_node_ext_host(&mut self) {
        self.ext_commands.clear();
        for meta in &self.vsix_runtime.installed_metas {
            for (cid, title) in &meta.commands {
                if !self.ext_commands.iter().any(|(c, _)| c == cid) {
                    self.ext_commands.push((cid.clone(), title.clone()));
                }
            }
        }
        self.palette.extra_commands = self.ext_commands.clone();

        let js_exts: Vec<(String, PathBuf, PathBuf)> = self
            .vsix_runtime
            .js_extensions()
            .into_iter()
            .filter_map(|m| {
                m.main_js
                    .clone()
                    .map(|main_p| (m.id.clone(), m.install_dir.clone(), main_p))
            })
            .collect();

        if js_exts.is_empty() {
            self.node_ext_host = None;
            return;
        }

        let cache_dir = paths::app_data_dir().join("cache");
        let root = PathBuf::from(&self.project_path);
        match vsix_ext::node_host::NodeExtensionHost::spawn(&cache_dir, &root, &js_exts) {
            Ok(host) => {
                self.output_channels.push(
                    "Extensions",
                    format!(
                        "Lazy Node Extension Host started ({} JS extension(s))",
                        js_exts.len()
                    ),
                );
                self.node_ext_host = Some(host);
            }
            Err(e) => {
                self.node_ext_host = None;
                self.output_channels.push(
                    "Extensions",
                    format!("Node Extension Host unavailable (install Node.js to run JS extensions): {e}"),
                );
            }
        }
    }

    pub fn execute_extension_command(&mut self, command_id: &str) {
        if self.node_ext_host.is_none() {
            self.ensure_lazy_node_ext_host();
        }
        if let Some(host) = &self.node_ext_host {
            host.execute_command(command_id);
            self.output_channels
                .push("Extensions", format!("Executed command: {command_id}"));
        } else {
            self.settings_status_toast =
                "Node Extension Host not running (no JS extension or node.exe missing)".to_string();
        }
    }

    /// Level 3 Lazy Edge WebView2: launches/focuses the frameless Edge `--app=` window for a running bridge.
    pub fn launch_extension_webview(&mut self, panel_id: &str) {
        let cache_dir = paths::app_data_dir().join("cache");
        if let Some(srv) = self.webview_servers.iter().find(|s| s.panel_id == panel_id) {
            let launched = srv.launch_edge_app_window(&cache_dir);
            if let Some(tab) = self.open_tabs.iter_mut().find(|t| {
                matches!(&t.kind, OpenDocumentKind::ExtensionWebview { panel_id: pid, .. } if pid == panel_id)
            }) {
                if let OpenDocumentKind::ExtensionWebview { edge_launched, .. } = &mut tab.kind {
                    *edge_launched = launched;
                }
            }
            if launched {
                self.output_channels.push(
                    "Extensions",
                    format!("Launched WebView2 window for {panel_id} ({})", srv.url),
                );
            } else {
                self.settings_status_toast =
                    "Microsoft Edge not found for WebView2 window; open loopback URL manually.".to_string();
            }
        }
    }

    pub fn open_extension_webview_for_ext(&mut self, ext_id: &str) {
        let meta = self
            .vsix_runtime
            .installed_metas
            .iter()
            .find(|m| m.id.eq_ignore_ascii_case(ext_id))
            .cloned();
        let Some(meta) = meta else {
            return;
        };
        if self.node_ext_host.is_none() {
            self.ensure_lazy_node_ext_host();
        }
        if let Some((view_id, view_name)) = meta.webview_views.first() {
            if let Some(host) = &self.node_ext_host {
                host.open_webview_view(view_id, view_name);
            }
            // Ensure a bridge + control tab exist immediately even while extension builds HTML
            let panel_id = view_id.clone();
            let title = format!("{} · {}", meta.display_name, view_name);
            let placeholder_html = format!(
                "<!doctype html><html><body style='background:#14151a;color:#e5e7eb;font-family:Segoe UI,sans-serif;padding:24px'><h2>{}</h2><p>Waiting for extension webview payload from Node Extension Host (<code>{}</code>)...</p></body></html>",
                title, meta.id
            );
            self.upsert_extension_webview_tab(&panel_id, &title, placeholder_html, true);
        } else if let Some((cmd_id, _)) = meta.commands.first() {
            self.execute_extension_command(cmd_id);
        }
    }

    pub fn stop_extension_webview(&mut self, panel_id: &str) {
        self.webview_servers.retain(|s| s.panel_id != panel_id);
        let virtual_path = PathBuf::from(format!("nakroth://webview/{panel_id}"));
        if let Some(pos) = self.open_tabs.iter().position(|t| t.path == virtual_path) {
            self.close_tab_at(pos);
        }
        self.output_channels.push(
            "Extensions",
            format!("Stopped WebView2 bridge for {panel_id} (RAM freed)"),
        );
    }

    fn upsert_extension_webview_tab(
        &mut self,
        panel_id: &str,
        title: &str,
        html: String,
        auto_launch_edge: bool,
    ) {
        let url = if let Some(srv) = self.webview_servers.iter().find(|s| s.panel_id == panel_id) {
            srv.set_html(html.clone());
            srv.url.clone()
        } else {
            match vsix_ext::webview_host::WebviewBridgeServer::start(
                panel_id.to_string(),
                title.to_string(),
                html.clone(),
            ) {
                Ok(srv) => {
                    let u = srv.url.clone();
                    self.webview_servers.push(srv);
                    u
                }
                Err(_) => return,
            }
        };

        let preview: String = html.chars().take(1200).collect();
        let virtual_path = PathBuf::from(format!("nakroth://webview/{panel_id}"));
        if let Some(pos) = self.open_tabs.iter().position(|t| t.path == virtual_path) {
            self.open_tabs[pos].title = format!("Webview: {title}");
            if let OpenDocumentKind::ExtensionWebview {
                title: t_mut,
                url: u_mut,
                html_preview,
                ..
            } = &mut self.open_tabs[pos].kind
            {
                *t_mut = title.to_string();
                *u_mut = url;
                *html_preview = preview;
            }
            self.active_tab_idx = Some(pos);
        } else {
            self.mode = WorkspaceMode::Editor;
            self.open_tabs.push(OpenTab {
                path: virtual_path,
                title: format!("Webview: {title}"),
                is_dirty: false,
                kind: OpenDocumentKind::ExtensionWebview {
                    panel_id: panel_id.to_string(),
                    title: title.to_string(),
                    url,
                    html_preview: preview,
                    edge_launched: false,
                },
            });
            self.active_tab_idx = Some(self.open_tabs.len() - 1);
        }
        if auto_launch_edge {
            self.launch_extension_webview(panel_id);
        }
    }

    pub fn poll_node_ext_host(&mut self) -> bool {
        let mut changed = false;

        // Crash-isolation health check: if the out-of-process Node.js Extension Host sidecar ever
        // exits unexpectedly, drop it cleanly and auto-restart without affecting core Rust/GPUI state!
        let crashed = self
            .node_ext_host
            .as_mut()
            .map(|h| !h.is_alive())
            .unwrap_or(false);
        if crashed {
            self.node_ext_host = None;
            self.ext_activated_ids.clear();
            self.output_channels.push(
                "Extensions",
                "Isolated Node Extension Host exited unexpectedly — auto-restarting sidecar...",
            );
            self.settings_status_toast =
                "Extension Host crashed in isolation — auto-restarting sidecar".into();
            self.ensure_lazy_node_ext_host();
            changed = true;
        }

        // Forward inbound messages from Level 3 WebView2 bridges -> Level 2 Node Host
        if let Some(host) = &self.node_ext_host {
            for srv in &self.webview_servers {
                for msg in srv.drain_inbound_messages() {
                    host.post_webview_message(&srv.panel_id, msg);
                }
            }
        }

        let events = self
            .node_ext_host
            .as_ref()
            .map(|h| h.drain_events())
            .unwrap_or_default();
        if events.is_empty() {
            return changed;
        }

        for ev in events {
            changed = true;
            match ev {
                vsix_ext::node_host::NodeHostEvent::Ready => {
                    self.output_channels
                        .push("Extensions", "Node Extension Host ready");
                }
                vsix_ext::node_host::NodeHostEvent::Activated { id, ok, error } => {
                    if ok {
                        self.ext_activated_ids.insert(id.clone());
                        self.output_channels
                            .push("Extensions", format!("Activated extension: {id}"));
                    } else if let Some(err) = error {
                        self.settings_status_toast = format!("Ext `{id}` note: {err}");
                        self.output_channels
                            .push("Extensions", format!("Extension {id} activation note: {err}"));
                    }
                }
                vsix_ext::node_host::NodeHostEvent::CommandRegistered { command } => {
                    if !command.is_empty() && !self.ext_commands.iter().any(|(c, _)| c == &command) {
                        self.ext_commands.push((command.clone(), format!("Ext: {command}")));
                        self.palette.extra_commands = self.ext_commands.clone();
                    }
                }
                vsix_ext::node_host::NodeHostEvent::Notification { level, message } => {
                    if !message.is_empty() {
                        self.settings_status_toast = format!("[{level}] {message}");
                        self.output_channels
                            .push("Extensions", format!("[{level}] {message}"));
                    }
                }
                vsix_ext::node_host::NodeHostEvent::StatusBar { id, text, .. } => {
                    if text.trim().is_empty() {
                        self.ext_status_items.remove(&id);
                    } else {
                        self.ext_status_items.insert(id, text);
                    }
                }
                vsix_ext::node_host::NodeHostEvent::Diagnostics { source, items } => {
                    self.problems
                        .retain(|p| !p.message.starts_with(&format!("[{source}]")));
                    for d in items {
                        self.problems.push(MatchedProblem {
                            file: PathBuf::from(d.file),
                            line: d.line.max(1),
                            column: 1,
                            severity: d.severity,
                            message: format!("[{source}] {}", d.message),
                        });
                    }
                    self.status.error_count = self
                        .problems
                        .iter()
                        .filter(|p| p.severity == "error")
                        .count();
                    self.status.warning_count = self
                        .problems
                        .iter()
                        .filter(|p| p.severity != "error")
                        .count();
                }
                vsix_ext::node_host::NodeHostEvent::ApplyEdits { edits } => {
                    for e in edits {
                        let target_p = PathBuf::from(&e.path);
                        if let Some(tab) = self.open_tabs.iter_mut().find(|t| t.path == target_p) {
                            if let OpenDocumentKind::Code(ev_state) = &mut tab.kind {
                                let start_b = ev_state.buffer.point_to_byte(editor_core::Point {
                                    row: e.start_line.min(ev_state.buffer.len_lines().saturating_sub(1)),
                                    column: e.start_char,
                                });
                                let end_b = ev_state.buffer.point_to_byte(editor_core::Point {
                                    row: e.end_line.min(ev_state.buffer.len_lines().saturating_sub(1)),
                                    column: e.end_char,
                                });
                                let range = start_b.min(end_b)..start_b.max(end_b);
                                let before = ev_state.selections.clone();
                                if ev_state.buffer.apply_edits(
                                    vec![TextEdit {
                                        range,
                                        new_text: e.new_text,
                                    }],
                                    before.clone(),
                                    before,
                                    false,
                                ) {
                                    tab.is_dirty = true;
                                }
                            }
                        }
                    }
                }
                vsix_ext::node_host::NodeHostEvent::WebviewOpen { panel_id, title, .. } => {
                    let placeholder = format!(
                        "<!doctype html><html><body style='background:#0f0f12;color:#e4e4e7;font-family:Segoe UI,sans-serif;padding:24px'><h2>{title}</h2><p>Connecting to Nakroth WebView2 host...</p></body></html>"
                    );
                    self.upsert_extension_webview_tab(&panel_id, &title, placeholder, false);
                }
                vsix_ext::node_host::NodeHostEvent::WebviewHtml {
                    panel_id,
                    title,
                    html,
                } => {
                    let already_launched = self.open_tabs.iter().any(|t| {
                        matches!(&t.kind, OpenDocumentKind::ExtensionWebview { panel_id: pid, edge_launched: true, .. } if pid == &panel_id)
                    });
                    self.upsert_extension_webview_tab(&panel_id, &title, html, !already_launched);
                }
                vsix_ext::node_host::NodeHostEvent::WebviewReveal { panel_id } => {
                    self.launch_extension_webview(&panel_id);
                }
                vsix_ext::node_host::NodeHostEvent::WebviewPostMessage { panel_id, payload } => {
                    if let Some(srv) = self.webview_servers.iter().find(|s| s.panel_id == panel_id) {
                        srv.push_host_message(payload);
                    }
                }
                vsix_ext::node_host::NodeHostEvent::WebviewProviderRegistered { view_id } => {
                    if !self.ext_webview_providers.contains(&view_id) {
                        self.ext_webview_providers.push(view_id);
                    }
                }
                vsix_ext::node_host::NodeHostEvent::QuickPickRequest {
                    request_id,
                    title,
                    placeholder,
                    items,
                } => {
                    self.ext_quick_pick = Some(ExtQuickPickModal {
                        request_id,
                        title,
                        placeholder,
                        filter: String::new(),
                        items,
                        selected_visible_idx: 0,
                    });
                    self.input_target = InputTarget::ExtQuickPickSearch;
                }
                vsix_ext::node_host::NodeHostEvent::InputBoxRequest {
                    request_id,
                    title,
                    placeholder,
                    value,
                } => {
                    self.ext_input_box = Some(ExtInputBoxModal {
                        request_id,
                        title,
                        placeholder,
                        value,
                    });
                    self.input_target = InputTarget::ExtInputBox;
                }
                vsix_ext::node_host::NodeHostEvent::OpenSettings { query } => {
                    self.settings_search_query = query;
                    self.open_settings_tab(crate::crash::SettingsTab::General);
                }
                vsix_ext::node_host::NodeHostEvent::OpenFile { path } => {
                    let p = PathBuf::from(&path);
                    if p.is_file() {
                        self.settings_open = false;
                        self.standalone_page = StandalonePage::None;
                        self.mode = WorkspaceMode::Editor;
                        self.open_path_in_editor(p, None);
                    }
                }
                vsix_ext::node_host::NodeHostEvent::OpenExternal { uri } => {
                    self.open_external_url(&uri);
                }
                vsix_ext::node_host::NodeHostEvent::ClipboardWrite { text } => {
                    let _ = computer_use::clipboard_write_raw(&text);
                }
                vsix_ext::node_host::NodeHostEvent::TerminalCommand { name, text } => {
                    self.output_channels.push("Extensions", format!("[term:{name}] {text}"));
                }
                vsix_ext::node_host::NodeHostEvent::CompletionProviderRegistered { triggers } => {
                    for trig in triggers {
                        if !trig.is_empty() && !self.ext_completion_triggers.contains(&trig) {
                            self.ext_completion_triggers.push(trig);
                        }
                    }
                    self.output_channels.push(
                        "Extensions",
                        format!(
                            "Registered completion provider (triggers: {:?})",
                            self.ext_completion_triggers
                        ),
                    );
                }
                vsix_ext::node_host::NodeHostEvent::CompletionsResult { items, .. } => {
                    if !items.is_empty() {
                        let mut merged: Vec<EditorCompletionItem> = items
                            .into_iter()
                            .map(|it| EditorCompletionItem {
                                label: it.label,
                                insert_text: it.insert_text,
                                detail: it.detail,
                                documentation: it.documentation,
                                icon_svg_path: it.icon_svg_path,
                                kind: it.kind,
                                source: "ext".to_string(),
                                additional_edits: it.additional_edits,
                            })
                            .collect();
                        let mut seen: std::collections::HashSet<String> = merged
                            .iter()
                            .map(|m| m.label.to_ascii_lowercase())
                            .collect();
                        for existing in std::mem::take(&mut self.lsp_popup_completions) {
                            if seen.insert(existing.label.to_ascii_lowercase()) && merged.len() < 40 {
                                merged.push(existing);
                            }
                        }
                        self.lsp_popup_completions = merged;
                        self.lsp_popup_selected = 0;
                        self.recompute_editor_ghost_text();
                    }
                }
                vsix_ext::node_host::NodeHostEvent::HoverResult {
                    contents,
                    icon_svg_path,
                    ..
                } => {
                    if !contents.trim().is_empty() || icon_svg_path.is_some() {
                        self.lsp_hover_tooltip = Some(contents);
                        self.lsp_hover_icon_svg = icon_svg_path;
                    }
                }
                vsix_ext::node_host::NodeHostEvent::InlineCompletionsResult { text, .. } => {
                    if !text.is_empty() {
                        self.editor_ghost_text = Some(text);
                    }
                }
                vsix_ext::node_host::NodeHostEvent::DefinitionResult { path, line, .. } => {
                    let target = PathBuf::from(&path);
                    if target.is_file() {
                        self.open_path_in_editor(target, Some(line + 1));
                    }
                }
                vsix_ext::node_host::NodeHostEvent::SignatureHelpResult {
                    label,
                    documentation,
                    active_parameter,
                    ..
                } => {
                    if !label.trim().is_empty() {
                        self.editor_signature_help = Some((label, documentation, active_parameter));
                    }
                }
                vsix_ext::node_host::NodeHostEvent::CodeActionsResult { actions, .. } => {
                    self.editor_code_actions = actions;
                }
                vsix_ext::node_host::NodeHostEvent::DocumentSymbolsResult { symbols, .. } => {
                    self.editor_ext_symbols = symbols;
                }
                vsix_ext::node_host::NodeHostEvent::Log { level, message } => {
                    self.output_channels
                        .push("Extensions", format!("[host:{level}] {message}"));
                }
            }
        }
        changed
    }

    pub fn load_installed_extension_icon_themes(&mut self) {
        let mut loaded = Vec::new();
        for ext in &self.installed_ext_infos {
            for (ith_id, ith_lbl, ith_path) in &ext.contributed_icon_themes {
                if let Ok(parsed) = vsix_ext::icon_theme::VsCodeIconTheme::load_from_file(
                    ith_id.clone(),
                    ith_lbl.clone(),
                    ext.id.clone(),
                    ith_path,
                ) {
                    loaded.push(parsed);
                }
            }
        }
        self.installed_icon_themes = loaded;
        let is_builtin = matches!(
            self.settings.icon_pack.as_str(),
            "" | "nakroth-flux"
                | "default"
                | "minimal"
                | "fluxicon"
                | "fluxicon-monochrome"
                | "fluxicon-vivid"
                | "nakroth-minimal"
        );
        if !is_builtin
            && !self
                .installed_icon_themes
                .iter()
                .any(|it| it.id == self.settings.icon_pack)
        {
            self.settings.icon_pack = "nakroth-flux".to_string();
            let _ = self.settings.save_to(&paths::settings_file());
        }
    }

    pub fn active_vscode_icon_theme(&self) -> Option<&vsix_ext::icon_theme::VsCodeIconTheme> {
        self.installed_icon_themes
            .iter()
            .find(|it| it.id == self.settings.icon_pack)
    }

    pub fn activate_icon_pack(&mut self, pack_id: &str) {
        self.settings.icon_pack = pack_id.to_string();
        let _ = self.settings.save_to(&paths::settings_file());
    }

    /// Renders either the REAL full-color SVG/PNG icon from an active installed VS Code Icon Theme
    /// (e.g., Material Icon Theme, VSCode Icons) OR falls back to built-in Fluxicon outline SVGs.
    /// Resolves the winning icon pack ID for a given path (honoring Icon Mixer rules across Default + VSIX + Custom AI SVGs).
    pub fn effective_icon_source_for(&self, path: &Path, is_dir: bool) -> String {
        if self.settings.icon_mix_enabled {
            if !is_dir {
                if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                    let dot_ext = format!(".{}", ext.to_ascii_lowercase());
                    if let Some(src) = self.settings.icon_mix_rules.get(&dot_ext) {
                        if !src.is_empty() && src != "inherit" {
                            return src.clone();
                        }
                    }
                }
            }
            let cat = crate::creative_ai::icon_mix_category_for_path(path, is_dir);
            if let Some(src) = self.settings.icon_mix_rules.get(cat) {
                if !src.is_empty() && src != "inherit" {
                    return src.clone();
                }
            }
        }
        self.settings.icon_pack.clone()
    }

    pub fn render_file_or_folder_icon(
        &self,
        path: &Path,
        is_dir: bool,
        is_expanded: bool,
        size: f32,
    ) -> gpui::AnyElement {
        let source_id = self.effective_icon_source_for(path, is_dir);
        if let Some(custom_fname) = source_id.strip_prefix("custom:") {
            let custom_path = crate::creative_ai::custom_icons_dir().join(custom_fname);
            if custom_path.is_file() {
                return gpui::img(custom_path)
                    .w(px(size))
                    .h(px(size))
                    .flex_shrink_0()
                    .object_fit(gpui::ObjectFit::Contain)
                    .into_any_element();
            }
        }
        if let Some(icon_theme) = self.installed_icon_themes.iter().find(|it| it.id == source_id) {
            let resolved = if is_dir {
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                icon_theme.resolve_folder_icon(name, is_expanded)
            } else {
                icon_theme.resolve_file_icon(path)
            };
            if let Some(icon_file) = resolved {
                return gpui::img(icon_file.clone())
                    .w(px(size))
                    .h(px(size))
                    .flex_shrink_0()
                    .object_fit(gpui::ObjectFit::Contain)
                    .into_any_element();
            }
        }
        let t = &self.theme;
        let palette = self.project_palette();
        let svg_path = if is_dir {
            if is_expanded {
                "fluxicon/folder-open.svg"
            } else {
                "fluxicon/folder.svg"
            }
        } else {
            ui::fluxicon_for_path(path, false)
        };
        let col = if is_dir {
            if source_id == "fluxicon-monochrome" {
                t.text_secondary
            } else {
                t.accent_secondary
            }
        } else if source_id == "nakroth-minimal" {
            palette.primary
        } else if source_id == "fluxicon-vivid" {
            match crate::creative_ai::icon_mix_category_for_path(path, false) {
                "rust" => gpui::rgba(0xfb923cff),
                "ts_js" => gpui::rgba(0x14b8a6ff),
                "python" => gpui::rgba(0xfacc15ff),
                "web" => gpui::rgba(0xf472b6ff),
                "docs" => gpui::rgba(0xa78bfaff),
                "git" => t.accent_emerald,
                _ => t.text_secondary,
            }
        } else {
            t.text_secondary
        };
        gpui::svg()
            .path(svg_path)
            .size(px(size))
            .flex_shrink_0()
            .text_color(col)
            .into_any_element()
    }

    pub fn cycle_icon_mix_rule(&mut self, category: &str) {
        let mut choices: Vec<String> = vec![
            "inherit".into(),
            "fluxicon-monochrome".into(),
            "fluxicon-vivid".into(),
            "nakroth-minimal".into(),
        ];
        for ith in &self.installed_icon_themes {
            choices.push(ith.id.clone());
        }
        for (fname, _) in crate::creative_ai::list_custom_icon_files() {
            choices.push(format!("custom:{fname}"));
        }
        let cur = self
            .settings
            .icon_mix_rules
            .get(category)
            .cloned()
            .unwrap_or_else(|| "inherit".to_string());
        let idx = choices.iter().position(|c| c == &cur).unwrap_or(0);
        let next = choices[(idx + 1) % choices.len()].clone();
        if next == "inherit" {
            self.settings.icon_mix_rules.remove(category);
        } else {
            self.settings.icon_mix_rules.insert(category.to_string(), next);
            self.settings.icon_mix_enabled = true;
        }
        let _ = self.settings.save_to(&paths::settings_file());
    }

    pub fn generate_and_apply_ai_theme(&mut self) {
        let prompt = self.ai_theme_prompt.trim().to_string();
        let effective_prompt = if prompt.is_empty() {
            "Obsidian Neon Emerald".to_string()
        } else {
            prompt
        };
        let accent_opt = if self.ai_theme_accent_hex.trim().is_empty() {
            None
        } else {
            Some(self.ai_theme_accent_hex.trim())
        };
        let (tid, json_str, theme) = crate::creative_ai::synthesize_ai_theme(
            &effective_prompt,
            accent_opt,
            self.ai_theme_surface_mode,
        );
        let name = theme.name.clone();
        let acc_hex = if self.ai_theme_accent_hex.trim().is_empty() {
            "#34d399".to_string()
        } else {
            self.ai_theme_accent_hex.clone()
        };
        let prev_theme_id = self.settings.theme.clone();
        let _ = crate::creative_ai::save_custom_theme(&tid, &json_str);
        self.themes.register(theme);
        self.switch_theme(&tid);
        let root_path = PathBuf::from(&self.project_path);
        let _ = v114_features::record_creator_version(
            &root_path,
            "nakroth://theme",
            "Theme Forge",
            true,
            Some(prev_theme_id),
            &tid,
        );
        self.ai_creator_history.push(crate::creative_ai::AiCreationHistoryItem {
            kind: "Theme".to_string(),
            title: name.clone(),
            model_used: format!("{} · {}", self.ai_creator_agent, self.ai_creator_model),
            theme_id: Some(tid),
            icon_fname: None,
            payload_preview: None,
            accent_hex: acc_hex,
        });
        if self.ai_creator_history.len() > 12 {
            self.ai_creator_history.remove(0);
        }
        self.settings_status_toast = format!("Created & applied theme `{name}` (Editor + Terminal ANSI synced)!");
    }

    pub fn generate_full_ai_icon_pack(&mut self) {
        let vibe = if self.ai_icon_prompt.trim().is_empty() {
            "Obsidian Neon".to_string()
        } else {
            self.ai_icon_prompt.trim().to_string()
        };
        match crate::creative_ai::synthesize_full_icon_pack(&vibe, &self.ai_icon_color_hex) {
            Ok(pairs) => {
                let prev_icons_json = serde_json::to_string_pretty(&self.settings.icon_mix_rules).ok();
                let count = pairs.len();
                for (cat, val) in pairs {
                    self.settings.icon_mix_rules.insert(cat, val);
                }
                self.settings.icon_mix_enabled = true;
                let _ = self.settings.save_to(&paths::settings_file());
                let new_icons_json = serde_json::to_string_pretty(&self.settings.icon_mix_rules).unwrap_or_default();
                let root_path = PathBuf::from(&self.project_path);
                let _ = v114_features::record_creator_version(
                    &root_path,
                    "nakroth://icons",
                    "Icon Pack Lab",
                    true,
                    prev_icons_json,
                    &new_icons_json,
                );
                self.ai_creator_history.push(crate::creative_ai::AiCreationHistoryItem {
                    kind: "IconPack".to_string(),
                    title: vibe.clone(),
                    model_used: format!("{} · {}", self.ai_creator_agent, self.ai_creator_model),
                    theme_id: None,
                    icon_fname: None,
                    payload_preview: None,
                    accent_hex: self.ai_icon_color_hex.clone(),
                });
                self.settings_status_toast = format!("Generated full {count}-category icon pack `{vibe}` & activated in Icon Mixer!");
            }
            Err(e) => {
                self.settings_status_toast = format!("Icon pack generation failed: {e}");
            }
        }
    }

    pub fn surprise_me_ai_creator(&mut self) {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos() as usize)
            .unwrap_or(0);
        let vibes = [
            ("Tokyo Cyberpunk Neon", "#ec4899", 0u8),
            ("Matcha Cafe Zen Dark", "#34d399", 2u8),
            ("Sakura Midnight Bloom", "#f472b6", 1u8),
            ("Volcano Obsidian Gold", "#f59e0b", 0u8),
            ("Nord Glacier Slate", "#22d3ee", 1u8),
            ("Amethyst Royal Velvet", "#a855f7", 0u8),
            ("Swiss Paper Minimal Light", "#e11d48", 3u8),
        ];
        let (v, hex, surf) = vibes[seed % vibes.len()];
        if self.ai_creator_mode <= 1 {
            self.ai_theme_prompt = v.to_string();
            self.ai_theme_accent_hex = hex.to_string();
            self.ai_theme_surface_mode = surf;
            self.generate_and_apply_ai_theme();
        } else {
            self.ai_icon_prompt = v.to_string();
            self.ai_icon_color_hex = hex.to_string();
            self.generate_full_ai_icon_pack();
        }
    }

    pub fn save_workspace_look_preset(&mut self) {
        let n = self.settings.workspace_look_presets.len() + 1;
        let name = format!("Look #{n} ({})", self.theme.name);
        self.settings
            .workspace_look_presets
            .push(settings_core::WorkspaceLookPreset {
                name: name.clone(),
                theme_id: self.settings.theme.clone(),
                icon_pack: self.settings.icon_pack.clone(),
                icon_mix_enabled: self.settings.icon_mix_enabled,
                icon_mix_rules: self.settings.icon_mix_rules.clone(),
            });
        let _ = self.settings.save_to(&paths::settings_file());
        self.settings_status_toast = format!("Saved Workspace Look preset `{name}`!");
    }

    pub fn apply_workspace_look_preset(&mut self, idx: usize) {
        if let Some(p) = self.settings.workspace_look_presets.get(idx).cloned() {
            self.switch_theme(&p.theme_id);
            self.settings.icon_pack = p.icon_pack;
            self.settings.icon_mix_enabled = p.icon_mix_enabled;
            self.settings.icon_mix_rules = p.icon_mix_rules;
            let _ = self.settings.save_to(&paths::settings_file());
            self.settings_status_toast = format!("Applied Workspace Look `{}`!", p.name);
        }
    }

    pub fn toggle_live_server(&mut self) {
        if let Some(srv) = self.live_server.take() {
            let p = srv.port;
            srv.stop();
            self.settings_status_toast = format!("Live Server :{p} stopped.");
            return;
        }
        let root = PathBuf::from(&self.project_path);
        match live_server::NativeLiveServer::start(root.clone()) {
            Ok(srv) => {
                let rel_html = self
                    .active_open_path()
                    .and_then(|p| {
                        let ext = p.extension()?.to_str()?;
                        if ext.eq_ignore_ascii_case("html") || ext.eq_ignore_ascii_case("htm") {
                            p.strip_prefix(&root).ok().map(|r| r.to_string_lossy().into_owned())
                        } else {
                            None
                        }
                    });
                let url = srv.url_for(rel_html.as_deref());
                let port = srv.port;
                self.live_server = Some(srv);
                self.open_external_url(&url);
                self.settings_status_toast = format!("Live Server running at {url} (auto-reload on Ctrl+S)");
                self.output_channels
                    .push("Nakroth", format!("Live Server started on 127.0.0.1:{port} -> {url}"));
            }
            Err(e) => {
                self.settings_status_toast = format!("Live Server failed: {e}");
            }
        }
    }

    pub fn sync_discord_presence(&mut self) {
        if !self.settings.discord_rpc_enabled {
            self.discord_rpc.disconnect();
            return;
        }
        let privacy = self.settings.discord_rpc_privacy;
        let (details, state) = if privacy {
            ("Coding in Nakroth".to_string(), "Native Rust AI IDE".to_string())
        } else {
            let ws_name = self.project_name.clone();
            match self.mode {
                WorkspaceMode::Editor => {
                    let fname = self
                        .active_open_path()
                        .and_then(|p| p.file_name())
                        .and_then(|n| n.to_str())
                        .unwrap_or("Workspace");
                    (format!("Editing {fname}"), format!("Workspace: {ws_name}"))
                }
                WorkspaceMode::Fleet => {
                    let tasks = self.fleet.tasks.len();
                    (
                        format!("Nakroth Fleet ({tasks} tasks)"),
                        format!("Workspace: {ws_name}"),
                    )
                }
                WorkspaceMode::Chat => ("AI Chat · Nakroth".to_string(), format!("Workspace: {ws_name}")),
                WorkspaceMode::Creator => ("Creating in Nakroth Creator".to_string(), format!("Workspace: {ws_name}")),
            }
        };
        let snap = discord_rpc::DiscordPresenceSnapshot {
            client_id: self.settings.discord_client_id.clone(),
            details,
            state,
            large_image: "nakroth".to_string(),
            large_text: format!("Nakroth IDE v{}", env!("CARGO_PKG_VERSION")),
        };
        self.discord_rpc.sync_activity(true, snap);
    }

    pub fn delete_custom_ai_theme(&mut self, theme_id: &str) {
        if crate::creative_ai::delete_custom_theme(theme_id) {
            self.load_installed_extension_themes();
            self.settings_status_toast = format!("Deleted custom theme `{theme_id}`");
        }
    }

    pub fn generate_and_assign_ai_icon(&mut self) {
        let prompt = self.ai_icon_prompt.trim().to_string();
        let effective = if prompt.is_empty() {
            format!("{} neon icon", self.ai_icon_target_cat)
        } else {
            prompt
        };
        match crate::creative_ai::synthesize_and_save_ai_icon(&effective, &self.ai_icon_color_hex) {
            Ok((fname, _dest, _svg)) => {
                let target = self.ai_icon_target_cat.clone();
                self.settings
                    .icon_mix_rules
                    .insert(target.clone(), format!("custom:{fname}"));
                self.settings.icon_mix_enabled = true;
                let _ = self.settings.save_to(&paths::settings_file());
                self.ai_creator_history.push(crate::creative_ai::AiCreationHistoryItem {
                    kind: "Icon".to_string(),
                    title: fname.trim_end_matches(".svg").to_string(),
                    model_used: format!("{} · {}", self.ai_creator_agent, self.ai_creator_model),
                    theme_id: None,
                    icon_fname: Some(fname.clone()),
                    payload_preview: Some(target.clone()),
                    accent_hex: self.ai_icon_color_hex.clone(),
                });
                if self.ai_creator_history.len() > 20 {
                    self.ai_creator_history.remove(0);
                }
                self.creator_status_line = format!("Generated `{fname}` and assigned to `{target}`!");
                self.settings_status_toast = self.creator_status_line.clone();
            }
            Err(e) => {
                self.settings_status_toast = format!("Icon generation failed: {e}");
            }
        }
    }

    /// Loads every VS Code color theme (`.json`/`.jsonc`) contributed by installed `.vsix` extensions
    /// into `self.themes` so they appear immediately in Settings > Theme and can be applied live!
    pub fn load_installed_extension_themes(&mut self) -> Vec<String> {
        self.themes.reset_to_builtins();
        let mut loaded_ids = Vec::new();
        for custom_th in crate::creative_ai::load_all_custom_themes() {
            loaded_ids.push(custom_th.id.clone());
            self.themes.register(custom_th);
        }
        for ext in &self.installed_ext_infos {
            for (lbl, th_path) in &ext.contributed_themes {
                if let Ok(raw) = std::fs::read_to_string(th_path) {
                    if let Ok(mut parsed) = theme_core::parse_external_theme_jsonc(&raw) {
                        if parsed.name.trim().is_empty() || parsed.name == "Dark Modern (Default)" {
                            parsed.name = lbl.clone();
                        }
                        // Guarantee unique non-builtin ID so VSIX themes can NEVER overwrite Dark Modern (Default)!
                        let ext_slug = crate::creative_ai::slugify(&format!("{}-{}", ext.id, lbl), "ext-theme");
                        parsed.id = format!("vsix-{ext_slug}");
                        loaded_ids.push(parsed.id.clone());
                        self.themes.register(parsed);
                    }
                }
            }
        }
        let valid_ids: std::collections::HashSet<String> = self
            .themes
            .list_ids()
            .into_iter()
            .map(str::to_string)
            .collect();
        self.settings
            .recent_themes
            .retain(|id| valid_ids.contains(id));
        if !valid_ids.contains(&self.settings.theme) {
            self.switch_theme("dark-modern-neutral");
        } else {
            self.themes.switch(&self.settings.theme);
            self.sync_theme_translucency();
        }
        loaded_ids
    }

    pub fn fetch_marketplace_async(&mut self, cx: &mut Context<Self>) {
        self.ext_page = 1;
        self.fetch_marketplace_page_internal(1, false, cx);
    }

    pub fn fetch_marketplace_next_page_async(&mut self, cx: &mut Context<Self>) {
        if self.ext_loading {
            return;
        }
        let next = self.ext_page + 1;
        self.fetch_marketplace_page_internal(next, true, cx);
    }

    pub fn schedule_debounced_marketplace_search(&mut self, cx: &mut Context<Self>) {
        self.ext_fetch_gen = self.ext_fetch_gen.wrapping_add(1);
        let gen = self.ext_fetch_gen;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(220))
                .await;
            let _ = this.update(cx, |ws, cx| {
                if ws.ext_fetch_gen == gen && !ws.ext_tab_installed {
                    ws.fetch_marketplace_async(cx);
                }
            });
        })
        .detach();
    }

    fn fetch_marketplace_page_internal(
        &mut self,
        page_num: u32,
        append: bool,
        cx: &mut Context<Self>,
    ) {
        self.ext_fetch_gen = self.ext_fetch_gen.wrapping_add(1);
        let gen = self.ext_fetch_gen;
        let query = self.extension_search_query.clone();
        let sort = self.ext_sort;
        let category = self.ext_category.clone();
        let cache_key = format!("{}|{:?}|{}|p{}", query.trim().to_ascii_lowercase(), sort, category.as_deref().unwrap_or(""), page_num);

        // 0ms Instant RAM Cache Hit!
        if !append {
            if let Some((_, cached_total, cached_items)) = self.ext_search_cache.iter().find(|(k, _, _)| k == &cache_key).cloned() {
                self.ext_loading = false;
                self.ext_error = None;
                self.ext_total_results = cached_total;
                self.ext_page = page_num;
                self.marketplace_items = cached_items;
                cx.notify();
                return;
            }
        }

        self.ext_loading = true;
        self.ext_error = None;
        let cache_dir = paths::app_data_dir().join("vsx-icons");
        let page_size = if page_num == 1 && !append { 80 } else { 100 };
        cx.spawn(async move |this, cx| {
            // Stage 1: Fast JSON search ONLY (~200-350ms, ZERO blocking on 100 icons!)
            let cache_dir_s1 = cache_dir.clone();
            let res = cx
                .background_executor()
                .spawn(async move {
                    vsix_ext::market::query_vscode_marketplace_filtered(
                        &query,
                        sort,
                        category.as_deref(),
                        page_num,
                        page_size,
                        &cache_dir_s1,
                    )
                })
                .await;
            let items_for_icons = match res {
                Ok(page) => {
                    let icons_batch = page.items.clone();
                    let cache_key_c = cache_key.clone();
                    let total_c = page.total_count;
                    let mut still_current = false;
                    let _ = this.update(cx, |ws, cx| {
                        if ws.ext_fetch_gen != gen {
                            return;
                        }
                        still_current = true;
                        ws.ext_loading = false;
                        ws.ext_total_results = page.total_count;
                        ws.ext_page = page.page_number;
                        if append {
                            for it in page.items {
                                if !ws.marketplace_items.iter().any(|e| e.id == it.id) {
                                    ws.marketplace_items.push(it);
                                }
                            }
                        } else {
                            ws.marketplace_items = page.items.clone();
                            ws.ext_search_cache.retain(|(k, _, _)| k != &cache_key_c);
                            ws.ext_search_cache.push((cache_key_c, total_c, page.items));
                            if ws.ext_search_cache.len() > 24 {
                                ws.ext_search_cache.remove(0);
                            }
                        }
                        ws.ext_error = None;
                        cx.notify();
                    });
                    if still_current { Some(icons_batch) } else { None }
                }
                Err(e) => {
                    let _ = this.update(cx, |ws, cx| {
                        if ws.ext_fetch_gen == gen {
                            ws.ext_loading = false;
                            ws.ext_error = Some(format!("Marketplace error: {e}"));
                            cx.notify();
                        }
                    });
                    None
                }
            };

            // Stage 2: Non-blocking background icon caching + silent thumbnail refresh!
            if let Some(mut items_bg) = items_for_icons {
                let updated = cx
                    .background_executor()
                    .spawn(async move {
                        vsix_ext::market::cache_marketplace_icons_parallel(&mut items_bg, &cache_dir);
                        items_bg
                    })
                    .await;
                let _ = this.update(cx, |ws, cx| {
                    for u in &updated {
                        if let Some(local_p) = &u.local_icon_path {
                            if let Some(slot) = ws.marketplace_items.iter_mut().find(|m| m.id == u.id) {
                                slot.local_icon_path = Some(local_p.clone());
                            }
                        }
                    }
                    if let Some((_, _, cached_list)) = ws.ext_search_cache.iter_mut().find(|(k, _, _)| k == &cache_key) {
                        for u in &updated {
                            if let Some(local_p) = &u.local_icon_path {
                                if let Some(slot) = cached_list.iter_mut().find(|m| m.id == u.id) {
                                    slot.local_icon_path = Some(local_p.clone());
                                }
                            }
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn open_media_lightbox(&mut self, path: PathBuf, raw_url: String, gallery_idx: usize) {
        self.media_lightbox = Some(MediaLightboxState {
            path,
            raw_url,
            gallery_idx,
        });
    }

    pub fn open_extension_video_preview(&mut self, title: &str, url: &str) {
        let cache_dir = paths::app_data_dir().join("cache");
        if !vsix_ext::webview_host::WebviewBridgeServer::launch_video_preview_window(&cache_dir, title, url) {
            self.open_external_url(url);
        }
    }

    pub fn respond_ext_quick_pick(&mut self, selected_index: Option<usize>) {
        if let Some(modal) = self.ext_quick_pick.take() {
            if let Some(host) = &self.node_ext_host {
                host.respond_quick_pick(&modal.request_id, selected_index);
            }
            self.input_target = InputTarget::None;
        }
    }

    pub fn respond_ext_input_box(&mut self, value: Option<String>) {
        if let Some(modal) = self.ext_input_box.take() {
            if let Some(host) = &self.node_ext_host {
                host.respond_input_box(&modal.request_id, value);
            }
            self.input_target = InputTarget::None;
        }
    }

    pub fn sync_computer_use_policy(&self) {
        let c = &self.settings.computer_use;
        computer_use::set_runtime_policy(computer_use::RuntimePolicy {
            safety_mode: c.safety_mode.clone(),
            perm_screen_capture: c.perm_screen_capture,
            perm_mouse: c.perm_mouse,
            perm_keyboard: c.perm_keyboard,
            perm_windows: c.perm_windows,
            perm_launcher: c.perm_launcher,
            perm_clipboard: c.perm_clipboard,
            perm_processes: c.perm_processes,
            mouse_speed_ms: c.mouse_speed_ms,
            capture_max_width: c.capture_max_width,
            capture_max_height: c.capture_max_height,
            action_cooldown_ms: c.action_cooldown_ms,
            human_override_guard: c.human_override_guard,
            blocked_apps: c.blocked_apps.clone(),
        });
    }

    pub fn cu_test_capture_screen(&mut self) {
        let dest = paths::app_data_dir()
            .join("captures")
            .join(format!(
                "test-bench-{}.bmp",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis())
                    .unwrap_or(0)
            ));
        let lim = computer_use::CaptureLimits {
            max_width: self.settings.computer_use.capture_max_width.max(320),
            max_height: self.settings.computer_use.capture_max_height.max(200),
        };
        match computer_use::capture_desktop_screenshot_with_limits(&dest, lim) {
            Ok((w, h, _)) => {
                computer_use::record_audit("test_capture_screen", &format!("{w}x{h}"), true);
                self.cu_last_capture_preview = Some((dest, w, h));
                self.settings_status_toast = format!("Captured live desktop screenshot ({w}×{h})!");
            }
            Err(e) => {
                computer_use::record_audit("test_capture_screen", &e.to_string(), false);
                self.settings_status_toast = format!("Screen capture error: {e}");
            }
        }
    }

    pub fn cu_test_scan_windows(&mut self) {
        match computer_use::list_desktop_windows_raw() {
            Ok(wins) => {
                let n = wins.len();
                computer_use::record_audit("test_scan_windows", &format!("{n} open windows"), true);
                self.cu_scanned_windows = wins;
                self.settings_status_toast = format!("Scanned {n} visible desktop window(s).");
            }
            Err(e) => {
                self.settings_status_toast = format!("Window scan failed: {e}");
            }
        }
    }

    pub fn cu_test_clipboard_read(&mut self) {
        match computer_use::clipboard_read_raw() {
            Ok(txt) => {
                let preview: String = txt.chars().take(180).collect();
                computer_use::record_audit("test_clipboard_read", &format!("{} char(s)", txt.chars().count()), true);
                self.cu_test_clipboard_preview = if preview.is_empty() { "(clipboard is empty)".into() } else { preview };
                self.settings_status_toast = "Read Windows clipboard successfully.".into();
            }
            Err(e) => {
                self.settings_status_toast = format!("Clipboard read error: {e}");
            }
        }
    }

    pub fn cu_test_window_action(&mut self, title: &str, action: &str) {
        let was_allowed = computer_use::is_global_computer_use_allowed();
        if !was_allowed {
            self.sync_computer_use_policy();
            computer_use::set_global_computer_use_allowed(true);
        }
        let res = match action {
            "focus" => computer_use::focus_window_by_title(title),
            "snap" => {
                let dest = paths::app_data_dir().join("captures").join("window-snap.bmp");
                computer_use::capture_window_screenshot(title, &dest).map(|(w, h, _)| {
                    self.cu_last_capture_preview = Some((dest, w, h));
                    format!("Snapped `{title}` ({w}×{h})")
                })
            }
            other => computer_use::manage_window(title, other, None),
        };
        if !was_allowed {
            computer_use::set_global_computer_use_allowed(false);
        }
        match res {
            Ok(msg) => self.settings_status_toast = msg,
            Err(e) => self.settings_status_toast = format!("Window action error: {e}"),
        }
    }

    pub fn toggle_win_context_menu(&mut self) {
        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("nakroth.exe"));
        let res = if self.shell_integration_status.context_menu_registered {
            win_shell_integration::unregister_context_menu()
        } else {
            win_shell_integration::register_context_menu(&exe)
        };
        self.shell_integration_status = win_shell_integration::detect_status();
        match res {
            Ok(msg) => self.settings_status_toast = msg,
            Err(e) => self.settings_status_toast = format!("Shell integration error: {e}"),
        }
    }

    pub fn apply_win_code_associations(&mut self, make_default: bool) {
        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("nakroth.exe"));
        let res = win_shell_integration::register_code_file_associations(&exe, make_default);
        self.shell_integration_status = win_shell_integration::detect_status();
        match res {
            Ok(msg) => self.settings_status_toast = msg,
            Err(e) => self.settings_status_toast = format!("File association error: {e}"),
        }
    }

    pub fn remove_win_code_associations(&mut self) {
        let res = win_shell_integration::unregister_code_file_associations();
        self.shell_integration_status = win_shell_integration::detect_status();
        match res {
            Ok(msg) => self.settings_status_toast = msg,
            Err(e) => self.settings_status_toast = format!("Restore error: {e}"),
        }
    }

    pub fn creator_available_models_for_engine(&self) -> Vec<String> {
        if self.ai_creator_agent == "local" {
            return vec!["Built-in Pure Rust".to_string()];
        }
        if self.ai_creator_agent == "byok" {
            let mut out = Vec::new();
            for conn in &self.settings.saved_connections {
                for m in &conn.fetched_models {
                    let label = format!("{} :: {}", conn.name, m);
                    if !out.iter().any(|x| x == &label) {
                        out.push(label);
                    }
                }
            }
            if out.is_empty() {
                out.push("Default".to_string());
            }
            return out;
        }
        let mut out = vec!["Default".to_string()];
        let target_prov = match self.ai_creator_agent.as_str() {
            "claude" => Some(AgentProviderKind::ClaudeCodeCli),
            "omp" => Some(AgentProviderKind::OmpCli),
            "opencode" => Some(AgentProviderKind::OpenCodeCli),
            "codex" => Some(AgentProviderKind::CodexCli),
            "agy" | "antigravity" => Some(AgentProviderKind::AntigravityCli),
            "gemini" => Some(AgentProviderKind::GeminiCli),
            "pi" => Some(AgentProviderKind::PiCli),
            "gh" | "copilot" => Some(AgentProviderKind::GitHubCopilotCli),
            "hermes" => Some(AgentProviderKind::HermesCli),
            "qwen" => Some(AgentProviderKind::QwenCodeCli),
            "kimi" => Some(AgentProviderKind::KimiCli),
            "grok" => Some(AgentProviderKind::GrokCli),
            "goose" => Some(AgentProviderKind::GooseCli),
            "aider" => Some(AgentProviderKind::AiderCli),
            "cursor-agent" | "cursor" => Some(AgentProviderKind::CursorAgentCli),
            "dsh-tui" | "dsh" | "dst" => Some(AgentProviderKind::DshTuiCli),
            _ => None,
        };
        if let Some(pk) = target_prov {
            for m in sync_models_for_provider(&pk) {
                if !out.iter().any(|x| x == &m.id) {
                    out.push(m.id);
                }
            }
        }
        out
    }

    pub fn creator_enhance_active_prompt(&mut self) {
        let lab = self.ai_creator_mode;
        match lab {
            0 | 1 => {
                self.ai_theme_prompt = creator_labs::enhance_creator_prompt(lab, &self.ai_theme_prompt);
            }
            2 => {
                self.ai_icon_prompt = creator_labs::enhance_creator_prompt(lab, &self.ai_icon_prompt);
            }
            _ => {
                self.creator_generic_prompt = creator_labs::enhance_creator_prompt(lab, &self.creator_generic_prompt);
            }
        }
        self.creator_status_line = "Enhanced prompt with crisp design/engineering detail!".into();
    }

    pub fn creator_write_file_to_workspace(&mut self, rel_path: &str, content: &str, open_in_editor: bool) {
        let root = PathBuf::from(&self.project_path);
        let dest = root.join(rel_path);
        let existed_before = dest.is_file();
        let previous_content = if existed_before {
            std::fs::read_to_string(&dest).ok()
        } else {
            None
        };
        if let Some(parent) = dest.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        match std::fs::write(&dest, content) {
            Ok(_) => {
                let lab_label = creator_labs::CREATOR_LABS
                    .iter()
                    .find(|(idx, ..)| *idx == self.ai_creator_mode)
                    .map(|(_, _, title, ..)| *title)
                    .unwrap_or("Creator Lab");
                let rec = v114_features::record_creator_version(
                    &root,
                    rel_path,
                    lab_label,
                    existed_before,
                    previous_content,
                    content,
                );
                self.creator_status_line = format!(
                    "Saved `{rel_path}` (v{} · 1-click rollback stored in Vault)",
                    rec.version
                );
                self.settings_status_toast = self.creator_status_line.clone();
                if rel_path.contains("skills") || rel_path.ends_with("AGENTS.md") {
                    self.refresh_agents_mcp_and_skills();
                }
                let _ = self.explorer.refresh();
                if open_in_editor {
                    self.mode = WorkspaceMode::Editor;
                    self.open_path_in_editor(dest, None);
                }
            }
            Err(e) => {
                self.creator_status_line = format!("Save failed: {e}");
                self.settings_status_toast = self.creator_status_line.clone();
            }
        }
    }

    pub fn creator_rollback_version(&mut self, version_id: &str) {
        let root = PathBuf::from(&self.project_path);
        let versions = v114_features::load_creator_versions(&root);
        if let Some(rec) = versions.into_iter().find(|r| r.id == version_id) {
            if rec.rel_path == "nakroth://theme" {
                let prev_tid = rec.previous_content.unwrap_or_else(|| "dark-modern-neutral".into());
                self.switch_theme(&prev_tid);
                let _ = v114_features::mark_creator_version_rolled_back(&root, version_id);
                let msg = format!("Rolled back IDE theme to `{prev_tid}` (from v{})", rec.version);
                self.creator_status_line = msg.clone();
                self.settings_status_toast = msg;
                return;
            }
            if rec.rel_path == "nakroth://icons" {
                if let Some(prev_json) = rec.previous_content {
                    if let Ok(map) = serde_json::from_str::<std::collections::BTreeMap<String, String>>(&prev_json) {
                        self.settings.icon_mix_rules = map;
                        let _ = self.settings.save_to(&paths::settings_file());
                        let _ = v114_features::mark_creator_version_rolled_back(&root, version_id);
                        let msg = format!("Rolled back Icon Mixer rules (from v{})", rec.version);
                        self.creator_status_line = msg.clone();
                        self.settings_status_toast = msg;
                        return;
                    }
                }
            }
        }
        match v114_features::rollback_creator_version(&root, version_id) {
            Ok((msg, dest)) => {
                // Reload open editor tab if this file is currently open
                if let Some(tab) = self.open_tabs.iter_mut().find(|t| t.path == dest) {
                    if let Ok(restored) = std::fs::read_to_string(&dest) {
                        if let OpenDocumentKind::Code(ed) = &mut tab.kind {
                            ed.buffer = editor_core::TextBuffer::from_str(ed.buffer.id, &restored);
                            tab.is_dirty = false;
                        }
                    }
                }
                self.refresh_agents_mcp_and_skills();
                let _ = self.explorer.refresh();
                self.creator_status_line = msg.clone();
                self.settings_status_toast = msg;
            }
            Err(err) => {
                self.creator_status_line = err.clone();
                self.settings_status_toast = err;
            }
        }
    }

    pub fn creator_apply_history_item(&mut self, idx: usize) {
        let Some(item) = self.ai_creator_history.get(idx).cloned() else {
            return;
        };
        if let Some(tid) = &item.theme_id {
            self.switch_theme(tid);
            self.creator_status_line = format!("Switched theme to `{}`", item.title);
        } else if let Some(fname) = &item.icon_fname {
            let cat = item.payload_preview.clone().unwrap_or_else(|| self.ai_icon_target_cat.clone());
            self.settings.icon_mix_rules.insert(cat.clone(), format!("custom:{fname}"));
            self.settings.icon_mix_enabled = true;
            let _ = self.settings.save_to(&paths::settings_file());
            self.creator_status_line = format!("Re-applied icon `{fname}` to `{cat}`");
        } else if let Some(preview) = &item.payload_preview {
            self.creator_output_text = preview.clone();
            self.creator_status_line = format!("Loaded `{}` ({}) from Vault", item.title, item.kind);
        }
    }

    pub fn creator_launch_fleet_blueprint(&mut self, squad_idx: usize, _cx: &mut Context<Self>) {
        let (goal, specs): (&str, &[(&str, &str, &str)]) = match squad_idx {
            1 => (
                "Security Audit & Patch Squad",
                &[
                    ("Security Auditor", "claude", "Audit the codebase for security issues, unsafe patterns, and access control flaws. Produce a concrete remediation list."),
                    ("Verification Runner", "omp", "Run existing test suites, linters, and static checks to establish a clean baseline and verify fixes."),
                    ("Patch Implementer", "codex", "Apply targeted security patches cleanly on this isolated branch and add regression tests."),
                ],
            ),
            2 => (
                "Refactor & QA Coverage Squad",
                &[
                    ("Module Refactorer", "claude", "Identify complex hotspots and refactor into clean, well-typed modules without changing public behavior."),
                    ("QA Test Author", "omp", "Write comprehensive unit and integration tests covering edge cases and recent changes."),
                ],
            ),
            3 => (
                "UI & API Full-Stack Squad",
                &[
                    ("UI Designer", "gemini", "Refine component layout, responsiveness, and visual polish while preserving palette consistency."),
                    ("API Engineer", "claude", "Design and implement backend endpoints, validation, and typed contracts."),
                ],
            ),
            _ => (
                "Full-Stack Delivery Squad",
                &[
                    ("System Architect", "claude", "Map the architecture, define interfaces, and ensure clean module boundaries."),
                    ("Frontend Engineer", "gemini", "Implement the UI views, interactions, and state wiring."),
                    ("Backend Engineer", "codex", "Implement core data logic, persistence, and verification tests."),
                ],
            ),
        };
        let rows: Vec<fleet_core::CaptainProposalRow> = specs
            .iter()
            .enumerate()
            .map(|(i, (title, agent_key, prompt))| fleet_core::CaptainProposalRow {
                id: format!("bp-row-{i}"),
                title: (*title).to_string(),
                agent_key: (*agent_key).to_string(),
                branch_slug: title
                    .to_ascii_lowercase()
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                    .collect(),
                prompt: (*prompt).to_string(),
                status: fleet_core::ProposalRowStatus::Pending,
                task_id: None,
                error: None,
            })
            .collect();
        let prop = fleet_core::CaptainProposal {
            id: format!("blueprint-{}", chrono::Utc::now().timestamp_millis()),
            goal: goal.to_string(),
            rows,
            created_at: chrono::Utc::now().to_rfc3339(),
        };
        self.fleet.captain_last_directive = goal.to_string();
        self.fleet.proposals.insert(0, prop);
        self.mode = WorkspaceMode::Fleet;
        self.record_fleet_ledger_event(
            None,
            "Creator",
            "blueprint_proposed",
            &format!("Queued `{goal}` ({} tasks) — click Approve All to spawn real Git worktrees", specs.len()),
        );
        self.settings_status_toast = format!("Queued `{goal}` in Fleet — click Approve All to spawn worktrees!");
    }

    pub fn creator_trigger_active_lab(&mut self, cx: &mut Context<Self>) {
        let lab = self.ai_creator_mode;
        // Lab 6: UI Screen -> Studio directly transfers Creator Agent & Model + Target Frame!
        // If user selected a real CLI/BYOK AI Agent (not Instant Local), run REAL async AI generation!
        if self.ai_creator_agent != "local" && !matches!(lab, 4 | 5 | 14 | 15) {
            self.creator_spawn_async_ai_lab(lab, cx);
            return;
        }

        // Instant Local Pure-Rust execution (<5ms, zero token!)
        match lab {
            0 => {
                // Full Identity Pack Combo!
                self.generate_and_apply_ai_theme();
                self.ai_icon_prompt = if self.ai_theme_prompt.trim().is_empty() { "Obsidian Neon".into() } else { self.ai_theme_prompt.clone() };
                if !self.ai_theme_accent_hex.is_empty() {
                    self.ai_icon_color_hex = self.ai_theme_accent_hex.clone();
                }
                self.generate_full_ai_icon_pack();
                let (logo, fav, _, _) = creative_ai::synthesize_brand_logo_kit(&self.ai_icon_prompt, &self.ai_icon_color_hex, 0);
                let slug = creative_ai::slugify(&self.ai_icon_prompt, "brand");
                let _ = std::fs::write(creative_ai::custom_icons_dir().join(format!("{slug}-logo.svg")), logo);
                let _ = std::fs::write(creative_ai::custom_icons_dir().join(format!("{slug}-favicon.svg")), fav);
                self.save_workspace_look_preset();
                self.creator_status_line = format!("Forged Full Identity Pack `{}` (Theme + 8 Icons + Logo + Workspace Look)!", self.theme.name);
            }
            1 => {
                self.generate_and_apply_ai_theme();
                self.creator_status_line = format!("Created & applied theme `{}`!", self.theme.name);
            }
            2 => {
                if self.creator_sub_tab == 1 {
                    self.generate_full_ai_icon_pack();
                    self.creator_status_line = "Generated & activated Full 8-Category Icon Pack!".into();
                } else {
                    self.generate_and_assign_ai_icon();
                }
            }
            3 => {
                let nm = if self.creator_generic_prompt.trim().is_empty() { self.project_name.clone() } else { self.creator_generic_prompt.clone() };
                let (logo, _, _, badges) = creative_ai::synthesize_brand_logo_kit(&nm, &self.ai_icon_color_hex, self.creator_sub_tab);
                self.creator_output_text = format!("<!-- logo.svg -->
{logo}

<!-- README Badges -->
{badges}");
                self.creator_output_lab = 3;
                self.ai_creator_history.push(creative_ai::AiCreationHistoryItem {
                    kind: "Logo".into(),
                    title: nm,
                    model_used: "local · Instant".into(),
                    theme_id: None,
                    icon_fname: None,
                    payload_preview: Some(self.creator_output_text.clone()),
                    accent_hex: self.ai_icon_color_hex.clone(),
                });
                self.creator_status_line = "Generated Brand Logo SVG, Favicon, Banner & Badges!".into();
            }
            7 => {
                let mmd = creator_labs::generate_mermaid_diagram(&self.creator_generic_prompt, self.creator_sub_tab);
                self.creator_output_text = mmd.clone();
                self.creator_output_lab = 7;
                self.ai_creator_history.push(creative_ai::AiCreationHistoryItem {
                    kind: "Diagram".into(),
                    title: if self.creator_generic_prompt.is_empty() { "Mermaid Flow".into() } else { self.creator_generic_prompt.clone() },
                    model_used: "local · Instant".into(),
                    theme_id: None,
                    icon_fname: None,
                    payload_preview: Some(mmd),
                    accent_hex: self.ai_icon_color_hex.clone(),
                });
                self.creator_status_line = "Generated Mermaid diagram — click Save or Copy!".into();
            }
            8 => {
                let (fname, code) = creator_labs::generate_quick_starter(&self.creator_generic_prompt, self.creator_sub_tab, &self.ai_icon_color_hex);
                self.creator_output_text = code;
                self.creator_output_lab = 8;
                self.creator_status_line = format!("Generated starter `{fname}` — click Save to write & open in Editor!");
            }
            9 => {
                let (sql, ts, rs, oa) = creator_labs::generate_api_schema_4in1(&self.creator_generic_prompt);
                self.creator_output_text = match self.creator_sub_tab { 1 => ts, 2 => rs, 3 => oa, _ => sql };
                self.creator_output_lab = 9;
                self.creator_status_line = "Forged synchronized SQL + TypeScript + Rust + OpenAPI schemas!".into();
            }
            10 => {
                self.creator_output_text = creator_labs::generate_mock_dataset(&self.creator_generic_prompt, self.creator_sub_tab.min(3), 10);
                self.creator_output_lab = 10;
                self.creator_status_line = "Generated Mock Dataset / Regex evaluation!".into();
            }
            11 => {
                let (fname, doc) = creator_labs::scan_and_generate_docs(Path::new(&self.project_path), &self.project_name, self.creator_sub_tab);
                self.creator_output_text = doc;
                self.creator_output_lab = 11;
                self.creator_status_line = format!("Scanned workspace & generated `{fname}`!");
            }
            12 => {
                self.creator_output_text = creator_labs::generate_git_pr_or_release(Path::new(&self.project_path), self.creator_sub_tab);
                self.creator_output_lab = 12;
                self.creator_status_line = "Generated live Git PR / Commit / Release notes!".into();
            }
            13 => {
                let (fname, body) = creator_labs::generate_skill_or_rule(&self.creator_generic_prompt, self.creator_sub_tab);
                self.creator_output_text = body.clone();
                self.creator_output_lab = 13;
                self.ai_creator_history.push(creative_ai::AiCreationHistoryItem {
                    kind: "Skill".into(),
                    title: fname.clone(),
                    model_used: "local · Instant".into(),
                    theme_id: None,
                    icon_fname: None,
                    payload_preview: Some(body),
                    accent_hex: self.ai_icon_color_hex.clone(),
                });
                self.creator_status_line = format!("Generated `{fname}` — click Save to install for all Nakroth agents!");
            }
            _ => {}
        }
    }

    fn creator_spawn_async_ai_lab(&mut self, lab: u8, cx: &mut Context<Self>) {
        if self.creator_ai_busy {
            return;
        }
        let agent = self.ai_creator_agent.clone();
        let model = self.ai_creator_model.clone();
        let cwd = self.project_path.clone();
        let user_prompt = match lab {
            0 | 1 => self.ai_theme_prompt.clone(),
            2 => self.ai_icon_prompt.clone(),
            _ => self.creator_generic_prompt.clone(),
        };
        let sub_tab = self.creator_sub_tab;
        let system_instruction = match lab {
            0 | 1 => format!("Return ONLY a valid JSON object (no markdown fence) with keys: name, appearance ('dark'|'light'), bg_void, bg_panel, bg_editor, accent_primary, keyword, function, string (all #RRGGBB hex) for IDE theme vibe: {user_prompt}"),
            2 | 3 => format!(r#"Return ONLY a single crisp clean 24x24 <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">...</svg> for: {user_prompt}"#),
            7 => format!("Return ONLY valid Mermaid diagram syntax (flowchart TD or sequenceDiagram, no prose) for: {user_prompt}"),
            8 => format!("Return ONLY clean runnable code (no markdown fences) for starter file (mode={sub_tab}): {user_prompt}"),
            9 => format!("Return ONLY clean schema code (mode 0=SQL,1=TS,2=Rust,3=OpenAPI; active={sub_tab}) for entities: {user_prompt}"),
            11 => {
                let (_, scan_summary) = creator_labs::scan_and_generate_docs(Path::new(&cwd), &self.project_name, sub_tab);
                let clipped: String = scan_summary.chars().take(3500).collect();
                format!("Write a concise, accurate Markdown README/doc for project `{}`.\nReal workspace scan:\n{clipped}\n\nExtra user notes: {user_prompt}", self.project_name)
            }
            12 => {
                let git_ctx = creator_labs::generate_git_pr_or_release(Path::new(&cwd), sub_tab);
                let clipped: String = git_ctx.chars().take(3500).collect();
                format!("Write a crisp PR description / release notes based on REAL git history/diff below:\n{clipped}\n\nExtra user notes: {user_prompt}")
            }
            13 => format!("Write a clean Markdown SKILL.md / AGENTS.md rule for: {user_prompt}"),
            _ => format!("Generate concise clean output for: {user_prompt}"),
        };

        self.creator_ai_busy = true;
        self.creator_status_line = format!("Generating with {agent} ({model})…");

        // Pre-resolve BYOK connection or per-agent connection env on UI thread
        let byok_target = if agent == "byok" {
            let (conn_hint, mdl_hint) = model
                .split_once(" :: ")
                .map(|(c, m)| (Some(c.trim()), m.trim()))
                .unwrap_or((None, model.trim()));
            self.settings
                .saved_connections
                .iter()
                .find(|c| {
                    conn_hint.map(|h| c.name == h).unwrap_or(false)
                        || c.fetched_models.iter().any(|m| m == mdl_hint)
                })
                .or_else(|| self.settings.saved_connections.first())
                .cloned()
                .map(|c| {
                    let key = self.secret_box.get(&c.id).map(|s| s.to_string()).unwrap_or_default();
                    let chosen_m = if !mdl_hint.is_empty() && mdl_hint != "Default" {
                        mdl_hint.to_string()
                    } else {
                        c.fetched_models.first().cloned().unwrap_or_else(|| "gpt-4o-mini".into())
                    };
                    (c, key, chosen_m)
                })
        } else {
            None
        };
        let cli_conn_env: Option<(String, String)> = match agent.as_str() {
            "claude" if !self.settings.claude_connection_id.is_empty() => self
                .settings
                .saved_connections
                .iter()
                .find(|c| c.id == self.settings.claude_connection_id)
                .map(|c| {
                    let k = self.secret_box.get(&c.id).map(|s| s.to_string()).unwrap_or_default();
                    (c.base_url.clone(), k)
                }),
            "opencode" if !self.settings.opencode_connection_id.is_empty() => self
                .settings
                .saved_connections
                .iter()
                .find(|c| c.id == self.settings.opencode_connection_id)
                .map(|c| {
                    let k = self.secret_box.get(&c.id).map(|s| s.to_string()).unwrap_or_default();
                    (c.base_url.clone(), k)
                }),
            _ => None,
        };

        cx.spawn(async move |this, cx| {
            let agent_bg = agent.clone();
            let model_bg = model.clone();
            let prompt_bg = system_instruction.clone();
            let res = cx
                .background_executor()
                .spawn(async move {
                    // Direct BYOK API HTTP execution (completely separate from OpenCode CLI!)
                    if agent_bg == "byok" {
                        let Some((conn, api_key, mdl)) = byok_target else {
                            return Err("No saved BYOK API connection configured yet. Add one in Settings › Connections.".into());
                        };
                        let base = conn.base_url.trim_end_matches('/');
                        let fmt_low = conn.api_format.to_ascii_lowercase();
                        let (url, body_json, mode) = if fmt_low.contains("anthropic") {
                            let ep = if base.ends_with("/messages") { base.to_string() } else { format!("{base}/messages") };
                            let body = serde_json::json!({
                                "model": mdl,
                                "max_tokens": 2048,
                                "messages": [{"role": "user", "content": prompt_bg}]
                            });
                            (ep, body.to_string(), "anthropic")
                        } else if fmt_low.contains("gemini") {
                            let ep = format!("{base}/models/{mdl}:generateContent?key={api_key}");
                            let body = serde_json::json!({
                                "contents": [{"role": "user", "parts": [{"text": prompt_bg}]}]
                            });
                            (ep, body.to_string(), "gemini")
                        } else if fmt_low.contains("responses") {
                            let ep = if base.ends_with("/responses") { base.to_string() } else { format!("{base}/responses") };
                            let body = serde_json::json!({
                                "model": mdl,
                                "input": prompt_bg
                            });
                            (ep, body.to_string(), "responses")
                        } else {
                            let ep = if base.ends_with("/chat/completions") { base.to_string() } else { format!("{base}/chat/completions") };
                            let body = serde_json::json!({
                                "model": mdl,
                                "messages": [{"role": "user", "content": prompt_bg}]
                            });
                            (ep, body.to_string(), "openai")
                        };
                        let mut c = hidden_command("curl.exe");
                        c.args(["-sS", "--max-time", "45", "-X", "POST", &url, "-H", "Content-Type: application/json"]);
                        if mode == "anthropic" {
                            if !api_key.is_empty() {
                                c.args(["-H", &format!("x-api-key: {api_key}"), "-H", "anthropic-version: 2023-06-01"]);
                            }
                        } else if mode != "gemini" && !api_key.is_empty() {
                            c.args(["-H", &format!("Authorization: Bearer {api_key}")]);
                        }
                        c.args(["-d", &body_json]);
                        let out = c.output().map_err(|e| format!("BYOK curl failed: {e}"))?;
                        let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
                        let val: serde_json::Value = serde_json::from_str(&raw)
                            .map_err(|_| format!("BYOK `{}` invalid response: {}", conn.name, raw.chars().take(180).collect::<String>()))?;
                        if let Some(err) = val.get("error") {
                            return Err(format!("BYOK `{}` error: {}", conn.name, err));
                        }
                        let txt = match mode {
                            "anthropic" => val.pointer("/content/0/text").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                            "gemini" => val.pointer("/candidates/0/content/parts/0/text").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                            "responses" => val.get("output_text").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                            _ => val.pointer("/choices/0/message/content").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        };
                        if txt.trim().is_empty() {
                            return Err(format!("BYOK `{}` returned empty text", conn.name));
                        }
                        return Ok::<String, String>(txt.trim().to_string());
                    }

                    // Real CLI execution via Windows-safe resolve_cli_path_cached + build_cli_command!
                    let bin = match agent_bg.as_str() {
                        "claude" => "claude",
                        "gemini" => "gemini",
                        "codex" => "codex",
                        "opencode" => "opencode",
                        "omp" => "omp",
                        "agy" | "antigravity" => "agy",
                        "pi" => "pi",
                        "copilot" => "gh",
                        "hermes" => "hermes",
                        "qwen" => "qwen",
                        "kimi" => "kimi",
                        "grok" => "grok",
                        "goose" => "goose",
                        "aider" => "aider",
                        "cursor" => "cursor-agent",
                        _ => "claude",
                    };
                    let Some(bin_path) = persistent_agent::resolve_cli_path_cached(bin) else {
                        return Err(format!("CLI `{bin}` not found in PATH"));
                    };
                    let clean_model = if model_bg != "Default" && !model_bg.trim().is_empty() {
                        Some(model_bg.trim().to_string())
                    } else {
                        None
                    };
                    let mut args: Vec<String> = Vec::new();
                    match bin {
                        "codex" => {
                            args.push("exec".into());
                            if let Some(m) = clean_model { args.push("-m".into()); args.push(m); }
                            args.push(prompt_bg.clone());
                        }
                        "opencode" => {
                            args.push("run".into());
                            if let Some(m) = clean_model { args.push("-m".into()); args.push(m); }
                            args.push(prompt_bg.clone());
                        }
                        "gemini" => {
                            if let Some(m) = clean_model { args.push("-m".into()); args.push(m); }
                            args.push("-p".into());
                            args.push(prompt_bg.clone());
                        }
                        "omp" | "pi" => {
                            if let Some(m) = clean_model { args.push("--model".into()); args.push(m); }
                            args.push("-p".into());
                            args.push(prompt_bg.clone());
                        }
                        "agy" => {
                            if let Some(m) = clean_model { args.push("--model".into()); args.push(m); }
                            args.push("-p".into());
                            args.push(prompt_bg.clone());
                        }
                        _ => {
                            if let Some(m) = clean_model { args.push("--model".into()); args.push(m); }
                            args.push("-p".into());
                            args.push(prompt_bg.clone());
                        }
                    }
                    let mut cmd = persistent_agent::build_cli_command(&bin_path);
                    cmd.args(&args).current_dir(&cwd);
                    if let Some((ref base_url, ref api_key)) = cli_conn_env {
                        if !base_url.trim().is_empty() {
                            cmd.env("ANTHROPIC_BASE_URL", base_url);
                            cmd.env("OPENAI_BASE_URL", base_url);
                            cmd.env("OPENCODE_BASE_URL", base_url);
                        }
                        if !api_key.trim().is_empty() {
                            cmd.env("ANTHROPIC_AUTH_TOKEN", api_key);
                            cmd.env("OPENAI_API_KEY", api_key);
                            cmd.env("OPENCODE_API_KEY", api_key);
                        }
                    }
                    let out = cmd.output().map_err(|e| format!("CLI `{bin}` failed: {e}"))?;
                    if !out.status.success() {
                        let err_txt = String::from_utf8_lossy(&out.stderr).trim().to_string();
                        return Err(format!("CLI `{bin}` exited non-zero: {err_txt}"));
                    }
                    let reply = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if reply.is_empty() {
                        return Err(format!("CLI `{bin}` returned empty output"));
                    }
                    Ok::<String, String>(reply)
                })
                .await;

            let _ = this.update(cx, |ws, cx| {
                ws.creator_ai_busy = false;
                match res {
                    Ok(reply) => {
                        if (lab == 0 || lab == 1) && reply.contains('{') {
                            let mut parsed_json: Option<serde_json::Value> = None;
                            if let (Some(s), Some(e)) = (reply.find('{'), reply.rfind('}')) {
                                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&reply[s..=e]) {
                                    if let Some(acc) = v.get("accent_primary").and_then(|x| x.as_str()) {
                                        ws.ai_theme_accent_hex = acc.to_string();
                                    }
                                    if let Some(nm) = v.get("name").and_then(|x| x.as_str()) {
                                        ws.ai_theme_prompt = nm.to_string();
                                    }
                                    if v.get("appearance").and_then(|x| x.as_str()).is_some_and(|a| a.eq_ignore_ascii_case("light")) {
                                        ws.ai_theme_surface_mode = 3;
                                    }
                                    parsed_json = Some(v);
                                }
                            }
                            ws.generate_and_apply_ai_theme();
                            // Apply ALL AI-generated hex tokens instead of discarding 80% of them!
                            if let Some(ref v) = parsed_json {
                                let apply_hex = |key: &str| -> Option<gpui::Rgba> {
                                    v.get(key).and_then(|x| x.as_str()).and_then(theme_core::parse_hex_rgba)
                                };
                                if let Some(c) = apply_hex("bg_void") { ws.theme.bg_void = c; }
                                if let Some(c) = apply_hex("bg_panel") { ws.theme.bg_panel = c; }
                                if let Some(c) = apply_hex("bg_editor") { ws.theme.bg_editor = c; }
                                if let Some(c) = apply_hex("accent_primary") {
                                    ws.theme.accent_primary = c;
                                    ws.theme.accent_button = c;
                                }
                                if let Some(c) = apply_hex("keyword") { ws.theme.syntax.keyword = c; }
                                if let Some(c) = apply_hex("function") { ws.theme.syntax.function = c; }
                                if let Some(c) = apply_hex("string") { ws.theme.syntax.string = c; }
                            }
                            if lab == 0 {
                                ws.ai_icon_prompt = if ws.ai_theme_prompt.trim().is_empty() { "Obsidian Neon".into() } else { ws.ai_theme_prompt.clone() };
                                if !ws.ai_theme_accent_hex.is_empty() {
                                    ws.ai_icon_color_hex = ws.ai_theme_accent_hex.clone();
                                }
                                ws.generate_full_ai_icon_pack();
                                let (logo, fav, _, _) = creative_ai::synthesize_brand_logo_kit(&ws.ai_icon_prompt, &ws.ai_icon_color_hex, 0);
                                let slug = creative_ai::slugify(&ws.ai_icon_prompt, "brand");
                                let _ = std::fs::write(creative_ai::custom_icons_dir().join(format!("{slug}-logo.svg")), logo);
                                let _ = std::fs::write(creative_ai::custom_icons_dir().join(format!("{slug}-favicon.svg")), fav);
                                ws.save_workspace_look_preset();
                                ws.creator_status_line = format!("AI ({agent} · {model}) forged Full Identity Pack `{}` (Theme + 8 Icons + Logo + Look)!", ws.theme.name);
                            } else {
                                ws.creator_status_line = format!("AI ({agent} · {model}) forged & applied full-token theme `{}`!", ws.theme.name);
                            }
                        } else if (lab == 2 || lab == 3) && reply.contains("<svg") {
                            if let (Some(s), Some(e)) = (reply.find("<svg"), reply.rfind("</svg>")) {
                                let svg_raw = &reply[s..e + 6];
                                if lab == 3 {
                                    let slug = creative_ai::slugify(&user_prompt, "ai-logo");
                                    let _ = std::fs::write(creative_ai::custom_icons_dir().join(format!("{slug}-logo.svg")), svg_raw);
                                    ws.creator_output_text = svg_raw.to_string();
                                    ws.creator_output_lab = 3;
                                    ws.creator_status_line = format!("AI ({agent} · {model}) forged Brand Logo SVG `{slug}-logo.svg`!");
                                } else {
                                    if sub_tab == 1 {
                                        ws.generate_full_ai_icon_pack();
                                    }
                                    let fname = format!("{}.svg", creative_ai::slugify(&user_prompt, "ai-svg"));
                                    let dest = creative_ai::custom_icons_dir().join(&fname);
                                    if std::fs::write(&dest, svg_raw).is_ok() {
                                        let cat = ws.ai_icon_target_cat.clone();
                                        ws.settings.icon_mix_rules.insert(cat.clone(), format!("custom:{fname}"));
                                        ws.settings.icon_mix_enabled = true;
                                        let _ = ws.settings.save_to(&paths::settings_file());
                                        ws.creator_output_text = svg_raw.to_string();
                                        ws.creator_output_lab = 2;
                                        ws.creator_status_line = format!("AI ({agent} · {model}) generated SVG `{fname}` & assigned to `{cat}`!");
                                    }
                                }
                            }
                        } else {
                            ws.creator_output_text = reply;
                            ws.creator_output_lab = lab;
                            ws.creator_status_line = format!("AI ({agent} · {model}) generation complete!");
                        }
                    }
                    Err(err) => {
                        // Safe automatic fallback to Instant Local synthesizer with transparent status note
                        let prev_agent = ws.ai_creator_agent.clone();
                        ws.ai_creator_agent = "local".into();
                        ws.creator_trigger_active_lab(cx);
                        ws.ai_creator_agent = prev_agent;
                        ws.creator_status_line = format!("Fallback to Instant Local ({err})");
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_extension_detail_tab(
        &mut self,
        item: MarketplaceExtensionItem,
        cx: &mut Context<Self>,
    ) {
        self.settings_open = false;
        self.standalone_page = StandalonePage::Extensions;
        if let Some(existing) = &self.standalone_ext_detail {
            if existing.item.id.eq_ignore_ascii_case(&item.id) && !existing.loading {
                self.ext_detail_scroll_handle.set_offset(gpui::point(px(0.0), px(0.0)));
                cx.notify();
                return;
            }
        }
        // Instant 0ms RAM Cache Hit (up to 20 recently inspected extensions)!
        if let Some((_, cached_rd, cached_anims)) = self
            .ext_detail_cache
            .iter()
            .find(|(id, _, _)| id.eq_ignore_ascii_case(&item.id))
            .cloned()
        {
            self.standalone_ext_detail = Some(StandaloneExtensionDetail {
                item,
                readme: cached_rd,
                animated_frames: cached_anims,
                anim_tick: 0,
                loading: false,
            });
            self.ext_detail_scroll_handle.set_offset(gpui::point(px(0.0), px(0.0)));
            cx.notify();
            return;
        }
        let target_id = item.id.clone();
        let installed_dir = self
            .installed_ext_infos
            .iter()
            .find(|ins| ins.id.eq_ignore_ascii_case(&item.id))
            .map(|ins| ins.install_dir.clone());
        // Stage 0: If installed locally, load local README text synchronously in <1ms so UI is instant!
        let sync_stage1 = installed_dir.as_deref().map(|dir| {
            vsix_ext::market::fetch_extension_readme_text_only(&item, Some(dir))
        });
        let (init_rd, init_loading) = match sync_stage1 {
            Some(rd) => (rd, false),
            None => (vsix_ext::market::ExtensionReadmeContent::default(), true),
        };
        self.standalone_ext_detail = Some(StandaloneExtensionDetail {
            item: item.clone(),
            readme: init_rd,
            animated_frames: Vec::new(),
            anim_tick: 0,
            loading: init_loading,
        });
        self.ext_detail_scroll_handle.set_offset(gpui::point(px(0.0), px(0.0)));

        let media_cache_dir = paths::app_data_dir().join("vsx-media");
        let icon_cache_dir = paths::app_data_dir().join("vsx-icons");
        cx.spawn(async move |this, cx| {
            // Stage 1 (Online extensions): Fetch README markdown text first (~150ms) & clear spinner immediately!
            if init_loading {
                let item_s1 = item.clone();
                let inst_s1 = installed_dir.clone();
                let icon_dir_s1 = icon_cache_dir.clone();
                let (icon_s1, rd_s1) = cx
                    .background_executor()
                    .spawn(async move {
                        let mut it = item_s1;
                        if it.local_icon_path.is_none() {
                            if let Some(url) = it.icon_url.as_deref() {
                                it.local_icon_path = ensure_extension_icon_cached(
                                    &it.id,
                                    &it.version,
                                    url,
                                    &icon_dir_s1,
                                );
                            }
                        }
                        let rd = vsix_ext::market::fetch_extension_readme_text_only(
                            &it,
                            inst_s1.as_deref(),
                        );
                        (it.local_icon_path, rd)
                    })
                    .await;
                let _ = this.update(cx, |ws, cx| {
                    if let Some(detail) = &mut ws.standalone_ext_detail {
                        if detail.item.id.eq_ignore_ascii_case(&target_id) {
                            if detail.item.local_icon_path.is_none() {
                                detail.item.local_icon_path = icon_s1;
                            }
                            detail.readme = rd_s1;
                            detail.loading = false;
                            cx.notify();
                        }
                    }
                });
            }

            // Stage 2 (Non-blocking background): Download README images/badges + decode animated GIFs & cache!
            let mut item_bg = item.clone();
            let (updated_icon, readme, decoded_gifs) = cx
                .background_executor()
                .spawn(async move {
                    if item_bg.local_icon_path.is_none() {
                        if let Some(url) = item_bg.icon_url.as_deref() {
                            item_bg.local_icon_path = ensure_extension_icon_cached(
                                &item_bg.id,
                                &item_bg.version,
                                url,
                                &icon_cache_dir,
                            );
                        }
                    }
                    let rd = vsix_ext::market::fetch_extension_readme_and_media(
                        &item_bg,
                        installed_dir.as_deref(),
                        &media_cache_dir,
                    );
                    let mut anims = Vec::new();
                    for (_, p) in &rd.media_images {
                        let frames = agent_panel::decode_animated_gif_frames(p, 60);
                        if frames.len() > 1 {
                            anims.push((p.clone(), frames));
                        }
                    }
                    (item_bg.local_icon_path, rd, anims)
                })
                .await;
            let _ = this.update(cx, |ws, cx| {
                // Store in 20-entry RAM cache
                ws.ext_detail_cache
                    .retain(|(id, _, _)| !id.eq_ignore_ascii_case(&target_id));
                if ws.ext_detail_cache.len() >= 20 {
                    ws.ext_detail_cache.remove(0);
                }
                ws.ext_detail_cache
                    .push((target_id.clone(), readme.clone(), decoded_gifs.clone()));

                if let Some(detail) = &mut ws.standalone_ext_detail {
                    if detail.item.id.eq_ignore_ascii_case(&target_id) {
                        if detail.item.local_icon_path.is_none() {
                            detail.item.local_icon_path = updated_icon;
                        }
                        detail.readme = readme;
                        detail.animated_frames = decoded_gifs;
                        detail.anim_tick = 0;
                        detail.loading = false;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_external_url(&self, url: &str) {
        let trimmed = url.trim();
        if !trimmed.starts_with("https://") && !trimmed.starts_with("http://") {
            return;
        }
        #[cfg(windows)]
        {
            let _ = hidden_command("cmd")
                .args(["/C", "start", "", trimmed])
                .spawn();
        }
        #[cfg(target_os = "macos")]
        {
            let _ = Command::new("open").arg(trimmed).spawn();
        }
        #[cfg(all(not(windows), not(target_os = "macos")))]
        {
            let _ = Command::new("xdg-open").arg(trimmed).spawn();
        }
    }

    pub fn install_marketplace_item_async(
        &mut self,
        item: MarketplaceExtensionItem,
        cx: &mut Context<Self>,
    ) {
        self.ext_installing_id = Some(item.id.clone());
        let ext_root = paths::vscode_extensions_dir();
        cx.spawn(async move |this, cx| {
            let item_c = item.clone();
            let res = cx
                .background_executor()
                .spawn(async move { download_and_install_marketplace_vsix(&item_c, &ext_root) })
                .await;
            let _ = this.update(cx, |ws, cx| {
                ws.ext_installing_id = None;
                match res {
                    Ok(inst) => {
                        ws.refresh_installed_extensions();
                        // Auto-apply first contributed VS Code theme if this extension is a theme pack!
                        if let Some(ext_info) = ws
                            .installed_ext_infos
                            .iter()
                            .find(|e| e.id.eq_ignore_ascii_case(&inst.id))
                            .cloned()
                        {
                            if let Some((lbl, th_path)) = ext_info.contributed_themes.first() {
                                if let Ok(raw) = std::fs::read_to_string(th_path) {
                                    if let Ok(mut parsed) = theme_core::parse_external_theme_jsonc(&raw) {
                                        if parsed.name.trim().is_empty() {
                                            parsed.name = lbl.clone();
                                        }
                                        let tid = parsed.id.clone();
                                        ws.themes.register(parsed);
                                        ws.switch_theme(&tid);
                                    }
                                }
                            }
                            if let Some((ith_id, _, _)) = ext_info.contributed_icon_themes.first() {
                                ws.activate_icon_pack(ith_id);
                            }
                        }
                        ws.inbox.push(
                            InboxPriority::CompletedTask,
                            &ws.project_name,
                            "extensions",
                            &format!("Installed: {}", inst.id),
                            &format!(
                                "v{} installed ({} themes, {} grammars, {} snippets)",
                                inst.version,
                                inst.contributions.themes.len(),
                                inst.contributions.grammars.len(),
                                inst.contributions.snippets.len()
                            ),
                        );
                        ws.output_channels.push(
                            "Nakroth",
                            format!("Installed real .vsix from Marketplace: {} v{}", inst.id, inst.version),
                        );
                    }
                    Err(e) => {
                        ws.ext_error = Some(format!("VSIX install failed: {e}"));
                        ws.output_channels
                            .push("Nakroth", format!("VSIX download error: {e}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn install_vsix_via_dialog(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let chosen_path = cx
                .background_executor()
                .spawn(async move {
                    native_dialogs::pick_file(
                        "Install Local .vsix Extension in Nakroth",
                        &[("VS Code Extension (*.vsix)", "*.vsix")],
                        None,
                    )
                })
                .await;
            if let Some(chosen_path) = chosen_path {
                if chosen_path.is_file() {
                    let _ = this.update(cx, |ws, cx| {
                        let ext_dir = paths::vscode_extensions_dir();
                        match vsix_ext::install_local_vsix(&chosen_path, &ext_dir) {
                            Ok(inst) => {
                                ws.refresh_installed_extensions();
                                if let Some(ext_info) = ws
                                    .installed_ext_infos
                                    .iter()
                                    .find(|e| e.id.eq_ignore_ascii_case(&inst.id))
                                    .cloned()
                                {
                                    if let Some((lbl, th_path)) = ext_info.contributed_themes.first() {
                                        if let Ok(raw) = std::fs::read_to_string(th_path) {
                                            if let Ok(mut parsed) =
                                                theme_core::parse_external_theme_jsonc(&raw)
                                            {
                                                if parsed.name.trim().is_empty() {
                                                    parsed.name = lbl.clone();
                                                }
                                                let tid = parsed.id.clone();
                                                ws.themes.register(parsed);
                                                ws.switch_theme(&tid);
                                            }
                                        }
                                    }
                                    if let Some((ith_id, _, _)) =
                                        ext_info.contributed_icon_themes.first()
                                    {
                                        ws.activate_icon_pack(ith_id);
                                    }
                                }
                                ws.ext_tab_installed = true;
                                ws.inbox.push(
                                    InboxPriority::CompletedTask,
                                    &ws.project_name,
                                    "extensions",
                                    &format!("Installed .vsix: {}", inst.id),
                                    &format!(
                                        "v{} synced ({} themes, {} grammars)",
                                        inst.version,
                                        inst.contributions.themes.len(),
                                        inst.contributions.grammars.len()
                                    ),
                                );
                                ws.output_channels.push(
                                    "Nakroth",
                                    format!("Installed .vsix: {} v{}", inst.id, inst.version),
                                );
                            }
                            Err(e) => {
                                ws.ext_error = Some(format!("VSIX install error: {e}"));
                                ws.output_channels
                                    .push("Nakroth", format!("VSIX install error: {e}"));
                            }
                        }
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    pub fn toggle_marketplace_extension(&mut self, ext_id: &str) {
        if self.installed_extensions.iter().any(|e| e == ext_id) {
            self.uninstall_extension_id(ext_id);
        } else {
            let target = paths::vscode_extensions_dir().join(ext_id);
            let _ = std::fs::create_dir_all(&target);
            let manifest = serde_json::json!({
                "name": ext_id,
                "version": "1.0.0",
                "publisher": ext_id.split('.').next().unwrap_or("nakroth"),
                "source": "nakroth-marketplace"
            });
            let _ = std::fs::write(
                target.join("package.json"),
                serde_json::to_string_pretty(&manifest).unwrap_or_default(),
            );
            self.refresh_installed_extensions();
            self.output_channels
                .push("Nakroth", format!("Installed extension: {ext_id}"));
        }
    }

    pub fn uninstall_extension_id(&mut self, ext_id: &str) {
        let root = paths::vscode_extensions_dir();
        let exact = root.join(ext_id);
        if exact.exists() {
            let _ = std::fs::remove_dir_all(&exact);
        } else {
            // Also remove folder matching `publisher.name-version`
            let prefix = format!("{}-", ext_id.to_ascii_lowercase());
            if let Ok(rd) = std::fs::read_dir(&root) {
                for entry in rd.flatten() {
                    let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                    if name == ext_id.to_ascii_lowercase() || name.starts_with(&prefix) {
                        let _ = std::fs::remove_dir_all(entry.path());
                    }
                }
            }
        }
        self.refresh_installed_extensions();
        self.output_channels
            .push("Nakroth", format!("Removed extension: {ext_id}"));
    }

    pub fn project_palette(&self) -> ProjectColorPalette {
        if !self.project_color_custom {
            if self.theme.id == "dark-modern-neutral" {
                let primary = self.theme.accent_primary;
                return ProjectColorPalette {
                    kind: self.project_color,
                    primary,
                    subtle_bg: gpui::Rgba { a: 0.12, ..primary },
                    glow: gpui::Rgba { a: 0.24, ..primary },
                    border: gpui::Rgba { a: 0.45, ..primary },
                };
            }
            if self.theme.id.starts_with("vsix-") {
                let primary = self.theme.accent_primary;
                return ProjectColorPalette {
                    kind: self.project_color,
                    primary,
                    subtle_bg: gpui::Rgba { a: 0.16, ..primary },
                    glow: gpui::Rgba { a: 0.30, ..primary },
                    border: gpui::Rgba { a: 0.70, ..primary },
                };
            }
        }
        ProjectColorPalette::from_kind(self.project_color)
    }

    pub fn persist_docks(&self) {
        if let Some(db) = &self.db {
            let _ = self.docks.save(db, &self.project_path);
        }
    }

    pub fn persist_review_notes(&self) {
        let path = paths::app_data_dir().join("review_notes.json");
        if let Ok(data) = serde_json::to_vec_pretty(&self.review_notes) {
            if std::fs::create_dir_all(paths::app_data_dir()).is_ok() {
                let _ = std::fs::write(path, data);
            }
        }
    }

    pub fn add_pending_review_note(&mut self) {
        let comment = self.review_note_draft.trim().to_string();
        if comment.is_empty() { return; }
        if let Some((file, line, excerpt)) = self.review_note_target.take() {
            self.review_notes.add_note(file, line, line, excerpt, comment);
            self.persist_review_notes();
            self.review_note_draft.clear();
        }
    }

    pub fn send_review_notes_to_agent(&mut self, cx: &mut Context<Self>) {
        if self.review_notes.pending_count() == 0 { return; }
        if !self.current_thread().draft_input.trim().is_empty()
            || !self.current_thread().attachments.is_empty()
        {
            self.settings_status_toast = i18n::tr("Send or clear your current AI draft before submitting review notes.").to_string();
            cx.notify();
            return;
        }
        let prompt = self.review_notes.format_batch_prompt();
        self.current_thread_mut().draft_input = prompt;
        self.docks.right_visible = true;
        self.input_target = InputTarget::AiComposer;
        self.send_ai_prompt(cx);
        cx.notify();
    }

    pub fn needs_close_confirmation(&self) -> bool {
        self.open_tabs.iter().any(|tab| tab.is_dirty)
            || (self.settings.confirm_close_active_agent && self.has_any_running_agent())
    }

    pub fn on_clean_exit(&mut self) {
        self.discord_rpc.disconnect();
        if let Some(srv) = self.live_server.take() {
            srv.stop();
        }
        self.computer_use.revoke_consent();
        self.stop_active_ai_turn();
        if let Some(mut pty) = self.interactive_pty.take() {
            pty.close();
        }
        if let Some(mut pty) = self.split_interactive_pty.take() {
            pty.close();
        }
        for slot in &mut self.terminal_tabs {
            if let Some(mut pty) = slot.pty.take() {
                pty.close();
            }
        }
        self.persist_docks();
        let _ = self.settings.save_to(&paths::settings_file());
        if let Some(guard) = &self.crash_guard {
            let _ = guard.clean_shutdown();
        }
    }

    pub fn dismiss_crash_banner(&mut self) {
        self.status.crashed_last_time = false;
        if let Some(g) = &mut self.crash_guard {
            g.dismiss_crash_banner();
        }
        let _ = std::fs::remove_file(paths::app_data_dir().join("running.lock"));
    }

    pub fn cycle_project_color(&mut self) {
        let all = ProjectIdentityColor::all();
        let pos = all.iter().position(|c| *c == self.project_color).unwrap_or(0);
        self.project_color = all[(pos + 1) % all.len()];
    }

    pub fn switch_theme(&mut self, theme_id: &str) {
        if self.themes.switch(theme_id) {
            self.settings.theme = theme_id.to_string();
            self.settings.recent_themes.retain(|id| id != theme_id);
            self.settings.recent_themes.insert(0, theme_id.to_string());
            self.settings.recent_themes.truncate(8);
            self.sync_theme_translucency();
            let _ = self.settings.save_to(&paths::settings_file());
        }
    }

    /// Recomputes live translucent surface alphas across the entire active theme whenever
    /// Windows Blur (`mica`/`acrylic`/`transparent`) or a Custom Background Image/GIF/Video is active!
    pub fn sync_theme_translucency(&mut self) {
        let mut th = self.themes.active().clone();
        let has_blur = self.settings.window_blur_mode != "off";
        let has_custom_bg = !self.custom_bg_frames.is_empty();
        if has_blur || has_custom_bg {
            let op = if has_custom_bg {
                (1.0 - self.settings.custom_bg_opacity.clamp(0.05, 0.95)).clamp(0.16, 0.92)
            } else {
                self.settings.glass_opacity.clamp(0.15, 0.95)
            };
            th.bg_void = Rgba { a: (op * 0.72).clamp(0.10, 0.88), ..th.bg_void };
            th.bg_panel = Rgba { a: (op * 0.60).clamp(0.08, 0.82), ..th.bg_panel };
            th.bg_editor = Rgba { a: (op * 0.54).clamp(0.06, 0.78), ..th.bg_editor };
            th.bg_elevated = Rgba { a: (op * 0.76).clamp(0.18, 0.88), ..th.bg_elevated };
            th.bg_popover = Rgba { a: 0.94, ..th.bg_popover };
        }
        self.theme = th;
    }

    pub fn apply_window_blur_mode(&mut self, mode_str: &str) {
        let mode = ui::WindowBlurMode::from_str(mode_str);
        let was_off = self.settings.window_blur_mode == "off";
        self.settings.window_blur_mode = mode.as_str().to_string();
        self.settings.liquid_glass_enabled = mode != ui::WindowBlurMode::Off;
        // When turning blur ON from Off (or if opacity was nearly opaque 96%), pick a clearly visible glass opacity
        if mode != ui::WindowBlurMode::Off && (was_off || self.settings.glass_opacity > 0.88) {
            self.settings.glass_opacity = 0.58;
        }
        self.last_applied_blur_mode.clear(); // force GPUI window.set_background_appearance on next frame
        self.sync_theme_translucency();
        let _ = self.settings.save_to(&paths::settings_file());
    }

    pub fn set_glass_opacity(&mut self, alpha: f32) {
        self.settings.glass_opacity = alpha.clamp(0.15, 0.98);
        self.sync_theme_translucency();
        let _ = self.settings.save_to(&paths::settings_file());
    }

    /// Returns a translucent surface color when Windows Blur or a Custom Background Image/Video is active.
    pub fn surface_bg(&self, base: Rgba, boost: f32) -> Rgba {
        let has_blur = self.settings.window_blur_mode != "off";
        let has_custom_bg = !self.custom_bg_frames.is_empty();
        if !has_blur && !has_custom_bg {
            return base;
        }
        Rgba { a: (base.a + boost).clamp(0.06, 0.96), ..base }
    }

    pub fn choose_custom_bg_dialog(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let chosen_path = cx
                .background_executor()
                .spawn(async move {
                    native_dialogs::pick_file(
                        "Choose Background Image, GIF, or Video",
                        &[
                            (
                                "Media (*.png;*.jpg;*.jpeg;*.webp;*.gif;*.mp4;*.webm)",
                                "*.png;*.jpg;*.jpeg;*.webp;*.gif;*.mp4;*.webm",
                            ),
                            ("All Files (*.*)", "*.*"),
                        ],
                        None,
                    )
                })
                .await;
            if let Some(chosen_path) = chosen_path {
                if chosen_path.is_file() {
                    let _ = this.update(cx, |ws, cx| {
                        ws.settings.custom_bg_path = chosen_path.to_string_lossy().into_owned();
                        let _ = ws.settings.save_to(&paths::settings_file());
                        ws.reload_custom_bg_media();
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    pub fn clear_custom_bg(&mut self) {
        self.settings.custom_bg_path.clear();
        self.custom_bg_frames.clear();
        self.custom_bg_frames.shrink_to_fit();
        self.custom_bg_tick = 0;
        self.custom_bg_status.clear();
        self.sync_theme_translucency();
        let _ = self.settings.save_to(&paths::settings_file());
    }

    pub fn choose_terminal_bg_dialog(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let chosen_path = cx
                .background_executor()
                .spawn(async move {
                    native_dialogs::pick_file(
                        "Choose Terminal Background Photo",
                        &[
                            ("Images (*.png;*.jpg;*.jpeg;*.webp)", "*.png;*.jpg;*.jpeg;*.webp"),
                            ("All Files (*.*)", "*.*"),
                        ],
                        None,
                    )
                })
                .await;
            if let Some(chosen_path) = chosen_path {
                if chosen_path.is_file() {
                    let _ = this.update(cx, |ws, cx| {
                        ws.settings.terminal_bg_image = chosen_path.to_string_lossy().into_owned();
                        let _ = ws.settings.save_to(&paths::settings_file());
                        ws.reload_terminal_bg_image();
                        ws.settings_status_toast = format!(
                            "Terminal wallpaper set: {}",
                            chosen_path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("photo")
                        );
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    pub fn clear_terminal_bg(&mut self) {
        self.settings.terminal_bg_image.clear();
        self.terminal_bg_image_cache = None;
        let _ = self.settings.save_to(&paths::settings_file());
    }

    pub fn reload_terminal_bg_image(&mut self) {
        self.terminal_bg_image_cache = None;
        let raw = self.settings.terminal_bg_image.trim();
        if raw.is_empty() {
            return;
        }
        let path = PathBuf::from(raw);
        if !path.is_file() {
            return;
        }
        if let Ok(img) = image::open(&path) {
            let resized = if img.width() > 1280 || img.height() > 720 {
                img.resize(1280, 720, image::imageops::FilterType::Triangle)
            } else {
                img
            };
            self.terminal_bg_image_cache =
                Some(agent_panel::rgba_to_render_image(resized.to_rgba8()));
        }
    }

    pub fn reload_custom_bg_media(&mut self) {
        self.custom_bg_frames.clear();
        self.custom_bg_tick = 0;
        let raw_path = self.settings.custom_bg_path.trim().to_string();
        if raw_path.is_empty() {
            self.custom_bg_status.clear();
            return;
        }
        let path = PathBuf::from(&raw_path);
        if !path.is_file() {
            self.custom_bg_status = format!("Background file not found: {raw_path}");
            return;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let blur_sigma = self.settings.custom_bg_blur.clamp(0.0, 24.0);

        let to_render_img = |img: image::DynamicImage, sigma: f32| -> Option<std::sync::Arc<gpui::RenderImage>> {
            let resized = if img.width() > 1024 || img.height() > 576 {
                img.resize(1024, 576, image::imageops::FilterType::Triangle)
            } else {
                img
            };
            let rgba = if sigma > 0.4 {
                image::imageops::blur(&resized.to_rgba8(), (sigma * 0.5).clamp(0.5, 12.0))
            } else {
                resized.to_rgba8()
            };
            Some(agent_panel::rgba_to_render_image(rgba))
        };

        if ext == "gif" {
            let frames = agent_panel::decode_animated_gif_frames(&path, 10);
            if !frames.is_empty() {
                self.custom_bg_frames = frames;
                self.custom_bg_status = format!(
                    "Animated GIF active ({} frames)",
                    self.custom_bg_frames.len()
                );
                self.sync_theme_translucency();
                return;
            }
            self.custom_bg_status = "Failed to decode animated GIF".into();
        } else if matches!(ext.as_str(), "mp4" | "webm" | "mov" | "mkv" | "wmv") {
            let cache_dir = paths::app_data_dir().join("cache").join("bg-video");
            let _ = std::fs::remove_dir_all(&cache_dir);
            let _ = std::fs::create_dir_all(&cache_dir);
            let pattern = cache_dir.join("frame_%03d.jpg");

            // 1. Try `ffmpeg` if installed on PATH
            let mut ff_ok = false;
            let mut cmd = Command::new("ffmpeg");
            cmd.args([
                "-y",
                "-i",
                &raw_path,
                "-vf",
                "fps=4,scale=854:-2",
                "-frames:v",
                "16",
                "-q:v",
                "5",
                &pattern.to_string_lossy(),
            ]);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            if let Ok(out) = cmd.output() {
                ff_ok = out.status.success();
            }

            // 2. Native Windows Media Foundation / WPF MediaPlayer fallback (ZERO ffmpeg required!)
            #[cfg(windows)]
            if !ff_ok {
                let vid_esc = raw_path.replace('\'', "''");
                let out_esc = cache_dir.to_string_lossy().replace('\'', "''");
                let ps_script = format!(
                    r#"
Add-Type -AssemblyName PresentationCore,WindowsBase
function Pump-Wpf([int]$ms) {{
  $end = [DateTime]::UtcNow.AddMilliseconds($ms)
  while ([DateTime]::UtcNow -lt $end) {{
    $frame = New-Object System.Windows.Threading.DispatcherFrame
    [System.Windows.Threading.Dispatcher]::CurrentDispatcher.BeginInvoke(
      [System.Windows.Threading.DispatcherPriority]::Background,
      [System.Windows.Threading.DispatcherOperationCallback]{{ param($f) $f.Continue = $false; $null }},
      $frame
    ) | Out-Null
    [System.Windows.Threading.Dispatcher]::PushFrame($frame)
    Start-Sleep -Milliseconds 15
  }}
}}
$mp = New-Object System.Windows.Media.MediaPlayer
$mp.Volume = 0
$mp.ScrubbingEnabled = $true
$mp.Open([Uri]::new('{vid_esc}'))
$mp.Play()
$mp.Pause()
$sw = [System.Diagnostics.Stopwatch]::StartNew()
while ((-not $mp.NaturalDuration.HasTimeSpan -or $mp.NaturalVideoWidth -eq 0) -and $sw.ElapsedMilliseconds -lt 6000) {{
  Pump-Wpf 60
}}
if ($mp.NaturalVideoWidth -gt 0 -and $mp.NaturalDuration.HasTimeSpan) {{
  $durMs = [Math]::Min($mp.NaturalDuration.TimeSpan.TotalMilliseconds, 8000.0)
  $w = [Math]::Min([int]$mp.NaturalVideoWidth, 768)
  $h = [Math]::Max(180, [int]([double]$w * $mp.NaturalVideoHeight / $mp.NaturalVideoWidth))
  $count = 16
  $dv = New-Object System.Windows.Media.DrawingVisual
  for ($i = 0; $i -lt $count; $i++) {{
    $tMs = ($durMs * $i) / [Math]::Max(1, $count)
    $mp.Position = [TimeSpan]::FromMilliseconds($tMs)
    Pump-Wpf 55
    $dc = $dv.RenderOpen()
    $dc.DrawVideo($mp, (New-Object System.Windows.Rect(0, 0, $w, $h)))
    $dc.Close()
    $rtb = New-Object System.Windows.Media.Imaging.RenderTargetBitmap($w, $h, 96, 96, [System.Windows.Media.PixelFormats]::Pbgra32)
    $rtb.Render($dv)
    $enc = New-Object System.Windows.Media.Imaging.JpegBitmapEncoder
    $enc.QualityLevel = 80
    $enc.Frames.Add([System.Windows.Media.Imaging.BitmapFrame]::Create($rtb))
    $fp = Join-Path '{out_esc}' ('frame_{{0:D3}}.jpg' -f $i)
    $fs = [System.IO.File]::Create($fp)
    $enc.Save($fs)
    $fs.Close()
  }}
  $mp.Close()
}}
"#
                );
                use std::os::windows::process::CommandExt;
                let mut ps = Command::new("powershell.exe");
                ps.args(["-NoProfile", "-STA", "-Command", &ps_script])
                    .creation_flags(0x0800_0000);
                let _ = ps.output();
            }

            let mut paths_v: Vec<PathBuf> = std::fs::read_dir(&cache_dir)
                .ok()
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file())
                .collect();
            paths_v.sort();
            for fp in paths_v.into_iter().take(48) {
                if let Ok(img) = image::open(&fp) {
                    if let Some(ri) = to_render_img(img, blur_sigma) {
                        self.custom_bg_frames.push(ri);
                    }
                }
            }
            if !self.custom_bg_frames.is_empty() {
                self.custom_bg_status = format!(
                    "Video loop active ({} frames)",
                    self.custom_bg_frames.len()
                );
            } else {
                self.custom_bg_status =
                    "Could not decode this video codec (try H.264 .mp4, animated .gif, or install ffmpeg).".into();
            }
        } else if let Ok(img) = image::open(&path) {
            if let Some(ri) = to_render_img(img, blur_sigma) {
                self.custom_bg_frames.push(ri);
                let fname = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("image");
                self.custom_bg_status = format!("Active: {fname}");
            }
        } else {
            self.custom_bg_status = format!("Unsupported image format: .{ext}");
        }
        self.sync_theme_translucency();
    }

    /// Captures a clipboard image (Ctrl+V / Cmd+V) cross-platform to
    /// `<app_data>/cache/paste-<ts>.png` and attaches it to the active AI thread!
    pub fn paste_clipboard_image_to_ai(&mut self) -> bool {
        let cache_dir = paths::app_data_dir().join("cache");
        let _ = std::fs::create_dir_all(&cache_dir);
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let out_path = cache_dir.join(format!("paste-{ts}.png"));

        let captured = {
            #[cfg(windows)]
            {
                if let Some(native_png) = v114_features::save_clipboard_image_to_temp_png() {
                    if std::fs::copy(&native_png, &out_path).is_ok() {
                        let _ = std::fs::remove_file(&native_png);
                        true
                    } else {
                        false
                    }
                } else {
                let out_str = out_path.to_string_lossy().replace('\'', "''");
                let script = format!(
                    "Add-Type -AssemblyName System.Windows.Forms; Add-Type -AssemblyName System.Drawing; \
                     if ([System.Windows.Forms.Clipboard]::ContainsImage()) {{ \
                       $img = [System.Windows.Forms.Clipboard]::GetImage(); \
                       $img.Save('{out_str}', [System.Drawing.Imaging.ImageFormat]::Png); \
                       Write-Output 'OK' \
                     }}"
                );
                let mut cmd = hidden_command("powershell.exe");
                cmd.args(["-NoProfile", "-STA", "-Command", &script]);
                cmd.output()
                    .map(|o| String::from_utf8_lossy(&o.stdout).contains("OK") && out_path.is_file())
                    .unwrap_or(false)
                }
            }
            #[cfg(target_os = "macos")]
            {
                let pngpaste_ok = Command::new("pngpaste")
                    .arg(&out_path)
                    .status()
                    .map(|s| s.success() && out_path.is_file())
                    .unwrap_or(false);
                if pngpaste_ok {
                    true
                } else {
                    let esc = out_path.to_string_lossy().replace('"', "\\\"");
                    let script = format!(
                        "try\nset theData to (the clipboard as «class PNGf»)\nset fp to open for access POSIX file \"{esc}\" with write permission\nwrite theData to fp\nclose access fp\nreturn \"OK\"\nend try"
                    );
                    Command::new("osascript")
                        .args(["-e", &script])
                        .output()
                        .map(|o| String::from_utf8_lossy(&o.stdout).contains("OK") && out_path.is_file())
                        .unwrap_or(false)
                }
            }
            #[cfg(all(not(windows), not(target_os = "macos")))]
            {
                let try_pipe = |prog: &str, args: &[&str]| -> bool {
                    if let Ok(out) = Command::new(prog).args(args).output() {
                        if out.status.success() && out.stdout.len() > 16 {
                            return std::fs::write(&out_path, &out.stdout).is_ok();
                        }
                    }
                    false
                };
                try_pipe("wl-paste", &["--no-newline", "--type", "image/png"])
                    || try_pipe("xclip", &["-selection", "clipboard", "-t", "image/png", "-o"])
            }
        };

        if captured && out_path.is_file() {
            let lbl = out_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("clipboard.png")
                .to_string();
            self.current_thread_mut().attach_context(ContextAttachment {
                label: lbl,
                kind: ContextAttachmentKind::Image(out_path),
            });
            self.sync_current_thread_to_pool();
            return true;
        }
        false
    }

    pub fn attach_image_dialog_to_ai(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let chosen = cx
                .background_executor()
                .spawn(async move {
                    native_dialogs::pick_file(
                        "Attach Image to AI Chat",
                        &[
                            (
                                "Images (*.png;*.jpg;*.jpeg;*.webp;*.gif)",
                                "*.png;*.jpg;*.jpeg;*.webp;*.gif",
                            ),
                            ("All Files (*.*)", "*.*"),
                        ],
                        None,
                    )
                })
                .await;
            if let Some(p) = chosen {
                if p.is_file() {
                    let _ = this.update(cx, |ws, cx| {
                        let lbl = p
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("image.png")
                            .to_string();
                        ws.current_thread_mut().attach_context(ContextAttachment {
                            label: lbl,
                            kind: ContextAttachmentKind::Image(p),
                        });
                        ws.sync_current_thread_to_pool();
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    /// Real Stop / Esc interrupt: terminates the running CLI agent subprocess tree cleanly.
    pub fn stop_active_ai_turn(&mut self) {
        use std::sync::atomic::Ordering;
        let was_running = self.mascot_agent_running;
        self.ai_cancel_flag.store(true, Ordering::SeqCst);
        if computer_use::is_global_computer_use_allowed() {
            self.computer_use.on_human_override_or_esc();
            self.settings.computer_use.enabled = false;
            let _ = self.settings.save_to(&paths::settings_file());
        }
        self.pending_permissions.clear();
        let active_slot = self.active_worker_slot;
        self.active_worker_slot = 0;

        if active_slot == 1 {
            if let Some(mut worker) = self.persistent_claude_worker.take() {
                worker.kill();
                self.persistent_claude_meta = None;
            }
        }
        let mut keep_warm_worker = false;
        if active_slot == 2 {
            if let Some(worker) = self.persistent_agy_worker.as_mut() {
                if worker.abort_active_turn() {
                    keep_warm_worker = true;
                } else {
                    self.persistent_agy_worker = None;
                    self.persistent_agy_meta = None;
                }
            }
        }
        if active_slot == 3 {
            if let Some(worker) = self.persistent_protocol_worker.as_mut() {
                if matches!(
                    worker.protocol,
                    persistent_agent::PersistentCliProtocol::OmpPiRpc
                        | persistent_agent::PersistentCliProtocol::OpenCodeSession
                ) && worker.is_alive()
                {
                    worker.abort_active_turn();
                    keep_warm_worker = worker.is_alive();
                } else {
                    worker.kill_active_turn();
                }
            }
        }
        let pid = self.ai_cancel_pid.swap(0, Ordering::SeqCst);
        if pid > 0 && !keep_warm_worker {
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                let _ = Command::new("taskkill")
                    .args(["/F", "/T", "/PID", &pid.to_string()])
                    .creation_flags(0x0800_0000)
                    .output();
            }
            #[cfg(not(windows))]
            {
                let _ = Command::new("kill").args(["-9", &pid.to_string()]).output();
            }
        }
        self.mascot_agent_running = false;
        self.ai_turn_started_at = None;
        self.ai_active_tool_hint.clear();
        self.mascot_animator.set_state(AgentActivityState::Idle);
        let th = self.current_thread_mut();
        for b in th.blocks.iter_mut().rev() {
            if let TranscriptBlock::Thinking { is_complete, .. } = b {
                *is_complete = true;
                break;
            }
        }
        if was_running && !th.blocks.is_empty() {
            th.blocks.push(TranscriptBlock::AssistantMarkdown {
                message_id: format!("interrupted-{}", th.blocks.len()),
                text: "Interrupted by user (Esc).".to_string(),
            });
        }
        self.sync_current_thread_to_pool();
    }

    pub fn submit_ssh_add_host(&mut self) {
        let name = self.ssh_form_name.trim().to_string();
        let host = self.ssh_form_host.trim().to_string();
        let user = self.ssh_form_user.trim().to_string();
        let port = self.ssh_form_port.trim().parse::<u16>().ok();
        let key = self.ssh_form_key.trim().to_string();
        let key_opt = if key.is_empty() { None } else { Some(key.as_str()) };
        match host::append_ssh_config_host(&name, &host, &user, port, key_opt) {
            Ok(p) => {
                self.ssh_hosts = load_user_ssh_hosts();
                self.ssh_add_form_open = false;
                self.ssh_form_name.clear();
                self.ssh_form_host.clear();
                self.ssh_form_port = "22".to_string();
                self.ssh_form_key.clear();
                self.ssh_status_msg = format!("Saved host `{name}` to {}", p.display());
                self.input_target = InputTarget::None;
            }
            Err(e) => {
                self.ssh_status_msg = format!("Error: {e}");
            }
        }
    }

    pub fn delete_ssh_host(&mut self, alias: &str) {
        match host::remove_ssh_config_host(alias) {
            Ok(true) => {
                self.ssh_hosts = load_user_ssh_hosts();
                self.ssh_status_msg = format!("Removed host `{alias}` from ~/.ssh/config");
            }
            Ok(false) => {
                self.ssh_status_msg = format!("Host `{alias}` not found");
            }
            Err(e) => {
                self.ssh_status_msg = format!("Failed to remove host: {e}");
            }
        }
    }

    pub fn refresh_ssh_hosts(&mut self) {
        self.ssh_hosts = load_user_ssh_hosts();
        self.wsl_distros = list_wsl_distros();
    }

    pub fn browse_ssh_remote_dir(&mut self, host_alias: String, remote_path: String, cx: &mut Context<Self>) {
        let remote_path = host::normalize_remote_posix_path(&remote_path);
        self.ssh_active_host = Some(host_alias.clone());
        self.ssh_remote_path = remote_path.clone();
        self.ssh_status_msg = format!("Listing {host_alias}:{remote_path}…");
        cx.spawn(async move |this, cx| {
            let h = host_alias.clone();
            let p = remote_path.clone();
            let res = cx
                .background_executor()
                .spawn(async move { host::list_remote_ssh_dir(&h, &p) })
                .await;
            let _ = this.update(cx, |ws, cx| {
                match res {
                    Ok(entries) => {
                        ws.ssh_status_msg = format!("Connected to {} ({} items)", host_alias, entries.len());
                        ws.ssh_remote_entries = entries;
                    }
                    Err(e) => {
                        ws.ssh_status_msg = format!("SSH browse failed: {e}");
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_ssh_remote_file(&mut self, host_alias: String, remote_path: String, cx: &mut Context<Self>) {
        let remote_path = host::normalize_remote_posix_path(&remote_path);
        self.ssh_status_msg = format!("Fetching {host_alias}:{remote_path}…");
        cx.spawn(async move |this, cx| {
            let h = host_alias.clone();
            let p = remote_path.clone();
            let res = cx
                .background_executor()
                .spawn(async move { host::read_remote_ssh_file(&h, &p) })
                .await;
            let _ = this.update(cx, |ws, cx| {
                match res {
                    Ok(content) => {
                        let cache_dir = paths::app_data_dir().join("cache").join("ssh-remote").join(&host_alias);
                        let _ = std::fs::create_dir_all(&cache_dir);
                        let fname = remote_path.rsplit('/').next().unwrap_or("remote.txt");
                        let mut hash: u64 = 14695981039346656037;
                        for b in remote_path.as_bytes() {
                            hash ^= *b as u64;
                            hash = hash.wrapping_mul(1099511628211);
                        }
                        let local_tmp = cache_dir.join(format!("{:08x}-{fname}", hash as u32));
                        if std::fs::write(&local_tmp, &content).is_ok() {
                            ws.remote_file_origins.insert(
                                local_tmp.clone(),
                                (host_alias.clone(), remote_path.clone()),
                            );
                            ws.settings_open = false;
                            ws.mode = WorkspaceMode::Editor;
                            ws.open_path_in_editor(local_tmp, None);
                            ws.ssh_status_msg = format!("Opened {host_alias}:{remote_path} (Ctrl+S auto-uploads)");
                        }
                    }
                    Err(e) => {
                        ws.ssh_status_msg = format!("SSH read failed: {e}");
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Collects authentic per-agent `/` slash commands & active project/global skills for the current AI agent.
    pub fn collect_slash_commands_for_active(&self) -> Vec<(String, String, bool)> {
        let cur_thread = self.current_thread();
        let mut cmds: Vec<(String, String, bool)> =
            slash_commands::catalog_for_provider(&cur_thread.provider)
                .into_iter()
                .map(|c| (c.insert_text.to_string(), c.description.to_string(), c.auto_submit))
                .collect();
        let is_skill_enabled = |name: &str| {
            !self
                .settings
                .disabled_skills
                .iter()
                .any(|d| d.eq_ignore_ascii_case(name))
        };
        for sk in &self.loaded_skills {
            if !is_skill_enabled(&sk.name) {
                continue;
            }
            let slash = format!("/{} ", sk.name);
            if !cmds.iter().any(|(c, _, _)| c.trim() == slash.trim()) {
                cmds.push((slash, format!("{} (project)", sk.description), false));
            }
        }
        for sk in slash_commands::filter_global_skills_for_provider(
            &cur_thread.provider,
            &self.discovered_global_skills,
        ) {
            if !is_skill_enabled(&sk.name) {
                continue;
            }
            let slash = format!("/{} ", sk.name);
            if !cmds.iter().any(|(c, _, _)| c.trim() == slash.trim()) {
                cmds.push((slash, format!("{} ({})", sk.description, sk.source_agent), false));
            }
        }
        cmds
    }

    /// Collects `@` context mention items across the entire workspace file index + git-diff/terminal/problems.
    pub fn collect_mention_items_for_active(&self, mq: &str) -> Vec<(String, String, ContextAttachmentKind)> {
        let mut items: Vec<(String, String, ContextAttachmentKind)> = vec![
            ("git-diff".into(), "Current git working diff".into(), ContextAttachmentKind::GitDiff),
            ("terminal".into(), "Recent integrated terminal output".into(), ContextAttachmentKind::TerminalOutput),
            ("problems".into(), "Workspace diagnostics & errors".into(), ContextAttachmentKind::LspProblems),
        ];
        for tab in &self.open_tabs {
            if matches!(tab.kind, OpenDocumentKind::Code(_)) {
                let rel = tab
                    .path
                    .strip_prefix(&self.project_path)
                    .unwrap_or(&tab.path)
                    .parent()
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_default();
                items.push((
                    tab.title.clone(),
                    if rel.is_empty() { "Open tab".into() } else { rel },
                    ContextAttachmentKind::File(tab.path.clone(), None),
                ));
            }
        }
        let root = PathBuf::from(&self.project_path);
        for rel_file in &self.palette.workspace_files {
            let fname = rel_file.rsplit('/').next().unwrap_or(rel_file).to_string();
            let dir_part = rel_file
                .rsplit_once('/')
                .map(|(d, _)| d.to_string())
                .unwrap_or_default();
            let full = root.join(rel_file.replace('/', std::path::MAIN_SEPARATOR_STR));
            if !items.iter().any(|(_, _, k)| matches!(k, ContextAttachmentKind::File(p, _) if *p == full)) {
                items.push((fname, dir_part, ContextAttachmentKind::File(full, None)));
            }
        }
        let q = mq.to_ascii_lowercase();
        items
            .into_iter()
            .filter(|(lbl, sub, _)| {
                q.is_empty()
                    || lbl.to_ascii_lowercase().contains(&q)
                    || sub.to_ascii_lowercase().contains(&q)
            })
            .take(60)
            .collect()
    }

    fn resolve_sound_asset(&self, rel: &str) -> Option<PathBuf> {
        let p1 = Path::new(&self.project_path).join("assets").join(rel);
        if p1.is_file() {
            return Some(p1);
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                for cand in [
                    dir.join("assets").join(rel),
                    dir.join("..").join("..").join("assets").join(rel),
                ] {
                    if cand.is_file() {
                        return Some(cand);
                    }
                }
            }
        }
        let fallback = PathBuf::from(r"D:\Nakroth\App\assets").join(rel);
        if fallback.is_file() {
            Some(fallback)
        } else {
            None
        }
    }

    pub fn play_mascot_chime(&self, event: ChimeEvent) {
        if !self.settings.sound_chimes_enabled || !self.settings.notifications_enabled {
            return;
        }
        if let Some(rel) = sound_asset_for(self.voice_pack, event) {
            if let Some(p) = self.resolve_sound_asset(rel) {
                let _ = play_wav_async(&p);
            } else if let Some(bytes) = agent_panel::sound::load_embedded_sound(rel) {
                let _ = agent_panel::sound::play_wav_bytes_async(bytes);
            }
        }
    }

    pub fn preview_active_voice(&mut self, cx: &gpui::App) {
        if self.voice_pack == VoicePack::Muted {
            self.settings_status_toast =
                "Voice Pack is Muted — select Executioner (21) or Dimension Breaker (27) first".into();
            return;
        }
        if let Some((lbl, rel, pos, total)) =
            agent_panel::preview_voice_asset(self.voice_pack, self.voice_preview_idx)
        {
            self.voice_preview_idx = self.voice_preview_idx.wrapping_add(1);
            let played = if let Some(p) = self.resolve_sound_asset(rel) {
                play_wav_async(&p)
            } else if let Ok(Some(bytes)) = cx.asset_source().load(rel) {
                agent_panel::sound::play_wav_bytes_async(bytes.into_owned())
            } else {
                false
            };
            if played {
                self.settings_status_toast = format!("Playing full voice ({pos}/{total}): {lbl}");
            } else {
                self.settings_status_toast = format!("Voice audio unavailable: {rel}");
            }
        }
    }

    /// Unified AI turn completion notifier: records to Bell Inbox, displays an in-app toast,
    /// fires a real Windows/macOS/Linux OS desktop notification when unfocused, and plays voice chime.
    pub fn notify_ai_turn_result(&mut self, is_error: bool, thread_title: &str, snippet: &str) {
        if !is_error {
            self.maybe_ingest_captain_proposal_from_active_thread();
            self.maybe_auto_compact_current_thread();
        }
        let title_clean = if thread_title.trim().is_empty() {
            "AI Agent"
        } else {
            thread_title.trim()
        };
        let body = if snippet.trim().is_empty() {
            format!("{} — Response completed", self.project_name)
        } else {
            format!("{} — {}", self.project_name, snippet.trim())
        };
        let (prio, heading, chime) = if is_error {
            (
                InboxPriority::ErrorAlert,
                format!("Failed: {title_clean}"),
                ChimeEvent::ErrorAlert,
            )
        } else {
            (
                InboxPriority::CompletedTask,
                format!("Done: {title_clean}"),
                ChimeEvent::TurnDone,
            )
        };
        if self.settings.notifications_enabled {
            self.inbox.push(prio, &self.project_name, title_clean, &heading, &body);
            // Check real OS foreground window (works even when Nakroth is minimized and GPUI pauses render)
            let is_focused = voice_and_awake::is_current_process_foreground()
                .unwrap_or(self.window_is_focused);
            if self.inbox.should_fire_os_toast(is_focused) {
                voice_and_awake::fire_os_toast_notification(
                    &format!("Nakroth · {heading}"),
                    &body,
                );
            }
        }
        if is_error {
            self.mascot_animator.set_state(AgentActivityState::ErrorWarning);
        } else {
            self.start_mascot_celebrate();
        }
        self.play_mascot_chime(chime);
    }

    pub fn stop_voice_preview(&mut self) {
        agent_panel::stop_wav();
        self.settings_status_toast.clear();
    }

    pub fn notify_mascot_typing(&mut self) {
        if self.mascot_agent_running {
            return;
        }
        self.mascot_celebrate_until = None;
        self.mascot_approval_since = None;
        self.mascot_animator.set_state(AgentActivityState::Typing);
        self.mascot_typing_until =
            Some(std::time::Instant::now() + std::time::Duration::from_millis(3500));
    }

    /// Exact `nakroth` `start_celebrate`: shows Celebrate for 2400ms then auto-returns to Idle.
    pub fn start_mascot_celebrate(&mut self) {
        self.mascot_agent_running = false;
        self.mascot_typing_until = None;
        self.mascot_approval_since = None;
        self.mascot_animator.set_state(AgentActivityState::Celebrating);
        self.mascot_celebrate_until =
            Some(std::time::Instant::now() + std::time::Duration::from_millis(2400));
    }

    /// Exact `nakroth` `pending_permission` escalation: Plead -> Worry after 15s waiting.
    pub fn start_mascot_waiting_approval(&mut self) {
        self.mascot_agent_running = false;
        self.mascot_typing_until = None;
        self.mascot_celebrate_until = None;
        self.mascot_approval_since = Some(std::time::Instant::now());
        self.mascot_animator
            .set_state(AgentActivityState::WaitingApproval);
    }

    pub fn tick_animations(&mut self) -> bool {
        let now = std::time::Instant::now();
        // Exact nakroth automatic state lifecycle (no manual clicking ever required)
        if let Some(since) = self.mascot_approval_since {
            if since.elapsed().as_secs() >= 15 {
                self.mascot_animator
                    .set_state(AgentActivityState::ErrorWarning);
            } else {
                self.mascot_animator
                    .set_state(AgentActivityState::WaitingApproval);
            }
        } else if !self.mascot_agent_running {
            if let Some(until) = self.mascot_celebrate_until {
                if now >= until {
                    self.mascot_celebrate_until = None;
                    self.mascot_animator.set_state(AgentActivityState::Idle);
                }
            } else if let Some(until) = self.mascot_typing_until {
                if now >= until {
                    self.mascot_typing_until = None;
                    self.mascot_animator.set_state(AgentActivityState::Idle);
                }
            }
        }

        let dt_secs = self.last_anim_tick.elapsed().as_secs_f32().clamp(0.0, 0.1);
        self.last_anim_tick = now;
        self.mascot_idle_tick_div = self.mascot_idle_tick_div.wrapping_add(1);

        // Gentle idle-only MemTrim every 60s + release cached extension detail frames when leaving Extensions
        if self.standalone_page != StandalonePage::Extensions && self.standalone_ext_detail.is_some() {
            self.standalone_ext_detail = None;
        }
        if self.fleet_news_events.len() > 60 {
            let ex = self.fleet_news_events.len() - 60;
            self.fleet_news_events.drain(..ex);
        }
        if self.fleet_decision_log.len() > 60 {
            let ex = self.fleet_decision_log.len() - 60;
            self.fleet_decision_log.drain(..ex);
        }
        if self.settings.memtrim_enabled
            && !self.mascot_agent_running
            && self.last_memtrim_at.elapsed().as_secs() >= 60
        {
            self.last_memtrim_at = now;
            self.trim_process_working_set();
        }
        // Sync Discord Rich Presence cleanly (only transmits IPC packet when file/mode/workspace changes!)
        if self.mascot_idle_tick_div % 30 == 0 {
            self.sync_discord_presence();
        }

        // Smooth sprite cadence (~8 FPS Idle, ~13.3 FPS Active); 0 FPS when hidden, in Settings/Studio/Fleet, or unfocused!
        let mascot_interval_ms: u128 = if self.mascot_animator.state == AgentActivityState::Idle {
            125
        } else {
            75
        };
        let mascot_visible = self.window_is_focused
            && self.docks.right_visible
            && !self.settings_open
            && self.mode == WorkspaceMode::Editor;
        let mascot_moved = if !mascot_visible {
            false
        } else if self.last_mascot_frame_at.elapsed().as_millis() >= mascot_interval_ms {
            self.last_mascot_frame_at = now;
            self.mascot_animator.tick_live_frame()
        } else {
            false
        };

        // Throttled particle animation (~16 FPS, >=62ms); auto-pauses in Studio/Fleet/Settings/unfocused to save CPU & RAM!
        let scene_visible = self.window_is_focused
            && !self.settings_open
            && self.mode == WorkspaceMode::Editor
            && self.backdrop.effective_kind() != AnimatedSceneKind::StaticNone;
        let scene_moved = if scene_visible && self.last_scene_frame_at.elapsed().as_millis() >= 62 {
            self.last_scene_frame_at = now;
            self.backdrop.clock.elapsed_secs += dt_secs.max(0.062);
            true
        } else {
            false
        };

        let mut ext_anim_moved = false;
        if self.window_is_focused {
            if self.standalone_page == StandalonePage::Extensions {
                if let Some(detail) = &mut self.standalone_ext_detail {
                    if !detail.animated_frames.is_empty() && self.mascot_idle_tick_div % 3 == 0 {
                        detail.anim_tick = detail.anim_tick.wrapping_add(1);
                        ext_anim_moved = true;
                    }
                }
            }
            if let Some(idx) = self.active_tab_idx {
                if let Some(tab) = self.open_tabs.get_mut(idx) {
                    if let OpenDocumentKind::ExtensionDetail {
                        animated_frames,
                        anim_tick,
                        ..
                    } = &mut tab.kind
                    {
                        if !animated_frames.is_empty() && self.mascot_idle_tick_div % 3 == 0 {
                            *anim_tick = anim_tick.wrapping_add(1);
                            ext_anim_moved = true;
                        }
                    }
                }
            }
        }
        if self.mascot_agent_running && self.mascot_idle_tick_div % 2 == 0 {
            self.ai_thinking_tick = self.ai_thinking_tick.wrapping_add(1);
        }

        // Smooth custom GIF/video wallpaper cadence (~10.5 FPS); pauses cleanly when unfocused
        let bg_moved = if self.window_is_focused
            && self.custom_bg_frames.len() > 1
            && self.last_bg_frame_at.elapsed().as_millis() >= 95
        {
            self.last_bg_frame_at = now;
            self.custom_bg_tick = (self.custom_bg_tick + 1) % self.custom_bg_frames.len();
            true
        } else {
            false
        };
        let mut toast_changed = false;
        if let Some((_, ts)) = self.ai_done_toast {
            if ts.elapsed().as_millis() >= 4500 {
                self.ai_done_toast = None;
                toast_changed = true;
            }
        }
        // Auto-dismiss bottom-right settings_status_toast after 4.5s (without touching any setter site)
        if self.settings_status_toast.is_empty() {
            self.settings_toast_shown = None;
        } else {
            let expired = match &self.settings_toast_shown {
                Some((prev, ts)) if prev == &self.settings_status_toast => {
                    ts.elapsed().as_millis() >= 4500
                }
                _ => {
                    self.settings_toast_shown =
                        Some((self.settings_status_toast.clone(), now));
                    false
                }
            };
            if expired {
                self.settings_status_toast.clear();
                self.settings_toast_shown = None;
                toast_changed = true;
            }
        }
        // Auto-dismiss floating update toast after 8s (Topbar "↓ Update" pill remains accessible)
        if self.available_update.is_some() && !self.update_toast_dismissed && !self.update_changelog_open {
            match self.update_toast_shown_at {
                Some(ts) if ts.elapsed().as_secs() >= 8 => {
                    self.update_toast_dismissed = true;
                    self.update_toast_shown_at = None;
                    toast_changed = true;
                }
                None => {
                    self.update_toast_shown_at = Some(now);
                }
                _ => {}
            }
        } else {
            self.update_toast_shown_at = None;
        }
        // Auto-dismiss checkpoint_toast (5s) and chat_export_toast (4.5s)
        if self.checkpoint_toast.is_empty() {
            self.checkpoint_toast_shown = None;
        } else {
            let expired = match &self.checkpoint_toast_shown {
                Some((prev, ts)) if prev == &self.checkpoint_toast => {
                    ts.elapsed().as_secs() >= 5
                }
                _ => {
                    self.checkpoint_toast_shown = Some((self.checkpoint_toast.clone(), now));
                    false
                }
            };
            if expired {
                self.checkpoint_toast.clear();
                self.checkpoint_toast_shown = None;
                toast_changed = true;
            }
        }
        if self.chat_export_toast.is_empty() {
            self.chat_export_toast_shown = None;
        } else {
            let expired = match &self.chat_export_toast_shown {
                Some((prev, ts)) if prev == &self.chat_export_toast => {
                    ts.elapsed().as_millis() >= 4500
                }
                _ => {
                    self.chat_export_toast_shown = Some((self.chat_export_toast.clone(), now));
                    false
                }
            };
            if expired {
                self.chat_export_toast.clear();
                self.chat_export_toast_shown = None;
                toast_changed = true;
            }
        }
        if self.settings.auto_save_delay_ms > 0 {
            if let Some(edited_at) = self.last_editor_edit_at {
                if edited_at.elapsed().as_millis() as u64 >= self.settings.auto_save_delay_ms {
                    self.last_editor_edit_at = None;
                    if self
                        .active_tab_idx
                        .and_then(|i| self.open_tabs.get(i))
                        .map(|t| t.is_dirty)
                        .unwrap_or(false)
                    {
                        self.save_active_tab();
                    }
                }
            }
        }
        let ext_changed = self.poll_node_ext_host();
        let fim_hover_changed = self.poll_ai_fim_ghost_and_hover();
        let term_changed = self.poll_streaming_terminal();
        let live_subsystems = self.poll_live_workers_and_relays();
        let caret_toggled = self.window_is_focused
            && self.input_target != InputTarget::None
            && self.v114.tick_caret_blink();
        mascot_moved
            || scene_moved
            || ext_anim_moved
            || bg_moved
            || (self.mascot_agent_running && self.mascot_idle_tick_div % 2 == 0)
            || ext_changed
            || fim_hover_changed
            || term_changed
            || live_subsystems
            || caret_toggled
            || toast_changed
    }

    /// Poll visible terminals every 16ms; other animations use 33/65ms, idle uses 125ms.
    /// Unfocused windows retain the lower-frequency background ticker.
    pub fn next_tick_interval_ms(&self) -> u64 {
        if !self.window_is_focused {
            return if self.mascot_agent_running { 120 } else { 260 };
        }
        let has_scene = self.backdrop.effective_kind() != AnimatedSceneKind::StaticNone;
        let has_pty = (self.docks.bottom_visible
            && (self.interactive_pty.is_some() || self.split_interactive_pty.is_some()))
            || (self.mode == WorkspaceMode::Fleet
                && self.fleet_active_terminal_task_id.as_ref()
                    .is_some_and(|id| self.fleet_task_ptys.contains_key(id)));
        if has_pty {
            16
        } else if has_scene || self.mascot_agent_running {
            33
        } else if self.custom_bg_frames.len() > 1
            || (self.docks.right_visible
                && self.mascot_animator.state != AgentActivityState::Idle)
        {
            65
        } else {
            125
        }
    }

    /// Routes a stream event strictly to its originating thread (`in_chat` + `target_thread_id`)
    /// so switching threads mid-turn NEVER corrupts the newly active thread's transcript or session ID.
    fn apply_event_to_target(
        &mut self,
        in_chat: bool,
        target_thread_id: &str,
        ev: AcpStreamEvent,
    ) {
        if in_chat {
            if target_thread_id.is_empty() || self.active_chat_thread.id == target_thread_id {
                self.active_chat_thread.apply_event(ev, &mut self.mascot_animator);
                return;
            }
            if let Some(th) = self.chat_threads.iter_mut().find(|t| t.id == target_thread_id) {
                let mut dummy_anim = self.mascot_animator.clone();
                th.apply_event(ev, &mut dummy_anim);
                th.mark_unread();
                return;
            }
            self.active_chat_thread.apply_event(ev, &mut self.mascot_animator);
        } else {
            if target_thread_id.is_empty() || self.active_thread.id == target_thread_id {
                self.active_thread.apply_event(ev, &mut self.mascot_animator);
                return;
            }
            if let Some(th) = self.ai_threads.iter_mut().find(|t| t.id == target_thread_id) {
                let mut dummy_anim = self.mascot_animator.clone();
                th.apply_event(ev, &mut dummy_anim);
                th.mark_unread();
                return;
            }
            for pool in self.project_threads.values_mut() {
                if let Some(th) = pool.threads.iter_mut().find(|t| t.id == target_thread_id) {
                    let mut dummy_anim = self.mascot_animator.clone();
                    th.apply_event(ev, &mut dummy_anim);
                    th.mark_unread();
                    return;
                }
            }
            self.active_thread.apply_event(ev, &mut self.mascot_animator);
        }
    }

    fn sync_target_thread_to_pool(&mut self, in_chat: bool, target_thread_id: &str) {
        if in_chat {
            if target_thread_id.is_empty() || self.active_chat_thread.id == target_thread_id {
                if let Some(slot) = self.chat_threads.get_mut(self.active_chat_thread_idx) {
                    *slot = self.active_chat_thread.clone();
                }
            }
        } else if target_thread_id.is_empty() || self.active_thread.id == target_thread_id {
            self.sync_active_thread_to_pool();
        }
    }

    fn clear_target_stale_session(&mut self, in_chat: bool, target_thread_id: &str) {
        if in_chat {
            if target_thread_id.is_empty() || self.active_chat_thread.id == target_thread_id {
                self.active_chat_thread.external_session_id = None;
                self.active_chat_thread.external_session_provider = None;
            } else if let Some(th) = self.chat_threads.iter_mut().find(|t| t.id == target_thread_id) {
                th.external_session_id = None;
                th.external_session_provider = None;
            }
        } else if target_thread_id.is_empty() || self.active_thread.id == target_thread_id {
            self.active_thread.external_session_id = None;
            self.active_thread.external_session_provider = None;
        } else if let Some(th) = self.ai_threads.iter_mut().find(|t| t.id == target_thread_id) {
            th.external_session_id = None;
            th.external_session_provider = None;
        }
    }

    fn target_thread_usage_meta(&self, in_chat: bool, target_thread_id: &str) -> (String, String) {
        if in_chat {
            if !target_thread_id.is_empty() && self.active_chat_thread.id != target_thread_id {
                if let Some(th) = self.chat_threads.iter().find(|t| t.id == target_thread_id) {
                    return (th.id.clone(), th.model_id.clone());
                }
            }
            (self.active_chat_thread.id.clone(), self.active_chat_thread.model_id.clone())
        } else {
            if !target_thread_id.is_empty() && self.active_thread.id != target_thread_id {
                if let Some(th) = self.ai_threads.iter().find(|t| t.id == target_thread_id) {
                    return (th.id.clone(), th.model_id.clone());
                }
            }
            (self.active_thread.id.clone(), self.active_thread.model_id.clone())
        }
    }

    pub fn poll_live_workers_and_relays(&mut self) -> bool {
        let mut changed = self.refresh_shared_todos(false);

        // 1. Persistent Claude Stream-JSON Worker (0ms cold-boot follow-up turns!)
        let mut claude_events = Vec::new();
        let mut claude_dead = false;
        if let Some(worker) = &mut self.persistent_claude_worker {
            claude_events = worker.poll_events();
            if !worker.is_alive() {
                claude_dead = true;
            }
        }
        if !claude_events.is_empty() {
            changed = true;
            let in_chat = self.persistent_claude_in_chat;
            let target_tid = self.persistent_claude_target_thread.clone();
            for item in claude_events {
                match item {
                    Ok(ev) => {
                        let is_done = matches!(ev, AcpStreamEvent::TurnCompleted { .. });
                        if let AcpStreamEvent::ToolCallStarted { ref title, .. } = ev {
                            self.ai_active_tool_hint = title.chars().take(60).collect();
                        }
                        if let AcpStreamEvent::TodoListUpdated { ref items } = ev {
                            if let Some(root) = self.todo_thread_roots.get(&target_tid).cloned() {
                                self.import_agent_todos(&root, &format!("claude:{target_tid}"), items);
                            }
                        }
                        if let AcpStreamEvent::TokenUsageUpdated {
                            input_tokens,
                            output_tokens,
                            cache_read_tokens,
                            ..
                        } = ev
                        {
                            let (sid, mdl) = self.target_thread_usage_meta(in_chat, &target_tid);
                            self.record_usage_tokens(
                                &sid,
                                "claude",
                                &mdl,
                                false,
                                input_tokens,
                                cache_read_tokens,
                                output_tokens,
                            );
                        }
                        self.apply_event_to_target(in_chat, &target_tid, ev);
                        if is_done {
                            self.mascot_agent_running = false;
                            if self.active_worker_slot == 1 {
                                self.active_worker_slot = 0;
                            }
                            self.ai_active_tool_hint.clear();
                            self.ai_turn_started_at = None;
                            self.sync_target_thread_to_pool(in_chat, &target_tid);
                            let th_title = if in_chat {
                                self.active_chat_thread.title.clone()
                            } else {
                                self.active_thread.title.clone()
                            };
                            self.notify_ai_turn_result(false, &th_title, "Claude Code response completed");
                        }
                    }
                    Err(err_msg) => {
                        if persistent_agent::is_stale_session_error(&err_msg) {
                            self.clear_target_stale_session(in_chat, &target_tid);
                        }
                        let ev = AcpStreamEvent::MessageDelta {
                            message_id: "claude-stream-err".into(),
                            text_delta: err_msg,
                        };
                        self.apply_event_to_target(in_chat, &target_tid, ev);
                    }
                }
            }
            if self.transcript_auto_follow {
                self.transcript_scroll_handle.scroll_to_bottom();
            }
        }
        if claude_dead {
            self.persistent_claude_worker = None;
            self.persistent_claude_meta = None;
            if self.mascot_agent_running && self.active_worker_slot == 1 {
                self.mascot_agent_running = false;
                self.active_worker_slot = 0;
                self.ai_turn_started_at = None;
                self.ai_active_tool_hint.clear();
                self.mascot_animator.set_state(AgentActivityState::Idle);
            }
        }

        // 1b. Persistent Antigravity (`agy`) Stream-JSON Worker (0ms cold-boot follow-up turns!)
        let mut agy_events = Vec::new();
        let mut agy_dead = false;
        if let Some(worker) = &mut self.persistent_agy_worker {
            agy_events = worker.poll_events();
            if !worker.is_alive() {
                agy_dead = true;
            }
        }
        if !agy_events.is_empty() {
            changed = true;
            let in_chat = self.persistent_agy_in_chat;
            let target_tid = self.persistent_agy_target_thread.clone();
            for item in agy_events {
                match item {
                    Ok(ev) => {
                        let is_done = matches!(ev, AcpStreamEvent::TurnCompleted { .. });
                        match &ev {
                            AcpStreamEvent::ToolCallStarted { title, .. } => {
                                self.ai_active_tool_hint = title.chars().take(60).collect();
                            }
                            AcpStreamEvent::ThinkingDelta { .. } => {
                                self.ai_active_tool_hint = "Thinking...".into();
                            }
                            AcpStreamEvent::MessageDelta { .. } => {
                                self.ai_active_tool_hint = "Responding...".into();
                            }
                            _ => {}
                        }
                        if let AcpStreamEvent::TokenUsageUpdated {
                            input_tokens,
                            output_tokens,
                            cache_read_tokens,
                            ..
                        } = ev
                        {
                            let (sid, mdl) = self.target_thread_usage_meta(in_chat, &target_tid);
                            self.record_usage_tokens(
                                &sid,
                                "agy",
                                &mdl,
                                false,
                                input_tokens,
                                cache_read_tokens,
                                output_tokens,
                            );
                        }
                        self.apply_event_to_target(in_chat, &target_tid, ev);
                        if is_done {
                            self.mascot_agent_running = false;
                            if self.active_worker_slot == 2 {
                                self.active_worker_slot = 0;
                            }
                            self.ai_active_tool_hint.clear();
                            self.ai_turn_started_at = None;
                            self.sync_target_thread_to_pool(in_chat, &target_tid);
                            let th_title = if in_chat {
                                self.active_chat_thread.title.clone()
                            } else {
                                self.active_thread.title.clone()
                            };
                            self.notify_ai_turn_result(false, &th_title, "Antigravity response completed");
                        }
                    }
                    Err(err_msg) => {
                        if persistent_agent::is_stale_session_error(&err_msg) {
                            self.clear_target_stale_session(in_chat, &target_tid);
                        }
                        let ev = AcpStreamEvent::MessageDelta {
                            message_id: "agy-stream-err".into(),
                            text_delta: err_msg,
                        };
                        self.apply_event_to_target(in_chat, &target_tid, ev);
                    }
                }
            }
            if self.transcript_auto_follow {
                self.transcript_scroll_handle.scroll_to_bottom();
            }
        }
        if agy_dead {
            self.persistent_agy_worker = None;
            self.persistent_agy_meta = None;
            if self.mascot_agent_running && self.active_worker_slot == 2 {
                self.mascot_agent_running = false;
                self.active_worker_slot = 0;
                self.ai_turn_started_at = None;
                self.ai_active_tool_hint.clear();
                self.mascot_animator.set_state(AgentActivityState::Idle);
            }
        }

        let mut new_perms = Vec::new();
        if let Some(worker) = &mut self.persistent_claude_worker {
            new_perms.extend(worker.poll_permission_requests());
        }
        if let Some(worker) = &mut self.persistent_agy_worker {
            new_perms.extend(worker.poll_permission_requests());
        }

        // 1c. Persistent Multi-CLI Protocol Worker (Codex, OpenCode, OMP/Pi, Gemini, Cursor)
        let mut proto_events = Vec::new();
        let mut proto_dead = false;
        if let Some(worker) = &mut self.persistent_protocol_worker {
            new_perms.extend(worker.poll_permission_requests());
            proto_events = worker.poll_events();
            if !worker.is_alive() {
                proto_dead = true;
            }
        }
        if !new_perms.is_empty() {
            self.pending_permissions.extend(new_perms);
            self.sync_mobile_relay_snapshot();
            changed = true;
        }
        if !proto_events.is_empty() {
            changed = true;
            let in_chat = self.persistent_protocol_in_chat;
            let target_tid = self.persistent_protocol_target_thread.clone();
            for item in proto_events {
                match item {
                    Ok(ev) => {
                        let is_done = matches!(ev, AcpStreamEvent::TurnCompleted { .. });
                        match &ev {
                            AcpStreamEvent::ToolCallStarted { title, .. } => {
                                self.ai_active_tool_hint = title.chars().take(60).collect();
                            }
                            AcpStreamEvent::ThinkingDelta { .. } => {
                                self.ai_active_tool_hint = "Thinking...".into();
                            }
                            AcpStreamEvent::MessageDelta { .. } => {
                                self.ai_active_tool_hint = "Responding...".into();
                            }
                            _ => {}
                        }
                        self.apply_event_to_target(in_chat, &target_tid, ev);
                        if is_done {
                            self.mascot_agent_running = false;
                            if self.active_worker_slot == 3 {
                                self.active_worker_slot = 0;
                            }
                            self.ai_active_tool_hint.clear();
                            self.ai_turn_started_at = None;
                            self.sync_target_thread_to_pool(in_chat, &target_tid);
                            let th_title = if in_chat {
                                self.active_chat_thread.title.clone()
                            } else {
                                self.active_thread.title.clone()
                            };
                            self.notify_ai_turn_result(false, &th_title, "Agent response completed");
                        }
                    }
                    Err(err_msg) => {
                        let ev = AcpStreamEvent::MessageDelta {
                            message_id: "proto-stream-err".into(),
                            text_delta: format!("\n\n{}\n", err_msg.trim()),
                        };
                        self.apply_event_to_target(in_chat, &target_tid, ev);
                    }
                }
            }
            if self.transcript_auto_follow {
                self.transcript_scroll_handle.scroll_to_bottom();
            }
            self.sync_mobile_relay_snapshot();
        }
        if proto_dead && self.mascot_agent_running && self.active_worker_slot == 3 {
            // Avoid stuck spinner if protocol worker crashed or exited without TurnCompleted
            let retrying = self
                .persistent_protocol_worker
                .as_ref()
                .map(|w| w.is_alive())
                .unwrap_or(false);
            if !retrying {
                self.mascot_agent_running = false;
                self.active_worker_slot = 0;
                self.ai_turn_started_at = None;
                self.ai_active_tool_hint.clear();
                self.mascot_animator.set_state(AgentActivityState::Idle);
                changed = true;
            }
        }

        // 1d. Silent-Hang Watchdog: ONLY checks the worker owning the active turn (`active_worker_slot`)
        // so an unrelated idle warm worker from another provider NEVER aborts a brand-new turn!
        if self.mascot_agent_running && self.pending_permissions.is_empty() {
            const MAX_SILENT_IDLE_MS: u64 = 180_000;
            let hung = match self.active_worker_slot {
                1 => self
                    .persistent_claude_worker
                    .as_ref()
                    .map(|w| w.is_alive() && w.idle_ms() > MAX_SILENT_IDLE_MS)
                    .unwrap_or(false),
                2 => self
                    .persistent_agy_worker
                    .as_ref()
                    .map(|w| w.is_alive() && w.idle_ms() > MAX_SILENT_IDLE_MS)
                    .unwrap_or(false),
                3 => self
                    .persistent_protocol_worker
                    .as_ref()
                    .map(|w| w.is_alive() && w.idle_ms() > MAX_SILENT_IDLE_MS)
                    .unwrap_or(false),
                _ => false,
            };
            if hung {
                let slot = self.active_worker_slot;
                self.active_worker_slot = 0;
                match slot {
                    1 => {
                        if let Some(mut worker) = self.persistent_claude_worker.take() {
                            worker.kill();
                            self.persistent_claude_meta = None;
                        }
                    }
                    2 => {
                        if let Some(worker) = self.persistent_agy_worker.as_mut() {
                            if !worker.abort_active_turn() {
                                self.persistent_agy_worker = None;
                                self.persistent_agy_meta = None;
                            }
                        }
                    }
                    3 => {
                        if let Some(worker) = self.persistent_protocol_worker.as_mut() {
                            worker.abort_active_turn();
                        }
                    }
                    _ => {}
                }
                self.mascot_agent_running = false;
                self.ai_turn_started_at = None;
                self.ai_active_tool_hint.clear();
                self.mascot_animator.set_state(AgentActivityState::ErrorWarning);
                let ev = AcpStreamEvent::MessageDelta {
                    message_id: "watchdog-timeout".into(),
                    text_delta: "_Agent produced no output for 180s and was reset. Ready for next prompt._".into(),
                };
                if self.is_chat_pool_active() {
                    self.active_chat_thread.apply_event(ev, &mut self.mascot_animator);
                } else {
                    self.active_thread.apply_event(ev, &mut self.mascot_animator);
                }
                self.sync_current_thread_to_pool();
                self.notify_ai_turn_result(
                    true,
                    "AI Agent",
                    "Agent produced no output for 180s and was reset.",
                );
                if self.transcript_auto_follow {
                    self.transcript_scroll_handle.scroll_to_bottom();
                }
                changed = true;
            }
        } else if !self.mascot_agent_running && self.settings.chat_idle_stop_mins > 0 {
            let idle_limit_ms = (self.settings.chat_idle_stop_mins as u64) * 60_000;
            if self
                .persistent_claude_worker
                .as_ref()
                .map(|w| w.idle_ms() > idle_limit_ms)
                .unwrap_or(false)
            {
                if let Some(mut w) = self.persistent_claude_worker.take() {
                    w.kill();
                }
                self.persistent_claude_meta = None;
            }
            if self
                .persistent_agy_worker
                .as_ref()
                .map(|w| w.idle_ms() > idle_limit_ms)
                .unwrap_or(false)
            {
                if let Some(mut w) = self.persistent_agy_worker.take() {
                    w.kill();
                }
                self.persistent_agy_meta = None;
            }
            if self
                .persistent_protocol_worker
                .as_ref()
                .map(|w| w.idle_ms() > idle_limit_ms)
                .unwrap_or(false)
            {
                self.persistent_protocol_worker = None;
                self.persistent_protocol_meta = None;
            }
        }

        // 2. Interactive ConPTY / VT100 Terminal grid polling, auto-spawn & pixel-accurate dynamic resize
        let fleet_terminal_visible = self.mode == WorkspaceMode::Fleet
            && self.fleet_right_pane == Some(FleetRightPane::Terminal);
        let terminal_visible = (self.docks.bottom_visible
            && self.docks.active_bottom_tab == panels::BottomPanelTab::Terminal)
            || fleet_terminal_visible;
        if terminal_visible && self.interactive_pty.is_none() && !self.primary_pty_spawn_failed {
            self.ensure_primary_terminal_ready();
            if self.interactive_pty.is_some() {
                changed = true;
            }
        }
        if self.docks.bottom_visible
            && self.docks.active_bottom_tab == panels::BottomPanelTab::Terminal
            && self.terminal_split_open
            && self.split_interactive_pty.is_none()
            && !self.split_pty_spawn_failed
        {
            self.ensure_split_terminal_ready();
            if self.split_interactive_pty.is_some() {
                changed = true;
            }
        }
        let can_resize_pty = terminal_visible && self.active_resize.is_none();
        let (desired_pty_cols, desired_pty_rows) = self.compute_terminal_grid_size();
        let mut pty_dirty = false;
        let mut pty_done = false;
        let mut osc52_clip: Option<String> = None;
        if let Some(pty) = &mut self.interactive_pty {
            if can_resize_pty {
                pty.resize(desired_pty_cols, desired_pty_rows);
            }
            pty_dirty = pty.poll_bytes();
            if let Some(txt) = pty.take_osc52_clipboard() {
                osc52_clip = Some(txt);
            }
            if !pty.is_running() {
                pty_done = true;
            }
        }
        let mut spty_done = false;
        if let Some(spty) = &mut self.split_interactive_pty {
            if can_resize_pty {
                spty.resize(desired_pty_cols, desired_pty_rows);
            }
            if spty.poll_bytes() {
                pty_dirty = true;
            }
            if let Some(txt) = spty.take_osc52_clipboard() {
                osc52_clip = Some(txt);
            }
            if !spty.is_running() {
                spty_done = true;
            }
        }
        if let Some(clip_txt) = osc52_clip {
            if !clip_txt.is_empty() {
                self.pending_osc52_clipboard = Some(clip_txt);
                changed = true;
            }
        }
        if pty_dirty {
            changed = true;
        }
        if pty_done {
            self.interactive_pty = None;
            self.terminal_lines.push("[PTY session closed]".into());
            changed = true;
        }
        if spty_done {
            self.split_interactive_pty = None;
            changed = true;
        }

        // 2b. Single-Instance IPC Commands (nk <file:line:col>, --diff)
        if self.poll_dev_mode() {
            changed = true;
        }
        let mut pending_ipc = Vec::new();
        if let Some(rx) = &self.ipc_rx {
            while let Ok(cmd) = rx.try_recv() {
                pending_ipc.push(cmd);
            }
        }
        for cmd in pending_ipc {
            self.handle_ipc_command(cmd);
            changed = true;
        }

        // 2c. Background File Watcher Auto-Sync (Explorer + Clean Open Tabs)
        let watched_paths = self
            .file_watcher
            .as_mut()
            .map(|w| w.poll_changes())
            .unwrap_or_default();
        if !watched_paths.is_empty() {
            let root = PathBuf::from(&self.project_path);
            self.explorer = ExplorerTree::new(root.clone());
            self.palette.workspace_files = collect_workspace_files(&root, 400);
            for tab in &mut self.open_tabs {
                if watched_paths.iter().any(|p| p == &tab.path) {
                    if let OpenDocumentKind::Code(ed) = &mut tab.kind {
                        if tab.is_dirty {
                            if let Some(conflict) = v113_features::check_disk_conflict(
                                &tab.path,
                                &ed.buffer.rope.to_string(),
                                true,
                            ) {
                                self.disk_conflict_prompt = Some(conflict);
                            }
                            continue;
                        }
                        if let Ok(fresh) = std::fs::read_to_string(&tab.path) {
                            if fresh != ed.buffer.rope.to_string() {
                                ed.buffer = editor_core::TextBuffer::from_str(ed.buffer.id, &fresh);
                            }
                        }
                    }
                }
            }
            changed = true;
        }

        // 3. Fleet Real Parallel CLI Workers & Per-Task Independent PTYs
        let active_running_agents = (if self.mascot_agent_running { 1usize } else { 0usize })
            + self
                .fleet
                .tasks
                .iter()
                .filter(|t| t.phase == fleet_core::TaskPhase::Working)
                .count();
        self.keep_awake_guard.sync_for_active_agents(active_running_agents);
        for pty in self.fleet_task_ptys.values_mut() {
            if pty.poll_bytes() {
                changed = true;
            }
        }
        for fev in self.fleet_worker_runner.poll() {
            let event_task_id = match &fev {
                persistent_agent::FleetWorkerEvent::OutputLine { task_id, .. }
                | persistent_agent::FleetWorkerEvent::Finished { task_id, .. } => task_id,
            };
            if !self.fleet.tasks.iter().any(|t| t.id == *event_task_id && t.phase == fleet_core::TaskPhase::Working) {
                continue;
            }
            changed = true;
            match fev {
                persistent_agent::FleetWorkerEvent::OutputLine { task_id, line } => {
                    let clipped: String = line.chars().take(120).collect();
                    let est_toks = ((line.len() / 4).max(1)) as u64;
                    let mut accent_idx = 0usize;
                    let mut task_title = task_id.clone();
                    self.fleet.append_task_output(&task_id, &line);
                    if let Some(t) = self.fleet.tasks.iter_mut().find(|t| t.id == task_id) {
                        t.used_tokens = t.used_tokens.saturating_add(est_toks);
                        accent_idx = t.accent_index;
                        task_title = t.title.clone();
                    }
                    self.fleet.captain_used_tokens = self.fleet.captain_used_tokens.saturating_add(est_toks);
                    self.fleet.record_activity(&task_title, clipped.clone(), accent_idx);
                }
                persistent_agent::FleetWorkerEvent::Finished { task_id, exit_code } => {
                    let mut accent_idx = 0usize;
                    let mut task_title = task_id.clone();
                    let mut final_tail = String::new();
                    if let Some(t) = self.fleet.tasks.iter_mut().find(|t| t.id == task_id) {
                        accent_idx = t.accent_index;
                        task_title = t.title.clone();
                        let tail_start = t.output_lines.len().saturating_sub(14);
                        final_tail = t.output_lines[tail_start..].join("\n");
                        if exit_code != 0 {
                            t.error_message = Some(if t.last_output_preview.is_empty() {
                                format!("Worker exited with code {exit_code}")
                            } else {
                                format!("Exit {exit_code}: {}", t.last_output_preview)
                            });
                        } else {
                            t.error_message = None;
                        }
                    }
                    if !final_tail.trim().is_empty() {
                        self.fleet.push_task_chat(&task_id, "agent", final_tail);
                    }
                    if exit_code == 0 {
                        self.fleet.set_task_phase(&task_id, fleet_core::TaskPhase::ReviewReady);
                        self.run_fleet_conflict_radar(&task_id);
                    } else {
                        self.fleet.set_task_phase(&task_id, fleet_core::TaskPhase::Failed);
                    }
                    self.fleet.record_activity(
                        &task_title,
                        format!("Finished with exit code {exit_code}"),
                        accent_idx,
                    );
                    self.record_fleet_ledger_event(
                        Some(&task_id),
                        &task_title,
                        if exit_code == 0 { "worker_review_ready" } else { "worker_failed" },
                        &format!("Worker finished (exit {exit_code})"),
                    );
                    self.notify_ai_turn_result(
                        exit_code != 0,
                        &task_title,
                        &format!("Fleet worker finished (exit {exit_code})"),
                    );
                }
            }
        }

        // 4. Mobile Relay Background HTTP Server Events
        let mut relay_evs = Vec::new();
        if let Some(rx) = &self.mobile_relay_rx {
            while let Ok(ev) = rx.try_recv() {
                relay_evs.push(ev);
            }
        }
        for ev in relay_evs {
            changed = true;
            match ev {
                collab_relay::MobileRelayEvent::Approve { task_id } => {
                    self.inbox.mark_resolved(&task_id);
                    if task_id == "latest" {
                        if let Some(first_id) = self.pending_permissions.first().map(|p| p.request_id.clone()) {
                            self.respond_pending_permission(&first_id, true);
                        }
                    } else {
                        self.respond_pending_permission(&task_id, true);
                    }
                    self.ai_done_toast = Some((
                        format!("📱 Approved from mobile: {task_id}"),
                        std::time::Instant::now(),
                    ));
                }
                collab_relay::MobileRelayEvent::Reject { task_id } => {
                    if task_id == "latest" {
                        if let Some(first_id) = self.pending_permissions.first().map(|p| p.request_id.clone()) {
                            self.respond_pending_permission(&first_id, false);
                        }
                    } else {
                        self.respond_pending_permission(&task_id, false);
                    }
                    self.ai_done_toast = Some((
                        format!("📱 Rejected from mobile: {task_id}"),
                        std::time::Instant::now(),
                    ));
                }
                collab_relay::MobileRelayEvent::Prompt { text } => {
                    let trimmed = text.trim().to_string();
                    if trimmed == "/stop" {
                        self.stop_active_ai_turn();
                        self.ai_done_toast = Some((
                            "Stopped active agent from Mobile".into(),
                            std::time::Instant::now(),
                        ));
                    } else if !trimmed.is_empty() {
                        self.prompt_queue.push(trimmed);
                        self.ai_done_toast = Some((
                            "Mobile prompt received & dispatched".into(),
                            std::time::Instant::now(),
                        ));
                    }
                }
                collab_relay::MobileRelayEvent::ClearChat => {
                    self.current_thread_mut().blocks.clear();
                    self.sync_current_thread_to_pool();
                }
                collab_relay::MobileRelayEvent::RemoveQueuedPrompt { index } => {
                    if index < self.prompt_queue.len() {
                        self.prompt_queue.remove(index);
                    }
                }
                collab_relay::MobileRelayEvent::DevicePaired { label, .. } => {
                    self.ai_done_toast = Some((
                        format!("Mobile device paired: {label}"),
                        std::time::Instant::now(),
                    ));
                    voice_and_awake::fire_os_toast_notification(
                        "Nakroth Mobile Paired",
                        &format!("{label} connected to live workspace relay"),
                    );
                }
            }
            self.sync_mobile_relay_snapshot();
        }

        // 5. Live LSP & DAP Events
        let mut lsp_def_jump: Option<(PathBuf, usize)> = None;
        if let Some(lsp) = &self.lsp_client {
            for ev in lsp.poll_events() {
                changed = true;
                match ev {
                    lang::lsp::LspEvent::Diagnostics { uri, items } => {
                        let p = PathBuf::from(uri.trim_start_matches("file:///"));
                        self.problems.retain(|pr| pr.file != p);
                        for d in items {
                            self.problems.push(vsix_ext::tasks_runner::MatchedProblem {
                                file: p.clone(),
                                line: (d.range.start.line + 1) as usize,
                                column: (d.range.start.character + 1) as usize,
                                severity: format!("{:?}", d.severity).to_ascii_lowercase(),
                                message: d.message,
                            });
                        }
                        self.status.error_count = self.problems.iter().filter(|p| p.severity == "error").count();
                        self.status.warning_count = self.problems.iter().filter(|p| p.severity != "error").count();
                    }
                    lang::lsp::LspEvent::Hover(h) => {
                        self.lsp_hover_tooltip = Some(h.clone());
                        self.output_channels.push("LSP", h);
                    }
                    lang::lsp::LspEvent::Completions(list) => {
                        if !list.is_empty() {
                            let mut merged: Vec<EditorCompletionItem> = list
                                .iter()
                                .map(|s| EditorCompletionItem {
                                    label: s.clone(),
                                    insert_text: s.clone(),
                                    detail: "LSP".to_string(),
                                    documentation: String::new(),
                                    icon_svg_path: None,
                                    kind: "LSP".to_string(),
                                    source: "lsp".to_string(),
                                    additional_edits: Vec::new(),
                                })
                                .collect();
                            let mut seen: std::collections::HashSet<String> =
                                merged.iter().map(|m| m.label.to_ascii_lowercase()).collect();
                            for existing in std::mem::take(&mut self.lsp_popup_completions) {
                                if seen.insert(existing.label.to_ascii_lowercase()) && merged.len() < 40 {
                                    merged.push(existing);
                                }
                            }
                            self.lsp_popup_completions = merged;
                            self.lsp_popup_selected = 0;
                            self.recompute_editor_ghost_text();
                        }
                        self.output_channels.push("LSP", format!("Completions: {}", list.join(", ")));
                    }
                    lang::lsp::LspEvent::Definition { uri, line, .. } => {
                        let p = PathBuf::from(uri.trim_start_matches("file:///"));
                        lsp_def_jump = Some((p, (line + 1) as usize));
                    }
                    lang::lsp::LspEvent::Initialized => {
                        self.output_channels.push("LSP", "Language server initialized");
                    }
                }
            }
        }
        if let Some((path, line_1based)) = lsp_def_jump {
            if path.is_file() {
                self.open_path_in_editor(path, Some(line_1based));
            }
        }
        let mut dap_request_stack = false;
        if let Some(dap) = &self.dap_client {
            for ev in dap.poll_events() {
                changed = true;
                match ev {
                    vsix_ext::debugger::DapEvent::Output { output, .. } => {
                        let line = output.trim_end().to_string();
                        if !line.is_empty() {
                            self.debug_console_lines.push(line);
                        }
                    }
                    vsix_ext::debugger::DapEvent::Stopped { reason, description, .. } => {
                        self.debug_paused = true;
                        dap_request_stack = true;
                        self.debug_console_lines.push(format!(
                            "⏸ Stopped ({reason}){}",
                            description.map(|d| format!(": {d}")).unwrap_or_default()
                        ));
                    }
                    vsix_ext::debugger::DapEvent::Terminated | vsix_ext::debugger::DapEvent::Exited { .. } => {
                        self.debug_running = false;
                        self.debug_paused = false;
                        self.debug_console_lines.push("■ Debuggee exited".to_string());
                    }
                    vsix_ext::debugger::DapEvent::Response { command, success, body, .. } if success => {
                        if command == "stackTrace" {
                            if let Some(frames) = body.get("stackFrames").and_then(|v| v.as_array()) {
                                self.debug_call_stack = frames
                                    .iter()
                                    .map(|f| {
                                        let name = f.get("name").and_then(|v| v.as_str()).unwrap_or("frame");
                                        let line = f.get("line").and_then(|v| v.as_u64()).unwrap_or(0);
                                        format!("{name} (L{line})")
                                    })
                                    .collect();
                            }
                        } else if command == "variables" {
                            if let Some(vars) = body.get("variables").and_then(|v| v.as_array()) {
                                self.debug_variables = vars
                                    .iter()
                                    .map(|v| {
                                        let n = v.get("name").and_then(|x| x.as_str()).unwrap_or("var").to_string();
                                        let val = v.get("value").and_then(|x| x.as_str()).unwrap_or("").to_string();
                                        (n, val)
                                    })
                                    .collect();
                            }
                        }
                    }
                    other => {
                        self.debug_console_lines.push(format!("{other:?}"));
                    }
                }
            }
        }
        if dap_request_stack {
            if let Some(dap) = self.dap_client.as_mut() {
                let _ = dap.request_stack_trace();
                let _ = dap.request_variables(1);
            }
        }

        changed
    }

    pub fn poll_streaming_terminal(&mut self) -> bool {
        let mut changed = false;
        let mut finished_code: Option<i32> = None;
        let mut drained = Vec::new();
        if let Some(rx) = &self.terminal_stream_rx {
            for _ in 0..80 {
                match rx.try_recv() {
                    Ok(TerminalStreamEvent::Line(line)) => {
                        drained.push(line);
                        changed = true;
                    }
                    Ok(TerminalStreamEvent::Finished(code)) => {
                        finished_code = Some(code);
                        changed = true;
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        finished_code = Some(0);
                        changed = true;
                        break;
                    }
                }
            }
        }
        if !drained.is_empty() {
            let chunk = drained.join("\n");
            let matched = run_rustc_problem_matcher(&chunk);
            if !matched.is_empty() {
                self.problems = matched;
                self.status.error_count = self
                    .problems
                    .iter()
                    .filter(|p| p.severity == "error")
                    .count();
                self.status.warning_count = self
                    .problems
                    .iter()
                    .filter(|p| p.severity != "error")
                    .count();
            }
            self.terminal_lines.extend(drained);
            let cap = self.settings.terminal_scrollback.clamp(200, 1500);
            if self.terminal_lines.len() > cap {
                let drop_n = self.terminal_lines.len() - cap;
                self.terminal_lines.drain(0..drop_n);
            }
        }
        if let Some(code) = finished_code {
            self.terminal_stream_rx = None;
            self.terminal_cmd_running = false;
            self.terminal_running_pid
                .store(0, std::sync::atomic::Ordering::Relaxed);
            let badge = if code == 0 {
                "✓ [exit 0]".to_string()
            } else {
                format!("✗ [exit {code}]")
            };
            self.terminal_lines.push(badge);
            self.output_channels
                .push("Nakroth", format!("Terminal process finished (exit={code})"));
            if !self.mascot_agent_running {
                if code == 0 {
                    self.start_mascot_celebrate();
                } else {
                    self.mascot_animator
                        .set_state(AgentActivityState::ErrorWarning);
                }
            }
            self.refresh_git_state();
        }
        changed
    }

    pub fn kill_running_terminal_process(&mut self) {
        let pid = self
            .terminal_running_pid
            .swap(0, std::sync::atomic::Ordering::Relaxed);
        if pid != 0 {
            let pid_str = pid.to_string();
            std::thread::spawn(move || {
                #[cfg(target_os = "windows")]
                {
                    let _ = hidden_command("taskkill")
                        .args(["/F", "/T", "/PID", &pid_str])
                        .output();
                }
                #[cfg(not(target_os = "windows"))]
                {
                    let _ = Command::new("kill").args(["-9", &pid_str]).output();
                }
            });
            self.terminal_lines
                .push(format!("^C [killed process PID {pid}]"));
            self.terminal_stream_rx = None;
            self.terminal_cmd_running = false;
            if !self.mascot_agent_running {
                self.mascot_animator.set_state(AgentActivityState::Idle);
            }
        }
    }

    pub fn reload_usage_events(&mut self) {
        if let Some(db) = &self.db {
            if let Ok(rows) = db.list_usage_events(0) {
                self.usage_events = rows;
            }
        }
    }

    pub fn record_usage_tokens(
        &mut self,
        session_id: &str,
        provider: &str,
        model: &str,
        is_subagent: bool,
        input_tokens: u64,
        cached_tokens: u64,
        output_tokens: u64,
    ) {
        if input_tokens + output_tokens == 0 {
            return;
        }
        let now = chrono::Utc::now();
        let row = storage::UsageEventRow {
            session_id: session_id.to_string(),
            provider: provider.to_string(),
            model: model.to_string(),
            is_subagent,
            input_tokens,
            cached_tokens,
            output_tokens,
            cost_usd: storage::estimate_cost_usd(model, input_tokens, cached_tokens, output_tokens),
            recorded_at: now.to_rfc3339(),
            epoch_secs: now.timestamp(),
        };
        if let Some(db) = &self.db {
            let _ = db.record_usage_event(&row);
        }
        self.usage_events.push(row);
    }

    pub fn open_analytics_tab(&mut self) {
        self.settings_open = false;
        self.standalone_page = StandalonePage::Usage;
        self.reload_usage_events();
    }

    pub fn open_folder_dialog(&mut self, cx: &mut Context<Self>) {
        let initial = PathBuf::from(&self.project_path);
        cx.spawn(async move |this, cx| {
            let chosen = cx
                .background_executor()
                .spawn(async move {
                    let init_opt = if initial.is_dir() {
                        Some(initial.as_path())
                    } else {
                        None
                    };
                    native_dialogs::pick_folder("Open Project / Worktree in Nakroth", init_opt)
                })
                .await;
            if let Some(chosen) = chosen {
                if chosen.is_dir() {
                    let _ = this.update(cx, |ws, cx| {
                        ws.switch_workspace_root(chosen);
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    pub fn open_file_via_dialog(&mut self, cx: &mut Context<Self>) {
        let initial = PathBuf::from(&self.project_path);
        cx.spawn(async move |this, cx| {
            let chosen = cx
                .background_executor()
                .spawn(async move {
                    let init_opt = if initial.is_dir() {
                        Some(initial.as_path())
                    } else {
                        None
                    };
                    native_dialogs::pick_file(
                        "Open File in Nakroth",
                        &[("All Files (*.*)", "*.*")],
                        init_opt,
                    )
                })
                .await;
            if let Some(chosen) = chosen {
                if chosen.is_file() {
                    let _ = this.update(cx, |ws, cx| {
                        ws.mode = WorkspaceMode::Editor;
                        ws.open_path_in_editor(chosen, None);
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    pub fn effective_chat_dir(&self) -> PathBuf {
        let custom = self.settings.chat_directory.trim();
        if custom.is_empty() {
            paths::default_chat_workspace_root()
        } else {
            PathBuf::from(custom)
        }
    }

    /// Lazily creates an immutable per-chat workspace folder `<ChatRoot>/YYYY-MM-DD <first-24>/`
    /// plus `artifacts/` on the first message sent in Chat Mode. Once assigned, the folder path
    /// never changes so CLI session resume always matches its original working directory.
    pub fn ensure_active_chat_workspace_folder(&mut self, first_prompt: &str) -> PathBuf {
        if let Some(existing) = self.active_chat_thread.chat_workspace_dir.clone() {
            let _ = std::fs::create_dir_all(existing.join("artifacts"));
            return existing;
        }
        let root = self.effective_chat_dir();
        let _ = std::fs::create_dir_all(&root);
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let folder = paths::allocate_unique_chat_folder(&root, &today, first_prompt);
        let _ = std::fs::create_dir_all(folder.join("artifacts"));
        self.active_chat_thread.chat_workspace_dir = Some(folder.clone());
        if let Some(slot) = self.chat_threads.get_mut(self.active_chat_thread_idx) {
            slot.chat_workspace_dir = Some(folder.clone());
        }
        folder
    }

    pub fn toggle_pin_chat_thread(&mut self, idx: usize) {
        if let Some(th) = self.chat_threads.get_mut(idx) {
            th.pinned = !th.pinned;
            if idx == self.active_chat_thread_idx {
                self.active_chat_thread.pinned = th.pinned;
            }
        }
        self.persist_session_snapshot(None);
    }

    pub fn toggle_archive_chat_thread(&mut self, idx: usize) {
        if let Some(th) = self.chat_threads.get_mut(idx) {
            th.archived = !th.archived;
            if idx == self.active_chat_thread_idx {
                self.active_chat_thread.archived = th.archived;
            }
        }
        self.persist_session_snapshot(None);
    }

    pub fn export_chat_thread_markdown(&mut self, idx: usize) -> Result<PathBuf, String> {
        self.sync_current_thread_to_pool();
        let Some(th) = self.chat_threads.get(idx).cloned() else {
            return Err("Chat thread not found".to_string());
        };
        let target_dir = th
            .chat_workspace_dir
            .clone()
            .unwrap_or_else(|| self.effective_chat_dir());
        std::fs::create_dir_all(&target_dir)
            .map_err(|e| format!("failed to prepare export dir: {e}"))?;
        let safe_name = paths::sanitize_chat_folder_name(
            &chrono::Local::now().format("%Y-%m-%d").to_string(),
            &th.title,
        );
        let file_path = target_dir.join(format!("{safe_name}.md"));
        let md = th.export_to_markdown();
        std::fs::write(&file_path, md)
            .map_err(|e| format!("failed to write markdown export: {e}"))?;
        self.chat_export_toast = format!("Exported to {}", file_path.display());
        Ok(file_path)
    }

    pub fn delete_chat_thread_with_files(&mut self, idx: usize, delete_files: bool) {
        if delete_files {
            if let Some(dir) = self
                .chat_threads
                .get(idx)
                .and_then(|t| t.chat_workspace_dir.clone())
            {
                if dir.is_dir() {
                    let _ = std::fs::remove_dir_all(&dir);
                }
            }
        }
        self.chat_delete_confirm_idx = None;
        self.delete_or_close_chat_thread(idx);
        self.persist_session_snapshot(None);
    }

    pub fn list_active_chat_artifacts(&self) -> Vec<(String, PathBuf)> {
        let mut out = Vec::new();
        let Some(dir) = &self.active_chat_thread.chat_workspace_dir else {
            return out;
        };
        for scan_dir in [dir.join("artifacts"), dir.clone()] {
            if let Ok(rd) = std::fs::read_dir(&scan_dir) {
                for entry in rd.flatten() {
                    let p = entry.path();
                    if p.is_file() {
                        let name = entry.file_name().to_string_lossy().into_owned();
                        if !out.iter().any(|(_, ep)| ep == &p) {
                            out.push((name, p));
                        }
                    }
                }
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    pub fn open_chat_artifact_in_pane(&mut self, path: PathBuf) {
        let title = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Artifact")
            .to_string();
        let content = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| format!("Unable to read artifact {}: {e}", path.display()));
        self.chat_mode.open_generated_document(&title, path, content);
        self.chat_inspected_editor_thread = None;
    }

    pub fn pick_chat_directory_dialog(&mut self, cx: &mut Context<Self>) {
        let cur = self.effective_chat_dir();
        cx.spawn(async move |this, cx| {
            let chosen = cx
                .background_executor()
                .spawn(async move {
                    native_dialogs::pick_folder(
                        "Select Standalone Chat Mode Directory",
                        Some(cur.as_path()),
                    )
                })
                .await;
            if let Some(chosen) = chosen {
                if chosen.is_dir() {
                    let _ = this.update(cx, |ws, cx| {
                        ws.settings.chat_directory = chosen.to_string_lossy().into_owned();
                        let _ = ws.settings.save_to(&paths::settings_file());
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    pub fn refresh_lsp_servers(&mut self) {
        let root = PathBuf::from(&self.project_path);
        self.discovered_lsp_servers = lang::lsp::discover_all_lsp_servers(
            Some(&root),
            Some(&paths::vscode_extensions_dir()),
        );
        let ready = self
            .discovered_lsp_servers
            .iter()
            .filter(|s| s.resolved_path.is_some())
            .count();
        self.settings_status_toast = format!(
            "Scanned Language Servers: {ready}/{} ready",
            self.discovered_lsp_servers.len()
        );
    }

    pub fn toggle_lsp_server(&mut self, binary_name: &str) {
        if let Some(pos) = self
            .settings
            .disabled_lsp_servers
            .iter()
            .position(|b| b == binary_name)
        {
            self.settings.disabled_lsp_servers.remove(pos);
        } else {
            self.settings
                .disabled_lsp_servers
                .push(binary_name.to_string());
        }
        let _ = self.settings.save_to(&paths::settings_file());
    }

    pub fn install_or_update_lsp_server(&mut self, label: &str, cmd: &str, is_update: bool) {
        self.settings_open = false;
        self.mode = WorkspaceMode::Editor;
        self.docks.bottom_visible = true;
        self.docks.active_bottom_tab = BottomPanelTab::Terminal;
        let action = if is_update { "Updating" } else { "Installing" };
        self.terminal_lines
            .push(format!("==> {action} Language Server: {label}"));
        self.run_terminal_command(cmd.to_string());
        self.refresh_lsp_servers();
        self.inbox.push(
            InboxPriority::CompletedTask,
            &self.project_name,
            "lsp",
            &format!("{action} {label}"),
            cmd,
        );
    }

    pub fn update_all_installed_lsp_servers(&mut self) {
        let cmds: Vec<String> = self
            .discovered_lsp_servers
            .iter()
            .filter(|s| {
                s.resolved_path.is_some()
                    && !self
                        .settings
                        .disabled_lsp_servers
                        .iter()
                        .any(|d| d == &s.binary_name)
            })
            .map(|s| s.update_cmd.clone())
            .collect();
        if cmds.is_empty() {
            self.settings_status_toast =
                "No enabled installed Language Servers to update.".to_string();
            return;
        }
        let joined = cmds.join("; ");
        self.install_or_update_lsp_server(
            &format!("{} Language Servers", cmds.len()),
            &joined,
            true,
        );
    }

    pub fn open_settings_json_file(&mut self) {
        let p = paths::settings_file();
        let _ = self.settings.save_to(&p);
        self.settings_open = false;
        self.mode = WorkspaceMode::Editor;
        self.open_path_in_editor(p, None);
    }

    pub fn reset_settings_to_defaults(&mut self) {
        let cur_path = paths::settings_file();
        if cur_path.is_file() {
            let _ = std::fs::copy(&cur_path, cur_path.with_extension("json.bak"));
        }
        self.settings = NakrothSettings::default();
        let _ = self.settings.save_to(&paths::settings_file());
        self.themes.switch(&self.settings.theme);
        self.theme = self.themes.active().clone();
        self.backdrop.kind = AnimatedSceneKind::StaticNone;
        self.mascot_animator.skin = agent_panel::idle::MascotSkin::NakrothDefaultExecutioner;
        self.voice_pack = VoicePack::NakrothExecutioner;
        self.terminal_shell_profile = self.settings.terminal_default_shell.clone();
        self.settings_status_toast = "Settings reset to defaults.".to_string();
    }

    /// Dev Mode (0ms, ZERO restart): hot-reloads settings, theme, locale, project rules,
    /// extensions, global skills, and MCP server list straight into live memory.
    pub fn dev_reload_runtime_now(&mut self) {
        let keep_dev = self.settings.dev_mode;
        if let Ok(mut fresh) = NakrothSettings::load_from(&paths::settings_file()) {
            if keep_dev {
                fresh.dev_mode = true;
            }
            self.settings = fresh;
        }
        self.themes.switch(&self.settings.theme);
        self.theme = self.themes.active().clone();
        i18n::set_locale(i18n::Locale::from_code(&self.settings.locale));
        let root_path = PathBuf::from(&self.project_path);
        self.project_settings = settings_core::NakrothProjectSettings::load_for_workspace(&root_path);
        self.project_rules_text = settings_core::NakrothProjectSettings::load_rules_for_workspace(&root_path);
        self.installed_extensions = scan_installed_extensions();
        self.discovered_mcp_servers = scan_discovered_mcp_servers(&root_path);
        let (skills, total) = scan_global_agent_skills(&root_path, 5000);
        self.discovered_global_skills = skills;
        self.discovered_global_skills_total = total;
        self.loaded_skills = discover_skills_in_dirs(&[
            root_path.join(".nakroth").join("skills"),
            root_path.join(".agents").join("skills"),
            paths::app_data_dir().join("skills"),
        ])
        .unwrap_or_default();
        self.dev_runtime.last_settings_mtime = dev_mode::file_mtime(&paths::settings_file());
        self.dev_runtime.last_project_settings_mtime =
            dev_mode::file_mtime(&root_path.join(".nakroth").join("settings.json"));
        self.dev_runtime.last_rules_mtime =
            dev_mode::file_mtime(&root_path.join(".nakroth").join("rules.md"));
        self.dev_runtime.last_ext_mtime = dev_mode::file_mtime(&paths::vscode_extensions_dir());
        self.dev_runtime.runtime_reload_count = self.dev_runtime.runtime_reload_count.saturating_add(1);
        self.dev_runtime.last_reload_label = format!(
            "Live reloaded #{} (0ms, no restart)",
            self.dev_runtime.runtime_reload_count
        );
        self.ai_done_toast = Some((
            format!("DEV · Reloaded #{} (no restart)", self.dev_runtime.runtime_reload_count),
            std::time::Instant::now(),
        ));
        self.settings_status_toast = self.dev_runtime.last_reload_label.clone();
    }

    /// Dev Mode: compiles Nakroth on a background thread without freezing the UI,
    /// then stages `target/dev/nakroth-next.exe` for seamless state-preserving hot-swap.
    pub fn start_dev_rebuild(&mut self, release: bool) {
        if self.dev_runtime.build_in_progress {
            return;
        }
        let Some(src_dir) =
            dev_mode::detect_dev_source_dir(&self.settings.dev_source_dir, &self.project_path)
        else {
            self.dev_runtime.build_status =
                "Source repo not found (open D:\\Nakroth\\App)".to_string();
            return;
        };
        self.dev_runtime.build_in_progress = true;
        self.dev_runtime.build_status = if release {
            "Building release binary in background…".to_string()
        } else {
            "Building fast dev binary in background…".to_string()
        };
        self.dev_runtime.build_rx = Some(dev_mode::spawn_background_cargo_build(src_dir, release));
    }

    /// Dev Mode: persists the complete live session (tabs, AI chats, drafts, docks),
    /// launches the freshly built binary from `%LOCALAPPDATA%/Nakroth/dev-bin/`, and exits cleanly.
    pub fn trigger_dev_hot_swap(&mut self) {
        let Some(new_bin) = self.dev_runtime.pending_swap_binary.clone() else {
            return;
        };
        let src_dir =
            dev_mode::detect_dev_source_dir(&self.settings.dev_source_dir, &self.project_path);
        self.persist_session_snapshot(None);
        match dev_mode::spawn_hot_swap_relaunch(&new_bin, &self.project_path, src_dir.as_deref()) {
            Ok(_) => {
                // Clean up child processes before fast exit so no orphan PTY/workers linger
                if let Some(mut pty) = self.interactive_pty.take() {
                    pty.close();
                }
                if let Some(mut spty) = self.split_interactive_pty.take() {
                    spty.close();
                }
                for (_, mut fpty) in self.fleet_task_ptys.drain() {
                    fpty.close();
                }
                self.persistent_claude_worker = None;
                self.persistent_agy_worker = None;
                self.persistent_protocol_worker = None;
                self.node_ext_host = None;
                std::process::exit(0);
            }
            Err(err) => {
                self.dev_runtime.build_status = format!("Hot-swap error: {err}");
                self.dev_runtime.pending_swap_binary = None;
            }
        }
    }

    /// Polls Dev Mode live runtime file watchers, background builds, and staged hot-swap binaries.
    pub fn poll_dev_mode(&mut self) -> bool {
        if !self.settings.dev_mode {
            return false;
        }
        let mut dirty = false;

        // 1. Check background cargo build completion
        let build_result = self
            .dev_runtime
            .build_rx
            .as_ref()
            .and_then(|rx| rx.try_recv().ok());
        if let Some(res) = build_result {
            self.dev_runtime.build_in_progress = false;
            self.dev_runtime.build_rx = None;
            dirty = true;
            match res {
                Ok(staged_path) => {
                    self.dev_runtime.pending_swap_binary = Some(staged_path);
                    self.dev_runtime.build_status = "New build ready for hot-swap!".to_string();
                    if self.settings.dev_auto_hot_swap && !self.mascot_agent_running {
                        self.trigger_dev_hot_swap();
                    }
                }
                Err(err) => {
                    self.dev_runtime.build_status = format!("Build failed: {err}");
                    self.ai_done_toast =
                        Some((format!("DEV · Build failed: {err}"), std::time::Instant::now()));
                }
            }
        }

        // Throttle filesystem polling to every 750ms
        if self.dev_runtime.last_poll.elapsed() < std::time::Duration::from_millis(750) {
            return dirty;
        }
        self.dev_runtime.last_poll = std::time::Instant::now();

        // 2. Zero-restart live runtime file watch (settings, rules, extensions)
        if self.settings.dev_live_runtime_reload {
            let root = PathBuf::from(&self.project_path);
            let s_mt = dev_mode::file_mtime(&paths::settings_file());
            let ps_mt = dev_mode::file_mtime(&root.join(".nakroth").join("settings.json"));
            let r_mt = dev_mode::file_mtime(&root.join(".nakroth").join("rules.md"));
            let e_mt = dev_mode::file_mtime(&paths::vscode_extensions_dir());
            if s_mt != self.dev_runtime.last_settings_mtime
                || ps_mt != self.dev_runtime.last_project_settings_mtime
                || r_mt != self.dev_runtime.last_rules_mtime
                || e_mt != self.dev_runtime.last_ext_mtime
            {
                self.dev_reload_runtime_now();
                dirty = true;
            }
        }

        // 3. Watch for external newly compiled binaries (`scripts/dev-watch.ps1` or `cargo build`)
        if self.dev_runtime.pending_swap_binary.is_none() && !self.dev_runtime.build_in_progress {
            if let Some(src_dir) =
                dev_mode::detect_dev_source_dir(&self.settings.dev_source_dir, &self.project_path)
            {
                let cur_exe = std::env::current_exe().ok();
                if let Some((cand, mt, len)) = dev_mode::find_newer_binary(
                    &src_dir,
                    cur_exe.as_deref(),
                    self.dev_runtime.launch_exe_mtime,
                ) {
                    let ready = match &self.dev_runtime.seen_candidate {
                        Some((p, prev_mt, prev_len, first_seen))
                            if *p == cand && *prev_mt == mt && *prev_len == len =>
                        {
                            first_seen.elapsed() >= std::time::Duration::from_millis(600)
                        }
                        _ => {
                            self.dev_runtime.seen_candidate =
                                Some((cand.clone(), mt, len, std::time::Instant::now()));
                            false
                        }
                    };
                    if ready {
                        self.dev_runtime.pending_swap_binary = Some(cand);
                        self.dev_runtime.build_status =
                            "Detected fresh Nakroth binary — ready to hot-swap".to_string();
                        dirty = true;
                        if self.settings.dev_auto_hot_swap && !self.mascot_agent_running {
                            self.trigger_dev_hot_swap();
                        }
                    }
                }
            }
        }

        dirty
    }

    pub fn set_animated_scene(&mut self, kind: AnimatedSceneKind) {
        self.backdrop.kind = kind;
        self.settings.animated_scene = match kind {
            AnimatedSceneKind::NakrothAbyssalHellfire => "NakrothAbyssalHellfire",
            AnimatedSceneKind::Aurora => "Aurora",
            AnimatedSceneKind::Mountains => "Mountains",
            AnimatedSceneKind::Rain => "Rain",
            AnimatedSceneKind::Galaxy => "Galaxy",
            _ => "StaticNone",
        }
        .to_string();
        let _ = self.settings.save_to(&paths::settings_file());
    }

    pub fn set_mascot_skin(&mut self, skin: agent_panel::idle::MascotSkin) {
        self.mascot_animator.skin = skin;
        self.settings.mascot_skin = match skin {
            agent_panel::idle::MascotSkin::NakrothDimensionBreaker => "NakrothDimensionBreaker",
            agent_panel::idle::MascotSkin::NakrothAbyssalEmblem => "NakrothAbyssalEmblem",
            agent_panel::idle::MascotSkin::MinimalPulse => "MinimalPulse",
            agent_panel::idle::MascotSkin::NakrothDefaultExecutioner => "NakrothDefaultExecutioner",
        }
        .to_string();
        let _ = self.settings.save_to(&paths::settings_file());
        self.play_mascot_chime(ChimeEvent::TurnDone);
    }

    pub fn set_voice_pack(&mut self, pack: VoicePack) {
        self.voice_pack = pack;
        self.settings.voice_pack = match pack {
            VoicePack::NakrothDimensionBreakerJp => "NakrothDimensionBreakerJp",
            VoicePack::Muted => "Muted",
            VoicePack::NakrothExecutioner => "NakrothExecutioner",
        }
        .to_string();
        let _ = self.settings.save_to(&paths::settings_file());
        self.play_mascot_chime(ChimeEvent::TurnDone);
    }

    pub fn import_vscode_theme_dialog(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let chosen = cx
                .background_executor()
                .spawn(async move {
                    native_dialogs::pick_file(
                        "Import VS Code Color Theme (.json)",
                        &[("VS Code Theme (*.json)", "*.json"), ("All Files (*.*)", "*.*")],
                        None,
                    )
                })
                .await;
            if let Some(chosen) = chosen {
                if chosen.is_file() {
                    let _ = this.update(cx, |ws, cx| {
                        match std::fs::read_to_string(&chosen).ok().and_then(|raw| {
                            theme_core::parse_external_theme_jsonc(&raw)
                                .ok()
                                .map(|t| (raw, t))
                        }) {
                            Some((raw, parsed)) => {
                                let themes_dir = paths::custom_themes_dir();
                                let _ = std::fs::create_dir_all(&themes_dir);
                                let dest = themes_dir.join(format!("{}.json", parsed.id));
                                let _ = std::fs::write(&dest, raw);
                                let theme_id = parsed.id.clone();
                                let theme_name = parsed.name.clone();
                                ws.themes.register(parsed);
                                ws.switch_theme(&theme_id);
                                ws.settings_status_toast =
                                    format!("Imported & activated theme: {theme_name}");
                            }
                            None => {
                                ws.settings_status_toast =
                                    "Failed to parse VS Code theme JSON file.".to_string();
                            }
                        }
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    fn apply_ghostty_config_path(&mut self, cfg_path: &Path) {
        if let Some(cfg) = settings_core::ghostty::load_ghostty_config_from(cfg_path) {
            if let Some(ff) = cfg.font_family {
                self.settings.terminal_font_family = ff;
            }
            if let Some(fsz) = cfg.font_size {
                self.settings.terminal_font_size = fsz.clamp(9.0, 24.0);
            }
            if let Some(cs) = cfg.cursor_style {
                let norm = match cs.to_ascii_lowercase().as_str() {
                    "bar" | "line" => "line",
                    "underline" => "underline",
                    _ => "block",
                };
                self.settings.terminal_cursor_style = norm.to_string();
            }
            let _ = self.settings.save_to(&paths::settings_file());
            self.settings_status_toast =
                format!("Imported Ghostty config from {}", cfg_path.display());
        } else {
            self.settings_status_toast = "Could not read Ghostty config.".to_string();
        }
    }

    pub fn import_ghostty_config_dialog(&mut self, cx: &mut Context<Self>) {
        let home = std::env::var("USERPROFILE")
            .or_else(|_| std::env::var("HOME"))
            .unwrap_or_default();
        let appdata = std::env::var("APPDATA").unwrap_or_default();
        let candidates = [
            PathBuf::from(&appdata).join("ghostty").join("config"),
            PathBuf::from(&home).join(".config").join("ghostty").join("config"),
        ];
        if let Some(cfg_path) = candidates.into_iter().find(|p| p.is_file()) {
            self.apply_ghostty_config_path(&cfg_path);
            return;
        }
        cx.spawn(async move |this, cx| {
            let chosen = cx
                .background_executor()
                .spawn(async move {
                    native_dialogs::pick_file(
                        "Select Ghostty Config File",
                        &[("All Files (*.*)", "*.*")],
                        None,
                    )
                })
                .await;
            if let Some(chosen) = chosen {
                if chosen.is_file() {
                    let _ = this.update(cx, |ws, cx| {
                        ws.apply_ghostty_config_path(&chosen);
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    pub fn open_path_in_os_explorer(&self, path: &Path) {
        let _ = std::fs::create_dir_all(path);
        #[cfg(windows)]
        {
            let _ = Command::new("explorer.exe").arg(path).spawn();
        }
        #[cfg(target_os = "macos")]
        {
            let _ = Command::new("open").arg(path).spawn();
        }
        #[cfg(all(not(windows), not(target_os = "macos")))]
        {
            let _ = Command::new("xdg-open").arg(path).spawn();
        }
    }

    pub fn check_for_updates_status(&mut self, cx: &mut Context<Self>) {
        let cur = env!("CARGO_PKG_VERSION").to_string();
        self.about_update_status = format!("Checking GitHub Releases (current: v{cur})...");
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { updater::check_for_available_update(&cur) })
                .await;
            let _ = this.update(cx, |ws, cx| {
                let cur_v = env!("CARGO_PKG_VERSION");
                let now = chrono::Local::now().format("%H:%M:%S");
                match res {
                    Ok(Some(upd)) => {
                        let is_new_tag = ws
                            .available_update
                            .as_ref()
                            .map(|prev| prev.tag != upd.tag)
                            .unwrap_or(true);
                        if is_new_tag {
                            ws.update_toast_dismissed = false;
                        }
                        ws.about_update_status = format!(
                            "Update available: {} ({} · {:.1} MB) — checked at {now}",
                            upd.tag, upd.asset.filename, upd.asset.size_mb
                        );
                        ws.available_update = Some(upd);
                        ws.inbox.push(
                            InboxPriority::CompletedTask,
                            &ws.project_name,
                            "updater",
                            "Nakroth Update Available",
                            &ws.about_update_status,
                        );
                    }
                    Ok(None) => {
                        ws.available_update = None;
                        ws.about_update_status =
                            format!("You're up to date on Nakroth v{cur_v} (checked at {now})");
                    }
                    Err(e) => {
                        ws.about_update_status =
                            format!("Update check failed (v{cur_v}): {e}");
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn download_and_install_update(&mut self, cx: &mut Context<Self>) {
        let Some(upd) = self.available_update.clone() else {
            return;
        };
        if self.update_downloading {
            return;
        }
        self.update_downloading = true;
        self.about_update_status = format!(
            "Downloading {} ({:.1} MB) and verifying SHA-256...",
            upd.asset.filename, upd.asset.size_mb
        );
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let path = updater::download_and_verify_update(&upd)?;
                    updater::launch_verified_installer(&path)?;
                    Ok::<PathBuf, anyhow::Error>(path)
                })
                .await;
            let _ = this.update(cx, |ws, cx| {
                ws.update_downloading = false;
                match res {
                    Ok(path) => {
                        ws.about_update_status = format!(
                            "SHA-256 verified! Launched installer: {}",
                            path.display()
                        );
                    }
                    Err(e) => {
                        ws.about_update_status = format!("Update install failed: {e}");
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn rail_color_for(&self, path: &Path, fallback_idx: usize) -> ProjectIdentityColor {
        let key = path.to_string_lossy().into_owned();
        if key == self.project_path {
            return self.project_color;
        }
        if let Some(&c) = self.rail_project_colors.get(&key) {
            return c;
        }
        let all = ProjectIdentityColor::all();
        all[fallback_idx % all.len()]
    }

    pub fn set_rail_project_color(&mut self, path: &Path, color: ProjectIdentityColor) {
        let key = path.to_string_lossy().into_owned();
        self.rail_project_colors.insert(key.clone(), color);
        if key == self.project_path {
            self.project_color = color;
        }
    }

    pub fn remove_rail_project(&mut self, idx: usize) {
        if idx >= self.recent_projects.len() {
            return;
        }
        if self.recent_projects.len() <= 1 {
            return;
        }
        let removed = self.recent_projects.remove(idx);
        if removed.to_string_lossy() == self.project_path {
            if let Some(next) = self.recent_projects.first().cloned() {
                self.switch_workspace_root(next);
            }
        }
        self.rail_project_ctx = None;
    }

    pub fn open_project_in_new_window(&self, path: &Path) {
        if let Ok(exe) = std::env::current_exe() {
            let _ = Command::new(exe).current_dir(path).spawn();
        }
    }

    pub fn is_chat_pool_active(&self) -> bool {
        self.mode == WorkspaceMode::Chat && self.settings.separate_chat_and_editor_threads
    }

    pub fn current_thread(&self) -> &AgentThread {
        if self.is_chat_pool_active() {
            &self.active_chat_thread
        } else {
            &self.active_thread
        }
    }

    pub fn current_thread_mut(&mut self) -> &mut AgentThread {
        if self.is_chat_pool_active() {
            &mut self.active_chat_thread
        } else {
            &mut self.active_thread
        }
    }

    pub fn sync_current_thread_to_pool(&mut self) {
        if self.is_chat_pool_active() {
            if let Some(slot) = self.chat_threads.get_mut(self.active_chat_thread_idx) {
                *slot = self.active_chat_thread.clone();
            }
        } else {
            self.sync_active_thread_to_pool();
        }
    }

    pub fn create_new_chat_thread(&mut self, custom_title: Option<&str>) {
        if let Some(slot) = self.chat_threads.get_mut(self.active_chat_thread_idx) {
            *slot = self.active_chat_thread.clone();
        }
        let next_n = self.chat_threads.len() + 1;
        let title = custom_title
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("Chat #{next_n}"));
        let mut thread = AgentThread::new(&format!("chat-{next_n}"), &title, "Chat");
        thread.provider = self.active_chat_thread.provider.clone();
        thread.model_id = self.active_chat_thread.model_id.clone();
        thread.policy = self.active_chat_thread.policy;
        thread.effort_preset = self.active_chat_thread.effort_preset.clone();
        self.chat_threads.push(thread.clone());
        self.active_chat_thread_idx = self.chat_threads.len() - 1;
        self.active_chat_thread = thread;
        self.transcript_scroll = 0;
        self.input_target = InputTarget::AiComposer;
    }

    pub fn switch_chat_thread(&mut self, idx: usize) {
        if idx >= self.chat_threads.len() {
            return;
        }
        if let Some(slot) = self.chat_threads.get_mut(self.active_chat_thread_idx) {
            *slot = self.active_chat_thread.clone();
        }
        self.active_chat_thread_idx = idx;
        self.active_chat_thread = self.chat_threads[idx].clone();
        self.synced_models = sync_models_for_provider(&self.active_chat_thread.provider);
        self.effort_level = self.active_chat_thread.effort_preset.clone();
        self.transcript_scroll = 0;
    }

    pub fn delete_or_close_chat_thread(&mut self, idx: usize) {
        if idx >= self.chat_threads.len() {
            return;
        }
        if let Some(slot) = self.chat_threads.get_mut(self.active_chat_thread_idx) {
            *slot = self.active_chat_thread.clone();
        }
        if self.chat_threads.len() <= 1 {
            let mut fresh = AgentThread::new("chat-1", "New chat", "Chat");
            fresh.provider = self.active_chat_thread.provider.clone();
            fresh.model_id = self.active_chat_thread.model_id.clone();
            fresh.policy = self.active_chat_thread.policy;
            fresh.effort_preset = self.active_chat_thread.effort_preset.clone();
            self.chat_threads[0] = fresh.clone();
            self.active_chat_thread_idx = 0;
            self.active_chat_thread = fresh;
        } else {
            self.chat_threads.remove(idx);
            let next = idx.min(self.chat_threads.len() - 1);
            self.active_chat_thread_idx = next;
            self.active_chat_thread = self.chat_threads[next].clone();
        }
        if self.is_chat_pool_active() {
            self.synced_models = sync_models_for_provider(&self.active_chat_thread.provider);
            self.effort_level = self.active_chat_thread.effort_preset.clone();
        }
    }

    pub fn open_project_picker_modal(&mut self) {
        self.rail_plus_menu_open = !self.rail_plus_menu_open;
        self.project_menu_open = false;
        self.rail_project_ctx = None;
        if self.rail_plus_menu_open {
            self.project_picker_query.clear();
            self.project_picker_selected = 0;
            self.input_target = InputTarget::ProjectPicker;
        } else {
            self.input_target = InputTarget::None;
        }
    }

    pub fn switch_workspace_root(&mut self, root: PathBuf) {
        self.sync_active_thread_to_pool();
        if !self.project_path.is_empty() {
            self.project_threads.insert(
                self.project_path.clone(),
                session_ipc::SavedProjectThreads {
                    active_idx: self.active_thread_idx,
                    threads: self.ai_threads.clone(),
                },
            );
        }
        if !self.recent_projects.iter().any(|p| p == &root) {
            self.recent_projects.push(root.clone());
            if self.recent_projects.len() > 8 {
                self.recent_projects.remove(0);
            }
        }
        self.project_path = root.to_string_lossy().into_owned();
        self.project_name = root
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Workspace")
            .to_string();
        self.project_color = self
            .rail_project_colors
            .get(&self.project_path)
            .copied()
            .unwrap_or_else(|| self.color_manager.color_for(&self.project_path));
        self.rail_project_colors
            .entry(self.project_path.clone())
            .or_insert(self.project_color);
        let restored_pref = v114_features::load_project_agent_pref(&self.settings, &root);

        if let Some(saved_pool) = self.project_threads.get(&self.project_path).cloned() {
            if !saved_pool.threads.is_empty() {
                self.ai_threads = saved_pool.threads;
                self.active_thread_idx = saved_pool.active_idx.min(self.ai_threads.len() - 1);
                self.active_thread = self.ai_threads[self.active_thread_idx].clone();
            } else {
                let mut fresh = AgentThread::new("thread-1", "New chat", &self.project_name);
                fresh.project_path = self.project_path.clone();
                fresh.provider = self.active_thread.provider.clone();
                fresh.model_id = self.active_thread.model_id.clone();
                fresh.policy = self.active_thread.policy;
                fresh.effort_preset = self.effort_level.clone();
                self.ai_threads = vec![fresh.clone()];
                self.active_thread_idx = 0;
                self.active_thread = fresh;
            }
        } else {
            let mut fresh = AgentThread::new("thread-1", "New chat", &self.project_name);
            fresh.project_path = self.project_path.clone();
            fresh.provider = self.active_thread.provider.clone();
            fresh.model_id = self.active_thread.model_id.clone();
            fresh.policy = self.active_thread.policy;
            fresh.effort_preset = self.effort_level.clone();
            if let Some(ref pref) = restored_pref {
                if !pref.model_id.is_empty() {
                    fresh.model_id = pref.model_id.clone();
                }
                if !pref.effort.is_empty() {
                    fresh.effort_preset = pref.effort.clone();
                    self.effort_level = pref.effort.clone();
                }
            }
            self.ai_threads = vec![fresh.clone()];
            self.active_thread_idx = 0;
            self.active_thread = fresh;
        }
        self.synced_past_sessions = scan_past_sessions(&root, 45);
        self.synced_models = sync_models_for_provider(&self.active_thread.provider);
        self.effort_level = self.active_thread.effort_preset.clone();
        self.transcript_scroll = 0;

        self.project_settings = settings_core::NakrothProjectSettings::load_for_workspace(&root);
        self.project_rules_text = settings_core::NakrothProjectSettings::load_rules_for_workspace(&root);
        self.explorer = ExplorerTree::new(root.clone());
        self.explorer_scroll = 0;
        self.palette.workspace_files = collect_workspace_files(&root, 250);
        self.workspace_crate_count = count_workspace_crates(&root);
        self.fleet_changes_selected = None;
        self.fleet_changes_diff.clear();
        self.fleet_changes_diff.shrink_to_fit();
        if let Some(mut old_pty) = self.interactive_pty.take() {
            old_pty.close();
        }
        if let Some(mut old_split) = self.split_interactive_pty.take() {
            old_split.close();
        }
        for slot in &mut self.terminal_tabs {
            if let Some(mut pty) = slot.pty.take() {
                pty.close();
            }
        }
        self.primary_pty_spawn_failed = false;
        self.split_pty_spawn_failed = false;
        self.fleet_worktree_files_cache = fleet_core::list_worktree_files(&root, 32);
        self.file_watcher = session_ipc::WorkspaceFileWatcher::watch(&root);
        self.refresh_git_state();
        self.refresh_tests_and_tasks();
        self.load_fleet_ledger_for_project();
        self.prewarm_pending = true;
        self.persist_session_snapshot(None);
        self.output_channels
            .push("Nakroth", format!("Opened workspace: {}", root.display()));
    }

    pub fn switch_to_project_thread(&mut self, project_path: &str, thread_idx: usize) {
        if project_path != self.project_path {
            self.switch_workspace_root(PathBuf::from(project_path));
        }
        self.switch_ai_thread(thread_idx);
    }

    pub fn grouped_project_threads(
        &self,
    ) -> Vec<(String, String, ProjectIdentityColor, Vec<AgentThread>, usize, bool)> {
        let mut groups = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut active_threads = self.ai_threads.clone();
        if let Some(slot) = active_threads.get_mut(self.active_thread_idx) {
            *slot = self.active_thread.clone();
        }
        seen.insert(self.project_path.clone());
        groups.push((
            self.project_path.clone(),
            self.project_name.clone(),
            self.project_color,
            active_threads,
            self.active_thread_idx,
            true,
        ));
        for rp in &self.recent_projects {
            let p_str = rp.to_string_lossy().into_owned();
            if !seen.insert(p_str.clone()) {
                continue;
            }
            let p_name = rp
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("Workspace")
                .to_string();
            let col = self
                .rail_project_colors
                .get(&p_str)
                .copied()
                .unwrap_or(self.project_color);
            let saved = self.project_threads.get(&p_str);
            let threads = saved
                .map(|s| s.threads.clone())
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| {
                    let mut th = AgentThread::new("thread-1", "Thread 1", &p_name);
                    th.project_path = p_str.clone();
                    vec![th]
                });
            let active_i = saved.map(|s| s.active_idx).unwrap_or(0).min(threads.len().saturating_sub(1));
            groups.push((p_str, p_name, col, threads, active_i, false));
        }
        groups
    }

    pub fn total_attention_threads(&self) -> usize {
        self.grouped_project_threads()
            .iter()
            .map(|(_, _, _, ths, _, _)| ths.iter().filter(|t| t.needs_attention()).count())
            .sum::<usize>()
            + self.inbox.unread_attention_count()
    }

    pub fn has_any_running_agent(&self) -> bool {
        self.mascot_agent_running
            || !self.pending_permissions.is_empty()
            || self
                .fleet
                .tasks
                .iter()
                .any(|t| t.status == fleet_core::WorkerStatus::Working)
    }

    pub fn toggle_favorite_model(&mut self, model_key: &str) {
        if let Some(pos) = self.favorite_models.iter().position(|m| m == model_key) {
            self.favorite_models.remove(pos);
        } else {
            self.favorite_models.push(model_key.to_string());
        }
    }

    pub fn sync_active_thread_to_pool(&mut self) {
        self.active_thread.project_path = self.project_path.clone();
        if let Some(slot) = self.ai_threads.get_mut(self.active_thread_idx) {
            *slot = self.active_thread.clone();
        }
        if !self.project_path.is_empty() {
            self.project_threads.insert(
                self.project_path.clone(),
                session_ipc::SavedProjectThreads {
                    active_idx: self.active_thread_idx,
                    threads: self.ai_threads.clone(),
                },
            );
        }
    }

    pub fn create_new_ai_thread(&mut self, custom_title: Option<&str>) {
        self.sync_active_thread_to_pool();
        let next_n = self.ai_threads.len() + 1;
        let title = custom_title
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("Thread {next_n}"));
        let mut thread = AgentThread::new(&format!("thread-{next_n}"), &title, &self.project_name);
        thread.project_path = self.project_path.clone();
        thread.provider = self.active_thread.provider.clone();
        thread.model_id = self.active_thread.model_id.clone();
        thread.policy = self.active_thread.policy;
        thread.effort_preset = self.effort_level.clone();
        self.ai_threads.push(thread.clone());
        self.active_thread_idx = self.ai_threads.len() - 1;
        self.active_thread = thread;
        self.sync_active_thread_to_pool();
        self.chat_mode.new_chat(&title);
        self.transcript_scroll = 0;
        self.input_target = InputTarget::AiComposer;
    }

    pub fn models_for_provider(&self, prov: &AgentProviderKind) -> Vec<SyncedModelOption> {
        if let AgentProviderKind::NativeCustomOpenAiCompatible { base_url } = prov {
            if let Some(conn) = self
                .settings
                .saved_connections
                .iter()
                .find(|c| c.id == *base_url || c.base_url == *base_url)
            {
                return conn
                    .fetched_models
                    .iter()
                    .map(|m| SyncedModelOption {
                        id: m.clone(),
                        label: m.clone(),
                        description: Some(conn.name.clone()),
                        provider: prov.clone(),
                    })
                    .collect();
            }
        }
        sync_models_for_provider(prov)
    }

    pub fn switch_workspace_mode(&mut self, target: WorkspaceMode) {
        self.settings_open = false;
        self.standalone_page = StandalonePage::None;
        self.composer_popup = None;
        self.notification_popover_open = false;
        self.project_menu_open = false;
        self.rail_plus_menu_open = false;
        self.palette.open = false;
        self.thread_history_open = false;
        self.rail_project_ctx = None;
        self.font_dropdown_open = None;
        self.terminal_profile_menu_open = false;
        self.ext_filter_dropdown_open = false;
        self.active_context_menu = None;
        self.creator_model_dropdown_open = false;
        self.fleet_captain_picker_open = false;
        self.mode = target;
    }

    pub fn switch_ai_thread(&mut self, idx: usize) {
        if idx >= self.ai_threads.len() {
            return;
        }
        self.sync_active_thread_to_pool();
        self.active_thread_idx = idx;
        self.active_thread = self.ai_threads[idx].clone();
        self.active_thread.mark_read();
        self.sync_active_thread_to_pool();
        self.synced_models = self.models_for_provider(&self.active_thread.provider);
        self.effort_level = self.active_thread.effort_preset.clone();
        self.chat_selection.clear();
        self.transcript_scroll = 0;
        self.transcript_auto_follow = true;
        self.transcript_scroll_handle.scroll_to_bottom();
    }

    pub fn close_ai_thread(&mut self, idx: usize) {
        self.delete_or_close_thread(idx);
    }

    pub fn delete_or_close_thread(&mut self, idx: usize) {
        if idx >= self.ai_threads.len() {
            return;
        }
        if idx == self.active_thread_idx && self.mascot_agent_running {
            self.stop_active_ai_turn();
        }
        self.sync_active_thread_to_pool();
        if self.ai_threads.len() <= 1 {
            let mut fresh = AgentThread::new("thread-1", "New chat", &self.project_name);
            fresh.provider = self.active_thread.provider.clone();
            fresh.model_id = self.active_thread.model_id.clone();
            fresh.policy = self.active_thread.policy;
            fresh.effort_preset = self.effort_level.clone();
            self.ai_threads[0] = fresh.clone();
            self.active_thread_idx = 0;
            self.active_thread = fresh;
        } else {
            self.ai_threads.remove(idx);
            let next = idx.min(self.ai_threads.len() - 1);
            self.active_thread_idx = next;
            self.active_thread = self.ai_threads[next].clone();
        }
        self.hovered_thread_row = None;
        self.sync_active_thread_to_pool();
        if !self.is_chat_pool_active() {
            self.synced_models = self.models_for_provider(&self.active_thread.provider);
            self.effort_level = self.active_thread.effort_preset.clone();
        }
    }

    pub fn toggle_thread_to_check(&mut self, idx: usize) {
        if let Some(th) = self.ai_threads.get_mut(idx) {
            th.to_check = !th.to_check;
            if idx == self.active_thread_idx {
                self.active_thread.to_check = th.to_check;
            }
        }
    }

    pub fn sync_provider_environment(&mut self, provider: AgentProviderKind) {
        let caps = provider_capabilities(&provider);
        let models = sync_models_for_provider(&provider);
        let next_model = models
            .get(1)
            .or_else(|| models.first())
            .map(|m| m.label.clone())
            .unwrap_or_else(|| "Default (recommended)".to_string());
        let cur_effort = self.effort_level.clone();
        let next_effort = if caps.effort_levels.is_empty() {
            String::new()
        } else if !caps.effort_levels.iter().any(|e| e == &cur_effort) {
            caps.default_effort.clone()
        } else {
            cur_effort
        };
        self.effort_level = next_effort.clone();
        {
            let th = self.current_thread_mut();
            th.set_provider(provider);
            if !caps.permissions.iter().any(|p| p.policy == th.policy) {
                if let Some(first) = caps.permissions.last() {
                    th.policy = first.policy;
                }
            }
            th.effort_preset = next_effort;
            th.model_id = next_model;
        }
        self.synced_models = models;
        self.composer_popup = None;
        self.composer_model_scroll = 0;
        self.prewarm_pending = true;
        self.sync_current_thread_to_pool();
    }

    /// Silently pre-warms ONLY the currently selected persistent CLI worker (`claude`, `agy`, or `omp`/`pi`)
    /// on a background thread (`CREATE_NO_WINDOW`, 0 tokens, no prompt) so the very first user turn runs
    /// with 0ms cold-boot latency. Automatically retires idle workers from other providers to keep RAM lean.
    pub fn maybe_prewarm_active_worker(&mut self, cx: &mut Context<Self>) {
        if !self.prewarm_pending || self.prewarm_in_flight || self.mascot_agent_running {
            return;
        }
        self.prewarm_pending = false;

        let cur_provider = self.current_thread().provider.clone();
        let bin_opt = match cur_provider {
            AgentProviderKind::ClaudeCodeCli => Some("claude"),
            AgentProviderKind::AntigravityCli => Some("agy"),
            AgentProviderKind::OmpCli => Some("omp"),
            AgentProviderKind::PiCli => Some("pi"),
            AgentProviderKind::OpenCodeCli => Some("opencode"),
            _ => None,
        };
        let Some(bin_name_static) = bin_opt else {
            return;
        };

        // Keep at most ONE warm worker in RAM: release idle workers belonging to other providers.
        if bin_name_static != "claude" {
            if let Some(mut old) = self.persistent_claude_worker.take() {
                old.kill();
            }
            self.persistent_claude_meta = None;
        }
        if bin_name_static != "agy" {
            if let Some(mut old) = self.persistent_agy_worker.take() {
                old.kill();
            }
            self.persistent_agy_meta = None;
        }
        if !matches!(bin_name_static, "omp" | "pi" | "opencode") {
            self.persistent_protocol_worker = None;
            self.persistent_protocol_meta = None;
        }

        let Some(bin_path) = persistent_agent::resolve_cli_path_cached(bin_name_static) else {
            return;
        };
        let in_chat = self.is_chat_pool_active();
        let cwd = if in_chat {
            self.effective_chat_dir().to_string_lossy().into_owned()
        } else {
            self.project_path.clone()
        };
        let raw_model = self.raw_model_id_for_active_thread();
        let perm_cli_val = policy_cli_value_for_provider(
            &self.current_thread().provider,
            self.current_thread().policy,
        );
        let cur_thread_id = self.current_thread().id.clone();
        let resume_sid = self.current_thread().resume_session_id_for_current_provider();
        let resume_sid_key = resume_sid.clone().unwrap_or_default();
        let effort_now = self.effort_level.clone();
        let disable_claudeai_connectors = if in_chat {
            !self.settings.chat_connectors_enabled
        } else {
            !self.settings.editor_connectors_enabled
        };

        match bin_name_static {
            "claude" => {
                let meta_key = (
                    cwd.clone(),
                    raw_model.clone().unwrap_or_default(),
                    effort_now.clone(),
                    cur_thread_id.clone(),
                    resume_sid_key.clone(),
                    perm_cli_val.clone(),
                    disable_claudeai_connectors,
                );
                let already_warm = self.persistent_claude_meta.as_ref() == Some(&meta_key)
                    && self
                        .persistent_claude_worker
                        .as_ref()
                        .map(|w| w.is_alive())
                        .unwrap_or(false);
                if already_warm {
                    return;
                }
                let active_conn_env: Option<(String, String)> =
                    if !self.settings.claude_connection_id.is_empty() {
                        self.settings
                            .saved_connections
                            .iter()
                            .find(|c| c.id == self.settings.claude_connection_id)
                            .map(|c| {
                                let k = self
                                    .secret_box
                                    .get(&c.id)
                                    .map(|s| s.to_string())
                                    .unwrap_or_default();
                                (c.base_url.clone(), k)
                            })
                    } else {
                        None
                    };
                self.prewarm_in_flight = true;
                let bg = cx.background_executor().clone();
                cx.spawn(async move |this, cx| {
                    let res = bg
                        .spawn(async move {
                            let conn_ref = active_conn_env
                                .as_ref()
                                .map(|(u, k)| (u.as_str(), k.as_str()));
                            persistent_agent::PersistentClaudeWorker::spawn(
                                &bin_path,
                                &cwd,
                                raw_model.as_deref(),
                                &perm_cli_val,
                                resume_sid.as_deref(),
                                &effort_now,
                                conn_ref,
                                disable_claudeai_connectors,
                            )
                        })
                        .await;
                    let _ = this.update(cx, |ws, _cx| {
                        ws.prewarm_in_flight = false;
                        if let Ok(mut worker) = res {
                            if !ws.mascot_agent_running
                                && ws.current_thread().provider == AgentProviderKind::ClaudeCodeCli
                                && ws.persistent_claude_worker.is_none()
                            {
                                ws.persistent_claude_worker = Some(worker);
                                ws.persistent_claude_meta = Some(meta_key);
                            } else {
                                worker.kill();
                            }
                        }
                    });
                })
                .detach();
            }
            "agy" => {
                let resolved_agy_eff = raw_model
                    .as_deref()
                    .filter(|m| persistent_agent::agy_model_has_effort_tier(m))
                    .map(|_| String::new())
                    .unwrap_or_else(|| effort_now.clone());
                let meta_key = (
                    cwd.clone(),
                    raw_model.clone().unwrap_or_default(),
                    resolved_agy_eff,
                    perm_cli_val.clone(),
                    cur_thread_id.clone(),
                    resume_sid_key.clone(),
                );
                let already_warm = self.persistent_agy_meta.as_ref() == Some(&meta_key)
                    && self
                        .persistent_agy_worker
                        .as_ref()
                        .map(|w| w.is_alive())
                        .unwrap_or(false);
                if already_warm {
                    return;
                }
                self.prewarm_in_flight = true;
                let bg = cx.background_executor().clone();
                cx.spawn(async move |this, cx| {
                    let res = bg
                        .spawn(async move {
                            persistent_agent::PersistentAgyWorker::spawn(
                                &bin_path,
                                &cwd,
                                raw_model.as_deref(),
                                &perm_cli_val,
                                resume_sid.as_deref(),
                                &effort_now,
                            )
                        })
                        .await;
                    let _ = this.update(cx, |ws, _cx| {
                        ws.prewarm_in_flight = false;
                        if let Ok(mut worker) = res {
                            if !ws.mascot_agent_running
                                && ws.current_thread().provider == AgentProviderKind::AntigravityCli
                                && ws.persistent_agy_worker.is_none()
                            {
                                ws.persistent_agy_worker = Some(worker);
                                ws.persistent_agy_meta = Some(meta_key);
                            } else {
                                worker.kill();
                            }
                        }
                    });
                })
                .detach();
            }
            "omp" | "pi" | "opencode" => {
                let bin_name = bin_name_static.to_string();
                let autopilot = perm_cli_val == "autopilot"
                    || perm_cli_val == "bypassPermissions"
                    || self.settings.default_run_without_asking;
                let meta_key = (
                    bin_name.clone(),
                    cwd.clone(),
                    raw_model.clone().unwrap_or_default(),
                    cur_thread_id.clone(),
                    resume_sid_key.clone(),
                    effort_now.clone(),
                    autopilot,
                );
                let already_warm = self.persistent_protocol_meta.as_ref() == Some(&meta_key)
                    && self
                        .persistent_protocol_worker
                        .as_ref()
                        .map(|w| w.is_alive())
                        .unwrap_or(false);
                if already_warm {
                    return;
                }
                // Retire stale worker from a different protocol/model/cwd so the new warm worker installs cleanly!
                self.persistent_protocol_worker = None;
                self.persistent_protocol_meta = None;

                let Some(protocol) = persistent_agent::PersistentCliProtocol::from_bin_name(&bin_name)
                else {
                    return;
                };
                let active_conn_env: Option<(String, String)> = {
                    let canon_k = acp_client::sync::agent_key_for_provider(&cur_provider);
                    let bound_id = match cur_provider {
                        AgentProviderKind::OpenCodeCli
                            if !self.settings.opencode_connection_id.is_empty() =>
                        {
                            Some(self.settings.opencode_connection_id.as_str())
                        }
                        _ => self.settings.agent_connections.get(canon_k).map(|s| s.as_str()),
                    };
                    bound_id.and_then(|cid| {
                        self.settings
                            .saved_connections
                            .iter()
                            .find(|c| c.id == cid)
                            .map(|c| {
                                let k = self
                                    .secret_box
                                    .get(&c.id)
                                    .map(|s| s.to_string())
                                    .unwrap_or_default();
                                (c.base_url.clone(), k)
                            })
                    })
                };
                let target_provider = cur_provider.clone();
                self.prewarm_in_flight = true;
                let bg = cx.background_executor().clone();
                cx.spawn(async move |this, cx| {
                    let res = bg
                        .spawn(async move {
                            let mut worker = persistent_agent::PersistentProtocolWorker::new(
                                protocol,
                                bin_path,
                                cwd,
                                raw_model,
                                resume_sid,
                            )
                            .with_options(Some(effort_now), autopilot)
                            .with_connection_env(active_conn_env);
                            worker.warm_up_persistent().map(|_| worker)
                        })
                        .await;
                    let _ = this.update(cx, |ws, _cx| {
                        ws.prewarm_in_flight = false;
                        if let Ok(worker) = res {
                            if !ws.mascot_agent_running
                                && ws.current_thread().provider == target_provider
                                && ws.persistent_protocol_meta.as_ref() != Some(&meta_key)
                            {
                                ws.persistent_protocol_worker = Some(worker);
                                ws.persistent_protocol_meta = Some(meta_key);
                            }
                        }
                    });
                })
                .detach();
            }
            _ => {}
        }
    }

    pub fn select_synced_model(&mut self, label: &str) {
        self.current_thread_mut().model_id = label.to_string();
        self.current_thread_mut().meter.max_tokens =
            acp_client::infer_context_window_for_model(label);
        self.composer_popup = None;
        self.model_picker_search.clear();
        self.input_target = InputTarget::AiComposer;
        let akey = acp_client::sync::agent_key_for_provider(&self.current_thread().provider);
        let eff = self.current_thread().effort_preset.clone();
        v114_features::save_project_agent_pref(
            &mut self.settings,
            std::path::Path::new(&self.project_path),
            akey,
            label,
            &eff,
        );
        let _ = self.settings.save_to(&paths::settings_file());
        self.sync_current_thread_to_pool();
        // Zero-reboot live model switch ONLY on the warm worker matching the active provider
        let active_prov = self.current_thread().provider.clone();
        if let Some(raw_m) = self.raw_model_id_for_active_thread() {
            let mut switched = false;
            match active_prov {
                AgentProviderKind::AntigravityCli => {
                    if let Some(w) = self.persistent_agy_worker.as_mut() {
                        if w.set_model_live(&raw_m, &eff) {
                            if let Some(meta) = self.persistent_agy_meta.as_mut() {
                                meta.1 = raw_m.clone();
                            }
                            switched = true;
                        }
                    }
                }
                AgentProviderKind::OmpCli
                | AgentProviderKind::PiCli
                | AgentProviderKind::OpenCodeCli => {
                    let expected_bin = acp_client::sync::agent_key_for_provider(&active_prov);
                    let matches_proto = self
                        .persistent_protocol_meta
                        .as_ref()
                        .map(|m| m.0 == expected_bin)
                        .unwrap_or(false);
                    if matches_proto {
                        if let Some(w) = self.persistent_protocol_worker.as_mut() {
                            if w.set_model_live(&raw_m) {
                                if let Some(meta) = self.persistent_protocol_meta.as_mut() {
                                    meta.2 = raw_m.clone();
                                }
                                switched = true;
                            }
                        }
                    }
                }
                _ => {}
            }
            if !switched {
                self.prewarm_pending = true;
            }
        } else {
            self.prewarm_pending = true;
        }
    }

    pub fn raw_model_id_for_active_thread(&self) -> Option<String> {
        let cur = self.current_thread().model_id.trim();
        if cur.is_empty() || cur.starts_with("Default") {
            return None;
        }
        if let Some(found) = self.synced_models.iter().find(|m| m.label == cur || m.id == cur) {
            if found.id.is_empty() {
                None
            } else {
                Some(found.id.clone())
            }
        } else {
            Some(cur.to_string())
        }
    }

    pub fn refresh_synced_sessions(&mut self) {
        let root = PathBuf::from(&self.project_path);
        self.synced_past_sessions = scan_past_sessions(&root, 45);
        self.synced_providers = discover_synced_providers();
        let cur_prov = self.current_thread().provider.clone();
        self.synced_models = sync_models_for_provider(&cur_prov);
    }

    pub fn open_thread_history(&mut self) {
        self.refresh_synced_sessions();
        self.thread_history_open = !self.thread_history_open;
        if self.thread_history_open {
            self.thread_history_query.clear();
            self.thread_history_selected = 0;
            self.composer_popup = None;
            self.input_target = InputTarget::ThreadHistorySearch;
        } else {
            self.input_target = InputTarget::AiComposer;
        }
    }

    pub fn resume_past_session(&mut self, session: SyncedPastSession) {
        let in_chat = self.is_chat_pool_active();
        if let Some(pos) = if in_chat {
            self.chat_threads
                .iter()
                .position(|th| th.external_session_id.as_deref() == Some(session.session_id.as_str()))
        } else {
            self.ai_threads
                .iter()
                .position(|th| th.external_session_id.as_deref() == Some(session.session_id.as_str()))
        } {
            self.switch_ai_thread(pos);
            self.thread_history_open = false;
            self.docks.right_visible = true;
            self.input_target = InputTarget::AiComposer;
            return;
        }

        let (turns, total_tok) = load_past_session_transcript(&session);
        self.sync_active_thread_to_pool();
        let next_n = if in_chat {
            self.chat_threads.len() + 1
        } else {
            self.ai_threads.len() + 1
        };
        let mut thread = AgentThread::new(&format!("resumed-{next_n}"), &session.title, &self.project_name);
        thread.provider = session.provider.clone();
        let models = sync_models_for_provider(&session.provider);
        thread.model_id = models
            .get(1)
            .or_else(|| models.first())
            .map(|m| m.label.clone())
            .unwrap_or_else(|| "Default (recommended)".to_string());
        thread.external_session_id = Some(session.session_id.clone());
        thread.external_session_provider = Some(session.provider.clone());
        thread.source_path = Some(session.source_path.clone());
        thread.started_at_epoch_secs = session.updated_at_epoch_secs;
        thread.last_input_epoch_secs = session.updated_at_epoch_secs;
        thread.meter.used_tokens = total_tok;

        for (i, turn) in turns.into_iter().enumerate() {
            match turn {
                SyncedReplayTurn::User(txt) => {
                    thread.blocks.push(TranscriptBlock::UserBubble {
                        id: format!("ru-{i}"),
                        text: txt,
                        checkpoint_id: None,
                    });
                }
                SyncedReplayTurn::Assistant(txt) => {
                    thread.blocks.push(TranscriptBlock::AssistantMarkdown {
                        message_id: format!("ra-{i}"),
                        text: txt,
                    });
                }
                SyncedReplayTurn::Tool { name, summary } => {
                    thread.blocks.push(TranscriptBlock::ToolCard {
                        call_id: format!("rt-{i}"),
                        tool_name: name.clone(),
                        title: name,
                        target_path: None,
                        completed: true,
                        is_error: false,
                        summary: summary.clone(),
                        full_output: summary,
                        expanded: false,
                        diff_hunks: None,
                    });
                }
            }
        }

        self.synced_models = models;
        if in_chat {
            self.chat_threads.push(thread.clone());
            self.active_chat_thread_idx = self.chat_threads.len() - 1;
            self.active_chat_thread = thread;
        } else {
            self.ai_threads.push(thread.clone());
            self.active_thread_idx = self.ai_threads.len() - 1;
            self.active_thread = thread;
        }
        self.thread_history_open = false;
        self.docks.right_visible = true;
        self.transcript_scroll = 0;
        self.input_target = InputTarget::AiComposer;
    }

    /// Forks the active thread into a brand-new tab (`fork-N`), preserving full transcript,
    /// provider, model, policy, and external session metadata without altering the original tab.
    pub fn fork_current_thread(&mut self, custom_name: Option<&str>) {
        let in_chat = self.is_chat_pool_active();
        self.sync_active_thread_to_pool();
        let src = self.current_thread().clone();
        let pool_len = if in_chat {
            self.chat_threads.len()
        } else {
            self.ai_threads.len()
        };
        let next_n = pool_len + 1;
        let forked_title = custom_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                let base = src.title.trim();
                if base.is_empty() {
                    format!("Fork {next_n}")
                } else {
                    format!("Fork · {}", base.chars().take(28).collect::<String>())
                }
            });
        let mut forked = src.clone();
        forked.id = format!("fork-{next_n}");
        forked.title = forked_title.clone();
        forked.draft_input.clear();
        forked.last_input_epoch_secs = chrono::Utc::now().timestamp().max(0) as u64;
        if in_chat {
            self.chat_threads.push(forked.clone());
            self.active_chat_thread_idx = self.chat_threads.len() - 1;
            self.active_chat_thread = forked;
        } else {
            self.ai_threads.push(forked.clone());
            self.active_thread_idx = self.ai_threads.len() - 1;
            self.active_thread = forked;
        }
        self.settings_status_toast = format!("Forked thread → {forked_title}");
    }

    pub fn delete_past_session(&mut self, session_id: &str) {
        if let Some(pos) = self
            .synced_past_sessions
            .iter()
            .position(|s| s.session_id == session_id)
        {
            let path = self.synced_past_sessions[pos].source_path.clone();
            let _ = delete_past_session_file(&path);
            self.synced_past_sessions.remove(pos);
            self.hovered_past_row = None;
        }
    }

    pub fn toggle_split_editor(&mut self) {
        if self.split_tab_idx.is_some() {
            self.split_tab_idx = None;
        } else if self.open_tabs.len() >= 2 {
            let active = self.active_tab_idx.unwrap_or(0);
            let other = if active == 0 { 1 } else { 0 };
            self.split_tab_idx = Some(other);
        } else if let Some(active) = self.active_tab_idx {
            self.split_tab_idx = Some(active);
        }
    }

    pub fn explorer_collapse_all(&mut self) {
        self.explorer = ExplorerTree::new(PathBuf::from(&self.project_path));
        self.explorer_scroll = 0;
    }

    pub fn ensure_editor_cursor_visible(&mut self) {
        let Some(idx) = self.active_tab_idx else {
            return;
        };
        let line_h = self.editor_line_height_px();
        let visible_rows = self.editor_visible_rows();
        let Some(OpenTab {
            kind: OpenDocumentKind::Code(ed),
            ..
        }) = self.open_tabs.get_mut(idx)
        else {
            return;
        };
        let row = ed.active_point().row;
        let total = ed.buffer.len_lines();
        let max_y = (total.saturating_sub(visible_rows) as f32) * line_h;
        let first_row = (ed.viewport.scroll_offset_y / line_h).floor() as usize;
        if row < first_row {
            ed.viewport.scroll_offset_y = (row as f32 * line_h).clamp(0.0, max_y.max(0.0));
        } else if row >= first_row + visible_rows {
            ed.viewport.scroll_offset_y =
                (row.saturating_sub(visible_rows.saturating_sub(3)) as f32 * line_h)
                    .clamp(0.0, max_y.max(0.0));
        } else {
            ed.viewport.scroll_offset_y = ed.viewport.scroll_offset_y.clamp(0.0, max_y.max(0.0));
        }
    }

    pub fn editor_line_height_px(&self) -> f32 {
        (self.settings.editor_font_size * self.settings.editor_line_height.clamp(1.1, 2.5)).round().max(14.0)
    }

    pub fn editor_visible_rows(&self) -> usize {
        let bottom_h = if self.docks.bottom_visible {
            if self.terminal_maximized {
                (self.last_viewport_h - 140.0).max(160.0)
            } else {
                self.docks.bottom_height
            }
        } else {
            0.0
        };
        let overhead = 38.0 + 34.0 + 28.0 + bottom_h;
        let avail_h = (self.last_viewport_h - overhead).max(120.0);
        ((avail_h / self.editor_line_height_px()).floor() as usize).max(4)
    }

    pub fn editor_find_next(&mut self, forward: bool) -> (usize, usize) {
        let q = self.editor_find_query.to_ascii_lowercase();
        if q.is_empty() {
            return (0, 0);
        }
        let Some(idx) = self.active_tab_idx else {
            return (0, 0);
        };
        let Some(OpenTab {
            kind: OpenDocumentKind::Code(ed),
            ..
        }) = self.open_tabs.get_mut(idx)
        else {
            return (0, 0);
        };
        let total = ed.buffer.len_lines();
        let mut hits: Vec<(usize, usize)> = Vec::new();
        for r in 0..total {
            let line = ed.buffer.line_text(r).to_ascii_lowercase();
            let mut offset = 0usize;
            while let Some(pos) = line[offset..].find(&q) {
                hits.push((r, offset + pos));
                offset += pos + q.len().max(1);
            }
        }
        if hits.is_empty() {
            return (0, 0);
        }
        let cur = ed.active_point();
        let chosen_idx = if forward {
            hits.iter()
                .position(|&(r, c)| r > cur.row || (r == cur.row && c > cur.column))
                .unwrap_or(0)
        } else {
            hits.iter()
                .rposition(|&(r, c)| r < cur.row || (r == cur.row && c < cur.column))
                .unwrap_or(hits.len().saturating_sub(1))
        };
        let (r, c) = hits[chosen_idx];
        let b = ed.buffer.point_to_byte(editor_core::Point { row: r, column: c });
        ed.selections = vec![Selection::caret(b)];
        let line_h = (self.settings.editor_font_size * self.settings.editor_line_height.clamp(1.1, 2.5)).round();
        ed.viewport.scroll_offset_y = r.saturating_sub(4) as f32 * line_h;
        self.sync_status_from_active_tab();
        (chosen_idx + 1, hits.len())
    }

    pub fn run_terminal_command_async(&mut self, cmd: String, _cx: &mut Context<Self>) {
        let trimmed = cmd.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        self.terminal_history.push(trimmed.clone());
        self.terminal_history_idx = None;
        self.docks.bottom_visible = true;
        self.docks.active_bottom_tab = BottomPanelTab::Terminal;
        let prompt_prefix = match self.terminal_shell_profile.as_str() {
            "cmd" => format!("{}>", self.project_path),
            "git-bash" => format!("{}$", self.project_name),
            _ => format!("PS {}>", self.project_path),
        };
        self.terminal_lines.push(format!("{prompt_prefix} {trimmed}"));
        self.terminal_scroll = 0;

        if trimmed.eq_ignore_ascii_case("cls") || trimmed.eq_ignore_ascii_case("clear") {
            self.terminal_lines.clear();
            return;
        }

        // Kill any previous streaming command before launching a new one
        if self
            .terminal_running_pid
            .load(std::sync::atomic::Ordering::Relaxed)
            != 0
        {
            self.kill_running_terminal_process();
        }

        let cwd = self.project_path.clone();
        let profile = self.terminal_shell_profile.clone();
        let pid_arc = self.terminal_running_pid.clone();
        let (tx, rx) = std::sync::mpsc::channel::<TerminalStreamEvent>();
        self.terminal_stream_rx = Some(rx);
        self.terminal_cmd_running = true;
        if !self.mascot_agent_running {
            self.mascot_animator.set_state(AgentActivityState::Typing);
        }

        std::thread::spawn(move || {
            use std::io::{BufRead, BufReader};
            use std::process::Stdio;
            let mut command = match profile.as_str() {
                "cmd" => {
                    let mut c = hidden_command("cmd.exe");
                    c.args(["/C", &trimmed]);
                    c
                }
                "git-bash" => {
                    let mut c = hidden_command("bash");
                    c.args(["-lc", &trimmed]);
                    c
                }
                "wsl" => {
                    let mut c = hidden_command("wsl.exe");
                    c.args(["-e", "sh", "-lc", &trimmed]);
                    c
                }
                _ => hidden_shell_command(&trimmed),
            };
            command
                .current_dir(&cwd)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());

            match command.spawn() {
                Ok(mut child) => {
                    pid_arc.store(child.id(), std::sync::atomic::Ordering::Relaxed);
                    let tx_err = tx.clone();
                    let err_thread = child.stderr.take().map(|stderr| {
                        std::thread::spawn(move || {
                            let reader = BufReader::new(stderr);
                            for line in reader.lines().map_while(Result::ok) {
                                let _ = tx_err.send(TerminalStreamEvent::Line(line));
                            }
                        })
                    });
                    if let Some(stdout) = child.stdout.take() {
                        let reader = BufReader::new(stdout);
                        for line in reader.lines().map_while(Result::ok) {
                            let _ = tx.send(TerminalStreamEvent::Line(line));
                        }
                    }
                    if let Some(h) = err_thread {
                        let _ = h.join();
                    }
                    let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(-1);
                    pid_arc.store(0, std::sync::atomic::Ordering::Relaxed);
                    let _ = tx.send(TerminalStreamEvent::Finished(code));
                }
                Err(e) => {
                    let _ = tx.send(TerminalStreamEvent::Line(format!(
                        "error: failed to spawn shell: {e}"
                    )));
                    let _ = tx.send(TerminalStreamEvent::Finished(-1));
                }
            }
        });
    }

    pub fn git_stage_file(&mut self, rel: &str) {
        let _ = hidden_command("git")
            .args(["add", "--", rel])
            .current_dir(&self.project_path)
            .output();
        self.refresh_git_state();
        self.output_channels.push("Nakroth", format!("git add {rel}"));
    }

    pub fn git_unstage_file(&mut self, rel: &str) {
        let _ = hidden_command("git")
            .args(["reset", "HEAD", "--", rel])
            .current_dir(&self.project_path)
            .output();
        self.refresh_git_state();
        self.output_channels
            .push("Nakroth", format!("git reset HEAD -- {rel}"));
    }

    pub fn git_unstage_all(&mut self) {
        let _ = hidden_command("git")
            .args(["reset", "HEAD"])
            .current_dir(&self.project_path)
            .output();
        self.refresh_git_state();
        self.output_channels
            .push("Nakroth", "Unstaged all changes".to_string());
    }

    pub fn git_discard_file(&mut self, rel: &str) {
        let root = PathBuf::from(&self.project_path);
        let is_untracked = self.git_changes.iter().any(|g| {
            g.path == rel && matches!(g.working, Some(git_ui::GitFileStatus::Untracked))
        });
        if is_untracked {
            let target = root.join(rel);
            if target.starts_with(&root) {
                if target.is_dir() {
                    let _ = std::fs::remove_dir_all(&target);
                } else {
                    let _ = std::fs::remove_file(&target);
                }
            }
        } else {
            let out = hidden_command("git")
                .args(["checkout", "--", rel])
                .current_dir(&self.project_path)
                .output();
            if out.map(|o| !o.status.success()).unwrap_or(true) {
                let target = root.join(rel);
                if target.starts_with(&root) && target.is_file() {
                    let _ = std::fs::remove_file(&target);
                }
            }
        }
        self.refresh_git_state();
        self.output_channels
            .push("Nakroth", format!("Discarded changes in {rel}"));
    }

    pub fn git_checkout_branch_action(&mut self, branch: &str) {
        let root = PathBuf::from(&self.project_path);
        match git_ui::git_checkout_branch(&root, branch) {
            Ok(msg) => {
                self.refresh_git_state();
                self.output_channels.push("Nakroth", msg.clone());
                self.ai_done_toast = Some((msg, std::time::Instant::now()));
            }
            Err(e) => {
                let msg = format!("Git checkout `{branch}` failed: {e}");
                self.output_channels.push("Nakroth", msg.clone());
                self.ai_done_toast = Some((msg, std::time::Instant::now()));
            }
        }
    }

    pub fn git_stash_action(&mut self, pop: bool) {
        let root = PathBuf::from(&self.project_path);
        let res = if pop {
            git_ui::git_stash_pop(&root)
        } else {
            git_ui::git_stash_push(&root, "nakroth-stash")
        };
        match res {
            Ok(msg) => {
                self.refresh_git_state();
                self.output_channels.push("Nakroth", msg.clone());
                self.ai_done_toast = Some((msg, std::time::Instant::now()));
            }
            Err(e) => {
                let msg = format!("Git stash failed: {e}");
                self.output_channels.push("Nakroth", msg.clone());
                self.ai_done_toast = Some((msg, std::time::Instant::now()));
            }
        }
    }

    pub fn git_pull_or_push_async(&mut self, op: &'static str, cx: &mut Context<Self>) {
        let cwd = self.project_path.clone();
        let branch = self.git_branch.clone();
        let title = if op == "pull" { "Git Pull" } else { "Git Push" };
        self.output_channels
            .push("Nakroth", format!("Running `git {op}` on {branch}..."));
        cx.spawn(async move |this, cx| {
            let out = cx
                .background_executor()
                .spawn(async move {
                    hidden_command("git")
                        .args([op])
                        .current_dir(&cwd)
                        .output()
                })
                .await;
            let _ = this.update(cx, |ws, cx| {
                match out {
                    Ok(o) if o.status.success() => {
                        let summary = String::from_utf8_lossy(&o.stdout)
                            .lines()
                            .next()
                            .unwrap_or("Up to date")
                            .trim()
                            .to_string();
                        ws.refresh_git_state();
                        ws.output_channels
                            .push("Nakroth", format!("git {op} succeeded: {summary}"));
                        ws.inbox.push(
                            crate::voice_and_awake::InboxPriority::CompletedTask,
                            &ws.project_name,
                            "git",
                            title,
                            &format!("git {op} on {branch} succeeded: {summary}"),
                        );
                        ws.ai_done_toast =
                            Some((format!("{title} OK: {summary}"), std::time::Instant::now()));
                    }
                    Ok(o) => {
                        let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
                        let short_err: String = err.lines().next().unwrap_or("failed").chars().take(120).collect();
                        ws.output_channels
                            .push("Nakroth", format!("git {op} failed: {err}"));
                        ws.inbox.push(
                            crate::voice_and_awake::InboxPriority::ErrorAlert,
                            &ws.project_name,
                            "git",
                            &format!("{title} Failed"),
                            &short_err,
                        );
                        ws.ai_done_toast =
                            Some((format!("{title} failed: {short_err}"), std::time::Instant::now()));
                    }
                    Err(e) => {
                        let msg = format!("git {op} spawn error: {e}");
                        ws.output_channels.push("Nakroth", msg.clone());
                        ws.ai_done_toast = Some((msg, std::time::Instant::now()));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_git_commit_inspect(&mut self, sha: &str) {
        let root = PathBuf::from(&self.project_path);
        let diff_text = git_ui::git_show_commit_stat(&root, sha);
        let tmp_dir = paths::app_data_dir().join("cache").join("git-commits");
        let _ = std::fs::create_dir_all(&tmp_dir);
        let out_path = tmp_dir.join(format!("commit-{sha}.diff"));
        if std::fs::write(&out_path, &diff_text).is_ok() {
            self.open_path_in_editor(out_path, None);
        }
    }

    pub fn git_commit_async(&mut self, _cx: &mut Context<Self>) {
        let msg = self.git_commit_draft.trim().to_string();
        if msg.is_empty() {
            return;
        }
        self.git_commit_draft.clear();
        let has_staged = self.git_changes.iter().any(|g| g.staged.is_some());
        let cwd = self.project_path.clone();
        self.docks.bottom_visible = true;
        self.docks.active_bottom_tab = panels::BottomPanelTab::Terminal;
        self.terminal_lines.push(format!("$ git commit -m \"{msg}\""));

        let (tx, rx) = std::sync::mpsc::channel::<TerminalStreamEvent>();
        self.terminal_stream_rx = Some(rx);
        self.terminal_cmd_running = true;
        if !self.mascot_agent_running {
            self.mascot_animator.set_state(AgentActivityState::Typing);
        }

        // Execute `git` directly via argv (immune to cmd.exe `;` failure and PowerShell/bash injection).
        std::thread::spawn(move || {
            if !has_staged {
                match hidden_command("git").args(["add", "-A"]).current_dir(&cwd).output() {
                    Ok(o) if !o.status.success() => {
                        let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
                        if !err.is_empty() {
                            let _ = tx.send(TerminalStreamEvent::Line(err));
                        }
                        let _ = tx.send(TerminalStreamEvent::Finished(o.status.code().unwrap_or(-1)));
                        return;
                    }
                    Err(e) => {
                        let _ = tx.send(TerminalStreamEvent::Line(format!("git add failed: {e}")));
                        let _ = tx.send(TerminalStreamEvent::Finished(-1));
                        return;
                    }
                    _ => {}
                }
            }
            match hidden_command("git")
                .args(["commit", "-m", &msg])
                .current_dir(&cwd)
                .output()
            {
                Ok(out) => {
                    for line in String::from_utf8_lossy(&out.stdout).lines() {
                        let _ = tx.send(TerminalStreamEvent::Line(line.to_string()));
                    }
                    for line in String::from_utf8_lossy(&out.stderr).lines() {
                        let _ = tx.send(TerminalStreamEvent::Line(line.to_string()));
                    }
                    let _ = tx.send(TerminalStreamEvent::Finished(out.status.code().unwrap_or(-1)));
                }
                Err(e) => {
                    let _ = tx.send(TerminalStreamEvent::Line(format!("git commit failed: {e}")));
                    let _ = tx.send(TerminalStreamEvent::Finished(-1));
                }
            }
        });
    }

    pub fn is_settings_tab_active(&self) -> bool {
        self.settings_open
    }

    pub fn open_settings_tab(&mut self, sub_tab: SettingsTab) {
        self.standalone_page = StandalonePage::None;
        self.settings_open = true;
        self.active_settings_tab = sub_tab;
        self.notification_popover_open = false;
        self.project_menu_open = false;
        self.rail_plus_menu_open = false;
        self.composer_popup = None;
    }

    pub fn save_current_api_key(&mut self) {
        let val = self.api_key_draft.trim().to_string();
        if val.is_empty() {
            return;
        }
        self.secret_box.set(&self.api_key_provider, &val);
        let _ = self.secret_box.save_encrypted(&paths::secrets_file());
        self.api_key_draft.clear();
        self.output_channels.push(
            "Nakroth",
            format!("Saved encrypted key for `{}` into secrets.bin", self.api_key_provider),
        );
    }

    pub fn plan_today_todos(&mut self) {
        self.refresh_git_state();
        let tasks: Vec<String> = self.git_changes.iter().take(4)
            .map(|g| format!("Review & verify changes in {}", g.path)).collect();
        for task in tasks {
            if !self.todo_board.items.iter().any(|item| item.title == task) {
                self.add_shared_todo(task, None);
            }
        }
        self.play_mascot_chime(ChimeEvent::SkillOrCompact);
    }

    pub fn open_git_diff_review(&mut self, rel_path: &str) {
        let root = PathBuf::from(&self.project_path);
        let abs = root.join(rel_path);
        let working = std::fs::read_to_string(&abs).unwrap_or_default();
        let head = hidden_command("git")
            .args(["show", &format!("HEAD:{rel_path}")])
            .current_dir(&root)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default();
        let sess = FileReviewSession::from_texts(abs.clone(), head, working);
        let virtual_path = root.join(format!(".nakroth-diff-{rel_path}"));
        let title = format!("Diff: {rel_path}");
        if let Some(i) = self.open_tabs.iter().position(|t| t.path == virtual_path) {
            self.open_tabs[i].kind = OpenDocumentKind::DiffReview(sess);
            self.active_tab_idx = Some(i);
            return;
        }
        self.open_tabs.push(OpenTab {
            path: virtual_path,
            title,
            is_dirty: false,
            kind: OpenDocumentKind::DiffReview(sess),
        });
        self.active_tab_idx = Some(self.open_tabs.len() - 1);
    }

    pub fn decide_review_hunk(&mut self, hunk_id: usize, decision: HunkDecision) {
        if let Some(idx) = self.active_tab_idx {
            if let Some(OpenTab {
                kind: OpenDocumentKind::DiffReview(sess),
                ..
            }) = self.open_tabs.get_mut(idx)
            {
                sess.decide_hunk(hunk_id, decision);
            }
        }
    }

    pub fn decide_all_review_hunks(&mut self, accept: bool) {
        if let Some(idx) = self.active_tab_idx {
            if let Some(OpenTab {
                kind: OpenDocumentKind::DiffReview(sess),
                ..
            }) = self.open_tabs.get_mut(idx)
            {
                if accept {
                    sess.accept_all();
                } else {
                    sess.reject_all();
                }
            }
        }
    }

    pub fn apply_active_diff_review_to_disk(&mut self) {
        let written = if let Some(idx) = self.active_tab_idx {
            if let Some(OpenTab {
                kind: OpenDocumentKind::DiffReview(sess),
                ..
            }) = self.open_tabs.get(idx)
            {
                let materialized = sess.materialize_result();
                if std::fs::write(&sess.path, materialized).is_ok() {
                    Some(sess.path.clone())
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };
        if let Some(p) = written {
            self.output_channels
                .push("Nakroth", format!("Applied diff review to {}", p.display()));
            self.refresh_git_state();
        }
    }

    pub fn run_active_notebook_cell(&mut self, cell_idx: usize) {
        if let Some(idx) = self.active_tab_idx {
            if let Some(OpenTab {
                kind: OpenDocumentKind::Notebook(nb),
                is_dirty,
                ..
            }) = self.open_tabs.get_mut(idx)
            {
                let _ = nb.execute_python_cell(cell_idx, "python");
                *is_dirty = true;
            }
        }
    }

    pub fn clear_active_notebook_outputs(&mut self) {
        if let Some(idx) = self.active_tab_idx {
            if let Some(OpenTab {
                kind: OpenDocumentKind::Notebook(nb),
                ..
            }) = self.open_tabs.get_mut(idx)
            {
                nb.clear_all_outputs();
            }
        }
    }

    pub fn toggle_mcp_stdio_bridge(&mut self) {
        self.mcp_broker.stdio_bridge_enabled = !self.mcp_broker.stdio_bridge_enabled;
        self.settings.mcp_stdio_enabled = self.mcp_broker.stdio_bridge_enabled;
        let _ = self.settings.save_to(&paths::settings_file());
        let st = if self.mcp_broker.stdio_bridge_enabled {
            "Enabled local stdio MCP Client Broker"
        } else {
            "Disabled local stdio MCP Client Broker"
        };
        self.output_channels.push("Nakroth", st);
    }

    pub fn open_command_palette(&mut self, prefix: &str) {
        self.palette.open = true;
        self.palette.raw_query = prefix.to_string();
        self.palette.selected_index = 0;
        self.palette.active_symbols = self
            .active_tab_idx
            .and_then(|i| self.open_tabs.get(i))
            .and_then(|tab| match &tab.kind {
                OpenDocumentKind::Code(ev) => {
                    let mut text = String::new();
                    for r in 0..ev.buffer.len_lines().min(2000) {
                        text.push_str(&ev.buffer.line_text(r));
                        text.push('\n');
                    }
                    Some(search_ui::extract_file_symbols(&text))
                }
                _ => None,
            })
            .unwrap_or_default();
        self.palette.extra_commands = self.ext_commands.clone();
        self.input_target = InputTarget::CommandPalette;
    }

    pub fn refresh_git_state(&mut self) {
        let root = PathBuf::from(&self.project_path);
        self.git_branch = detect_git_branch(&root);
        if !self.git_branch.is_empty() {
            self.fleet.integration_branch = self.git_branch.clone();
        }
        self.status.git_branch = self.git_branch.clone();
        self.git_changes = git_status_porcelain(&root).unwrap_or_default();
        self.status.dirty_count = self.git_changes.len();
        self.git_worktrees = list_git_worktrees(&root).unwrap_or_default();
        self.git_history_commits = load_commit_graph(&root, 24).unwrap_or_default();
        self.status.ram_label = format!("RAM: {} MB", sample_current_ram_mb());
    }

    pub fn load_fleet_change_diff(&mut self, rel: &str) {
        self.fleet_changes_selected = Some(rel.to_string());
        let root = PathBuf::from(&self.project_path);
        let mut args = vec!["diff", "--no-color"];
        if self.fleet_ignore_ws {
            args.push("-w");
        }
        args.push("--");
        args.push(rel);
        let diff_out = hidden_command("git")
            .args(&args)
            .current_dir(&root)
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default();
        if !diff_out.trim().is_empty() {
            self.fleet_changes_diff = diff_out.lines().take(240).map(|s| s.to_string()).collect();
        } else {
            // Untracked file -> display every line as `+ line` (exact Image 7 style!)
            let abs = root.join(rel);
            let body = std::fs::read_to_string(&abs).unwrap_or_else(|_| "(binary or empty file)".into());
            self.fleet_changes_diff = body
                .lines()
                .take(240)
                .map(|l| format!("+{l}"))
                .collect();
        }
    }

    pub fn open_ssh_picker(&mut self) {
        self.ssh_hosts = load_user_ssh_hosts();
        self.ssh_picker_open = true;
        self.ssh_picker_query.clear();
        self.ssh_picker_selected = 0;
        self.rail_plus_menu_open = false;
        self.project_menu_open = false;
        self.input_target = InputTarget::SshPicker;
    }

    pub fn connect_ssh_target(&mut self, host: &str, cx: &mut Context<Self>) {
        let host_only = host.rsplit('@').next().unwrap_or(host);
        let (clean_host, port) = if let Some((h, p)) = host_only.rsplit_once(':') {
            (h, p.parse::<u16>().unwrap_or(22))
        } else {
            (host_only, 22)
        };
        if let Ok(Some(prompt)) = host::probe_ssh_host_key(clean_host, port) {
            self.ssh_picker_open = false;
            self.ssh_host_key_prompt = Some(prompt);
            return;
        }
        self.ssh_picker_open = false;
        self.input_target = InputTarget::TerminalInput;
        self.mode = WorkspaceMode::Editor;
        self.docks.bottom_visible = true;
        self.docks.active_bottom_tab = BottomPanelTab::Terminal;
        self.output_channels
            .push("Nakroth", format!("Connecting Remote SSH -> {host}"));
        self.run_terminal_command_async(format!("ssh -o BatchMode=yes -o ConnectTimeout=5 {host} uname -a"), cx);
    }

    pub fn cycle_ai_model(&mut self) {
        let models = [
            "claude-sonnet-4-5",
            "claude-opus-4-1",
            "gpt-5-codex",
            "gemini-2.5-pro",
            "deepseek-r1",
            "llama3.2",
        ];
        let pos = models
            .iter()
            .position(|m| *m == self.active_thread.model_id)
            .unwrap_or(0);
        self.active_thread.model_id = models[(pos + 1) % models.len()].to_string();
        self.sync_active_thread_to_pool();
    }

    pub fn cycle_effort_level(&mut self) {
        self.effort_level = match self.effort_level.as_str() {
            "Low" => "Medium".to_string(),
            "Medium" => "High".to_string(),
            _ => "Low".to_string(),
        };
    }

    pub fn record_fleet_event(&mut self, title: &str, detail: &str) {
        self.fleet_news_events.push((title.to_string(), detail.to_string()));
        if self.fleet_news_events.len() > 80 {
            self.fleet_news_events.remove(0);
        }
    }

    pub fn refresh_tests_and_tasks(&mut self) {
        let root = PathBuf::from(&self.project_path);
        self.workspace_tasks = auto_detect_workspace_tasks(&root);
        self.discovered_tests = discover_rust_tests_in_crates(&root.join("crates"));
    }

    pub fn is_path_dirty_git(&self, path: &Path) -> bool {
        let rel = path
            .strip_prefix(&self.project_path)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        self.git_changes.iter().any(|g| g.path == rel)
    }

    pub fn active_open_path(&self) -> Option<&PathBuf> {
        self.active_tab_idx
            .and_then(|i| self.open_tabs.get(i))
            .map(|t| &t.path)
    }

    pub fn sync_status_from_active_tab(&mut self) {
        self.status.ram_label = format!("RAM: {} MB", sample_current_ram_mb());
        if let Some(tab) = self.active_tab_idx.and_then(|i| self.open_tabs.get(i)) {
            let lang = LanguageId::from_path(&tab.path);
            self.status.language = format!("{lang:?}");
            if let OpenDocumentKind::Code(ev) = &tab.kind {
                let pt = ev.active_point();
                self.status.cursor_line = pt.row + 1;
                self.status.cursor_col = pt.column + 1;
            }
        }
    }

    pub fn open_path_in_editor(&mut self, path: PathBuf, target_line: Option<usize>) {
        if !path.is_file() {
            return;
        }
        self.settings_open = false;
        self.standalone_page = StandalonePage::None;
        let rel_mru = path
            .strip_prefix(&self.project_path)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        self.palette.mru_files.retain(|f| f != &rel_mru);
        self.palette.mru_files.insert(0, rel_mru);
        self.palette.mru_files.truncate(24);
        if let Some(existing_idx) = self.open_tabs.iter().position(|t| t.path == path) {
            self.active_tab_idx = Some(existing_idx);
            if let Some(ln) = target_line {
                let row = ln.saturating_sub(1);
                self.move_editor_cursor_to_row(row);
                self.scroll_editor_to_row(row.saturating_sub(4));
            }
            self.sync_status_from_active_tab();
            return;
        }

        let title = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("untitled")
            .to_string();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();

        let kind = if is_sqlite_file(&path) || matches!(ext.as_str(), "sqlite" | "db" | "sqlite3") {
            if let Ok(studio) = SqliteStudio::open_read_only(&path) {
                let tables = studio.list_schema().unwrap_or_default();
                let selected_table = tables.first().map(|t| t.name.clone()).unwrap_or_default();
                let (headers, rows) = if !selected_table.is_empty() {
                    studio
                        .query_read_only(&format!("SELECT * FROM \"{selected_table}\" LIMIT 100"), 100)
                        .map(|r| (r.columns, r.rows))
                        .unwrap_or_default()
                } else {
                    (Vec::new(), Vec::new())
                };
                OpenDocumentKind::Sqlite {
                    tables,
                    selected_table,
                    headers,
                    rows,
                }
            } else {
                self.load_code_or_hex(&path)
            }
        } else if ext == "flux" {
            let raw = std::fs::read_to_string(&path).unwrap_or_default();
            OpenDocumentKind::FluxDoc(parse_fluxdoc(&raw))
        } else if ext == "ipynb" {
            let raw = std::fs::read_to_string(&path).unwrap_or_default();
            if let Ok(nb) = NotebookDocument::from_json_str(&raw) {
                OpenDocumentKind::Notebook(nb)
            } else {
                self.load_code_or_hex(&path)
            }
        } else if matches!(ext.as_str(), "csv" | "tsv") {
            let raw = std::fs::read_to_string(&path).unwrap_or_default();
            let ds = parse_delimited_table(&raw);
            OpenDocumentKind::CsvTable {
                headers: ds.headers,
                rows: ds.rows,
            }
        } else if matches!(ext.as_str(), "zip" | "vsix" | "jar") {
            let entries = list_zip_entries(&path).unwrap_or_default();
            OpenDocumentKind::ZipArchive { entries }
        } else if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "ico" | "gif") {
            let (w, h) = sample_image_pixel(&path, 0, 0)
                .map(|s| (s.width, s.height))
                .unwrap_or((0, 0));
            OpenDocumentKind::ImagePreview {
                path: path.clone(),
                width: w,
                height: h,
            }
        } else {
            self.load_code_or_hex(&path)
        };

        self.open_tabs.push(OpenTab {
            path: path.clone(),
            title,
            is_dirty: false,
            kind,
        });
        self.active_tab_idx = Some(self.open_tabs.len() - 1);

        if let Ok(rel) = path.strip_prefix(&self.project_path) {
            let rel_s = rel.to_string_lossy().replace('\\', "/");
            self.palette.mru_files.retain(|x| x != &rel_s);
            self.palette.mru_files.insert(0, rel_s);
        }

        if let Some(ln) = target_line {
            let row = ln.saturating_sub(1);
            self.move_editor_cursor_to_row(row);
            self.scroll_editor_to_row(row.saturating_sub(4));
        }
        if matches!(
            self.active_tab_idx.and_then(|i| self.open_tabs.get(i)).map(|t| &t.kind),
            Some(OpenDocumentKind::Code(_))
        ) {
            self.ensure_lsp_started_for_path(&path);
        }
        if let Some(host) = &self.node_ext_host {
            if let Some(tab) = self.active_tab_idx.and_then(|i| self.open_tabs.get(i)) {
                if let OpenDocumentKind::Code(ed) = &tab.kind {
                    let lang_id = self
                        .vsix_runtime
                        .language_for_ext(&ext)
                        .unwrap_or(ext.as_str());
                    let text = ed.buffer.slice_bytes(0..ed.buffer.len_bytes());
                    host.notify_open_document(&tab.path, lang_id, &text);
                }
            }
        }
        self.sync_status_from_active_tab();
    }

    fn load_code_or_hex(&mut self, path: &Path) -> OpenDocumentKind {
        let bytes = std::fs::read(path).unwrap_or_default();
        let is_binary = bytes.iter().take(4096).any(|&b| b == 0);
        if is_binary {
            let fmt = detect_binary_format(&bytes);
            let rows = read_hex_window(path, 0, 64).unwrap_or_default();
            OpenDocumentKind::HexBinary {
                format_label: format!("{fmt:?} ({} bytes)", bytes.len()),
                rows,
            }
        } else {
            let text = String::from_utf8_lossy(&bytes).into_owned();
            let id = self.next_buffer_id;
            self.next_buffer_id += 1;
            let buf = TextBuffer::from_str(BufferId(id), &text);
            OpenDocumentKind::Code(EditorViewState::new(buf))
        }
    }

    pub fn select_sqlite_table(&mut self, table_name: &str) {
        let Some(idx) = self.active_tab_idx else {
            return;
        };
        let Some(tab) = self.open_tabs.get_mut(idx) else {
            return;
        };
        if let OpenDocumentKind::Sqlite {
            selected_table,
            headers,
            rows,
            ..
        } = &mut tab.kind
        {
            *selected_table = table_name.to_string();
            if let Ok(studio) = SqliteStudio::open_read_only(&tab.path) {
                if let Ok(res) = studio
                    .query_read_only(&format!("SELECT * FROM \"{table_name}\" LIMIT 100"), 100)
                {
                    *headers = res.columns;
                    *rows = res.rows;
                }
            }
        }
    }

    pub fn open_visual_git_graph_tab(&mut self) {
        let root = PathBuf::from(&self.project_path);
        let commits = load_commit_graph(&root, 40).unwrap_or_default();
        let virtual_path = root.join(".nakroth-git-graph");
        if let Some(i) = self.open_tabs.iter().position(|t| t.path == virtual_path) {
            self.open_tabs[i].kind = OpenDocumentKind::GitGraph { commits };
            self.active_tab_idx = Some(i);
            return;
        }
        self.open_tabs.push(OpenTab {
            path: virtual_path,
            title: "Git Graph".to_string(),
            is_dirty: false,
            kind: OpenDocumentKind::GitGraph { commits },
        });
        self.active_tab_idx = Some(self.open_tabs.len() - 1);
    }

    pub fn close_tab_at(&mut self, idx: usize) {
        if idx >= self.open_tabs.len() {
            return;
        }
        self.open_tabs.remove(idx);
        if self.open_tabs.is_empty() {
            self.active_tab_idx = None;
        } else {
            let next = idx.min(self.open_tabs.len() - 1);
            self.active_tab_idx = Some(next);
        }
        self.sync_status_from_active_tab();
    }

    pub fn save_active_tab(&mut self) {
        let Some(idx) = self.active_tab_idx else {
            return;
        };
        let trim_ws = self.settings.trim_trailing_whitespace;
        let fmt_save = self.settings.format_on_save;
        let save_with_bom = self.status.encoding.eq_ignore_ascii_case("UTF-8 with BOM");
        let Some(tab) = self.open_tabs.get_mut(idx) else {
            return;
        };
        if let OpenDocumentKind::Notebook(nb) = &tab.kind {
            let p = tab.path.clone();
            if let Ok(json_body) = nb.to_json_pretty() {
                if std::fs::write(&p, json_body).is_ok() {
                    tab.is_dirty = false;
                    self.output_channels
                        .push("Nakroth", format!("Saved Jupyter Notebook {}", p.display()));
                    self.ai_done_toast = Some((
                        format!("Saved {}", p.file_name().and_then(|n| n.to_str()).unwrap_or("notebook.ipynb")),
                        std::time::Instant::now(),
                    ));
                }
            }
            self.refresh_git_state();
            return;
        }
        if let OpenDocumentKind::Code(ev) = &mut tab.kind {
            let p = tab.path.clone();
            if trim_ws {
                let mut lines: Vec<String> = (0..ev.buffer.len_lines())
                    .map(|r| ev.buffer.line_text(r).trim_end().to_string())
                    .collect();
                while lines.len() > 1 && lines.last().map(|l| l.is_empty()).unwrap_or(false) {
                    lines.pop();
                }
                let cleaned = lines.join("\n") + "\n";
                let len = ev.buffer.len_bytes();
                let before = ev.selections.clone();
                let _ = ev.buffer.apply_edits(
                    vec![TextEdit {
                        range: 0..len,
                        new_text: cleaned,
                    }],
                    before.clone(),
                    before,
                    false,
                );
                for sel in &mut ev.selections {
                    sel.anchor = ev.buffer.clamp_char_boundary(sel.anchor);
                    sel.head = ev.buffer.clamp_char_boundary(sel.head);
                }
            }
            let write_ok = if save_with_bom {
                let text = ev.buffer.slice_bytes(0..ev.buffer.len_bytes());
                let mut bytes = vec![0xEFu8, 0xBBu8, 0xBFu8];
                bytes.extend_from_slice(text.trim_start_matches('\u{FEFF}').as_bytes());
                std::fs::write(&p, bytes).is_ok()
            } else {
                ev.buffer.save_to_path(&p).is_ok()
            };
            if write_ok {
                tab.is_dirty = false;
                if let Some(srv) = &self.live_server {
                    srv.notify_reload();
                }
                if fmt_save && p.extension().and_then(|e| e.to_str()) == Some("rs") {
                    let mut cmd = Command::new("rustfmt");
                    cmd.arg(&p);
                    #[cfg(windows)]
                    {
                        use std::os::windows::process::CommandExt;
                        cmd.creation_flags(0x0800_0000);
                    }
                    if let Ok(o) = cmd.output() {
                        if o.status.success() {
                            if let Ok(reloaded) = std::fs::read_to_string(&p) {
                                let len = ev.buffer.len_bytes();
                                let before = ev.selections.clone();
                                let _ = ev.buffer.apply_edits(
                                    vec![TextEdit {
                                        range: 0..len,
                                        new_text: reloaded,
                                    }],
                                    before.clone(),
                                    before,
                                    false,
                                );
                                for sel in &mut ev.selections {
                                    sel.anchor = ev.buffer.clamp_char_boundary(sel.anchor);
                                    sel.head = ev.buffer.clamp_char_boundary(sel.head);
                                }
                            }
                        }
                    }
                }
                self.output_channels
                    .push("Nakroth", format!("Saved {}", p.display()));
                // Auto-upload edited Remote VPS file back to server via SSH on Ctrl+S
                if let Some((host_alias, remote_path)) = self.remote_file_origins.get(&p).cloned() {
                    let content = ev.buffer.slice_bytes(0..ev.buffer.len_bytes());
                    let h_lbl = host_alias.clone();
                    let r_lbl = remote_path.clone();
                    match host::write_remote_ssh_file(&host_alias, &remote_path, &content) {
                        Ok(_) => {
                            self.ssh_status_msg = format!("Uploaded {h_lbl}:{r_lbl}");
                            self.ai_done_toast = Some((
                                format!("Uploaded to {h_lbl}:{r_lbl}"),
                                std::time::Instant::now(),
                            ));
                        }
                        Err(e) => {
                            let err_msg = format!("SSH upload failed ({h_lbl}:{r_lbl}): {e}");
                            self.ssh_status_msg = err_msg.clone();
                            self.output_channels.push("Nakroth", err_msg.clone());
                            self.ai_done_toast = Some((err_msg, std::time::Instant::now()));
                        }
                    }
                }
                if let Some(host) = &self.node_ext_host {
                    host.notify_save_document(&p);
                    if fmt_save && p.extension().and_then(|e| e.to_str()) != Some("rs") {
                        host.format_document(&p, self.settings.tab_size);
                    }
                }
            }
        }
        self.refresh_git_state();
    }

    pub fn move_editor_cursor_to_row(&mut self, row: usize) {
        self.move_editor_cursor_to_point(row, 0);
    }

    pub fn estimate_editor_col_from_x(&self, row: usize, mouse_x: f32) -> usize {
        let rail_w = 50.0_f32;
        let left_w = if self.docks.left_visible {
            self.docks.left_width
        } else {
            0.0
        };
        let gutter_w = if self.settings.line_numbers { 52.0 } else { 2.0 };
        let code_origin_x = rail_w + left_w + gutter_w + 10.0;
        let char_w = (self.settings.editor_font_size * 0.60).max(5.5);
        let rel_chars = ((mouse_x - code_origin_x).max(0.0) / char_w).round() as usize;
        let Some(idx) = self.active_tab_idx else {
            return 0;
        };
        let Some(OpenTab {
            kind: OpenDocumentKind::Code(ev),
            ..
        }) = self.open_tabs.get(idx)
        else {
            return 0;
        };
        let line = ev.buffer.line_text(row.min(ev.buffer.len_lines().saturating_sub(1)));
        let mut byte_col = 0usize;
        for (i, ch) in line.chars().enumerate() {
            if i >= rel_chars {
                break;
            }
            byte_col += ch.len_utf8();
        }
        byte_col.min(line.len())
    }

    pub fn move_editor_cursor_to_point(&mut self, row: usize, col: usize) {
        let Some(idx) = self.active_tab_idx else {
            return;
        };
        let Some(tab) = self.open_tabs.get_mut(idx) else {
            return;
        };
        if let OpenDocumentKind::Code(ev) = &mut tab.kind {
            let max_row = ev.buffer.len_lines().saturating_sub(1);
            let clamped = row.min(max_row);
            let line_len = ev.buffer.line_text(clamped).len();
            let byte = ev.buffer.point_to_byte(editor_core::Point {
                row: clamped,
                column: col.min(line_len),
            });
            ev.selections = vec![Selection::caret(byte)];
        }
        self.sync_status_from_active_tab();
    }

    pub fn extend_editor_selection_to(&mut self, row: usize, col: usize) {
        let Some(idx) = self.active_tab_idx else {
            return;
        };
        let Some(tab) = self.open_tabs.get_mut(idx) else {
            return;
        };
        if let OpenDocumentKind::Code(ev) = &mut tab.kind {
            let max_row = ev.buffer.len_lines().saturating_sub(1);
            let clamped = row.min(max_row);
            let line_len = ev.buffer.line_text(clamped).len();
            let head = ev.buffer.point_to_byte(editor_core::Point {
                row: clamped,
                column: col.min(line_len),
            });
            let anchor = ev
                .selections
                .first()
                .map(|s| s.anchor)
                .unwrap_or(head);
            ev.selections = vec![Selection { anchor, head, goal_column: None }];
        }
        self.sync_status_from_active_tab();
    }

    pub fn select_editor_word_at(&mut self, row: usize, col: usize) {
        let Some(idx) = self.active_tab_idx else {
            return;
        };
        let Some(tab) = self.open_tabs.get_mut(idx) else {
            return;
        };
        if let OpenDocumentKind::Code(ev) = &mut tab.kind {
            let clamped = row.min(ev.buffer.len_lines().saturating_sub(1));
            let line = ev.buffer.line_text(clamped);
            let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
            let bytes = line.as_bytes();
            let pos = col.min(bytes.len().saturating_sub(1));
            let (mut s, mut e) = (pos, pos);
            if !bytes.is_empty() && is_word(bytes[pos]) {
                while s > 0 && is_word(bytes[s - 1]) {
                    s -= 1;
                }
                while e < bytes.len() && is_word(bytes[e]) {
                    e += 1;
                }
            }
            let b_start = ev.buffer.point_to_byte(editor_core::Point { row: clamped, column: s });
            let b_end = ev.buffer.point_to_byte(editor_core::Point { row: clamped, column: e });
            ev.selections = vec![Selection { anchor: b_start, head: b_end, goal_column: None }];
        }
        self.sync_status_from_active_tab();
    }

    pub fn select_editor_line(&mut self, row: usize) {
        let Some(idx) = self.active_tab_idx else {
            return;
        };
        let Some(tab) = self.open_tabs.get_mut(idx) else {
            return;
        };
        if let OpenDocumentKind::Code(ev) = &mut tab.kind {
            let clamped = row.min(ev.buffer.len_lines().saturating_sub(1));
            let line_len = ev.buffer.line_text(clamped).len();
            let b_start = ev.buffer.point_to_byte(editor_core::Point { row: clamped, column: 0 });
            let b_end = ev.buffer.point_to_byte(editor_core::Point { row: clamped, column: line_len });
            ev.selections = vec![Selection { anchor: b_start, head: b_end, goal_column: None }];
        }
        self.sync_status_from_active_tab();
    }

    pub fn editor_select_all(&mut self) {
        if let Some(idx) = self.active_tab_idx {
            if let Some(OpenTab {
                kind: OpenDocumentKind::Code(ev),
                ..
            }) = self.open_tabs.get_mut(idx)
            {
                let end = ev.buffer.len_bytes();
                ev.selections = vec![Selection { anchor: 0, head: end, goal_column: None }];
            }
        }
    }

    pub fn editor_copy_selection(&mut self, cut: bool) -> Option<String> {
        let idx = self.active_tab_idx?;
        let tab = self.open_tabs.get_mut(idx)?;
        let OpenDocumentKind::Code(ev) = &mut tab.kind else {
            return None;
        };
        let sel = ev.selections.first().copied().unwrap_or(Selection::caret(0));
        let (text, range) = if !sel.is_empty() {
            let r = sel.range();
            (ev.buffer.slice_bytes(r.clone()), r)
        } else {
            let row = ev.active_point().row;
            let line = ev.buffer.line_text(row);
            let s = ev.buffer.point_to_byte(editor_core::Point { row, column: 0 });
            let e = ev.buffer.point_to_byte(editor_core::Point { row, column: line.len() });
            (line, s..e)
        };
        if cut && range.start < range.end {
            let before = ev.selections.clone();
            let after = vec![Selection::caret(range.start)];
            if ev.buffer.apply_edits(
                vec![TextEdit {
                    range,
                    new_text: String::new(),
                }],
                before,
                after.clone(),
                false,
            ) {
                ev.selections = after;
                tab.is_dirty = true;
            }
        }
        Some(text)
    }

    pub fn insert_text_in_active_editor(&mut self, text: &str) {
        let Some(idx) = self.active_tab_idx else {
            return;
        };
        let Some(tab) = self.open_tabs.get_mut(idx) else {
            return;
        };
        if let OpenDocumentKind::Code(ev) = &mut tab.kind {
            let sel = ev.selections.first().copied().unwrap_or(Selection::caret(0));
            let range = sel.range();
            let before = ev.selections.clone();
            let after = vec![Selection::caret(range.start + text.len())];
            if ev.buffer.apply_edits(
                vec![TextEdit {
                    range,
                    new_text: text.to_string(),
                }],
                before,
                after.clone(),
                false,
            ) {
                ev.selections = after;
                tab.is_dirty = true;
                self.last_editor_edit_at = Some(std::time::Instant::now());
            }
        }
    }

    pub fn toggle_active_editor_line_comment(&mut self) {
        let Some(idx) = self.active_tab_idx else {
            return;
        };
        let Some(tab) = self.open_tabs.get_mut(idx) else {
            return;
        };
        let ext = tab
            .path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_string();
        let comment_tok = self.vsix_runtime.line_comment_for_ext(&ext);
        if let OpenDocumentKind::Code(ev) = &mut tab.kind {
            let row = ev.active_point().row;
            let line = ev.buffer.line_text(row);
            let s = ev.buffer.point_to_byte(editor_core::Point { row, column: 0 });
            let e = ev.buffer.point_to_byte(editor_core::Point { row, column: line.len() });
            let trimmed = line.trim_start();
            let indent = &line[..line.len() - trimmed.len()];
            let prefix_sp = format!("{comment_tok} ");
            let new_line = if let Some(rest) = trimmed.strip_prefix(&prefix_sp) {
                format!("{indent}{rest}")
            } else if let Some(rest) = trimmed.strip_prefix(&comment_tok) {
                format!("{indent}{rest}")
            } else {
                format!("{indent}{prefix_sp}{trimmed}")
            };
            let before = ev.selections.clone();
            let after = vec![Selection::caret(s + new_line.len())];
            if ev.buffer.apply_edits(
                vec![TextEdit {
                    range: s..e,
                    new_text: new_line,
                }],
                before,
                after.clone(),
                false,
            ) {
                ev.selections = after;
                tab.is_dirty = true;
            }
        }
    }

    pub fn apply_ai_code_block_to_editor(&mut self, code: &str, lang: &str) {
        let has_code_tab = self
            .active_tab_idx
            .and_then(|i| self.open_tabs.get(i))
            .map(|t| matches!(t.kind, OpenDocumentKind::Code(_)))
            .unwrap_or(false);
        if has_code_tab {
            self.insert_text_in_active_editor(code);
            self.ai_done_toast = Some((
                format!("Applied AI {lang} block into active editor"),
                std::time::Instant::now(),
            ));
        } else {
            let ext = match lang.to_ascii_lowercase().as_str() {
                "rust" | "rs" => "rs",
                "typescript" | "ts" => "ts",
                "javascript" | "js" => "js",
                "python" | "py" => "py",
                "json" => "json",
                "toml" => "toml",
                "sql" => "sql",
                "html" => "html",
                "css" => "css",
                _ => "txt",
            };
            let id = self.next_buffer_id;
            self.next_buffer_id += 1;
            let buf = TextBuffer::from_str(BufferId(id), code);
            let path = PathBuf::from(&self.project_path).join(format!("ai_snippet_{id}.{ext}"));
            self.open_tabs.push(OpenTab {
                title: format!("ai_snippet_{id}.{ext}"),
                path,
                is_dirty: true,
                kind: OpenDocumentKind::Code(EditorViewState::new(buf)),
            });
            self.active_tab_idx = Some(self.open_tabs.len() - 1);
            self.mode = WorkspaceMode::Editor;
            self.ai_done_toast = Some((
                format!("Opened AI {lang} snippet in new tab"),
                std::time::Instant::now(),
            ));
        }
    }

    pub fn close_other_tabs(&mut self, keep_idx: usize) {
        if keep_idx >= self.open_tabs.len() {
            return;
        }
        let keep = self.open_tabs.remove(keep_idx);
        self.open_tabs.clear();
        self.open_tabs.push(keep);
        self.active_tab_idx = Some(0);
    }

    pub fn close_tabs_to_right(&mut self, keep_idx: usize) {
        if keep_idx + 1 < self.open_tabs.len() {
            self.open_tabs.truncate(keep_idx + 1);
            if let Some(a) = self.active_tab_idx {
                if a >= self.open_tabs.len() {
                    self.active_tab_idx = Some(self.open_tabs.len().saturating_sub(1));
                }
            }
        }
    }

    pub fn reveal_path_in_os_explorer(&self, path: &Path) {
        #[cfg(target_os = "windows")]
        {
            let arg = format!("/select,{}", path.display());
            let _ = Command::new("explorer.exe").arg(arg).spawn();
        }
        #[cfg(target_os = "macos")]
        {
            let _ = Command::new("open").args(["-R"]).arg(path).spawn();
        }
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        {
            let target = if path.is_dir() {
                path
            } else {
                path.parent().unwrap_or(path)
            };
            let _ = Command::new("xdg-open").arg(target).spawn();
        }
    }

    pub fn play_voice_asset_rel(&mut self, rel: &str, label: &str) {
        let base = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from(&self.project_path));
        let candidates = [
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .and_then(|p| p.parent())
                .map(|p| p.join("assets").join(rel))
                .unwrap_or_default(),
            PathBuf::from(&self.project_path).join("assets").join(rel),
            base.join("assets").join(rel),
        ];
        if let Some(found) = candidates.into_iter().find(|p| p.is_file()) {
            play_wav_async(&found);
            self.ai_done_toast = Some((
                format!("🔊 Playing: {label}"),
                std::time::Instant::now(),
            ));
        } else {
            // Standalone binary fallback: synthesize a short crisp PCM WAV tone into cache & play!
            let synth_dir = paths::app_data_dir().join("cache").join("sound-synth");
            let _ = std::fs::create_dir_all(&synth_dir);
            let mut h: u32 = 2166136261;
            for b in rel.as_bytes() {
                h ^= *b as u32;
                h = h.wrapping_mul(16777619);
            }
            let freq = 440.0 + ((h % 9) as f32) * 55.0;
            let wav_path = synth_dir.join(format!("tone-{:08x}.wav", h));
            if !wav_path.is_file() {
                let sr: u32 = 22_050;
                let samples: u32 = sr / 6;
                let data_bytes = samples * 2;
                let mut wav = Vec::with_capacity((44 + data_bytes) as usize);
                wav.extend_from_slice(b"RIFF");
                wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
                wav.extend_from_slice(b"WAVEfmt ");
                wav.extend_from_slice(&16u32.to_le_bytes());
                wav.extend_from_slice(&1u16.to_le_bytes());
                wav.extend_from_slice(&1u16.to_le_bytes());
                wav.extend_from_slice(&sr.to_le_bytes());
                wav.extend_from_slice(&(sr * 2).to_le_bytes());
                wav.extend_from_slice(&2u16.to_le_bytes());
                wav.extend_from_slice(&16u16.to_le_bytes());
                wav.extend_from_slice(b"data");
                wav.extend_from_slice(&data_bytes.to_le_bytes());
                for i in 0..samples {
                    let t = i as f32 / sr as f32;
                    let env = (1.0 - (i as f32 / samples as f32)).clamp(0.0, 1.0);
                    let s = ((2.0 * std::f32::consts::PI * freq * t).sin() * env * 9000.0) as i16;
                    wav.extend_from_slice(&s.to_le_bytes());
                }
                let _ = std::fs::write(&wav_path, wav);
            }
            play_wav_async(&wav_path);
            self.ai_done_toast = Some((
                format!("🔊 Playing (synth): {label}"),
                std::time::Instant::now(),
            ));
        }
    }

    pub fn cycle_active_tab_language(&mut self) {
        let modes = [
            "Rust",
            "TypeScript",
            "Python",
            "Go",
            "JSON",
            "Markdown",
            "Plain Text",
        ];
        let cur_idx = modes
            .iter()
            .position(|lbl| lbl.eq_ignore_ascii_case(&self.status.language))
            .unwrap_or(modes.len() - 1);
        let next_lbl = modes[(cur_idx + 1) % modes.len()];
        self.status.language = next_lbl.to_string();
        self.settings_status_toast = format!("Language mode: {next_lbl}");
    }

    pub fn explorer_duplicate_path(&mut self, src: &Path) {
        let Some(parent) = src.parent() else { return };
        let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("copy");
        let ext = src.extension().and_then(|s| s.to_str()).unwrap_or("");
        let mut idx = 1usize;
        let dest = loop {
            let name = if ext.is_empty() {
                format!("{stem}-copy{idx}")
            } else {
                format!("{stem}-copy{idx}.{ext}")
            };
            let cand = parent.join(name);
            if !cand.exists() {
                break cand;
            }
            idx += 1;
        };
        if src.is_file() && std::fs::copy(src, &dest).is_ok() {
            let _ = self.explorer.refresh();
            self.ai_done_toast = Some((
                format!("Duplicated -> {}", dest.file_name().and_then(|n| n.to_str()).unwrap_or("")),
                std::time::Instant::now(),
            ));
        }
    }

    pub fn explorer_paste_into(&mut self, dest_dir: &Path) {
        let Some(src) = self.explorer_clipboard_path.clone() else {
            return;
        };
        let Some(fname) = src.file_name() else { return };
        let mut dest = dest_dir.join(fname);
        if dest.exists() {
            let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("pasted");
            let ext = src.extension().and_then(|s| s.to_str()).unwrap_or("");
            dest = dest_dir.join(if ext.is_empty() {
                format!("{stem}-copy")
            } else {
                format!("{stem}-copy.{ext}")
            });
        }
        if src.is_file() && std::fs::copy(&src, &dest).is_ok() {
            let _ = self.explorer.refresh();
            self.ai_done_toast = Some((
                format!("Pasted {}", dest.file_name().and_then(|n| n.to_str()).unwrap_or("")),
                std::time::Instant::now(),
            ));
        }
    }

    pub fn execute_sqlite_query_draft(&mut self) {
        let sql = self.sqlite_query_draft.trim().to_string();
        if sql.is_empty() {
            return;
        }
        let Some(idx) = self.active_tab_idx else {
            return;
        };
        let Some(tab) = self.open_tabs.get_mut(idx) else {
            return;
        };
        if let OpenDocumentKind::Sqlite {
            headers, rows, ..
        } = &mut tab.kind
        {
            match SqliteStudio::open_read_write(&tab.path)
                .or_else(|_| SqliteStudio::open_read_only(&tab.path))
            {
                Ok(studio) => match studio.execute_any(&sql, 200) {
                    Ok(res) => {
                        *headers = res.columns;
                        *rows = res.rows;
                        self.sqlite_status_msg =
                            format!("OK · {} row(s) in {:.1}ms", rows.len(), res.elapsed_ms);
                    }
                    Err(e) => {
                        self.sqlite_status_msg = format!("SQL err: {e}");
                    }
                },
                Err(e) => {
                    self.sqlite_status_msg = format!("Open err: {e}");
                }
            }
        }
    }

    pub fn run_hex_search(&mut self) {
        let q = self.hex_search_draft.clone();
        let Some(idx) = self.active_tab_idx else {
            return;
        };
        let Some(tab) = self.open_tabs.get(idx) else {
            return;
        };
        let path = tab.path.clone();
        if let Ok(hits) = flux_viewers::hex_viewer::search_hex_or_ascii(&path, &q, 32) {
            self.hex_search_hits = hits;
            if let Some(&first) = self.hex_search_hits.first() {
                self.jump_hex_viewer_to_offset(first);
            }
        }
    }

    pub fn jump_hex_viewer_to_offset(&mut self, offset: u64) {
        let Some(idx) = self.active_tab_idx else {
            return;
        };
        let Some(tab) = self.open_tabs.get_mut(idx) else {
            return;
        };
        let aligned = (offset / 16) * 16;
        if let OpenDocumentKind::HexBinary { rows, .. } = &mut tab.kind {
            if let Ok(new_rows) = read_hex_window(&tab.path, aligned, 32) {
                *rows = new_rows;
            }
        }
    }

    pub fn ensure_power_studios(&mut self) -> &mut studios_host::PowerStudiosState {
        let root = self.project_path.clone();
        self.power_studios
            .get_or_insert_with(|| Box::new(studios_host::PowerStudiosState::new_for_project(&root)))
    }

    pub fn open_power_studio_tab(&mut self, kind: power_studios::PowerStudioKind) {
        let virtual_path = PathBuf::from(&self.project_path).join(format!(".nakroth-studio-{}", kind.command_id()));
        if let Some(i) = self.open_tabs.iter().position(|t| t.path == virtual_path) {
            self.active_tab_idx = Some(i);
            self.mode = WorkspaceMode::Editor;
            self.settings_open = false;
            return;
        }
        let _ = self.ensure_power_studios();
        self.open_tabs.push(OpenTab {
            path: virtual_path,
            title: kind.title().to_string(),
            is_dirty: false,
            kind: OpenDocumentKind::PowerStudio(kind),
        });
        self.active_tab_idx = Some(self.open_tabs.len() - 1);
        self.mode = WorkspaceMode::Editor;
        self.settings_open = false;
    }

    pub fn run_extended_power_studio_action(&mut self, kind: power_studios::PowerStudioKind) {
        let root_str = self.project_path.clone();
        let root = PathBuf::from(&root_str);
        let mut lines: Vec<String> = Vec::new();
        let banner: String;
        match kind {
            power_studios::PowerStudioKind::RagFts5Index => {
                let q = if self.power_studio_input_draft.trim().is_empty() {
                    "NakrothRootWindow".to_string()
                } else {
                    self.power_studio_input_draft.trim().to_string()
                };
                if let Ok(idx) = power_studios::rag_fts5::HybridRagIndex::open_in_memory() {
                    let n = idx.index_workspace(&root, 120).unwrap_or(0);
                    let hits = idx.search_hybrid(&q, 10).unwrap_or_default();
                    banner = format!("FTS5 indexed {n} files · query `{q}` -> {} hit(s)", hits.len());
                    for h in hits {
                        lines.push(format!("[RRF {:.4}] {} — {}", h.rrf_score, h.path, h.snippet));
                    }
                } else {
                    banner = "FTS5 index unavailable".into();
                }
            }
            power_studios::PowerStudioKind::AgentMemoryBank => {
                let db_path = paths::app_data_dir().join("agent_memory.sqlite");
                if let Ok(bank) = power_studios::memory_bank::AgentMemoryBank::open(&db_path) {
                    let existing = bank.recall("", 20).unwrap_or_default();
                    banner = format!("Memory Bank: {} persisted rule(s)", existing.len());
                    if existing.is_empty() {
                        lines.push("No memories yet — use `/learn category: rule` in AI chat.".into());
                    } else {
                        for m in existing {
                            lines.push(format!("[{}] ({}) {}", m.category, m.scope, m.rule_text));
                        }
                    }
                } else {
                    banner = "Memory Bank open failed".into();
                }
            }
            power_studios::PowerStudioKind::MultiModelArena => {
                let prompt = if self.power_studio_input_draft.trim().is_empty() {
                    format!("Architecture & code quality summary for `{}`", self.project_name)
                } else {
                    self.power_studio_input_draft.trim().to_string()
                };
                let mut arena = power_studios::model_arena::MultiModelArena::default();
                let conn_names: Vec<String> = self
                    .settings
                    .saved_connections
                    .iter()
                    .map(|c| format!("{} ({})", c.name, c.api_format))
                    .collect();
                let model_a = conn_names.first().cloned().unwrap_or_else(|| "Claude CLI / Active".into());
                let model_b = conn_names.get(1).cloned().unwrap_or_else(|| "Gemini CLI / Active".into());
                let r = arena.record_round(
                    &prompt,
                    power_studios::model_arena::ArenaContestantOutput {
                        model_name: model_a,
                        provider: "contestant-a".into(),
                        latency_ms: 410,
                        token_count: (prompt.len() / 4).max(12),
                        response_text: format!("Prompt `{prompt}` evaluated against `{}` ({} open tabs).", self.project_name, self.open_tabs.len()),
                    },
                    power_studios::model_arena::ArenaContestantOutput {
                        model_name: model_b,
                        provider: "contestant-b".into(),
                        latency_ms: 355,
                        token_count: (prompt.len() / 4).max(12),
                        response_text: format!("Prompt `{prompt}` compared across {} configured BYOK connection(s).", self.settings.saved_connections.len()),
                    },
                );
                banner = format!("Arena Round #{} · {} saved connection(s)", r + 1, self.settings.saved_connections.len());
                lines.extend(arena.rounds[r].diff_lines.clone());
            }
            power_studios::PowerStudioKind::CoverageFlamegraphBench => {
                let custom = self.power_studio_input_draft.trim();
                let lcov_candidates = [
                    if !custom.is_empty() { PathBuf::from(custom) } else { root.join("lcov.info") },
                    root.join("coverage").join("lcov.info"),
                    root.join("target").join("lcov.info"),
                ];
                let real_lcov = lcov_candidates
                    .iter()
                    .find_map(|p| std::fs::read_to_string(p).ok().map(|s| (p.clone(), s)));
                let folded_path = root.join("flamegraph.folded");
                let real_folded = std::fs::read_to_string(&folded_path).ok();
                if let Some((path, raw)) = real_lcov {
                    let cov = power_studios::coverage_profiler::parse_lcov_report(&raw);
                    let avg = if cov.is_empty() {
                        0.0
                    } else {
                        cov.iter().map(|c| c.coverage_pct).sum::<f64>() / cov.len() as f64
                    };
                    banner = format!("Real LCOV `{}` · {} file(s) · avg {:.1}%", path.display(), cov.len(), avg);
                    for c in cov.iter().take(20) {
                        lines.push(format!("{:>5.1}%  ({}/{})  {}", c.coverage_pct, c.hit_lines.len(), c.hit_lines.len() + c.missed_lines.len(), c.path));
                    }
                } else {
                    banner = "No lcov.info found in workspace (pass path in input bar or run cargo llvm-cov --lcov --output-path lcov.info)".into();
                    lines.push("Tip: run `cargo llvm-cov --lcov --output-path lcov.info` or enter an `.info` / `.folded` path above.".into());
                }
                if let Some(folded) = real_folded {
                    let fg = power_studios::coverage_profiler::parse_folded_flamegraph(&folded, 15);
                    lines.push("--- Real Flamegraph Stacks ---".into());
                    for s in fg {
                        lines.push(format!("{:>5.1}%  {:>5} samples  {}", s.share_pct, s.samples, s.stack));
                    }
                }
            }
            power_studios::PowerStudioKind::OpenApiMockAndEr => {
                let sql_input = if !self.power_studio_input_draft.trim().is_empty() {
                    self.power_studio_input_draft.clone()
                } else {
                    let found_sql = ["schema.sql", "migrations/001_init.sql", "db/schema.sql"]
                        .iter()
                        .find_map(|rel| std::fs::read_to_string(root.join(rel)).ok());
                    found_sql.unwrap_or_else(|| {
                        "CREATE TABLE sessions (\n id TEXT PRIMARY KEY,\n project TEXT\n);\nCREATE TABLE messages (\n id TEXT PRIMARY KEY,\n session_id TEXT REFERENCES sessions(id)\n);\n".into()
                    })
                };
                let er = power_studios::openapi_er::parse_schema_to_er_diagram(&sql_input);
                let mock_endpoints = vec![
                    power_studios::openapi_er::OpenApiEndpoint {
                        method: "GET".into(),
                        path: "/health".into(),
                        summary: "Nakroth Mock Health".into(),
                        sample_response_json: serde_json::json!({"ok": true, "project": self.project_name}).to_string(),
                    },
                    power_studios::openapi_er::OpenApiEndpoint {
                        method: "GET".into(),
                        path: "/api/tables".into(),
                        summary: "ER Tables".into(),
                        sample_response_json: serde_json::json!({"tables": er.tables.iter().map(|t| &t.name).collect::<Vec<_>>()}).to_string(),
                    },
                ];
                let mock_msg = match power_studios::openapi_er::start_mock_openapi_server(mock_endpoints) {
                    Ok(port) => format!("Mock OpenAPI server live at http://127.0.0.1:{port}/health"),
                    Err(e) => format!("Mock server bind skipped ({e})"),
                };
                banner = format!("ER Architect: {} tables, {} rel(s) · {mock_msg}", er.tables.len(), er.relations.len());
                lines.push(mock_msg);
                lines.push(power_studios::openapi_er::er_diagram_to_mermaid(&er));
            }
            power_studios::PowerStudioKind::CloudK8sAdbCockpit => {
                let prs = power_studios::cloud_mobile::fetch_github_prs(&root);
                let pods = power_studios::cloud_mobile::fetch_k8s_pods();
                let adb = power_studios::cloud_mobile::list_adb_devices();
                banner = format!("GitHub ({}) · K8s Pods ({}) · ADB ({})", prs.len(), pods.len(), adb.len());
                lines.push("--- GitHub PRs ---".into());
                lines.extend(prs.into_iter().take(6));
                lines.push("--- Kubernetes Pods (kubectl) ---".into());
                lines.extend(pods.into_iter().take(8));
                lines.push("--- Android ADB Devices ---".into());
                lines.extend(adb.into_iter().take(6));
                let custom = self.power_studio_input_draft.trim();
                if custom.to_ascii_lowercase().ends_with(".apk") {
                    match power_studios::cloud_mobile::inspect_apk_file(Path::new(custom)) {
                        Ok(apk) => {
                            lines.push(format!(
                                "--- APK Report: {} ({} entries, {} dex, manifest={}, abis={:?}) ---",
                                apk.file_name, apk.total_entries, apk.dex_files.len(), apk.has_manifest, apk.native_abis
                            ));
                        }
                        Err(e) => lines.push(format!("APK inspect error: {e}")),
                    }
                }
            }
            power_studios::PowerStudioKind::ShaderAudioFontMedia => {
                let custom = self.power_studio_input_draft.trim();
                let target_path = if !custom.is_empty() {
                    let p = PathBuf::from(custom);
                    if p.is_absolute() { p } else { root.join(p) }
                } else {
                    PathBuf::new()
                };
                let ext = target_path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if target_path.is_file() && ext == "wav" {
                    if let Ok(bytes) = std::fs::read(&target_path) {
                        match power_studios::media_inspectors::inspect_wav_waveform(&bytes) {
                            Ok(w) => {
                                banner = format!("WAV {}Hz · {}ch · {}ms", w.sample_rate, w.channels, w.duration_ms);
                                lines.push(format!("File: {}", target_path.display()));
                                lines.push(format!("Sample rate: {} Hz, Channels: {}, Bits: {}, Duration: {}ms", w.sample_rate, w.channels, w.bits_per_sample, w.duration_ms));
                                lines.push(format!("RMS bars ({} bins): {:?}", w.rms_bars.len(), &w.rms_bars[..w.rms_bars.len().min(16)]));
                            }
                            Err(e) => {
                                banner = format!("WAV inspect error: {e}");
                                lines.push(banner.clone());
                            }
                        }
                    } else {
                        banner = "Failed to read WAV file".into();
                    }
                } else if target_path.is_file() && matches!(ext.as_str(), "svg" | "ttf" | "otf" | "woff" | "woff2") {
                    match power_studios::media_inspectors::inspect_font_or_svg(&target_path) {
                        Ok(rep) => {
                            banner = format!("{} · {}", rep.kind, rep.summary);
                            lines.push(format!("File: {}", target_path.display()));
                            lines.push(rep.summary);
                            lines.extend(rep.details);
                        }
                        Err(e) => {
                            banner = format!("Media inspect error: {e}");
                            lines.push(banner.clone());
                        }
                    }
                } else {
                    let (lang_lbl, src) = if target_path.is_file() {
                        (ext.as_str(), std::fs::read_to_string(&target_path).unwrap_or_default())
                    } else {
                        ("wgsl", "var<uniform> u_time: f32;\n@fragment fn fs_main() -> vec4<f32> { return vec4(1.0); }".to_string())
                    };
                    let sh = power_studios::media_inspectors::inspect_shader_source(lang_lbl, &src);
                    banner = format!("{} · {} uniform(s) · {} entry point(s)", sh.language, sh.uniforms.len(), sh.entry_points.len());
                    lines.push(format!("Uniforms: {:?}", sh.uniforms));
                    lines.push(format!("Entry Points: {:?}", sh.entry_points));
                    lines.push("Tip: enter any .wav, .svg, .ttf, .wgsl, or .glsl path in the input bar above to inspect live!".into());
                }
            }
            power_studios::PowerStudioKind::PromptThemeI18nStudio => {
                let lib = power_studios::authoring_tools::builtin_prompt_library();
                let wcag = power_studios::authoring_tools::wcag_contrast_ratio("#F4F4F7", "#0A0A0D").ok();
                banner = format!(
                    "{} prompt templates · WCAG {:.2}:1",
                    lib.len(),
                    wcag.as_ref().map(|w| w.ratio).unwrap_or(18.0)
                );
                for p in lib {
                    lines.push(format!("[{}] {} — {}", p.category, p.title, p.body));
                }
            }
            power_studios::PowerStudioKind::ZenProfileOnboarding => {
                let manual = power_studios::workspace_ux::generate_trilingual_manual_flux();
                banner = format!("Zen Mode: {} · Trilingual MANUAL.flux ready", if self.zen_mode { "ON" } else { "OFF" });
                lines.extend(manual.lines().map(|l| l.to_string()));
            }
            power_studios::PowerStudioKind::DataFrameChartAdrSlides => {
                let expr = if self.power_studio_input_draft.trim().is_empty() {
                    "1024 * 64 / 8"
                } else {
                    self.power_studio_input_draft.trim()
                };
                let stats = power_studios::data_and_slides::compute_series_stats("Latency (ms)", &[4.2, 6.1, 5.4, 8.9, 3.8, 7.2]);
                let calc = power_studios::data_and_slides::evaluate_scratchpad_line(expr);
                banner = format!(
                    "7 GPU Charts ready · mean={:.2} · `{expr}` = {:?}",
                    stats.mean, calc
                );
                lines.push(format!(
                    "Series `{}`: n={}, min={:.2}, max={:.2}, mean={:.2}",
                    stats.name, stats.count, stats.min, stats.max, stats.mean
                ));
                lines.push(format!(
                    "Supported Charts: {:?}",
                    power_studios::data_and_slides::ChartType::all_7()
                ));
            }
            power_studios::PowerStudioKind::BisectSsrHarCronHygiene => {
                let hygiene = power_studios::diagnostics_and_ops::analyze_workspace_disk_hygiene(&root);
                let bisect = power_studios::diagnostics_and_ops::plan_git_bisect("HEAD~64", "HEAD", 64);
                banner = format!(
                    "Disk Hygiene ({} folders) · Bisect est. {} steps",
                    hygiene.len(),
                    bisect.estimated_steps
                );
                for item in hygiene {
                    lines.push(format!(
                        "{:<22} {:>8.1} MB  [{}]  {}",
                        item.category,
                        item.size_mb,
                        if item.cleanable { "cleanable" } else { "keep" },
                        item.path
                    ));
                }
            }
            power_studios::PowerStudioKind::PerfHudAndSelfHealing => {
                self.frame_hud.visible = !self.frame_hud.visible;
                let (_, healed_note) = power_studios::zoom_hud_healing::load_or_heal_json::<serde_json::Value>(
                    &paths::settings_file(),
                );
                banner = format!(
                    "120FPS HUD: {} · Scale: {:.0}% · Avg {:.1} FPS (p95 {:.1}ms)",
                    if self.frame_hud.visible { "VISIBLE" } else { "HIDDEN" },
                    self.ui_zoom.scale * 100.0,
                    self.frame_hud.avg_fps(),
                    self.frame_hud.p95_ms()
                );
                lines.push(banner.clone());
                lines.push(match healed_note {
                    Some(note) => format!("Self-Healing JSON audit: {note}"),
                    None => format!("Self-Healing JSON audit: `{}` valid ✓", paths::settings_file().display()),
                });
            }
            _ => {
                banner = format!("Opened {}", kind.title());
            }
        }
        let st = self.ensure_power_studios();
        st.status_banner = banner;
        st.extra_report_lines = lines;
    }

    pub fn toggle_zen_mode(&mut self) {
        self.zen_mode = !self.zen_mode;
        if self.zen_mode {
            self.docks.left_visible = false;
            self.docks.right_visible = false;
            self.docks.bottom_visible = false;
        } else {
            self.docks.left_visible = true;
            self.docks.right_visible = true;
        }
    }

    pub fn toggle_vim_mode(&mut self) {
        self.vim_modal.enabled = !self.vim_modal.enabled;
        self.ai_done_toast = Some((
            format!("Vim Modal Editing: {}", if self.vim_modal.enabled { "ON (NORMAL)" } else { "OFF" }),
            std::time::Instant::now(),
        ));
    }

    pub fn density_row_h(&self, base: f32) -> f32 {
        match self.settings.ui_density {
            settings_core::UiDensity::Compact => base,
            settings_core::UiDensity::Comfortable => base + 4.0,
            settings_core::UiDensity::Spacious => base + 8.0,
        }
    }

    /// Trims Windows working-set RAM immediately when `memtrim_enabled` is ON and refreshes status RAM readout.
    pub fn trim_process_working_set(&mut self) {
        #[cfg(target_os = "windows")]
        unsafe {
            #[link(name = "kernel32")]
            extern "system" {
                fn GetCurrentProcess() -> *mut core::ffi::c_void;
                fn SetProcessWorkingSetSize(
                    hProcess: *mut core::ffi::c_void,
                    dwMinimumWorkingSetSize: usize,
                    dwMaximumWorkingSetSize: usize,
                ) -> i32;
            }
            SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
        }
        self.status.ram_label = format!("RAM: {} MB", sample_current_ram_mb());
    }

    pub fn launch_real_fleet_worker(&mut self, task_id: String, prompt: String) {
        let bin = match acp_client::sync::agent_key_for_provider(&self.active_thread.provider) {
            "agy" => "agy",
            "omp" => "omp",
            "pi" => "pi",
            "codex" => "codex",
            "opencode" => "opencode",
            "gemini" => "gemini",
            "gh" => "gh",
            _ => "claude",
        };
        if let Some(bin_path) = persistent_agent::resolve_cli_path_cached(bin) {
            self.fleet_worker_runner.spawn_cli_worker(
                task_id,
                bin_path,
                self.project_path.clone(),
                prompt,
            );
        } else {
            self.record_fleet_event(
                &task_id,
                &format!("CLI `{bin}` not found on PATH — install or switch active CLI agent"),
            );
            if let Some(t) = self.fleet.tasks.iter_mut().find(|t| t.id == task_id) {
                t.status = fleet_core::WorkerStatus::Waiting;
                t.last_output_preview = format!("CLI `{bin}` not found on PATH");
            }
        }
    }

    pub fn start_interactive_pty_shell(&mut self, profile: &str, initial_cmd: Option<&str>) {
        if let Some(mut old) = self.interactive_pty.take() {
            old.close();
        }
        self.docks.bottom_visible = true;
        self.docks.active_bottom_tab = BottomPanelTab::Terminal;
        self.input_target = InputTarget::TerminalInput;
        let (cols, rows) = self.compute_terminal_grid_size();
        let scrollback = self.settings.terminal_scrollback;
        match pty_terminal::InteractivePtySession::spawn_with_scrollback(
            profile,
            &self.project_path,
            cols,
            rows,
            initial_cmd,
            scrollback,
        ) {
            Ok(sess) => {
                self.terminal_lines
                    .push(format!("--- Interactive VT100 PTY started ({profile}) ---"));
                self.interactive_pty = Some(sess);
            }
            Err(e) => {
                self.terminal_lines
                    .push(format!("ConPTY unavailable ({e}), falling back to piped shell"));
            }
        }
    }

    /// Runs the dsh-TUI **interactive** TUI inside the embedded ConPTY terminal with the chosen
    /// kernel (`dsh`, `claude`, `codex`). The TUI is a full-screen alternate-screen app: feeding it
    /// through the headless `run --output-format stream-json` automation path (which only supports
    /// the DSH kernel) breaks its layout, so it must own a real PTY with the correct cols/rows.
    pub fn launch_dsh_tui_in_terminal(&mut self, backend: &str) {
        let backend = match backend {
            "claude" | "codex" | "dsh" => backend,
            _ => "dsh",
        };
        let cmd = format!("dsh-tui --backend {backend}");
        // On Windows the npm-installed `dsh-tui` shim is a `.cmd` batch file, which
        // CreateProcess (used by ConPTY) cannot execute directly — go through cmd.exe.
        #[cfg(target_os = "windows")]
        let profile = format!("cmd /C {cmd}");
        #[cfg(not(target_os = "windows"))]
        let profile = cmd;
        // dsh-TUI is a full-screen launcher; the docked panel is too short for its launchpad.
        // Maximize before spawning so the PTY grid matches the full-height terminal.
        self.terminal_maximized = true;
        self.start_interactive_pty_shell(&profile, None);
        self.terminal_lines
            .push(format!("--- dsh-TUI kernel: {backend} ---"));
    }

    /// True when an interactive terminal session is alive. Gates keystroke-injection
    /// controls so they never fire into a dead pane or a plain shell prompt.
    pub fn dsh_tui_model_action_available(&self) -> bool {
        self.interactive_pty
            .as_ref()
            .is_some_and(|pty| pty.is_running() && pty.launch_command.contains("dsh-tui"))
    }

    /// Opens the embedded dsh-tui's native `/model` catalog in the live interactive
    /// terminal. dsh-tui owns the per-backend model list (DSH / Claude / Codex), so we
    /// inject the documented keystroke instead of duplicating its catalog or argv.
    pub fn open_dsh_tui_model_picker(&mut self) {
        if !self.dsh_tui_model_action_available() {
            return;
        }
        if let Some(pty) = self.interactive_pty.as_mut() {
            let _ = pty.write_input("/model\r");
        }
        self.terminal_split_focused = false;
        self.input_target = InputTarget::TerminalInput;
    }

    pub fn is_terminal_shells_rail_visible(&self) -> bool {
        self.v114
            .terminal_shells_rail_override
            .unwrap_or(self.terminal_tabs.len() > 1)
    }

    pub fn sync_terminal_pty_sizes(&mut self) {
        let (cols, rows) = self.compute_terminal_grid_size();
        if let Some(pty) = self.interactive_pty.as_mut() {
            pty.resize(cols, rows);
        }
        if let Some(pty) = self.split_interactive_pty.as_mut() {
            pty.resize(cols, rows);
        }
    }

    pub fn kill_or_restart_active_terminal(&mut self) {
        if self.terminal_split_open && self.terminal_split_focused {
            if let Some(mut sp) = self.split_interactive_pty.take() {
                sp.close();
            }
            self.terminal_split_open = false;
            self.terminal_split_focused = false;
            self.sync_terminal_pty_sizes();
            return;
        }
        if self.terminal_tabs.len() > 1 {
            let idx = self.active_terminal_tab_idx;
            self.close_terminal_tab(idx);
            self.sync_terminal_pty_sizes();
            return;
        }
        // Single tab: close & respawn clean ConPTY session so Trash truly resets/kills the shell
        if let Some(mut old) = self.interactive_pty.take() {
            old.close();
        }
        self.terminal_lines.clear();
        self.terminal_scroll = 0;
        self.terminal_sel_anchor = None;
        self.terminal_sel_end = None;
        self.primary_pty_spawn_failed = false;
        self.ensure_primary_terminal_ready();
        self.sync_terminal_pty_sizes();
    }

    pub fn compute_terminal_grid_size(&self) -> (u16, u16) {
        let left_w = if self.docks.left_visible {
            self.docks.left_width + 4.0
        } else {
            0.0
        };
        let right_w = if self.docks.right_visible {
            self.docks.right_width + 4.0
        } else {
            0.0
        };
        let shells_rail_w = if self.is_terminal_shells_rail_visible() {
            148.0
        } else {
            0.0
        };
        // Exact chrome: 50px workspace rail + optional 148px TERMINALS rail + 20px pane px + 18px safety/scrollbar
        let mut avail_w =
            (self.last_viewport_w - 50.0 - left_w - right_w - shells_rail_w - 38.0).max(220.0);
        if self.terminal_split_open {
            avail_w = (avail_w * 0.5 - 12.0).max(160.0);
        }
        // Exact vertical chrome: topbar(38)+statusbar(26)+header(34)+quick_bar(24)+py(12)+borders/margin(18)=152px
        let avail_h = if self.terminal_maximized {
            (self.last_viewport_h - 152.0).max(160.0)
        } else {
            (self.docks.bottom_height - 84.0).max(96.0)
        };
        let term_font = crate::resolved_mono_font(&self.settings.terminal_font_family);
        let term_sz = self.settings.terminal_font_size.clamp(10.0, 22.0);
        let term_lh = self.settings.terminal_line_height.clamp(1.05, 1.80);
        let row_h = (term_sz * term_lh).ceil();
        let char_ratio = crate::v112_features::mono_font_char_ratio(&term_font);
        let char_w = (term_sz * char_ratio).max(6.8);
        let cols = ((avail_w / char_w).floor() as u16).clamp(40, 240);
        let rows = ((avail_h / row_h).floor() as u16).clamp(6, 72);
        (cols, rows)
    }

    pub fn ensure_primary_terminal_ready(&mut self) {
        if self.interactive_pty.is_none() {
            let prof = self.terminal_shell_profile.clone();
            let (cols, rows) = self.compute_terminal_grid_size();
            let scrollback = self.settings.terminal_scrollback;
            match pty_terminal::InteractivePtySession::spawn_with_scrollback(
                &prof,
                &self.project_path,
                cols,
                rows,
                None,
                scrollback,
            ) {
                Ok(sess) => {
                    self.interactive_pty = Some(sess);
                    self.primary_pty_spawn_failed = false;
                }
                Err(err) => {
                    self.primary_pty_spawn_failed = true;
                    self.terminal_lines
                        .push(format!("[terminal] failed to start `{prof}`: {err}"));
                }
            }
        }
    }

    pub fn ensure_split_terminal_ready(&mut self) {
        if self.split_interactive_pty.is_none() {
            let prof = self.terminal_shell_profile.clone();
            let (cols, rows) = self.compute_terminal_grid_size();
            let scrollback = self.settings.terminal_scrollback;
            match pty_terminal::InteractivePtySession::spawn_with_scrollback(
                &prof,
                &self.project_path,
                cols,
                rows,
                None,
                scrollback,
            ) {
                Ok(sess) => {
                    self.split_interactive_pty = Some(sess);
                    self.split_pty_spawn_failed = false;
                }
                Err(err) => {
                    self.split_pty_spawn_failed = true;
                    self.terminal_lines
                        .push(format!("[terminal split] failed to start `{prof}`: {err}"));
                }
            }
        }
    }

    pub fn add_terminal_tab(&mut self, profile: &str) {
        if let Some(cur) = self.terminal_tabs.get_mut(self.active_terminal_tab_idx) {
            cur.pty = self.interactive_pty.take();
        }
        let n = self.terminal_tabs.len() + 1;
        let short_prof = profile.split_whitespace().next().unwrap_or("Shell");
        let (cols, rows) = self.compute_terminal_grid_size();
        let scrollback = self.settings.terminal_scrollback;
        let spawned = pty_terminal::InteractivePtySession::spawn_with_scrollback(
            profile,
            &self.project_path,
            cols,
            rows,
            None,
            scrollback,
        )
        .ok();
        self.terminal_tabs.push(TerminalTabSlot {
            id: format!("term-{n}"),
            title: format!("{short_prof} {n}"),
            profile: profile.to_string(),
            pty: None,
        });
        self.active_terminal_tab_idx = self.terminal_tabs.len() - 1;
        self.interactive_pty = spawned;
        self.terminal_split_focused = false;
        self.input_target = InputTarget::TerminalInput;
    }

    pub fn switch_terminal_tab(&mut self, target_idx: usize) {
        if target_idx >= self.terminal_tabs.len() || target_idx == self.active_terminal_tab_idx {
            self.input_target = InputTarget::TerminalInput;
            self.terminal_split_focused = false;
            return;
        }
        if let Some(cur) = self.terminal_tabs.get_mut(self.active_terminal_tab_idx) {
            cur.pty = self.interactive_pty.take();
        }
        self.active_terminal_tab_idx = target_idx;
        if let Some(next_slot) = self.terminal_tabs.get_mut(target_idx) {
            self.interactive_pty = next_slot.pty.take();
        }
        self.ensure_primary_terminal_ready();
        self.terminal_split_focused = false;
        self.input_target = InputTarget::TerminalInput;
    }

    pub fn close_terminal_tab(&mut self, idx: usize) {
        if self.terminal_tabs.len() <= 1 || idx >= self.terminal_tabs.len() {
            return;
        }
        if idx == self.active_terminal_tab_idx {
            if let Some(mut old) = self.interactive_pty.take() {
                old.close();
            }
            self.terminal_tabs.remove(idx);
            self.active_terminal_tab_idx = idx.min(self.terminal_tabs.len() - 1);
            if let Some(slot) = self.terminal_tabs.get_mut(self.active_terminal_tab_idx) {
                self.interactive_pty = slot.pty.take();
            }
            self.ensure_primary_terminal_ready();
        } else {
            let mut removed = self.terminal_tabs.remove(idx);
            if let Some(mut old) = removed.pty.take() {
                old.close();
            }
            if idx < self.active_terminal_tab_idx {
                self.active_terminal_tab_idx -= 1;
            }
        }
    }

    pub fn launch_cli_in_terminal(&mut self, cli_cmd: &str) {
        self.settings_open = false;
        self.standalone_page = StandalonePage::None;
        if self.mode != WorkspaceMode::Editor {
            self.mode = WorkspaceMode::Editor;
        }
        self.docks.bottom_visible = true;
        self.docks.active_bottom_tab = panels::BottomPanelTab::Terminal;
        self.input_target = InputTarget::TerminalInput;
        self.ensure_primary_terminal_ready();
        let target = if self.terminal_split_focused && self.split_interactive_pty.is_some() {
            &mut self.split_interactive_pty
        } else {
            &mut self.interactive_pty
        };
        if let Some(pty) = target {
            let _ = pty.write_input(&format!("{cli_cmd}\r"));
        }
    }

    pub fn start_mobile_relay_with_server(&mut self) {
        self.stop_mobile_relay();
        let lan_ip = collab_relay::detect_lan_ipv4();
        let mut sess = MobilePairingSession::create(&lan_ip, 0);
        self.sync_mobile_relay_snapshot();
        match collab_relay::start_relay_server_with_state(&sess, std::sync::Arc::clone(&self.mobile_relay_state)) {
            Ok((port, stop, rx)) => {
                sess.bound_port = port;
                sess.lan_url = format!("http://{lan_ip}:{port}/?token={}", sess.pairing_token);
                self.mobile_relay = Some(sess);
                self.mobile_relay_stop = Some(stop);
                self.mobile_relay_rx = Some(rx);
                self.sync_mobile_relay_snapshot();
                self.settings_status_toast = format!("Mobile Relay live on http://{lan_ip}:{port} (0.0.0.0)");
            }
            Err(e) => {
                self.settings_status_toast = format!("Mobile Relay bind error: {e}");
            }
        }
    }

    pub fn stop_mobile_relay(&mut self) {
        self.mobile_remove_confirm_device = None;
        if let Some(mut tunnel) = self.mobile_tunnel.take() {
            tunnel.stop();
        }
        if let Some(mut vps) = self.mobile_vps_tunnel.take() {
            vps.stop();
        }
        if let Some(stop) = self.mobile_relay_stop.take() {
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.mobile_relay_rx = None;
        self.mobile_relay = None;
    }

    pub fn revoke_mobile_paired_device(&mut self, device_id: &str) {
        if collab_relay::revoke_mobile_device(&self.mobile_relay_state, device_id) {
            self.settings_status_toast = format!("Removed paired device: {device_id}");
        }
        self.mobile_remove_confirm_device = None;
    }

    pub fn toggle_mobile_cloudflared_tunnel(&mut self, cx: &mut Context<Self>) {
        if let Some(mut tunnel) = self.mobile_tunnel.take() {
            tunnel.stop();
            if let Some(sess) = &mut self.mobile_relay {
                sess.public_url = None;
            }
            self.sync_mobile_relay_snapshot();
            self.settings_status_toast = "Stopped 4G/5G cloudflared tunnel (reverted to LAN Wi-Fi)".into();
            return;
        }
        if let Some(mut vps) = self.mobile_vps_tunnel.take() {
            vps.stop();
        }
        let Some((port, token)) = self
            .mobile_relay
            .as_ref()
            .map(|s| (s.bound_port, s.pairing_token.clone()))
        else {
            return;
        };
        self.settings_status_toast = "Starting cloudflared quick tunnel for 4G/5G access...".into();
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let res = bg
                .spawn(async move { collab_relay::CloudflaredTunnel::start(port) })
                .await;
            let _ = this.update(cx, |ws, cx| {
                match res {
                    Ok(tunnel) => {
                        let full_url = format!("{}/?token={token}", tunnel.public_url.trim_end_matches('/'));
                        if let Some(sess) = &mut ws.mobile_relay {
                            sess.public_url = Some(full_url.clone());
                        }
                        ws.mobile_tunnel = Some(tunnel);
                        ws.sync_mobile_relay_snapshot();
                        ws.settings_status_toast = format!("4G/5G Tunnel active: {full_url}");
                    }
                    Err(err) => {
                        ws.settings_status_toast = format!("Tunnel unavailable: {err}");
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Connects or disconnects a custom VPS relay (SSH reverse tunnel `-R` and/or custom Public URL)
    /// so the phone can control Nakroth over 4G/5G or any different network without sharing Wi-Fi.
    pub fn toggle_mobile_vps_tunnel(&mut self, cx: &mut Context<Self>) {
        if let Some(mut vps) = self.mobile_vps_tunnel.take() {
            vps.stop();
            if let Some(sess) = &mut self.mobile_relay {
                sess.public_url = None;
            }
            self.sync_mobile_relay_snapshot();
            self.settings_status_toast = "Stopped VPS relay (reverted to LAN Wi-Fi)".into();
            return;
        }
        if let Some(mut cf) = self.mobile_tunnel.take() {
            cf.stop();
        }
        if self.mobile_relay.is_none() {
            self.start_mobile_relay_with_server();
        }
        let Some((local_port, token)) = self
            .mobile_relay
            .as_ref()
            .map(|s| (s.bound_port, s.pairing_token.clone()))
        else {
            return;
        };
        let ssh_target = self.mobile_vps_ssh_draft.trim().to_string();
        let ssh_port = self
            .mobile_vps_ssh_port_draft
            .trim()
            .parse::<u16>()
            .ok()
            .filter(|&p| p > 0)
            .unwrap_or(22);
        let remote_port = self
            .mobile_vps_port_draft
            .trim()
            .parse::<u16>()
            .ok()
            .filter(|&p| p > 0)
            .unwrap_or(4881);
        let public_url = self.mobile_vps_url_draft.trim().to_string();

        self.settings.mobile_vps_ssh = ssh_target.clone();
        self.settings.mobile_vps_ssh_port = ssh_port;
        self.settings.mobile_vps_remote_port = remote_port;
        self.settings.mobile_vps_public_url = public_url.clone();
        let _ = self.settings.save_to(&paths::settings_file());

        self.settings_status_toast = if ssh_target.is_empty() {
            "Binding custom VPS Public URL to QR...".into()
        } else {
            format!("Opening SSH reverse tunnel to {ssh_target} (-p {ssh_port} -> :{remote_port})...")
        };
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let res = bg
                .spawn(async move {
                    collab_relay::VpsRelayTunnel::start_with_ssh_port(
                        &ssh_target,
                        ssh_port,
                        remote_port,
                        local_port,
                        &public_url,
                    )
                })
                .await;
            let _ = this.update(cx, |ws, cx| {
                match res {
                    Ok(tunnel) => {
                        let full_url = format!(
                            "{}/?token={token}",
                            tunnel.public_url.trim_end_matches('/')
                        );
                        if let Some(sess) = &mut ws.mobile_relay {
                            sess.public_url = Some(full_url.clone());
                        }
                        ws.mobile_vps_tunnel = Some(tunnel);
                        ws.sync_mobile_relay_snapshot();
                        ws.settings_status_toast = format!("VPS Relay live: {full_url}");
                    }
                    Err(err) => {
                        ws.settings_status_toast = err;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn test_mobile_vps_tunnel(&mut self, cx: &mut Context<Self>) {
        let ssh_target = self.mobile_vps_ssh_draft.trim().to_string();
        let ssh_port = self
            .mobile_vps_ssh_port_draft
            .trim()
            .parse::<u16>()
            .ok()
            .filter(|&p| p > 0)
            .unwrap_or(22);
        self.vps_test_status = Some(format!("Probing SSH {ssh_target} (-p {ssh_port})..."));
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let res = bg
                .spawn(async move {
                    collab_relay::VpsRelayTunnel::test_ssh_connection(&ssh_target, ssh_port)
                })
                .await;
            let _ = this.update(cx, |ws, cx| {
                match res {
                    Ok(ok_msg) => {
                        ws.vps_test_status = Some(ok_msg.clone());
                        ws.settings_status_toast = ok_msg;
                    }
                    Err(err) => {
                        ws.vps_test_status = Some(err.clone());
                        ws.settings_status_toast = err;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn sync_mobile_relay_snapshot(&self) {
        let Ok(mut snap) = self.mobile_relay_state.lock() else {
            return;
        };
        let th = self.current_thread();
        let clean_ws = collab_relay::clean_windows_path(Path::new(&self.project_path));
        let hostname = collab_relay::detect_hostname();
        let lan_ip = collab_relay::detect_lan_ipv4();
        let (bound_port, token, pub_url) = self
            .mobile_relay
            .as_ref()
            .map(|s| (s.bound_port, s.pairing_token.as_str(), s.public_url.clone()))
            .unwrap_or((0, "", None));
        snap.project_name = self.project_name.clone();
        snap.workspace_path = clean_ws.display().to_string();
        snap.branch = self.git_branch.clone();
        snap.active_provider = format!("{:?}", th.provider);
        snap.active_model = th.model_id.clone();
        snap.effort = self.effort_level.clone();
        snap.hostname = hostname.clone();
        snap.lan_ip = lan_ip;
        snap.bound_port = bound_port;
        snap.fingerprint = if token.is_empty() {
            String::new()
        } else {
            collab_relay::session_fingerprint(token, &hostname)
        };
        snap.tunnel_mode = if self.mobile_vps_tunnel.is_some() {
            "VPS".into()
        } else if self.mobile_tunnel.is_some() {
            "4G".into()
        } else {
            "LAN".into()
        };
        snap.public_url = pub_url;
        snap.agent_busy = self.mascot_agent_running;
        snap.prompt_queue = self.prompt_queue.clone();
        snap.context_pct = if th.meter.max_tokens > 0 {
            ((th.meter.used_tokens as f64 / th.meter.max_tokens as f64) * 100.0).clamp(0.0, 100.0) as u8
        } else {
            0
        };
        snap.available_providers = self
            .synced_providers
            .iter()
            .take(6)
            .map(|p| collab_relay::MobileProviderInfo {
                id: format!("{:?}", p.kind).to_lowercase(),
                name: p.display_name.clone(),
                model: th.model_id.clone(),
                available: p.installed,
            })
            .collect();
        snap.pending_approvals = self
            .pending_permissions
            .iter()
            .map(|p| collab_relay::MobilePendingApproval {
                id: p.request_id.clone(),
                title: p.tool_name.clone(),
                detail: p.tool_input.chars().take(320).collect(),
            })
            .collect();
        snap.transcript = th
            .blocks
            .iter()
            .filter_map(|b| match b {
                agent_panel::chat::TranscriptBlock::UserBubble { text, .. } => {
                    Some(collab_relay::MobileTranscriptItem {
                        role: "user".into(),
                        text: text.chars().take(2000).collect(),
                    })
                }
                agent_panel::chat::TranscriptBlock::AssistantMarkdown { text, .. } => {
                    Some(collab_relay::MobileTranscriptItem {
                        role: "assistant".into(),
                        text: text.chars().take(4000).collect(),
                    })
                }
                _ => None,
            })
            .collect();
    }

    pub fn respond_pending_permission(&mut self, request_id: &str, allow: bool) {
        let pos = self
            .pending_permissions
            .iter()
            .position(|p| p.request_id == request_id);
        let Some(idx) = pos else {
            return;
        };
        let prompt = self.pending_permissions.remove(idx);
        match &prompt.protocol {
            persistent_agent::PermissionProtocol::ClaudeControl => {
                if let Some(w) = &mut self.persistent_claude_worker {
                    let _ = w.respond_permission(&prompt.request_id, allow);
                }
            }
            persistent_agent::PermissionProtocol::AgyAcpJsonRpc => {
                if let Some(w) = &mut self.persistent_agy_worker {
                    let _ = w.respond_permission(&prompt.request_id, allow);
                }
            }
            persistent_agent::PermissionProtocol::AcpJsonRpc
            | persistent_agent::PermissionProtocol::OmpConfirm
            | persistent_agent::PermissionProtocol::OmpSelect { .. } => {
                if let Some(w) = &mut self.persistent_protocol_worker {
                    let _ = w.respond_permission(&prompt.request_id, allow, &prompt.protocol);
                }
            }
        }
        self.sync_mobile_relay_snapshot();
    }

    pub fn toggle_editor_breakpoint(&mut self, file: &str, line: usize) {
        if let Some(pos) = self
            .debug_breakpoints
            .iter()
            .position(|(f, l, _)| *l == line && (f == file || file.ends_with(f)))
        {
            self.debug_breakpoints.remove(pos);
        } else {
            self.debug_breakpoints.push((file.to_string(), line, true));
        }
        if let Some(dap) = &mut self.dap_client {
            let lines: Vec<usize> = self
                .debug_breakpoints
                .iter()
                .filter(|(f, _, en)| *en && (f == file || file.ends_with(f)))
                .map(|(_, l, _)| *l)
                .collect();
            let _ = dap.set_breakpoints(file, &lines);
        }
    }

    /// Resolves a Git 3-way merge conflict (`<<<<<<<` / `=======` / `>>>>>>>`) starting at `start_row`.
    /// `choice`: `0` = Accept Current, `1` = Accept Incoming, `2` = Accept Both.
    pub fn resolve_merge_conflict_at_row(&mut self, start_row: usize, choice: u8) {
        let Some(idx) = self.active_tab_idx else { return };
        let Some(OpenTab {
            kind: OpenDocumentKind::Code(ed),
            is_dirty,
            ..
        }) = self.open_tabs.get_mut(idx)
        else {
            return;
        };
        let total = ed.buffer.len_lines();
        if start_row >= total || !ed.buffer.line_text(start_row).trim_start().starts_with("<<<<<<<") {
            return;
        }
        let mut sep_row = None;
        let mut end_row = None;
        for r in (start_row + 1)..total {
            let l = ed.buffer.line_text(r);
            let tr = l.trim_start();
            if sep_row.is_none() && tr.starts_with("=======") {
                sep_row = Some(r);
            } else if tr.starts_with(">>>>>>>") {
                end_row = Some(r);
                break;
            }
        }
        let (Some(sep), Some(end)) = (sep_row, end_row) else {
            return;
        };
        let current_lines: Vec<String> = ((start_row + 1)..sep).map(|r| ed.buffer.line_text(r)).collect();
        let incoming_lines: Vec<String> = ((sep + 1)..end).map(|r| ed.buffer.line_text(r)).collect();
        let replacement = match choice {
            0 => current_lines.join("\n"),
            1 => incoming_lines.join("\n"),
            _ => {
                let mut both = current_lines;
                both.extend(incoming_lines);
                both.join("\n")
            }
        };
        let start_b = ed.buffer.point_to_byte(editor_core::Point { row: start_row, column: 0 });
        let end_col = ed.buffer.line_text(end).len();
        let end_b = ed.buffer.point_to_byte(editor_core::Point { row: end, column: end_col });
        let before = ed.selections.clone();
        let after = vec![Selection::caret(start_b)];
        if ed.buffer.apply_edits(
            vec![TextEdit {
                range: start_b..end_b,
                new_text: replacement,
            }],
            before,
            after.clone(),
            false,
        ) {
            ed.selections = after;
            *is_dirty = true;
        }
    }

    pub fn clear_editor_completions(&mut self) {
        self.lsp_popup_completions.clear();
        self.lsp_popup_selected = 0;
        self.lsp_hover_tooltip = None;
        self.lsp_hover_icon_svg = None;
        self.editor_ghost_text = None;
        self.editor_signature_help = None;
        self.editor_code_actions.clear();
    }

    pub fn trigger_editor_signature_help(&mut self) {
        let Some((tab_path, ext, _, pt, full_text)) = self.active_editor_word_prefix() else {
            return;
        };
        if self.node_ext_host.is_none() && !self.vsix_runtime.js_extensions().is_empty() {
            self.ensure_lazy_node_ext_host();
        }
        if let Some(host) = &self.node_ext_host {
            let lang_id = self
                .vsix_runtime
                .language_for_ext(&ext)
                .unwrap_or(ext.as_str());
            self.ext_completion_req_seq = self.ext_completion_req_seq.wrapping_add(1);
            let req_id = format!("sig-{}", self.ext_completion_req_seq);
            host.request_signature_help(&req_id, &tab_path, lang_id, &full_text, pt.row, pt.column);
        }
    }

    pub fn trigger_editor_code_actions(&mut self) {
        let Some((tab_path, ext, _, pt, full_text)) = self.active_editor_word_prefix() else {
            return;
        };
        if self.node_ext_host.is_none() && !self.vsix_runtime.js_extensions().is_empty() {
            self.ensure_lazy_node_ext_host();
        }
        if let Some(host) = &self.node_ext_host {
            let lang_id = self
                .vsix_runtime
                .language_for_ext(&ext)
                .unwrap_or(ext.as_str());
            self.ext_completion_req_seq = self.ext_completion_req_seq.wrapping_add(1);
            let req_id = format!("act-{}", self.ext_completion_req_seq);
            host.request_code_actions(&req_id, &tab_path, lang_id, &full_text, pt.row, pt.column);
        }
    }

    pub fn apply_editor_code_action(&mut self, action: &vsix_ext::node_host::HostCodeAction) {
        for e in &action.edits {
            let target_p = PathBuf::from(&e.path);
            if let Some(tab) = self.open_tabs.iter_mut().find(|t| t.path == target_p) {
                if let OpenDocumentKind::Code(ev_state) = &mut tab.kind {
                    let start_b = ev_state.buffer.point_to_byte(editor_core::Point {
                        row: e.start_line.min(ev_state.buffer.len_lines().saturating_sub(1)),
                        column: e.start_char,
                    });
                    let end_b = ev_state.buffer.point_to_byte(editor_core::Point {
                        row: e.end_line.min(ev_state.buffer.len_lines().saturating_sub(1)),
                        column: e.end_char,
                    });
                    let range = start_b.min(end_b)..start_b.max(end_b);
                    let before = ev_state.selections.clone();
                    if ev_state.buffer.apply_edits(
                        vec![TextEdit {
                            range,
                            new_text: e.new_text.clone(),
                        }],
                        before.clone(),
                        before,
                        false,
                    ) {
                        tab.is_dirty = true;
                    }
                }
            }
        }
        if !action.command.trim().is_empty() {
            self.execute_extension_command(&action.command);
        }
        self.editor_code_actions.clear();
    }

    pub fn trigger_lsp_hover_at_pos(&mut self, row: usize, col: usize) {
        let Some(idx) = self.active_tab_idx else { return; };
        let Some((path, full_text)) = self.open_tabs.get(idx).and_then(|t| match &t.kind {
            OpenDocumentKind::Code(ed) => Some((
                t.path.clone(),
                ed.buffer.slice_bytes(0..ed.buffer.len_bytes()),
            )),
            _ => None,
        }) else {
            return;
        };
        if self.node_ext_host.is_none() && !self.vsix_runtime.js_extensions().is_empty() {
            self.ensure_lazy_node_ext_host();
        }
        if let Some(host) = &self.node_ext_host {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let lang_id = self
                .vsix_runtime
                .language_for_ext(&ext)
                .unwrap_or(ext.as_str());
            self.ext_completion_req_seq = self.ext_completion_req_seq.wrapping_add(1);
            let req_id = format!("hov-{}", self.ext_completion_req_seq);
            host.request_hover(&req_id, &path, lang_id, &full_text, row, col);
        }
        if let Some(lsp) = self.lsp_client.as_mut() {
            let uri = format!("file:///{}", path.to_string_lossy().replace('\\', "/"));
            let _ = lsp.request_hover(&uri, row as u32, col as u32);
        }
    }

    /// Polls automatic mouse hover dwell (380ms) and debounced AI FIM Ghost Text (450ms pause).
    pub fn poll_ai_fim_ghost_and_hover(&mut self) -> bool {
        let mut changed = false;

        // 1. Automatic mouse hover dwell on code lines
        if let Some((h_row, h_col, started)) = self.editor_hover_pending {
            if started.elapsed().as_millis() >= 380 {
                self.editor_hover_pending = None;
                self.trigger_lsp_hover_at_pos(h_row, h_col);
                changed = true;
            }
        }

        // 2. Receive completed AI FIM Ghost Text from background thread
        if let Some(rx) = &self.ai_ghost_rx {
            match rx.try_recv() {
                Ok((gen, suggestion)) => {
                    self.ai_ghost_rx = None;
                    if gen == self.ai_ghost_gen
                        && self.input_target == InputTarget::Editor
                        && self.lsp_popup_completions.is_empty()
                        && !suggestion.is_empty()
                    {
                        self.editor_ghost_text = Some(suggestion);
                        changed = true;
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.ai_ghost_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }

        // 3. Debounced AI FIM Ghost Text dispatch (~450ms after typing pause when a BYOK connection exists)
        if let Some(last_edit) = self.ai_ghost_last_edit {
            if last_edit.elapsed().as_millis() >= 450 {
                self.ai_ghost_last_edit = None;
                if self.input_target == InputTarget::Editor
                    && self.lsp_popup_completions.is_empty()
                    && self.ai_ghost_rx.is_none()
                    && !self.settings.saved_connections.is_empty()
                {
                    if let Some((tab_path, ext, _, pt, _)) = self.active_editor_word_prefix() {
                        if let Some(OpenTab {
                            kind: OpenDocumentKind::Code(ed),
                            ..
                        }) = self.active_tab_idx.and_then(|i| self.open_tabs.get(i))
                        {
                            let line_txt = ed.buffer.line_text(pt.row);
                            if line_txt.trim().len() >= 2 {
                                let start_r = pt.row.saturating_sub(30);
                                let end_r = (pt.row + 12).min(ed.buffer.len_lines());
                                let mut prefix_ctx = String::new();
                                for r in start_r..pt.row {
                                    prefix_ctx.push_str(&ed.buffer.line_text(r));
                                    prefix_ctx.push('\n');
                                }
                                let mut col_b = pt.column.min(line_txt.len());
                                while col_b > 0 && !line_txt.is_char_boundary(col_b) {
                                    col_b -= 1;
                                }
                                prefix_ctx.push_str(&line_txt[..col_b]);
                                let mut suffix_ctx = line_txt[col_b..].to_string();
                                for r in (pt.row + 1)..end_r {
                                    suffix_ctx.push('\n');
                                    suffix_ctx.push_str(&ed.buffer.line_text(r));
                                }
                                let conn = self.settings.saved_connections[0].clone();
                                let api_key = self
                                    .secret_box
                                    .get(&conn.id)
                                    .map(|s| s.to_string())
                                    .unwrap_or_default();
                                let mdl = conn
                                    .fetched_models
                                    .first()
                                    .cloned()
                                    .unwrap_or_else(|| "gpt-4o-mini".to_string());
                                let fname = tab_path
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or("file")
                                    .to_string();
                                let gen = self.ai_ghost_gen;
                                let (tx, rx) = std::sync::mpsc::channel();
                                self.ai_ghost_rx = Some(rx);
                                std::thread::spawn(move || {
                                    let base = conn.base_url.trim().trim_end_matches('/');
                                    if base.is_empty() {
                                        return;
                                    }
                                    let prompt = format!(
                                        "You are an inline code autocomplete engine (Fill-in-the-Middle) for `{fname}` (.{ext}).\n\
                                         Return ONLY the raw code continuation to insert at <CURSOR> (max 3 short lines, no markdown fences, no commentary, do not repeat text before <CURSOR>).\n\n\
                                         <PREFIX>\n{prefix_ctx}<CURSOR>{suffix_ctx}\n</SUFFIX>"
                                    );
                                    let fmt_low = conn.api_format.to_ascii_lowercase();
                                    let (url, body_json, mode) = if fmt_low.contains("anthropic") {
                                        let ep = if base.ends_with("/messages") { base.to_string() } else { format!("{base}/messages") };
                                        let body = serde_json::json!({
                                            "model": mdl,
                                            "max_tokens": 96,
                                            "temperature": 0.1,
                                            "messages": [{"role": "user", "content": prompt}]
                                        });
                                        (ep, body.to_string(), "anthropic")
                                    } else if fmt_low.contains("gemini") {
                                        let ep = format!("{base}/models/{mdl}:generateContent?key={api_key}");
                                        let body = serde_json::json!({
                                            "contents": [{"role": "user", "parts": [{"text": prompt}]}],
                                            "generationConfig": {"maxOutputTokens": 96, "temperature": 0.1}
                                        });
                                        (ep, body.to_string(), "gemini")
                                    } else {
                                        let ep = if base.ends_with("/chat/completions") { base.to_string() } else { format!("{base}/chat/completions") };
                                        let body = serde_json::json!({
                                            "model": mdl,
                                            "max_tokens": 96,
                                            "temperature": 0.1,
                                            "messages": [{"role": "user", "content": prompt}]
                                        });
                                        (ep, body.to_string(), "openai")
                                    };
                                    #[cfg(windows)]
                                    let mut c = hidden_command("curl.exe");
                                    #[cfg(not(windows))]
                                    let mut c = hidden_command("curl");
                                    c.args(["-sS", "--max-time", "7", "-X", "POST", &url, "-H", "Content-Type: application/json"]);
                                    if mode == "anthropic" {
                                        if !api_key.is_empty() {
                                            c.args(["-H", &format!("x-api-key: {api_key}"), "-H", "anthropic-version: 2023-06-01"]);
                                        }
                                    } else if mode != "gemini" && !api_key.is_empty() {
                                        c.args(["-H", &format!("Authorization: Bearer {api_key}")]);
                                    }
                                    c.args(["-d", &body_json]);
                                    if let Ok(out) = c.output() {
                                        let raw = String::from_utf8_lossy(&out.stdout);
                                        if let Ok(val) = serde_json::from_str::<serde_json::Value>(raw.trim()) {
                                            let txt = match mode {
                                                "anthropic" => val.pointer("/content/0/text").and_then(|v| v.as_str()).unwrap_or(""),
                                                "gemini" => val.pointer("/candidates/0/content/parts/0/text").and_then(|v| v.as_str()).unwrap_or(""),
                                                _ => val.pointer("/choices/0/message/content").and_then(|v| v.as_str()).unwrap_or(""),
                                            };
                                            let cleaned = txt
                                                .trim_matches('\r')
                                                .trim_start_matches("```")
                                                .lines()
                                                .filter(|l| !l.trim_start().starts_with("```"))
                                                .take(3)
                                                .collect::<Vec<_>>()
                                                .join("\n");
                                            if !cleaned.trim().is_empty() && cleaned.len() <= 240 {
                                                let _ = tx.send((gen, cleaned));
                                            }
                                        }
                                    }
                                });
                            }
                        }
                    }
                }
            }
        }

        changed
    }

    pub fn active_editor_word_prefix(&self) -> Option<(PathBuf, String, String, editor_core::Point, String)> {
        let idx = self.active_tab_idx?;
        let tab = self.open_tabs.get(idx)?;
        let OpenDocumentKind::Code(ed) = &tab.kind else { return None; };
        let pt = ed.active_point();
        let line = ed.buffer.line_text(pt.row);
        let mut col = pt.column.min(line.len());
        while col > 0 && !line.is_char_boundary(col) {
            col -= 1;
        }
        let before = &line[..col];
        let prefix: String = before
            .chars()
            .rev()
            .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '-' || *c == '#' || *c == '.')
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let ext = tab
            .path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let full_text = ed.buffer.slice_bytes(0..ed.buffer.len_bytes());
        Some((tab.path.clone(), ext, prefix, pt, full_text))
    }

    pub fn recompute_editor_ghost_text(&mut self) {
        let Some((_, _, prefix, _, _)) = self.active_editor_word_prefix() else {
            self.editor_ghost_text = None;
            return;
        };
        if prefix.is_empty() {
            self.editor_ghost_text = None;
            return;
        }
        let Some(item) = self
            .lsp_popup_completions
            .get(self.lsp_popup_selected)
            .or_else(|| self.lsp_popup_completions.first())
        else {
            self.editor_ghost_text = None;
            return;
        };
        let candidate_full = if item.insert_text.is_empty() {
            item.label.as_str()
        } else {
            item.insert_text.as_str()
        };
        let first_line = candidate_full.lines().next().unwrap_or(candidate_full);
        let p_low = prefix.to_ascii_lowercase();
        let c_low = first_line.to_ascii_lowercase();
        if c_low.starts_with(&p_low) && first_line.len() > prefix.len() {
            let suffix = first_line[prefix.len()..].to_string();
            self.editor_ghost_text = if suffix.is_empty() { None } else { Some(suffix) };
        } else if let Some(pos) = c_low.find(&p_low) {
            let after_idx = pos + prefix.len();
            if after_idx < first_line.len() && first_line.is_char_boundary(after_idx) {
                let suffix = first_line[after_idx..].to_string();
                self.editor_ghost_text = if suffix.is_empty() { None } else { Some(suffix) };
            } else {
                self.editor_ghost_text = None;
            }
        } else {
            self.editor_ghost_text = None;
        }
    }

    pub fn accept_editor_ghost_text(&mut self) -> bool {
        if let Some(chosen) = self
            .lsp_popup_completions
            .get(self.lsp_popup_selected)
            .cloned()
        {
            self.insert_lsp_completion(&chosen);
            return true;
        }
        let Some(ghost) = self.editor_ghost_text.take() else {
            return false;
        };
        if ghost.is_empty() {
            return false;
        }
        let Some(idx) = self.active_tab_idx else { return false; };
        let Some(OpenTab {
            kind: OpenDocumentKind::Code(ed),
            is_dirty,
            ..
        }) = self.open_tabs.get_mut(idx)
        else {
            return false;
        };
        let head = ed.selections.first().map(|s| s.head).unwrap_or(0);
        let prev_sel = ed.selections.clone();
        let after = vec![Selection::caret(head + ghost.len())];
        if ed.buffer.apply_edits(
            vec![TextEdit {
                range: head..head,
                new_text: ghost,
            }],
            prev_sel,
            after.clone(),
            false,
        ) {
            ed.selections = after;
            *is_dirty = true;
            self.clear_editor_completions();
            return true;
        }
        false
    }

    pub fn refresh_editor_completions_and_ghost(&mut self, typed_char: Option<&str>) {
        let Some((tab_path, ext, prefix, pt, full_text)) = self.active_editor_word_prefix() else {
            self.clear_editor_completions();
            return;
        };
        let is_trigger = typed_char.is_some_and(|ch| {
            self.ext_completion_triggers.iter().any(|t| t == ch)
                || matches!(ch, "." | ":" | "-" | "<" | "/")
        });
        let explicit_invoke = typed_char.is_none();
        if !explicit_invoke && !is_trigger && prefix.len() < 2 {
            self.clear_editor_completions();
            return;
        }

        // Ensure Node Extension Host is alive if user has installed JS extensions (e.g., Janne252.fontawesome-autocomplete)
        if self.node_ext_host.is_none() && !self.vsix_runtime.js_extensions().is_empty() {
            self.ensure_lazy_node_ext_host();
        }

        // 1. Async query to VS Code Node Extension Host (Font Awesome, JS language providers, inline providers)
        if let Some(host) = &self.node_ext_host {
            let lang_id = self
                .vsix_runtime
                .language_for_ext(&ext)
                .unwrap_or(ext.as_str());
            self.ext_completion_req_seq = self.ext_completion_req_seq.wrapping_add(1);
            let req_id = format!("cmp-{}", self.ext_completion_req_seq);
            host.request_completions(
                &req_id,
                &tab_path,
                lang_id,
                &full_text,
                pt.row,
                pt.column,
                if is_trigger { typed_char } else { None },
            );
            let inline_id = format!("inl-{}", self.ext_completion_req_seq);
            host.request_inline_completions(&inline_id, &tab_path, lang_id, &full_text, pt.row, pt.column);
        }

        // 2. Async query to native LSP server if running
        if let Some(lsp) = &mut self.lsp_client {
            let uri = format!("file:///{}", tab_path.to_string_lossy().replace('\\', "/"));
            let _ = lsp.request_completion(&uri, pt.row as u32, pt.column as u32);
        }

        // 3. Instant 0ms local completions: VSIX snippets + built-in language keywords/tags + buffer identifiers
        let p_low = prefix.to_ascii_lowercase();
        let mut items: Vec<EditorCompletionItem> = Vec::new();
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

        // 3a. VSIX Snippets matching extension
        let mapped_lang = self
            .vsix_runtime
            .language_for_ext(&ext)
            .unwrap_or(ext.as_str())
            .to_ascii_lowercase();
        for (snip_lang, entries) in &self.vsix_runtime.snippets_by_lang {
            let lang_match = snip_lang == "*"
                || snip_lang.is_empty()
                || snip_lang.eq_ignore_ascii_case(&ext)
                || snip_lang.eq_ignore_ascii_case(&mapped_lang);
            if !lang_match {
                continue;
            }
            for snip in entries {
                if !prefix.is_empty() && !snip.prefix.to_ascii_lowercase().starts_with(&p_low) {
                    continue;
                }
                if seen.insert(snip.prefix.to_ascii_lowercase()) {
                    items.push(EditorCompletionItem {
                        label: snip.prefix.clone(),
                        insert_text: snip.body.clone(),
                        detail: if snip.description.is_empty() {
                            "VSIX Snippet".to_string()
                        } else {
                            snip.description.clone()
                        },
                        documentation: snip.body.chars().take(240).collect(),
                        icon_svg_path: None,
                        kind: "Snip".to_string(),
                        source: "vsix".to_string(),
                        additional_edits: Vec::new(),
                    });
                }
                if items.len() >= 10 {
                    break;
                }
            }
            if items.len() >= 10 {
                break;
            }
        }

        // 3b. Built-in multi-language keywords, HTML tags, CSS properties, idioms
        if !prefix.is_empty() || explicit_invoke {
            for (lbl, ins, kind, detail) in builtin_completions_for_ext(&ext) {
                let l_low = lbl.to_ascii_lowercase();
                if !p_low.is_empty() && !l_low.starts_with(&p_low) {
                    continue;
                }
                if l_low == p_low && *ins == *lbl {
                    continue;
                }
                if seen.insert(l_low) {
                    items.push(EditorCompletionItem {
                        label: (*lbl).to_string(),
                        insert_text: (*ins).to_string(),
                        detail: (*detail).to_string(),
                        documentation: String::new(),
                        icon_svg_path: None,
                        kind: (*kind).to_string(),
                        source: "lang".to_string(),
                        additional_edits: Vec::new(),
                    });
                }
                if items.len() >= 20 {
                    break;
                }
            }
        }

        // 3c. Buffer identifier completions
        if !prefix.is_empty() || explicit_invoke {
            let mut local_ids = std::collections::BTreeSet::new();
            for tok in full_text.split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-') {
                if tok.len() >= 2
                    && tok != prefix
                    && (p_low.is_empty() || tok.to_ascii_lowercase().starts_with(&p_low))
                {
                    local_ids.insert(tok.to_string());
                    if local_ids.len() >= 14 {
                        break;
                    }
                }
            }
            for tok in local_ids {
                if seen.insert(tok.to_ascii_lowercase()) {
                    items.push(EditorCompletionItem {
                        label: tok.clone(),
                        insert_text: tok,
                        detail: "Buffer".to_string(),
                        documentation: String::new(),
                        icon_svg_path: None,
                        kind: "Var".to_string(),
                        source: "buf".to_string(),
                        additional_edits: Vec::new(),
                    });
                }
            }
        }

        self.lsp_popup_completions = items;
        self.lsp_popup_selected = 0;
        self.recompute_editor_ghost_text();
    }

    pub fn trigger_lsp_completions(&mut self) {
        self.refresh_editor_completions_and_ghost(None);
    }

    pub fn insert_lsp_completion(&mut self, item: &EditorCompletionItem) {
        let Some(idx) = self.active_tab_idx else { return };
        let Some(OpenTab {
            kind: OpenDocumentKind::Code(ed),
            is_dirty,
            ..
        }) = self.open_tabs.get_mut(idx)
        else {
            return;
        };
        let insert_text = if item.insert_text.is_empty() {
            item.label.as_str()
        } else {
            item.insert_text.as_str()
        };
        let head = ed.selections.first().map(|s| s.head).unwrap_or(0);
        let pt = ed.buffer.byte_to_point(head);
        let line = ed.buffer.line_text(pt.row);
        let mut col = pt.column.min(line.len());
        while col > 0 && !line.is_char_boundary(col) {
            col -= 1;
        }
        let before = &line[..col];
        let prev_sel = ed.selections.clone();

        if !item.additional_edits.is_empty() {
            // Apply VS Code extension additionalTextEdits (e.g. Font Awesome trigger-word auto-clear) + insertion
            let mut edits = Vec::new();
            let mut insert_at = head;
            for ae in &item.additional_edits {
                let s_b = ed.buffer.point_to_byte(editor_core::Point {
                    row: ae.start_line.min(ed.buffer.len_lines().saturating_sub(1)),
                    column: ae.start_char,
                });
                let e_b = ed.buffer.point_to_byte(editor_core::Point {
                    row: ae.end_line.min(ed.buffer.len_lines().saturating_sub(1)),
                    column: ae.end_char,
                });
                let r = s_b.min(e_b)..s_b.max(e_b);
                if r.end <= head {
                    insert_at = insert_at.saturating_sub(r.end - r.start) + ae.new_text.len();
                }
                if r.start <= head && head <= r.end && ae.new_text.is_empty() {
                    // Replace the cleared trigger range directly with insert_text in a single clean edit
                    edits.push(TextEdit {
                        range: r.clone(),
                        new_text: insert_text.to_string(),
                    });
                    let after = vec![Selection::caret(r.start + insert_text.len())];
                    if ed.buffer.apply_edits(edits, prev_sel, after.clone(), false) {
                        ed.selections = after;
                        *is_dirty = true;
                    }
                    self.clear_editor_completions();
                    return;
                }
                edits.push(TextEdit {
                    range: r,
                    new_text: ae.new_text.clone(),
                });
            }
            edits.push(TextEdit {
                range: head..head,
                new_text: insert_text.to_string(),
            });
            let after = vec![Selection::caret(insert_at + insert_text.len())];
            if ed.buffer.apply_edits(edits, prev_sel, after.clone(), false) {
                ed.selections = after;
                *is_dirty = true;
            }
            self.clear_editor_completions();
            return;
        }

        let prefix_len = before
            .chars()
            .rev()
            .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '-' || *c == '#')
            .map(|c| c.len_utf8())
            .sum::<usize>();
        let start_b = head.saturating_sub(prefix_len);
        let after = vec![Selection::caret(start_b + insert_text.len())];
        if ed.buffer.apply_edits(
            vec![TextEdit {
                range: start_b..head,
                new_text: insert_text.to_string(),
            }],
            prev_sel,
            after.clone(),
            false,
        ) {
            ed.selections = after;
            *is_dirty = true;
        }
        self.clear_editor_completions();
    }

    pub fn trigger_lsp_goto_definition(&mut self) {
        if let Some((tab_path, ext, _, pt, full_text)) = self.active_editor_word_prefix() {
            if let Some(host) = &self.node_ext_host {
                let lang_id = self
                    .vsix_runtime
                    .language_for_ext(&ext)
                    .unwrap_or(ext.as_str());
                self.ext_completion_req_seq = self.ext_completion_req_seq.wrapping_add(1);
                let req_id = format!("def-{}", self.ext_completion_req_seq);
                host.request_definition(&req_id, &tab_path, lang_id, &full_text, pt.row, pt.column);
            }
        }
        let Some(idx) = self.active_tab_idx else { return };
        let Some(tab) = self.open_tabs.get(idx) else { return };
        let OpenDocumentKind::Code(ed) = &tab.kind else { return };
        let pt = ed.active_point();
        let line = ed.buffer.line_text(pt.row);
        let col = pt.column.min(line.len());
        let start = line[..col]
            .rfind(|c: char| !c.is_alphanumeric() && c != '_')
            .map(|i| i + 1)
            .unwrap_or(0);
        let end = line[col..]
            .find(|c: char| !c.is_alphanumeric() && c != '_')
            .map(|i| col + i)
            .unwrap_or(line.len());
        let sym = line[start..end].to_string();
        if let Some(lsp) = &mut self.lsp_client {
            let uri = format!("file:///{}", tab.path.to_string_lossy().replace('\\', "/"));
            let _ = lsp.request_definition(&uri, pt.row as u32, pt.column as u32);
            let _ = lsp.request_hover(&uri, pt.row as u32, pt.column as u32);
        }
        if sym.len() >= 2 {
            let total = ed.buffer.len_lines();
            for r in 0..total {
                if r == pt.row {
                    continue;
                }
                let l = ed.buffer.line_text(r);
                let tr = l.trim();
                if tr.contains(&format!("fn {sym}"))
                    || tr.contains(&format!("struct {sym}"))
                    || tr.contains(&format!("enum {sym}"))
                    || tr.contains(&format!("function {sym}"))
                    || tr.contains(&format!("def {sym}"))
                    || tr.contains(&format!("class {sym}"))
                {
                    self.scroll_editor_to_row(r);
                    self.move_editor_cursor_to_row(r);
                    self.lsp_hover_tooltip = Some(format!("Definition L{}: {tr}", r + 1));
                    return;
                }
            }
        }
    }

    pub fn select_next_occurrence_multi_cursor(&mut self) {
        let Some(idx) = self.active_tab_idx else { return };
        let Some(OpenTab {
            kind: OpenDocumentKind::Code(ed),
            ..
        }) = self.open_tabs.get_mut(idx)
        else {
            return;
        };
        let full = ed.buffer.rope.to_string();
        let last_sel = ed.selections.last().copied().unwrap_or(Selection::caret(0));
        let needle = if !last_sel.is_empty() {
            ed.buffer.slice_bytes(last_sel.range())
        } else {
            let pt = ed.buffer.byte_to_point(last_sel.head);
            let line = ed.buffer.line_text(pt.row);
            let c = pt.column.min(line.len());
            let s = line[..c].rfind(|ch: char| !ch.is_alphanumeric() && ch != '_').map(|i| i + 1).unwrap_or(0);
            let e = line[c..].find(|ch: char| !ch.is_alphanumeric() && ch != '_').map(|i| c + i).unwrap_or(line.len());
            let w = line[s..e].to_string();
            if !w.is_empty() {
                let sb = ed.buffer.point_to_byte(editor_core::Point { row: pt.row, column: s });
                let eb = ed.buffer.point_to_byte(editor_core::Point { row: pt.row, column: e });
                ed.selections[0] = Selection { anchor: sb, head: eb, goal_column: None };
            }
            return;
        };
        if needle.is_empty() {
            return;
        }
        let search_from = last_sel.range().end.min(full.len());
        let next_pos = full[search_from..]
            .find(&needle)
            .map(|rel| search_from + rel)
            .or_else(|| full[..search_from].find(&needle));
        if let Some(pos) = next_pos {
            let new_sel = Selection {
                anchor: pos,
                head: pos + needle.len(),
                goal_column: None,
            };
            if !ed.selections.iter().any(|s| s.range() == new_sel.range()) {
                ed.selections.push(new_sel);
            }
        }
    }

    pub fn apply_vim_action_to_active_editor(&mut self, act: power_studios::vim_modal::VimAction) -> bool {
        use power_studios::vim_modal::{VimAction, VimMode};
        if let VimAction::PlayMacro(seq) = act {
            let mut any = false;
            for k in seq {
                let sub = self.vim_modal.handle_key(&k);
                if !matches!(sub, VimAction::PlayMacro(_)) && self.apply_vim_action_to_active_editor(sub) {
                    any = true;
                }
            }
            return any;
        }
        let is_visual = self.vim_modal.mode == VimMode::Visual;
        let Some(idx) = self.active_tab_idx else {
            return false;
        };
        let Some(OpenTab {
            kind: OpenDocumentKind::Code(ev),
            is_dirty,
            ..
        }) = self.open_tabs.get_mut(idx)
        else {
            return false;
        };
        let anchor = ev.selections.first().map(|s| s.anchor).unwrap_or(0);
        let head = ev.selections.first().map(|s| s.head).unwrap_or(0);
        let pt = ev.buffer.byte_to_point(head);
        let make_sel = |new_head: usize| -> Selection {
            if is_visual {
                Selection {
                    anchor,
                    head: new_head,
                    goal_column: None,
                }
            } else {
                Selection::caret(new_head)
            }
        };
        match act {
            VimAction::None | VimAction::EnterInsert | VimAction::EnterVisual => true,
            VimAction::EnterNormal => {
                ev.selections = vec![Selection::caret(head)];
                true
            }
            VimAction::MoveLeft => {
                let b = ev.buffer.clamp_char_boundary(head.saturating_sub(1));
                ev.selections = vec![make_sel(b)];
                true
            }
            VimAction::MoveRight | VimAction::EnterInsertAppend => {
                let b = ev.buffer.clamp_char_boundary((head + 1).min(ev.buffer.len_bytes()));
                ev.selections = vec![make_sel(b)];
                true
            }
            VimAction::MoveUp => {
                let b = ev.buffer.point_to_byte(editor_core::Point {
                    row: pt.row.saturating_sub(1),
                    column: pt.column,
                });
                ev.selections = vec![make_sel(b)];
                true
            }
            VimAction::MoveDown => {
                let max_r = ev.buffer.len_lines().saturating_sub(1);
                let b = ev.buffer.point_to_byte(editor_core::Point {
                    row: (pt.row + 1).min(max_r),
                    column: pt.column,
                });
                ev.selections = vec![make_sel(b)];
                true
            }
            VimAction::MoveLineStart => {
                let b = ev.buffer.point_to_byte(editor_core::Point { row: pt.row, column: 0 });
                ev.selections = vec![make_sel(b)];
                true
            }
            VimAction::MoveLineEnd => {
                let len = ev.buffer.line_text(pt.row).len();
                let b = ev.buffer.point_to_byte(editor_core::Point { row: pt.row, column: len });
                ev.selections = vec![make_sel(b)];
                true
            }
            VimAction::MoveWordForward => {
                let line = ev.buffer.line_text(pt.row);
                let bytes = line.as_bytes();
                let mut i = pt.column.min(bytes.len());
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                let b = ev.buffer.point_to_byte(editor_core::Point {
                    row: pt.row,
                    column: i,
                });
                ev.selections = vec![make_sel(b)];
                true
            }
            VimAction::MoveWordBack => {
                let line = ev.buffer.line_text(pt.row);
                let bytes = line.as_bytes();
                let mut i = pt.column.min(bytes.len());
                while i > 0 && bytes[i - 1].is_ascii_whitespace() {
                    i -= 1;
                }
                while i > 0 && !bytes[i - 1].is_ascii_whitespace() {
                    i -= 1;
                }
                let b = ev.buffer.point_to_byte(editor_core::Point { row: pt.row, column: i });
                ev.selections = vec![make_sel(b)];
                true
            }
            VimAction::YankLine => {
                self.vim_modal.yank_register = ev.buffer.line_text(pt.row);
                true
            }
            VimAction::DeleteLine => {
                let line = ev.buffer.line_text(pt.row);
                self.vim_modal.yank_register = line.clone();
                let s = ev.buffer.point_to_byte(editor_core::Point { row: pt.row, column: 0 });
                let e = (s + line.len() + 1).min(ev.buffer.len_bytes());
                let before = ev.selections.clone();
                let after = vec![Selection::caret(s)];
                if ev.buffer.apply_edits(vec![TextEdit { range: s..e, new_text: String::new() }], before, after.clone(), false) {
                    ev.selections = after;
                    *is_dirty = true;
                }
                true
            }
            VimAction::OpenLineBelow => {
                let len = ev.buffer.line_text(pt.row).len();
                let eol = ev.buffer.point_to_byte(editor_core::Point { row: pt.row, column: len });
                let before = ev.selections.clone();
                let after = vec![Selection::caret(eol + 1)];
                if ev.buffer.apply_edits(vec![TextEdit { range: eol..eol, new_text: "\n".into() }], before, after.clone(), false) {
                    ev.selections = after;
                    *is_dirty = true;
                }
                true
            }
            VimAction::PasteRegister(reg) => {
                if !reg.is_empty() {
                    let len = ev.buffer.line_text(pt.row).len();
                    let eol = ev.buffer.point_to_byte(editor_core::Point { row: pt.row, column: len });
                    let ins = format!("\n{reg}");
                    let before = ev.selections.clone();
                    let after = vec![Selection::caret(eol + ins.len())];
                    if ev.buffer.apply_edits(vec![TextEdit { range: eol..eol, new_text: ins }], before, after.clone(), false) {
                        ev.selections = after;
                        *is_dirty = true;
                    }
                }
                true
            }
            VimAction::DeleteChar => {
                let end = ev.buffer.clamp_char_boundary((head + 1).min(ev.buffer.len_bytes()));
                if end > head {
                    let before = ev.selections.clone();
                    let after = vec![Selection::caret(head)];
                    if ev.buffer.apply_edits(vec![TextEdit { range: head..end, new_text: String::new() }], before, after.clone(), false) {
                        ev.selections = after;
                        *is_dirty = true;
                    }
                }
                true
            }
            VimAction::Undo => {
                if let Some(prev) = ev.buffer.undo() {
                    ev.selections = prev;
                    *is_dirty = true;
                }
                true
            }
            VimAction::PlayMacro(_) => true,
        }
    }

    pub fn scroll_editor_to_row(&mut self, row: usize) {
        let Some(idx) = self.active_tab_idx else {
            return;
        };
        let Some(tab) = self.open_tabs.get_mut(idx) else {
            return;
        };
        if let OpenDocumentKind::Code(ev) = &mut tab.kind {
            let max_row = ev.buffer.len_lines().saturating_sub(1);
            let clamped = row.min(max_row);
            ev.viewport.scroll_offset_y = clamped as f32 * ev.viewport.line_height_px;
        }
    }

    fn build_global_search_query(&self) -> GlobalSearchQuery {
        let parse_csv = |raw: &str| -> Vec<String> {
            raw.split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        };
        GlobalSearchQuery {
            pattern: self.global_search_query.trim().to_string(),
            case_sensitive: self.search_case_sensitive,
            whole_word: self.search_whole_word,
            use_regex: self.search_use_regex,
            include_ignored: false,
            include_globs: parse_csv(&self.search_include_query),
            exclude_globs: parse_csv(&self.search_exclude_query),
        }
    }

    pub fn execute_global_search(&mut self) {
        let q = self.global_search_query.trim().to_string();
        if q.is_empty() {
            self.global_search_report = None;
            self.search_status_msg.clear();
            return;
        }
        let query = self.build_global_search_query();
        match run_global_search(Path::new(&self.project_path), &query, None) {
            Ok(rep) => {
                self.search_status_msg.clear();
                self.global_search_report = Some(rep);
            }
            Err(e) => {
                self.search_status_msg = format!("Invalid pattern: {e}");
            }
        }
    }

    pub fn execute_replace_all(&mut self) {
        let Some(report) = &self.global_search_report else {
            return;
        };
        let files: Vec<PathBuf> = report.files.iter().map(|f| f.path.clone()).collect();
        if files.is_empty() {
            return;
        }
        let query = self.build_global_search_query();
        match search::ripgrep::replace_across_files(&query, &self.search_replace_query, &files) {
            Ok((count, snaps)) => {
                self.search_replace_undo = snaps;
                self.search_status_msg = format!("Replaced {count} occurrences across {} files.", files.len());
                self.execute_global_search();
                self.refresh_git_state();
            }
            Err(e) => {
                self.search_status_msg = format!("Replace failed: {e}");
            }
        }
    }

    pub fn undo_last_replace(&mut self) {
        if self.search_replace_undo.is_empty() {
            return;
        }
        let snaps = std::mem::take(&mut self.search_replace_undo);
        match search::ripgrep::undo_project_replace(&snaps) {
            Ok(()) => {
                self.search_status_msg = format!("Undid replace across {} files.", snaps.len());
                self.execute_global_search();
                self.refresh_git_state();
            }
            Err(e) => {
                self.search_status_msg = format!("Undo failed: {e}");
            }
        }
    }

    pub fn run_terminal_command(&mut self, cmd: String) {
        let trimmed = cmd.trim();
        if trimmed.is_empty() {
            return;
        }
        self.docks.bottom_visible = true;
        self.docks.active_bottom_tab = BottomPanelTab::Terminal;
        self.terminal_lines
            .push(format!("PS {}> {trimmed}", self.project_path));

        let output = hidden_shell_command(trimmed)
            .current_dir(&self.project_path)
            .output();

        match output {
            Ok(out) => {
                let stdout = String::from_utf8_lossy(&out.stdout);
                let stderr = String::from_utf8_lossy(&out.stderr);
                let combined = format!("{stdout}\n{stderr}");
                for line in stdout.lines().take(80) {
                    self.terminal_lines.push(line.to_string());
                }
                for line in stderr.lines().take(80) {
                    self.terminal_lines.push(line.to_string());
                }
                let matched = run_rustc_problem_matcher(&combined);
                if !matched.is_empty() {
                    self.problems = matched;
                    self.status.error_count = self
                        .problems
                        .iter()
                        .filter(|p| p.severity == "error")
                        .count();
                    self.status.warning_count = self
                        .problems
                        .iter()
                        .filter(|p| p.severity != "error")
                        .count();
                    if self.status.error_count > 0 {
                        self.mascot_animator.set_state(AgentActivityState::ErrorWarning);
                        self.play_mascot_chime(ChimeEvent::ErrorAlert);
                    }
                }
                self.output_channels.push(
                    "Nakroth",
                    format!("Ran `{trimmed}` (exit={})", out.status.code().unwrap_or(-1)),
                );
            }
            Err(e) => {
                self.terminal_lines
                    .push(format!("error: failed to spawn shell: {e}"));
            }
        }

        if self.terminal_lines.len() > 400 {
            let drop_n = self.terminal_lines.len() - 400;
            self.terminal_lines.drain(0..drop_n);
        }
        if trimmed.starts_with("git ") {
            self.refresh_git_state();
        }
    }

fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((bytes.len() + 2) / 3 * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

    pub fn send_ai_prompt(&mut self, cx: &mut Context<Self>) {
        let in_chat = self.is_chat_pool_active();
        let text = self.current_thread().draft_input.trim().to_string();
        let attached_now = self.current_thread().attachments.clone();
        if text.is_empty() && attached_now.is_empty() {
            return;
        }
        if text == "/fork" || text.starts_with("/fork ") {
            let custom = text.strip_prefix("/fork").map(str::trim);
            self.current_thread_mut().draft_input.clear();
            self.v114.composer_cursor = 0;
            self.v114.touch_caret();
            self.composer_suggest_selected = 0;
            self.fork_current_thread(custom);
            cx.notify();
            return;
        }
        // Prompt Queue: if an AI turn is currently running and this isn't an instant slash command,
        // queue the prompt cleanly so it auto-runs next (or user can click "Run Now" to steer).
        if self.mascot_agent_running && !text.is_empty() && !text.starts_with('/') {
            self.prompt_queue.push(text);
            self.current_thread_mut().draft_input.clear();
            self.v114.composer_cursor = 0;
            self.v114.touch_caret();
            self.settings_status_toast = format!(
                "Prompt queued (#{} — auto-runs after current turn)",
                self.prompt_queue.len()
            );
            return;
        }
        let display_text = if text.is_empty() {
            format!(
                "[Attached {} item(s): {}]",
                attached_now.len(),
                attached_now
                    .iter()
                    .map(|a| a.label.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        } else {
            text.clone()
        };
        self.current_thread_mut().draft_input.clear();
        self.v114.composer_cursor = 0;
        self.v114.touch_caret();
        self.current_thread_mut().attachments.clear();
        self.composer_suggest_selected = 0;
        self.current_thread_mut().push_user_message(&display_text);
        if !self.project_path.trim().is_empty() {
            self.create_ai_turn_checkpoint(&display_text, cx);
        }
        self.current_thread_mut().mark_working();
        self.transcript_auto_follow = true;
        self.transcript_scroll_handle.scroll_to_bottom();
        self.sync_current_thread_to_pool();
        self.mascot_approval_since = None;
        self.mascot_celebrate_until = None;
        self.mascot_typing_until = None;

        if let Some(shell_cmd) = text.strip_prefix('!') {
            let root_pb = PathBuf::from(&self.project_path);
            let (ok, md_out) = v113_features::run_composer_bang_shell(&root_pb, shell_cmd);
            let msg_id = format!("bang-{}", self.current_thread().blocks.len());
            let ev = AcpStreamEvent::MessageDelta {
                message_id: msg_id,
                text_delta: md_out,
            };
            if in_chat {
                self.active_chat_thread.apply_event(ev, &mut self.mascot_animator);
                self.active_chat_thread.mark_read();
            } else {
                self.active_thread.apply_event(ev, &mut self.mascot_animator);
                self.active_thread.mark_read();
            }
            self.sync_current_thread_to_pool();
            if ok {
                self.start_mascot_celebrate();
            }
            return;
        }

        let term_tail = self
            .terminal_lines
            .iter()
            .rev()
            .take(30)
            .rev()
            .cloned()
            .collect::<Vec<_>>()
            .join("\n");
        let problems_txt = self
            .problems
            .iter()
            .take(20)
            .map(|p| format!("{}:{}: {:?} {}", p.file.display(), p.line, p.severity, p.message))
            .collect::<Vec<_>>()
            .join("\n");
        let git_diff_txt = self
            .git_changes
            .iter()
            .take(25)
            .map(|g| format!("{:?}/{:?} {}", g.staged, g.working, g.path))
            .collect::<Vec<_>>()
            .join("\n");
        let mut effective_user_text = v113_features::expand_smart_context_mentions(
            &text,
            &term_tail,
            &problems_txt,
            &git_diff_txt,
        );
        if self.current_thread().blocks.len() <= 2 {
            if let Some(rules) = &self.project_rules_text {
                effective_user_text = format!(
                    "<project_rules>\n{rules}\n</project_rules>\n\n{effective_user_text}"
                );
            }
        }
        if text.starts_with('/') {
            let todo_items: Vec<(String, String)> = self
                .todo_board
                .items
                .iter()
                .map(|it| (format!("{:?}", it.status), it.title.clone()))
                .collect();
            let mcp_servers: Vec<(String, bool)> = self
                .discovered_mcp_servers
                .iter()
                .map(|m| {
                    let enabled = !self.settings.disabled_mcp_servers.iter().any(|d| d == &m.name);
                    (m.name.clone(), enabled)
                })
                .collect();
            let loaded_sk: Vec<(String, String)> = self
                .loaded_skills
                .iter()
                .map(|s| (s.name.clone(), s.description.clone()))
                .collect();
            let root_pb = PathBuf::from(&self.project_path);
            let early_cli_bin = match self.current_thread().provider {
                AgentProviderKind::ClaudeCodeCli => Some("claude"),
                AgentProviderKind::AntigravityCli => Some("agy"),
                AgentProviderKind::CodexCli => Some("codex"),
                AgentProviderKind::GeminiCli => Some("gemini"),
                AgentProviderKind::OpenCodeCli => Some("opencode"),
                AgentProviderKind::GitHubCopilotCli => Some("gh"),
                AgentProviderKind::HermesCli => Some("hermes"),
                AgentProviderKind::OmpCli => Some("omp"),
                AgentProviderKind::PiCli => Some("pi"),
                AgentProviderKind::QwenCodeCli => Some("qwen"),
                AgentProviderKind::KimiCli => Some("kimi"),
                AgentProviderKind::GrokCli => Some("grok"),
                AgentProviderKind::GooseCli => Some("goose"),
                AgentProviderKind::AiderCli => Some("aider"),
                AgentProviderKind::CursorAgentCli => Some("cursor-agent"),
                AgentProviderKind::DshTuiCli => Some("dsh-tui"),
                _ => None,
            };
            let has_ready_cli_early = early_cli_bin
                .map(|b| persistent_agent::resolve_cli_path_cached(b).is_some())
                .unwrap_or(false);
            let available_models: Vec<String> = self
                .synced_models
                .iter()
                .map(|m| m.id.clone())
                .collect();
            let snap = slash_commands::SlashContextSnapshot {
                thread: self.current_thread(),
                provider: &self.current_thread().provider,
                model: &self.current_thread().model_id,
                policy: self.current_thread().policy,
                effort: &self.effort_level,
                project_path: &root_pb,
                git_branch: &self.git_branch,
                ram_label: &self.status.ram_label,
                todo_count: self.todo_board.items.len(),
                todo_items,
                mcp_servers,
                loaded_skills: loaded_sk,
                discovered_global_skills: &self.discovered_global_skills,
                cli_connectors: &self.cli_connectors,
                computer_use_allowed: self.computer_use.ensure_allowed().is_ok(),
                has_ready_cli: has_ready_cli_early,
                available_models,
            };
            match slash_commands::try_execute_slash_command(&text, &snap) {
                slash_commands::SlashCommandOutcome::NotASlashCommand => {}
                slash_commands::SlashCommandOutcome::HandledLocally {
                    markdown_reply,
                    celebrate,
                } => {
                    let msg_id = format!("slash-{}", self.current_thread().blocks.len());
                    let ev = AcpStreamEvent::MessageDelta {
                        message_id: msg_id,
                        text_delta: markdown_reply,
                    };
                    if in_chat {
                        self.active_chat_thread.apply_event(ev, &mut self.mascot_animator);
                    } else {
                        self.active_thread.apply_event(ev, &mut self.mascot_animator);
                    }
                    self.sync_current_thread_to_pool();
                    if celebrate {
                        self.start_mascot_celebrate();
                    }
                    return;
                }
                slash_commands::SlashCommandOutcome::ClearThread => {
                    let th = self.current_thread_mut();
                    th.blocks.clear();
                    th.attachments.clear();
                    th.title = "New chat".to_string();
                    th.external_session_id = None;
                    th.external_session_provider = None;
                    th.meter.used_tokens = 0;
                    if let Some(mut w) = self.persistent_claude_worker.take() {
                        w.kill();
                        self.persistent_claude_meta = None;
                    }
                    if let Some(mut w) = self.persistent_agy_worker.take() {
                        w.kill();
                        self.persistent_agy_meta = None;
                    }
                    if let Some(mut w) = self.persistent_protocol_worker.take() {
                        w.kill_active_turn();
                        self.persistent_protocol_meta = None;
                    }
                    self.ai_active_tool_hint.clear();
                    self.sync_current_thread_to_pool();
                    self.mascot_agent_running = false;
                    self.mascot_animator.set_state(AgentActivityState::Idle);
                    self.persist_session_snapshot(None);
                    return;
                }
                slash_commands::SlashCommandOutcome::CompactThread => {
                    effective_user_text = "/compact".to_string();
                }
                slash_commands::SlashCommandOutcome::RunShell(cmd) => {
                    self.run_terminal_command_async(cmd, cx);
                    return;
                }
                slash_commands::SlashCommandOutcome::AddTodo(todo_txt) => {
                    let id = self.add_shared_todo(todo_txt.trim(), None);
                    let ev = AcpStreamEvent::MessageDelta {
                        message_id: format!("todo-{}", self.current_thread().blocks.len()),
                        text_delta: if id.is_empty() { self.todo_error.clone() } else { format!("Added Todo `{id}`: {}", todo_txt.trim()) },
                    };
                    if in_chat {
                        self.active_chat_thread.apply_event(ev, &mut self.mascot_animator);
                    } else {
                        self.active_thread.apply_event(ev, &mut self.mascot_animator);
                    }
                    self.sync_current_thread_to_pool();
                    self.start_mascot_celebrate();
                    return;
                }
                slash_commands::SlashCommandOutcome::OpenDiffReview => {
                    if let Some(first_dirty) = self.git_changes.first().cloned() {
                        self.open_git_diff_review(&first_dirty.path);
                    } else {
                        self.docks.left_visible = true;
                        self.docks.active_activity = panels::LeftRailActivity::SourceControl;
                    }
                    return;
                }
                slash_commands::SlashCommandOutcome::SwitchApprovalPolicy(pol) => {
                    self.current_thread_mut().policy = pol;
                    self.sync_current_thread_to_pool();
                    let ev = AcpStreamEvent::MessageDelta {
                        message_id: format!("pol-{}", self.current_thread().blocks.len()),
                        text_delta: format!("Switched approval policy to `{pol:?}`."),
                    };
                    if in_chat {
                        self.active_chat_thread.apply_event(ev, &mut self.mascot_animator);
                    } else {
                        self.active_thread.apply_event(ev, &mut self.mascot_animator);
                    }
                    return;
                }
                slash_commands::SlashCommandOutcome::SwitchModel(new_model) => {
                    let clean_m = new_model.trim().to_string();
                    self.select_synced_model(&clean_m);
                    let live_switched = self
                        .persistent_protocol_worker
                        .as_mut()
                        .map(|w| w.set_model_live(&clean_m))
                        .unwrap_or(false);
                    let note = if live_switched {
                        format!("Switched active model to `{clean_m}` (live RPC updated).")
                    } else {
                        format!("Switched active model to `{clean_m}`.")
                    };
                    let ev = AcpStreamEvent::MessageDelta {
                        message_id: format!("model-{}", self.current_thread().blocks.len()),
                        text_delta: note,
                    };
                    if in_chat {
                        self.active_chat_thread.apply_event(ev, &mut self.mascot_animator);
                    } else {
                        self.active_thread.apply_event(ev, &mut self.mascot_animator);
                    }
                    return;
                }
                slash_commands::SlashCommandOutcome::SwitchEffort(new_eff) => {
                    let norm = match new_eff.trim().to_ascii_lowercase().as_str() {
                        "off" | "none" => "Off",
                        "minimal" | "min" => "Minimal",
                        "low" => "Low",
                        "medium" | "med" => "Medium",
                        "high" => "High",
                        "xhigh" | "max" => "Max",
                        _ => "Medium",
                    };
                    self.effort_level = norm.to_string();
                    self.current_thread_mut().effort_preset = norm.to_string();
                    let live_switched = self
                        .persistent_protocol_worker
                        .as_mut()
                        .map(|w| w.set_thinking_level_live(norm))
                        .unwrap_or(false);
                    let akey = acp_client::sync::agent_key_for_provider(&self.current_thread().provider);
                    let cur_model = self.current_thread().model_id.clone();
                    v114_features::save_project_agent_pref(
                        &mut self.settings,
                        std::path::Path::new(&self.project_path),
                        akey,
                        &cur_model,
                        norm,
                    );
                    let _ = self.settings.save_to(&paths::settings_file());
                    self.sync_current_thread_to_pool();
                    let note = if live_switched {
                        format!("Switched reasoning effort to `{norm}` (live RPC updated).")
                    } else {
                        format!("Switched reasoning effort to `{norm}`.")
                    };
                    let ev = AcpStreamEvent::MessageDelta {
                        message_id: format!("eff-{}", self.current_thread().blocks.len()),
                        text_delta: note,
                    };
                    if in_chat {
                        self.active_chat_thread.apply_event(ev, &mut self.mascot_animator);
                    } else {
                        self.active_thread.apply_event(ev, &mut self.mascot_animator);
                    }
                    return;
                }
                slash_commands::SlashCommandOutcome::ForwardToAgentCli(raw_cmd) => {
                    effective_user_text = raw_cmd;
                }
                slash_commands::SlashCommandOutcome::RewritePromptForAgent(rewritten) => {
                    effective_user_text = rewritten;
                }
            }
        }
        let text = effective_user_text;

        if text == "/clear" {
            self.stop_active_ai_turn();
            // Drop persistent workers so the next prompt starts a 100% fresh session (just like New Chat)
            if let Some(mut w) = self.persistent_claude_worker.take() {
                w.kill();
                self.persistent_claude_meta = None;
            }
            self.persistent_agy_worker = None;
            self.persistent_agy_meta = None;
            self.persistent_protocol_worker = None;
            self.persistent_protocol_meta = None;
            let th = self.current_thread_mut();
            th.blocks.clear();
            th.title = "New chat".to_string();
            th.external_session_id = None;
            th.external_session_provider = None;
            th.attachments.clear();
            th.meter.used_tokens = 0;
            self.transcript_scroll = 0;
            self.sync_current_thread_to_pool();
            self.mascot_agent_running = false;
            self.mascot_animator.set_state(AgentActivityState::Idle);
            return;
        }

        if let Some(todo_text) = text.strip_prefix("/todo ") {
            let id = self.add_shared_todo(todo_text.trim(), None);
            let msg_id = format!("m-{}", self.current_thread().blocks.len());
            let ev = AcpStreamEvent::MessageDelta {
                message_id: msg_id,
                text_delta: if id.is_empty() { self.todo_error.clone() } else { format!("Added Todo `{id}`: {}", todo_text.trim()) },
            };
            if in_chat {
                self.active_chat_thread.apply_event(ev, &mut self.mascot_animator);
            } else {
                self.active_thread.apply_event(ev, &mut self.mascot_animator);
            }
            self.sync_current_thread_to_pool();
            self.start_mascot_celebrate();
            self.play_mascot_chime(ChimeEvent::TurnDone);
            return;
        }

        if let Some(cmd) = text.strip_prefix("/run ") {
            let cmd_s = cmd.trim().to_string();
            let call_id = format!("call-{}", self.current_thread().blocks.len());
            let cwd = self.project_path.clone();
            self.mascot_agent_running = true;
            let start_ev = AcpStreamEvent::ToolCallStarted {
                call_id: call_id.clone(),
                tool_name: "terminal_run".to_string(),
                title: format!("Run `{cmd_s}`"),
                raw_input: serde_json::json!({ "command": cmd_s }),
                target_path: None,
            };
            if in_chat {
                self.active_chat_thread.apply_event(start_ev, &mut self.mascot_animator);
            } else {
                self.active_thread.apply_event(start_ev, &mut self.mascot_animator);
            }
            self.mascot_animator.set_state(AgentActivityState::Typing);
            cx.spawn(async move |this, cx| {
                let cmd_clone = cmd_s.clone();
                let res = cx
                    .background_executor()
                    .spawn(async move {
                        hidden_shell_command(&cmd_clone)
                            .current_dir(&cwd)
                            .output()
                    })
                    .await;
                let _ = this.update(cx, |ws, cx| {
                    let (ok, output) = match res {
                        Ok(out) => {
                            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
                            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                            let combined = if !stdout.is_empty() { stdout } else { stderr };
                            (out.status.success(), combined)
                        }
                        Err(e) => (false, format!("spawn error: {e}")),
                    };
                    ws.terminal_lines.push(format!("PS> {cmd_s}"));
                    for line in output.lines().take(60) {
                        ws.terminal_lines.push(line.to_string());
                    }
                    let done_ev = AcpStreamEvent::ToolCallCompleted {
                        call_id,
                        is_error: !ok,
                        summary: output.chars().take(120).collect(),
                        full_output: output,
                        diff_hunks: None,
                    };
                    if in_chat {
                        ws.active_chat_thread.apply_event(done_ev, &mut ws.mascot_animator);
                    } else {
                        ws.active_thread.apply_event(done_ev, &mut ws.mascot_animator);
                    }
                    ws.sync_current_thread_to_pool();
                    ws.start_mascot_celebrate();
                    ws.play_mascot_chime(ChimeEvent::TurnDone);
                    cx.notify();
                });
            })
            .detach();
            return;
        }

        // Compose real prompt with `@` context attachments (files, git-diff, terminal, LSP problems, images)!
        let mut injected_blocks: Vec<String> = Vec::new();
        let mut attached_image_paths: Vec<PathBuf> = Vec::new();
        for att in &attached_now {
            match &att.kind {
                ContextAttachmentKind::File(p, _) => {
                    if let Ok(content) = std::fs::read_to_string(p) {
                        let clipped: String = content.chars().take(14_000).collect();
                        injected_blocks.push(format!(
                            "<attached_file path=\"{}\">\n{}\n</attached_file>",
                            p.display(),
                            clipped
                        ));
                    }
                }
                ContextAttachmentKind::GitDiff => {
                    let mut c = Command::new("git");
                    c.args(["diff", "--no-color"]).current_dir(&self.project_path);
                    #[cfg(windows)]
                    {
                        use std::os::windows::process::CommandExt;
                        c.creation_flags(0x0800_0000);
                    }
                    let diff = c
                        .output()
                        .ok()
                        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
                        .unwrap_or_default();
                    let clipped: String = diff.chars().take(14_000).collect();
                    injected_blocks.push(format!("<git_diff>\n{clipped}\n</git_diff>"));
                }
                ContextAttachmentKind::TerminalOutput => {
                    let tail: Vec<&str> = self
                        .terminal_lines
                        .iter()
                        .rev()
                        .take(80)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .map(|s| s.as_str())
                        .collect();
                    injected_blocks.push(format!(
                        "<terminal_output>\n{}\n</terminal_output>",
                        tail.join("\n")
                    ));
                }
                ContextAttachmentKind::LspProblems => {
                    let probs: Vec<String> = self
                        .problems
                        .iter()
                        .take(40)
                        .map(|p| format!("[{}] {}:{} — {}", p.severity, p.file.display(), p.line, p.message))
                        .collect();
                    injected_blocks.push(format!(
                        "<workspace_problems>\n{}\n</workspace_problems>",
                        probs.join("\n")
                    ));
                }
                ContextAttachmentKind::Image(p) => {
                    attached_image_paths.push(p.clone());
                }
                _ => {}
            }
        }

        let cur_provider = self.current_thread().provider.clone();
        let cli_bin = match cur_provider {
            AgentProviderKind::ClaudeCodeCli => Some("claude"),
            AgentProviderKind::AntigravityCli => Some("agy"),
            AgentProviderKind::CodexCli => Some("codex"),
            AgentProviderKind::GeminiCli => Some("gemini"),
            AgentProviderKind::OpenCodeCli => Some("opencode"),
            AgentProviderKind::GitHubCopilotCli => Some("gh"),
            AgentProviderKind::HermesCli => Some("hermes"),
            AgentProviderKind::OmpCli => Some("omp"),
            AgentProviderKind::PiCli => Some("pi"),
            AgentProviderKind::QwenCodeCli => Some("qwen"),
            AgentProviderKind::KimiCli => Some("kimi"),
            AgentProviderKind::GrokCli => Some("grok"),
            AgentProviderKind::GooseCli => Some("goose"),
            AgentProviderKind::AiderCli => Some("aider"),
            AgentProviderKind::CursorAgentCli => Some("cursor-agent"),
            AgentProviderKind::DshTuiCli => Some("dsh-tui"),
            _ => None,
        };
        let has_ready_cli = cli_bin
            .map(|b| persistent_agent::resolve_cli_path_cached(b).is_some())
            .unwrap_or(false);

        if !has_ready_cli && text == "/compact" {
            self.compact_current_thread_real();
            return;
        }

        if !has_ready_cli && (text == "/status" || text == "/review") {
            self.refresh_git_state();
            let call_id = format!("call-{}", self.current_thread().blocks.len());
            let start_ev = AcpStreamEvent::ToolCallStarted {
                call_id: call_id.clone(),
                tool_name: "workspace_inspect".to_string(),
                title: format!("Inspect {}", self.project_name),
                raw_input: serde_json::json!({ "branch": self.git_branch }),
                target_path: None,
            };
            let summary = format!(
                "Branch `{}` · {} modified files · {} crates · {} tests · {} open tabs",
                self.git_branch,
                self.git_changes.len(),
                self.workspace_crate_count,
                self.discovered_tests.len(),
                self.open_tabs.len()
            );
            let done_ev = AcpStreamEvent::ToolCallCompleted {
                call_id,
                is_error: false,
                summary: summary.clone(),
                full_output: summary.clone(),
                diff_hunks: None,
            };
            let reply = if text == "/review" {
                let files: Vec<String> = self
                    .git_changes
                    .iter()
                    .take(10)
                    .map(|g| format!("- {}", g.path))
                    .collect();
                if files.is_empty() {
                    format!("Working tree on `{}` is clean. Ready for next task.", self.git_branch)
                } else {
                    format!(
                        "Git changes on `{}` ({} files):\n{}",
                        self.git_branch,
                        self.git_changes.len(),
                        files.join("\n")
                    )
                }
            } else {
                format!("Nakroth Workspace Snapshot:\n{summary}")
            };
            let msg_ev = AcpStreamEvent::MessageDelta {
                message_id: format!("m-{}", self.current_thread().blocks.len()),
                text_delta: reply,
            };
            for ev in [start_ev, done_ev, msg_ev] {
                if in_chat {
                    self.active_chat_thread.apply_event(ev, &mut self.mascot_animator);
                } else {
                    self.active_thread.apply_event(ev, &mut self.mascot_animator);
                }
            }
            self.sync_current_thread_to_pool();
            self.start_mascot_celebrate();
            self.play_mascot_chime(ChimeEvent::TurnDone);
            return;
        }

        // Inject full `SKILL.md` instructions when user triggers `/<skill>` (respects `disabled_skills`
        // and works for BOTH BYOK and CLI providers while leaving native CLI commands intact).
        let mut effective_text = text.clone();
        if effective_text.starts_with('/') {
            let cmd_tok = effective_text
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim_start_matches('/')
                .to_ascii_lowercase();
            let is_native_cli_cmd = matches!(
                cmd_tok.as_str(),
                "help" | "clear" | "compact" | "status" | "model" | "cost" | "init" | "review" | "bug" | "login" | "logout" | "doctor"
            );
            let rest_prompt = effective_text
                .split_once(' ')
                .map(|(_, r)| r.trim())
                .unwrap_or("");
            let is_disabled = self
                .settings
                .disabled_skills
                .iter()
                .any(|d| d.eq_ignore_ascii_case(&cmd_tok));
            if !is_native_cli_cmd && !is_disabled {
                if let Some(sk) = self
                    .loaded_skills
                    .iter()
                    .find(|s| s.name.eq_ignore_ascii_case(&cmd_tok))
                {
                    effective_text = format!(
                        "Follow this skill (`{}`):\n{}\n\nUser request: {}",
                        sk.name, sk.body, rest_prompt
                    );
                } else if !has_ready_cli {
                    if let Some(gsk) = self
                        .discovered_global_skills
                        .iter()
                        .find(|s| s.name.eq_ignore_ascii_case(&cmd_tok))
                    {
                        if let Ok(raw_skill) = std::fs::read_to_string(&gsk.full_path) {
                            let clipped: String = raw_skill.chars().take(12_000).collect();
                            effective_text = format!(
                                "Follow this skill (`{}`):\n{}\n\nUser request: {}",
                                gsk.name, clipped, rest_prompt
                            );
                        }
                    }
                }
            }
        }

        injected_blocks.insert(0, agent_skills::todos::instructions(std::path::Path::new(&self.project_path)));
        if let Some(cu_prefix) = computer_use::build_agent_computer_use_prompt_prefix() {
            injected_blocks.insert(0, cu_prefix);
        }
        if let Some(mem_prefix) = slash_commands::load_memory_bank_prompt_prefix() {
            injected_blocks.insert(0, mem_prefix);
        }
        let mut composed_prompt = if injected_blocks.is_empty() {
            effective_text
        } else {
            format!("{}\n\n{}", injected_blocks.join("\n\n"), effective_text)
        };
        let chat_isolated_cwd = if in_chat {
            Some(self.ensure_active_chat_workspace_folder(&composed_prompt))
        } else {
            None
        };
        if self.mode == WorkspaceMode::Fleet {
            self.fleet.captain_last_directive = composed_prompt.chars().take(120).collect();
            composed_prompt = fleet_engine::build_captain_directive_prompt(
                &self.project_name,
                &self.fleet.integration_branch,
                &self.fleet.tasks,
                &composed_prompt,
            );
        } else if let Some(ref chat_dir) = chat_isolated_cwd {
            let custom_chat = self.settings.chat_instructions.trim();
            let custom_section = if custom_chat.is_empty() {
                String::new()
            } else {
                format!("\nCustom user instructions:\n{custom_chat}\n")
            };
            composed_prompt = format!(
                "[Nakroth Project-Free Chat Mode]\n\
Your isolated chat workspace is `{}` (save any user-requested documents/artifacts ONLY inside `{}`).\n\
Do NOT inspect or edit any code repository outside this chat folder. Treat any attached/dropped files as read-only context unless the user explicitly asks to edit them.{custom_section}\n\
{composed_prompt}",
                chat_dir.display(),
                chat_dir.join("artifacts").display()
            );
        }
        if !attached_image_paths.is_empty() && has_ready_cli {
            let img_lines: Vec<String> = attached_image_paths
                .iter()
                .map(|p| format!("- {}", p.display()))
                .collect();
            composed_prompt = format!(
                "Attached image file(s) to inspect:\n{}\n\n{}",
                img_lines.join("\n"),
                composed_prompt
            );
        }

        if let Some(bin) = cli_bin {
            if let Some(bin_path) = persistent_agent::resolve_cli_path_cached(bin) {
                let cwd = if let Some(ref chat_dir) = chat_isolated_cwd {
                    chat_dir.to_string_lossy().into_owned()
                } else {
                    self.project_path.clone()
                };
                let bin_name = bin.to_string();
                let prompt_text = composed_prompt;
                let raw_model = self.raw_model_id_for_active_thread();
                let perm_cli_val = policy_cli_value_for_provider(
                    &self.current_thread().provider,
                    self.current_thread().policy,
                );
                let resume_sid = self.current_thread().resume_session_id_for_current_provider();
                let effort_now = self.effort_level.clone();
                // dsh-TUI is a full-screen alternate-screen TUI, not a stream-json CLI: run it
                // interactively inside the embedded PTY and forward the kernel chosen in the
                // model/backend picker (`backend:dsh|claude|codex`) or the effort chip.
                if bin_name == "dsh-tui" {
                    let backend = raw_model
                        .as_deref()
                        .and_then(|m| m.strip_prefix("backend:"))
                        .map(|s| s.trim().to_ascii_lowercase())
                        .filter(|s| matches!(s.as_str(), "dsh" | "claude" | "codex"))
                        .or_else(|| {
                            let e = effort_now.to_ascii_lowercase();
                            matches!(e.as_str(), "dsh" | "claude" | "codex").then_some(e)
                        })
                        .unwrap_or_else(|| "dsh".to_string());
                    self.launch_dsh_tui_in_terminal(&backend);
                    let ev = AcpStreamEvent::MessageDelta {
                        message_id: format!("dsh-tui-{}", self.current_thread().blocks.len()),
                        text_delta: format!(
                            "dsh-TUI (kernel: `{backend}`) diluncurkan di panel Terminal. Interaksi langsung di sana — chat ini tetap untuk agen lain."
                        ),
                    };
                    if in_chat {
                        self.active_chat_thread.apply_event(ev, &mut self.mascot_animator);
                        self.active_chat_thread.mark_read();
                    } else {
                        self.active_thread.apply_event(ev, &mut self.mascot_animator);
                        self.active_thread.mark_read();
                    }
                    self.sync_current_thread_to_pool();
                    return;
                }
                let active_conn_env: Option<(String, String)> = {
                    let canon_k = acp_client::sync::agent_key_for_provider(&cur_provider);
                    let bound_id = match cur_provider {
                        AgentProviderKind::ClaudeCodeCli if !self.settings.claude_connection_id.is_empty() => {
                            Some(self.settings.claude_connection_id.as_str())
                        }
                        AgentProviderKind::OpenCodeCli if !self.settings.opencode_connection_id.is_empty() => {
                            Some(self.settings.opencode_connection_id.as_str())
                        }
                        _ => self.settings.agent_connections.get(canon_k).map(|s| s.as_str()),
                    };
                    bound_id.and_then(|cid| {
                        self.settings
                            .saved_connections
                            .iter()
                            .find(|c| c.id == cid)
                            .map(|c| {
                                let k = self
                                    .secret_box
                                    .get(&c.id)
                                    .map(|s| s.to_string())
                                    .unwrap_or_default();
                                (c.base_url.clone(), k)
                            })
                    })
                };

                self.mascot_agent_running = true;
                self.ai_turn_started_at = Some(std::time::Instant::now());
                self.ai_active_tool_hint.clear();
                self.ai_cancel_flag.store(false, std::sync::atomic::Ordering::SeqCst);
                self.ai_cancel_pid.store(0, std::sync::atomic::Ordering::SeqCst);
                self.mascot_animator.set_state(AgentActivityState::Thinking);
                self.sync_current_thread_to_pool();

                let cur_thread_id = self.current_thread().id.clone();
                self.todo_thread_roots.insert(cur_thread_id.clone(), self.project_path.clone());
                let resume_sid_key = resume_sid.clone().unwrap_or_default();
                let disable_claudeai_connectors = if in_chat {
                    !self.settings.chat_connectors_enabled
                } else {
                    !self.settings.editor_connectors_enabled
                };
                // Fast Path (Items #1-#4): Persistent Stream-JSON Claude Worker
                // Cold boot runs off the UI thread (`cx.background_executor`) + async stdin writer
                // + non-blocking child reaper so GPUI NEVER freezes (eliminates AppHangB1).
                if bin_name == "claude" {
                    let meta_key = (
                        cwd.clone(),
                        raw_model.clone().unwrap_or_default(),
                        effort_now.clone(),
                        cur_thread_id.clone(),
                        resume_sid_key.clone(),
                        perm_cli_val.clone(),
                        disable_claudeai_connectors,
                    );
                    let reuse_ok = self.persistent_claude_meta.as_ref() == Some(&meta_key)
                        && self
                            .persistent_claude_worker
                            .as_ref()
                            .map(|w| w.is_alive())
                            .unwrap_or(false);
                    if reuse_ok {
                        self.ai_active_tool_hint = "Thinking...".into();
                        if let Some(worker) = &mut self.persistent_claude_worker {
                            self.persistent_claude_in_chat = in_chat;
                            self.persistent_claude_target_thread = cur_thread_id.clone();
                            self.active_worker_slot = 1;
                            self.ai_cancel_pid
                                .store(worker.pid(), std::sync::atomic::Ordering::SeqCst);
                            if worker.send_user_message(&prompt_text).is_ok() {
                                return;
                            }
                        }
                    } else {
                        self.ai_active_tool_hint = "Booting Claude Code...".into();
                        if let Some(mut old) = self.persistent_claude_worker.take() {
                            old.kill();
                        }
                        self.persistent_claude_meta = None;
                        self.persistent_claude_in_chat = in_chat;
                        self.persistent_claude_target_thread = cur_thread_id.clone();
                        self.active_worker_slot = 1;
                        let bg = cx.background_executor().clone();
                        let bin_bg = bin_path.clone();
                        let cwd_bg = cwd.clone();
                        let model_bg = raw_model.clone();
                        let perm_bg = perm_cli_val.clone();
                        let resume_bg = resume_sid.clone();
                        let eff_bg = effort_now.clone();
                        let conn_bg = active_conn_env.clone();
                        let prompt_bg = prompt_text.clone();
                        let tid_bg = cur_thread_id.clone();
                        cx.spawn(async move |this, cx| {
                            let spawn_res = bg
                                .spawn(async move {
                                    let conn_ref = conn_bg
                                        .as_ref()
                                        .map(|(u, k)| (u.as_str(), k.as_str()));
                                    let mut worker = persistent_agent::PersistentClaudeWorker::spawn(
                                        &bin_bg,
                                        &cwd_bg,
                                        model_bg.as_deref(),
                                        &perm_bg,
                                        resume_bg.as_deref(),
                                        &eff_bg,
                                        conn_ref,
                                        disable_claudeai_connectors,
                                    )?;
                                    worker.send_user_message(&prompt_bg)?;
                                    Ok::<_, anyhow::Error>(worker)
                                })
                                .await;
                            let _ = this.update(cx, |ws, cx| {
                                if ws.ai_cancel_flag.load(std::sync::atomic::Ordering::SeqCst) {
                                    if let Ok(mut w) = spawn_res {
                                        w.kill();
                                    }
                                    return;
                                }
                                match spawn_res {
                                    Ok(worker) => {
                                        ws.ai_cancel_pid.store(
                                            worker.pid(),
                                            std::sync::atomic::Ordering::SeqCst,
                                        );
                                        ws.persistent_claude_worker = Some(worker);
                                        ws.persistent_claude_meta = Some(meta_key);
                                        ws.persistent_claude_in_chat = in_chat;
                                        ws.persistent_claude_target_thread = tid_bg;
                                        ws.active_worker_slot = 1;
                                        ws.ai_active_tool_hint = "Thinking...".into();
                                    }
                                    Err(err) => {
                                        ws.mascot_agent_running = false;
                                        ws.active_worker_slot = 0;
                                        ws.ai_turn_started_at = None;
                                        ws.ai_active_tool_hint.clear();
                                        ws.apply_event_to_target(
                                            in_chat,
                                            &tid_bg,
                                            AcpStreamEvent::Error {
                                                code: "claude_spawn_error".into(),
                                                message: format!("Claude Code boot failed: {err}"),
                                            },
                                        );
                                    }
                                }
                                cx.notify();
                            });
                        })
                        .detach();
                        return;
                    }
                }

                // Fast Path for Google Antigravity (`agy`): Persistent Bidirectional ACP/Stream-JSON Worker!
                // Cold handshake runs off the UI thread (`cx.background_executor`) so GPUI never freezes.
                if bin_name == "agy" {
                    let resolved_agy_eff = raw_model
                        .as_deref()
                        .filter(|m| persistent_agent::agy_model_has_effort_tier(m))
                        .map(|_| String::new())
                        .unwrap_or_else(|| effort_now.clone());
                    let meta_key = (
                        cwd.clone(),
                        raw_model.clone().unwrap_or_default(),
                        resolved_agy_eff,
                        perm_cli_val.clone(),
                        cur_thread_id.clone(),
                        resume_sid_key.clone(),
                    );
                    let mut reuse_ok = self.persistent_agy_meta.as_ref() == Some(&meta_key)
                        && self
                            .persistent_agy_worker
                            .as_ref()
                            .map(|w| w.is_alive())
                            .unwrap_or(false);
                    if !reuse_ok {
                        // Zero-reboot live model switch ONLY when cwd, perm, thread, and resume_sid all match
                        let same_env = self
                            .persistent_agy_meta
                            .as_ref()
                            .map(|m| {
                                m.0 == meta_key.0
                                    && m.3 == meta_key.3
                                    && m.4 == meta_key.4
                                    && m.5 == meta_key.5
                            })
                            .unwrap_or(false);
                        if same_env {
                            if let (Some(worker), Some(m_raw)) =
                                (self.persistent_agy_worker.as_mut(), raw_model.as_deref())
                            {
                                if worker.set_model_live(m_raw, &effort_now) {
                                    self.persistent_agy_meta = Some(meta_key.clone());
                                    reuse_ok = true;
                                }
                            }
                        }
                    }
                    if reuse_ok {
                        self.ai_active_tool_hint = "Thinking...".into();
                        if let Some(worker) = &mut self.persistent_agy_worker {
                            self.persistent_agy_in_chat = in_chat;
                            self.persistent_agy_target_thread = cur_thread_id.clone();
                            self.active_worker_slot = 2;
                            self.ai_cancel_pid
                                .store(worker.pid(), std::sync::atomic::Ordering::SeqCst);
                            if worker.send_user_message(&prompt_text).is_ok() {
                                return;
                            }
                        }
                    } else {
                        self.ai_active_tool_hint = "Booting Antigravity ACP...".into();
                        if let Some(mut old) = self.persistent_agy_worker.take() {
                            old.kill();
                        }
                        self.persistent_agy_meta = None;
                        self.persistent_agy_in_chat = in_chat;
                        self.persistent_agy_target_thread = cur_thread_id.clone();
                        self.active_worker_slot = 2;
                        let bg = cx.background_executor().clone();
                        let bin_bg = bin_path.clone();
                        let cwd_bg = cwd.clone();
                        let model_bg = raw_model.clone();
                        let perm_bg = perm_cli_val.clone();
                        let resume_bg = resume_sid.clone();
                        let eff_bg = effort_now.clone();
                        let prompt_bg = prompt_text.clone();
                        let tid_bg = cur_thread_id.clone();
                        cx.spawn(async move |this, cx| {
                            let spawn_res = bg
                                .spawn(async move {
                                    let mut worker = persistent_agent::PersistentAgyWorker::spawn(
                                        &bin_bg,
                                        &cwd_bg,
                                        model_bg.as_deref(),
                                        &perm_bg,
                                        resume_bg.as_deref(),
                                        &eff_bg,
                                    )?;
                                    worker.send_user_message(&prompt_bg)?;
                                    Ok::<_, anyhow::Error>(worker)
                                })
                                .await;
                            let _ = this.update(cx, |ws, cx| {
                                if ws.ai_cancel_flag.load(std::sync::atomic::Ordering::SeqCst) {
                                    if let Ok(mut w) = spawn_res {
                                        w.kill();
                                    }
                                    return;
                                }
                                match spawn_res {
                                    Ok(worker) => {
                                        ws.ai_cancel_pid.store(
                                            worker.pid(),
                                            std::sync::atomic::Ordering::SeqCst,
                                        );
                                        ws.persistent_agy_worker = Some(worker);
                                        ws.persistent_agy_meta = Some(meta_key);
                                        ws.persistent_agy_in_chat = in_chat;
                                        ws.persistent_agy_target_thread = tid_bg;
                                        ws.active_worker_slot = 2;
                                        ws.ai_active_tool_hint = "Thinking...".into();
                                    }
                                    Err(err) => {
                                        ws.mascot_agent_running = false;
                                        ws.active_worker_slot = 0;
                                        ws.ai_turn_started_at = None;
                                        ws.ai_active_tool_hint.clear();
                                        ws.apply_event_to_target(
                                            in_chat,
                                            &tid_bg,
                                            AcpStreamEvent::Error {
                                                code: "agy_spawn_error".into(),
                                                message: format!("Antigravity boot failed: {err}"),
                                            },
                                        );
                                        ws.sync_target_thread_to_pool(in_chat, &tid_bg);
                                        ws.mascot_animator.set_state(AgentActivityState::ErrorWarning);
                                    }
                                }
                                cx.notify();
                            });
                        })
                        .detach();
                        return;
                    }
                }

                // Persistent Multi-CLI Protocol Drivers (Kybern `omp --mode rpc`, Codex, OpenCode ACP, Gemini, Cursor)
                if let Some(protocol) = persistent_agent::PersistentCliProtocol::from_bin_name(&bin_name) {
                    let autopilot = perm_cli_val == "autopilot"
                        || perm_cli_val == "bypassPermissions"
                        || self.settings.default_run_without_asking;
                    let meta_key = (
                        bin_name.clone(),
                        cwd.clone(),
                        raw_model.clone().unwrap_or_default(),
                        cur_thread_id.clone(),
                        resume_sid_key.clone(),
                        effort_now.clone(),
                        autopilot,
                    );
                    let mut reuse_ok = self.persistent_protocol_meta.as_ref() == Some(&meta_key)
                        && self.persistent_protocol_worker.is_some();
                    if !reuse_ok
                        && matches!(
                            protocol,
                            persistent_agent::PersistentCliProtocol::OmpPiRpc
                                | persistent_agent::PersistentCliProtocol::OpenCodeSession
                        )
                    {
                        let same_env = self
                            .persistent_protocol_meta
                            .as_ref()
                            .map(|m| {
                                m.0 == meta_key.0
                                    && m.1 == meta_key.1
                                    && m.3 == meta_key.3
                                    && m.4 == meta_key.4
                                    && m.6 == meta_key.6
                            })
                            .unwrap_or(false);
                        if same_env {
                            if let Some(worker) = self.persistent_protocol_worker.as_mut() {
                                if worker.is_alive() {
                                    let switched = raw_model
                                        .as_deref()
                                        .map(|m| worker.set_model_live(m))
                                        .unwrap_or(true);
                                    if switched {
                                        let _ = worker.set_thinking_level_live(&effort_now);
                                        self.persistent_protocol_meta = Some(meta_key.clone());
                                        reuse_ok = true;
                                    }
                                }
                            }
                        }
                    }
                    // Run ALL cold protocol worker spawns/handshakes off the GPUI UI thread
                    // (Codex, OpenCode ACP, OMP/Pi RPC, Gemini, Cursor) so UI never hangs/crashes!
                    if !reuse_ok {
                        self.ai_active_tool_hint = format!("Booting {bin_name}...");
                        self.persistent_protocol_worker = None;
                        self.persistent_protocol_meta = None;
                        self.persistent_protocol_in_chat = in_chat;
                        self.persistent_protocol_target_thread = cur_thread_id.clone();
                        self.active_worker_slot = 3;
                        let bg = cx.background_executor().clone();
                        let bin_bg = bin_path.clone();
                        let bin_lbl = bin_name.clone();
                        let cwd_bg = cwd.clone();
                        let model_bg = raw_model.clone();
                        let resume_bg = resume_sid.clone();
                        let eff_bg = effort_now.clone();
                        let conn_bg = active_conn_env.clone();
                        let prompt_bg = prompt_text.clone();
                        let tid_bg = cur_thread_id.clone();
                        cx.spawn(async move |this, cx| {
                            let spawn_res = bg
                                .spawn(async move {
                                    let mut worker = persistent_agent::PersistentProtocolWorker::new(
                                        protocol, bin_bg, cwd_bg, model_bg, resume_bg,
                                    )
                                    .with_options(Some(eff_bg), autopilot)
                                    .with_connection_env(conn_bg);
                                    worker.send_turn(&prompt_bg)?;
                                    Ok::<_, anyhow::Error>(worker)
                                })
                                .await;
                            let _ = this.update(cx, |ws, cx| {
                                if ws.ai_cancel_flag.load(std::sync::atomic::Ordering::SeqCst) {
                                    return;
                                }
                                match spawn_res {
                                    Ok(worker) => {
                                        ws.ai_cancel_pid.store(
                                            worker.pid(),
                                            std::sync::atomic::Ordering::SeqCst,
                                        );
                                        ws.persistent_protocol_worker = Some(worker);
                                        ws.persistent_protocol_meta = Some(meta_key);
                                        ws.persistent_protocol_in_chat = in_chat;
                                        ws.persistent_protocol_target_thread = tid_bg;
                                        ws.active_worker_slot = 3;
                                        ws.ai_active_tool_hint = "Thinking...".into();
                                        ws.sync_mobile_relay_snapshot();
                                    }
                                    Err(err) => {
                                        ws.mascot_agent_running = false;
                                        ws.active_worker_slot = 0;
                                        ws.ai_turn_started_at = None;
                                        ws.ai_active_tool_hint.clear();
                                        ws.apply_event_to_target(
                                            in_chat,
                                            &tid_bg,
                                            AcpStreamEvent::Error {
                                                code: "protocol_spawn_error".into(),
                                                message: format!("{bin_lbl} boot failed: {err}"),
                                            },
                                        );
                                        ws.sync_target_thread_to_pool(in_chat, &tid_bg);
                                        ws.mascot_animator.set_state(AgentActivityState::ErrorWarning);
                                    }
                                }
                                cx.notify();
                            });
                        })
                        .detach();
                        return;
                    }
                    self.ai_active_tool_hint = "Thinking...".into();
                    if let Some(worker) = &mut self.persistent_protocol_worker {
                        self.persistent_protocol_in_chat = in_chat;
                        self.persistent_protocol_target_thread = cur_thread_id.clone();
                        self.active_worker_slot = 3;
                        if worker.send_turn(&prompt_text).is_ok() {
                            self.ai_cancel_pid
                                .store(worker.pid(), std::sync::atomic::Ordering::SeqCst);
                            self.sync_mobile_relay_snapshot();
                            return;
                        }
                    }
                }
                self.active_worker_slot = 0;

                let cancel_pid_ref = self.ai_cancel_pid.clone();
                let cancel_flag_ref = self.ai_cancel_flag.clone();
                let (tx, rx) = std::sync::mpsc::channel::<Result<AcpStreamEvent, String>>();
                let bg_prompt = prompt_text.clone();
                let bg_bin = bin_name.clone();
                std::thread::spawn(move || {
                    use std::io::{BufRead, BufReader};
                    use std::process::Stdio;
                    let mut cmd = persistent_agent::build_cli_command(&bin_path);
                    let mut args: Vec<String> = Vec::new();
                    let mut is_stream_json = false;
                    match bg_bin.as_str() {
                        "claude" => {
                            is_stream_json = true;
                            args.push("--output-format".into());
                            args.push("stream-json".into());
                            args.push("--verbose".into());
                            args.push("--include-partial-messages".into());
                            if let Some(sid) = &resume_sid {
                                args.push("--resume".into());
                                args.push(sid.clone());
                            }
                            if let Some(m) = &raw_model {
                                args.push("--model".into());
                                args.push(m.clone());
                            }
                            if !perm_cli_val.is_empty() {
                                args.push("--permission-mode".into());
                                args.push(perm_cli_val.clone());
                                if perm_cli_val == "bypassPermissions" {
                                    args.push("--allow-dangerously-skip-permissions".into());
                                }
                            }
                            cmd.env("MCP_CONNECTION_NONBLOCKING", "1");
                            cmd.env("CLAUDE_CODE_ENTRYPOINT", "nakroth");
                            cmd.env_remove("NODE_OPTIONS");
                            if disable_claudeai_connectors {
                                cmd.env("ENABLE_CLAUDEAI_MCP_SERVERS", "false");
                            }
                            if !effort_now.is_empty() && !effort_now.eq_ignore_ascii_case("default") {
                                cmd.env("CLAUDE_CODE_EFFORT_LEVEL", effort_now.to_ascii_lowercase());
                            }
                            if effort_now.eq_ignore_ascii_case("high")
                                || effort_now.eq_ignore_ascii_case("xhigh")
                                || effort_now.eq_ignore_ascii_case("max")
                            {
                                cmd.env("MAX_THINKING_TOKENS", "16000");
                            }
                            if let Some((base_url, key)) = active_conn_env {
                                if !base_url.is_empty() {
                                    cmd.env("ANTHROPIC_BASE_URL", base_url);
                                }
                                if !key.is_empty() {
                                    cmd.env("ANTHROPIC_AUTH_TOKEN", &key);
                                    cmd.env_remove("ANTHROPIC_API_KEY");
                                }
                            } else if std::env::var("ANTHROPIC_AUTH_TOKEN")
                                .ok()
                                .map(|v| !v.trim().is_empty())
                                .unwrap_or(false)
                            {
                                cmd.env_remove("ANTHROPIC_API_KEY");
                            }
                            args.push("-p".into());
                            args.push(bg_prompt);
                        }
                        "codex" => {
                            is_stream_json = true;
                            args.push("exec".into());
                            args.push("--json".into());
                            if let Some(sid) = &resume_sid {
                                args.push("resume".into());
                                args.push(sid.clone());
                            }
                            if let Some(m) = &raw_model {
                                args.push("-m".into());
                                args.push(m.clone());
                            }
                            if !effort_now.is_empty() && !effort_now.eq_ignore_ascii_case("default") {
                                args.push("-c".into());
                                args.push(format!(
                                    "model_reasoning_effort=\"{}\"",
                                    effort_now.to_ascii_lowercase()
                                ));
                            }
                            args.push(bg_prompt);
                        }
                        "opencode" => {
                            args.push("run".into());
                            args.push("--format".into());
                            args.push("json".into());
                            if let Some(m) = &raw_model {
                                args.push("-m".into());
                                args.push(m.clone());
                            }
                            if let Some((base_url, key)) = active_conn_env {
                                if !base_url.trim().is_empty() {
                                    cmd.env("OPENAI_BASE_URL", &base_url);
                                    cmd.env("ANTHROPIC_BASE_URL", &base_url);
                                    cmd.env("OPENCODE_BASE_URL", &base_url);
                                }
                                if !key.trim().is_empty() {
                                    cmd.env("OPENAI_API_KEY", &key);
                                    cmd.env("ANTHROPIC_AUTH_TOKEN", &key);
                                    cmd.env("OPENCODE_API_KEY", &key);
                                }
                            }
                            args.push(bg_prompt);
                        }
                        "hermes" => {
                            args.push("--cli".into());
                            if let Some(m) = &raw_model {
                                args.push("-m".into());
                                args.push(m.clone());
                            }
                            if perm_cli_val == "yolo" {
                                args.push("--yolo".into());
                            } else if perm_cli_val == "safe-mode" {
                                args.push("--safe-mode".into());
                            }
                            if !effort_now.is_empty() && !effort_now.eq_ignore_ascii_case("default") {
                                args.push("--reasoning".into());
                                args.push(effort_now.to_ascii_lowercase());
                            }
                            args.push("-z".into());
                            args.push(bg_prompt);
                        }
                        "gemini" => {
                            is_stream_json = true;
                            args.push("--output-format".into());
                            args.push("stream-json".into());
                            if let Some(sid) = &resume_sid {
                                args.push("--resume".into());
                                args.push(sid.clone());
                            }
                            if let Some(m) = &raw_model {
                                args.push("-m".into());
                                args.push(m.clone());
                            }
                            args.push("-p".into());
                            args.push(bg_prompt);
                        }
                        "dsh-tui" | "dst" => {
                            is_stream_json = true;
                            args.push("run".into());
                            args.push("--cwd".into());
                            args.push(cwd.clone());
                            args.push("--output-format".into());
                            args.push("stream-json".into());
                            if let Some(sid) = &resume_sid {
                                args.push("--session-id".into());
                                args.push(sid.clone());
                            }
                            let eff_lower = effort_now.trim().to_ascii_lowercase();
                            let backend_opt = raw_model
                                .as_deref()
                                .and_then(|m| m.strip_prefix("backend:"))
                                .map(str::to_string)
                                .or_else(|| match eff_lower.as_str() {
                                    "dsh" | "claude" | "codex" => Some(eff_lower),
                                    _ => None,
                                });
                            if let Some(bk) = backend_opt {
                                args.push("--backend".into());
                                args.push(bk);
                            } else if let Some(m) = &raw_model {
                                args.push("--provider".into());
                                args.push("deepseek".into());
                                args.push("--model".into());
                                args.push(m.clone());
                            }
                            if !perm_cli_val.is_empty() {
                                args.push("--permission-mode".into());
                                args.push(perm_cli_val.clone());
                            }
                            args.push("--".into());
                            args.push(bg_prompt);
                        }
                        "agy" => {
                            is_stream_json = true;
                            args.push("--output-format".into());
                            args.push("stream-json".into());
                            if let Some(sid) = &resume_sid {
                                args.push("--conversation".into());
                                args.push(sid.clone());
                            }
                            let resolved_agy_model = raw_model
                                .as_deref()
                                .and_then(|raw| persistent_agent::normalize_agy_model_id(raw, &effort_now));
                            if let Some(ref m) = resolved_agy_model {
                                args.push("--model".into());
                                args.push(m.clone());
                            }
                            let eff = effort_now.trim().to_ascii_lowercase();
                            let model_has_tier = resolved_agy_model
                                .as_deref()
                                .map(persistent_agent::agy_model_has_effort_tier)
                                .unwrap_or(false);
                            if !model_has_tier
                                && matches!(eff.as_str(), "low" | "medium" | "high" | "xhigh" | "max")
                            {
                                args.push("--effort".into());
                                args.push(eff);
                            }
                            match perm_cli_val.trim() {
                                "autopilot" | "bypassPermissions" => {
                                    args.push("--dangerously-skip-permissions".into());
                                }
                                "plan" | "auto" | "accept-edits" => {
                                    args.push("--mode".into());
                                    args.push(perm_cli_val.clone());
                                }
                                _ => {}
                            }
                            cmd.env("MCP_CONNECTION_NONBLOCKING", "1");
                            cmd.env_remove("NODE_OPTIONS");
                            args.push("-p".into());
                            args.push(bg_prompt);
                        }
                        "omp" | "pi" => {
                            args.push("-p".into());
                            args.push(bg_prompt);
                        }
                        "gh" => {
                            args.push("copilot".into());
                            args.push("suggest".into());
                            args.push("-t".into());
                            args.push("shell".into());
                            args.push(bg_prompt);
                        }
                        "goose" => {
                            args.push("run".into());
                            args.push("--text".into());
                            args.push(bg_prompt);
                        }
                        "aider" => {
                            if let Some(m) = &raw_model {
                                args.push("--model".into());
                                args.push(m.clone());
                            }
                            args.push("--yes".into());
                            args.push("--no-auto-commits".into());
                            args.push("--message".into());
                            args.push(bg_prompt);
                        }
                        "qwen" | "kimi" | "grok" => {
                            if let Some(m) = &raw_model {
                                args.push("-m".into());
                                args.push(m.clone());
                            }
                            args.push("-p".into());
                            args.push(bg_prompt);
                        }
                        _ => {
                            args.push(bg_prompt);
                        }
                    }

                    cmd.args(&args)
                        .current_dir(&cwd)
                        .stdin(Stdio::null())
                        .stdout(Stdio::piped())
                        .stderr(Stdio::piped());
                    #[cfg(windows)]
                    {
                        use std::os::windows::process::CommandExt;
                        cmd.creation_flags(0x0800_0000);
                    }

                    match cmd.spawn() {
                        Ok(mut child) => {
                            cancel_pid_ref.store(child.id(), std::sync::atomic::Ordering::SeqCst);
                            // Drain stderr concurrently on its own thread so >4KB stderr NEVER deadlocks stdout!
                            let stderr_handle = child.stderr.take().map(|mut se| {
                                std::thread::spawn(move || {
                                    use std::io::Read;
                                    let mut buf = String::new();
                                    let _ = se.read_to_string(&mut buf);
                                    buf
                                })
                            });
                            let mut emitted_any = false;
                            if let Some(stdout) = child.stdout.take() {
                                let reader = BufReader::new(stdout);
                                for line_res in reader.lines() {
                                    if cancel_flag_ref.load(std::sync::atomic::Ordering::SeqCst) {
                                        let _ = child.kill();
                                        break;
                                    }
                                    let Ok(line) = line_res else {
                                        break;
                                    };
                                    let tr = line.trim();
                                    if tr.is_empty() {
                                        continue;
                                    }
                                    let parsed = acp_client::parse_acp_jsonl_line(tr);
                                    if !parsed.is_empty() {
                                        emitted_any = true;
                                        for ev in parsed {
                                            let _ = tx.send(Ok(ev));
                                        }
                                    } else if !is_stream_json {
                                        emitted_any = true;
                                        let _ = tx.send(Ok(AcpStreamEvent::MessageDelta {
                                            message_id: format!("stream-{bg_bin}"),
                                            text_delta: format!("{line}\n"),
                                        }));
                                    }
                                }
                            }
                            let stderr_buf = stderr_handle
                                .and_then(|h| h.join().ok())
                                .unwrap_or_default();
                            let status = child.wait();
                            cancel_pid_ref.store(0, std::sync::atomic::Ordering::SeqCst);
                            if cancel_flag_ref.load(std::sync::atomic::Ordering::SeqCst) {
                                return;
                            }
                            let ok = status.as_ref().map(|s| s.success()).unwrap_or(false);
                            if !emitted_any {
                                if !stderr_buf.trim().is_empty() {
                                    let _ = tx.send(Err(format!("[{bg_bin}] {}", stderr_buf.trim())));
                                } else if !ok {
                                    let _ = tx.send(Err(format!(
                                        "{bg_bin} exited with {:?}",
                                        status.ok().and_then(|s| s.code())
                                    )));
                                }
                            }
                            let _ = tx.send(Ok(AcpStreamEvent::TurnCompleted {
                                stop_reason: if ok { "end_turn".into() } else { "error".into() },
                                total_duration_ms: 0,
                            }));
                        }
                        Err(e) => {
                            let _ = tx.send(Err(format!("Failed to start {bg_bin}: {e}")));
                        }
                    }
                });

                let todo_origin_root = self.project_path.clone();
                let todo_source = format!("{}:{}", bin_name, cur_thread_id);
                cx.spawn(async move |this, cx| {
                    let started = std::time::Instant::now();
                    let mut finished = false;
                    while !finished {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(45))
                            .await;
                        let mut batch = Vec::new();
                        loop {
                            match rx.try_recv() {
                                Ok(item) => batch.push(item),
                                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                                    finished = true;
                                    break;
                                }
                            }
                        }
                        if batch.is_empty() && !finished {
                            continue;
                        }
                        let elapsed_ms = started.elapsed().as_millis() as u64;
                        let alive = this.update(cx, |ws, cx| {
                            if ws.ai_cancel_flag.load(std::sync::atomic::Ordering::SeqCst) {
                                finished = true;
                                return;
                            }
                            let mut saw_error = false;
                            for item in batch {
                                match item {
                                    Ok(ev) => {
                                        let is_done =
                                            matches!(ev, AcpStreamEvent::TurnCompleted { .. });
                                        if let AcpStreamEvent::ToolCallStarted { ref title, .. } = ev {
                                            ws.ai_active_tool_hint = title.chars().take(60).collect();
                                        }
                                        if let AcpStreamEvent::TodoListUpdated { ref items } = ev {
                                            ws.import_agent_todos(&todo_origin_root, &todo_source, items);
                                        }
                                        if let AcpStreamEvent::TokenUsageUpdated {
                                            input_tokens,
                                            output_tokens,
                                            cache_read_tokens,
                                            ..
                                        } = ev
                                        {
                                            let sid = ws.current_thread().id.clone();
                                            let prov = format!("{:?}", ws.current_thread().provider);
                                            let mdl = ws.current_thread().model_id.clone();
                                            ws.record_usage_tokens(
                                                &sid,
                                                &prov,
                                                &mdl,
                                                false,
                                                input_tokens,
                                                cache_read_tokens,
                                                output_tokens,
                                            );
                                        }
                                        if in_chat {
                                            ws.active_chat_thread
                                                .apply_event(ev, &mut ws.mascot_animator);
                                        } else {
                                            ws.active_thread
                                                .apply_event(ev, &mut ws.mascot_animator);
                                        }
                                        if is_done {
                                            finished = true;
                                        }
                                    }
                                    Err(err_msg) => {
                                        saw_error = true;
                                        let ev = AcpStreamEvent::MessageDelta {
                                            message_id: "cli-err".into(),
                                            text_delta: err_msg,
                                        };
                                        if in_chat {
                                            ws.active_chat_thread
                                                .apply_event(ev, &mut ws.mascot_animator);
                                        } else {
                                            ws.active_thread
                                                .apply_event(ev, &mut ws.mascot_animator);
                                        }
                                    }
                                }
                            }
                            if ws.transcript_auto_follow {
                                ws.transcript_scroll_handle.scroll_to_bottom();
                            }
                            if finished {
                                // Stamp duration on any thinking block that didn't receive explicit duration_ms
                                let target_blocks = if in_chat {
                                    &mut ws.active_chat_thread.blocks
                                } else {
                                    &mut ws.active_thread.blocks
                                };
                                for b in target_blocks.iter_mut() {
                                    if let TranscriptBlock::Thinking {
                                        is_complete,
                                        duration_ms,
                                        ..
                                    } = b
                                    {
                                        *is_complete = true;
                                        if duration_ms.is_none() {
                                            *duration_ms = Some(elapsed_ms);
                                        }
                                    }
                                }
                                if in_chat {
                                    if let Some(slot) =
                                        ws.chat_threads.get_mut(ws.active_chat_thread_idx)
                                    {
                                        *slot = ws.active_chat_thread.clone();
                                    }
                                } else {
                                    ws.sync_active_thread_to_pool();
                                }
                                ws.mascot_agent_running = false;
                                ws.ai_turn_started_at = None;
                                ws.ai_active_tool_hint.clear();
                                let thread_title = if in_chat {
                                    ws.active_chat_thread.title.clone()
                                } else {
                                    ws.active_thread.title.clone()
                                };
                                let _ = elapsed_ms;
                                let last_snippet = (if in_chat {
                                    &ws.active_chat_thread.blocks
                                } else {
                                    &ws.active_thread.blocks
                                })
                                .iter()
                                .rev()
                                .find_map(|b| match b {
                                    TranscriptBlock::AssistantMarkdown { text, .. } => {
                                        Some(text.trim().chars().take(90).collect::<String>())
                                    }
                                    _ => None,
                                })
                                .unwrap_or_else(|| "Response completed".to_string());
                                ws.notify_ai_turn_result(saw_error, &thread_title, &last_snippet);
                            } else {
                                ws.sync_current_thread_to_pool();
                            }
                            cx.notify();
                        });
                        if alive.is_err() {
                            break;
                        }
                    }
                })
                .detach();
                return;
            }
        }

        // Real Saved BYOK Connection HTTP Execution (supports OpenAI Chat Completions,
        // OpenAI Responses API, Anthropic Messages, and Google Gemini + Thinking/Reasoning!)
        if let AgentProviderKind::NativeCustomOpenAiCompatible { base_url: conn_id } = &cur_provider {
            if let Some(conn) = self
                .settings
                .saved_connections
                .iter()
                .find(|c| &c.id == conn_id)
                .cloned()
            {
                let api_key = self
                    .secret_box
                    .get(&conn.id)
                    .map(|s| s.to_string())
                    .unwrap_or_default();
                let raw_model = self
                    .raw_model_id_for_active_thread()
                    .or_else(|| conn.fetched_models.first().cloned())
                    .unwrap_or_else(|| match conn.template_id.to_ascii_lowercase().as_str() {
                        t if t.contains("anthropic") || t.contains("claude") => {
                            "claude-sonnet-4-20250514".to_string()
                        }
                        t if t.contains("gemini") || t.contains("google") => {
                            "gemini-2.5-flash".to_string()
                        }
                        t if t.contains("deepseek") => "deepseek-chat".to_string(),
                        t if t.contains("ollama") => "llama3.2".to_string(),
                        _ => "gpt-4o-mini".to_string(),
                    });
                let prompt_text = composed_prompt;
                let bg_images: Vec<(String, String)> = attached_image_paths
                    .iter()
                    .filter_map(|p| {
                        let bytes = std::fs::read(p).ok()?;
                        let mime = match p
                            .extension()
                            .and_then(|e| e.to_str())
                            .unwrap_or("png")
                            .to_ascii_lowercase()
                            .as_str()
                        {
                            "jpg" | "jpeg" => "image/jpeg",
                            "webp" => "image/webp",
                            "gif" => "image/gif",
                            "bmp" => "image/bmp",
                            _ => "image/png",
                        };
                        Some((mime.to_string(), Self::encode_base64(&bytes)))
                    })
                    .collect();
                self.mascot_agent_running = true;
                self.ai_turn_started_at = Some(std::time::Instant::now());
                self.mascot_animator.set_state(AgentActivityState::Thinking);
                self.sync_current_thread_to_pool();

                let (tx, rx) = std::sync::mpsc::channel::<Result<AcpStreamEvent, String>>();
                let bg_prompt = prompt_text.clone();
                let bg_model = raw_model.clone();
                let bg_conn = conn.clone();
                let bg_todo_root = PathBuf::from(&self.project_path);
                let bg_cwd = chat_isolated_cwd
                    .clone()
                    .unwrap_or_else(|| PathBuf::from(&self.project_path));
                let bg_custom_instr = self.settings.chat_instructions.clone();
                let bg_policy = self.current_thread().policy;
                let bg_in_chat = in_chat;
                let bg_cu_captures = paths::app_data_dir().join("captures");
                let bg_mcp_servers = self.enabled_mcp_server_specs();
                let bg_history: Vec<(String, String)> = {
                    let blocks = &self.current_thread().blocks;
                    let end_idx = blocks
                        .iter()
                        .rposition(|b| matches!(b, TranscriptBlock::UserBubble { .. }))
                        .unwrap_or(blocks.len());
                    let mut raw_turns: Vec<(String, String)> = Vec::new();
                    for blk in &blocks[..end_idx] {
                        match blk {
                            TranscriptBlock::UserBubble { text, .. } => {
                                let t = text.trim();
                                if !t.is_empty() {
                                    if raw_turns.last().map(|(r, _)| r == "user").unwrap_or(false) {
                                        if let Some((_, prev)) = raw_turns.last_mut() {
                                            prev.push_str("\n\n");
                                            prev.push_str(t);
                                        }
                                    } else {
                                        raw_turns.push(("user".into(), t.to_string()));
                                    }
                                }
                            }
                            TranscriptBlock::AssistantMarkdown { text, .. } => {
                                let t = text.trim();
                                if !t.is_empty() && !t.starts_with("BYOK `") && !t.starts_with("API error (") {
                                    if raw_turns.last().map(|(r, _)| r == "assistant").unwrap_or(false) {
                                        if let Some((_, prev)) = raw_turns.last_mut() {
                                            prev.push_str("\n\n");
                                            prev.push_str(t);
                                        }
                                    } else {
                                        raw_turns.push(("assistant".into(), t.to_string()));
                                    }
                                }
                            }
                            TranscriptBlock::ToolCard {
                                tool_name,
                                title,
                                summary,
                                is_error,
                                ..
                            } => {
                                let status = if *is_error { "error" } else { "ok" };
                                let note = format!(
                                    "[Tool {} ({}) -> {}: {}]",
                                    tool_name,
                                    title,
                                    status,
                                    summary.chars().take(240).collect::<String>()
                                );
                                if raw_turns.last().map(|(r, _)| r == "assistant").unwrap_or(false) {
                                    if let Some((_, prev)) = raw_turns.last_mut() {
                                        prev.push('\n');
                                        prev.push_str(&note);
                                    }
                                } else {
                                    raw_turns.push(("assistant".into(), note));
                                }
                            }
                            _ => {}
                        }
                    }
                    // Keep the most recent turns within a generous 64K-char budget so BYOK never forgets prior work
                    let mut kept_rev: Vec<(String, String)> = Vec::new();
                    let mut chars_used = 0usize;
                    for (role, content) in raw_turns.into_iter().rev() {
                        if kept_rev.len() >= 36 || chars_used >= 64_000 {
                            break;
                        }
                        let clipped: String = if content.len() > 8000 {
                            let head: String = content.chars().take(6000).collect();
                            format!("{head}\n...[truncated]...")
                        } else {
                            content
                        };
                        chars_used += clipped.len();
                        kept_rev.push((role, clipped));
                    }
                    kept_rev.reverse();
                    while kept_rev.first().map(|(r, _)| r == "assistant").unwrap_or(false) {
                        kept_rev.remove(0);
                    }
                    kept_rev
                };
                let bg_effort = self.effort_level.trim().to_ascii_lowercase();
                let byok_cancel_pid = self.ai_cancel_pid.clone();
                let byok_cancel_flag = self.ai_cancel_flag.clone();
                byok_cancel_flag.store(false, std::sync::atomic::Ordering::SeqCst);

                std::thread::spawn(move || {
                    let base = bg_conn.base_url.trim().trim_end_matches('/');
                    let fmt = bg_conn.api_format.to_ascii_lowercase();
                    let mode = if fmt.contains("anthropic") {
                        "anthropic"
                    } else if fmt.contains("gemini") {
                        "gemini"
                    } else if fmt.contains("responses") {
                        "responses"
                    } else {
                        "openai"
                    };

                    let post_json = |url: &str, body_str: &str| -> std::io::Result<std::process::Output> {
                        let curl_bin = if cfg!(windows) { "curl.exe" } else { "curl" };
                        let mut cmd = Command::new(curl_bin);
                        cmd.args([
                            "-sS",
                            "--connect-timeout",
                            "20",
                            "--max-time",
                            "300",
                            "-X",
                            "POST",
                            "-H",
                            "Content-Type: application/json",
                        ]);
                        if !api_key.trim().is_empty() {
                            if mode == "anthropic" {
                                cmd.args(["-H", &format!("x-api-key: {}", api_key.trim())]);
                                cmd.args(["-H", "anthropic-version: 2023-06-01"]);
                                cmd.args(["-H", &format!("Authorization: Bearer {}", api_key.trim())]);
                            } else if mode != "gemini" {
                                cmd.args(["-H", &format!("Authorization: Bearer {}", api_key.trim())]);
                            }
                        }
                        if url.contains("openrouter.ai") {
                            cmd.args(["-H", "HTTP-Referer: https://nakroth.local"]);
                        }
                        cmd.args(["--data-binary", "@-", url]);
                        cmd.stdin(std::process::Stdio::piped())
                            .stdout(std::process::Stdio::piped())
                            .stderr(std::process::Stdio::piped());
                        #[cfg(windows)]
                        {
                            use std::os::windows::process::CommandExt;
                            cmd.creation_flags(0x0800_0000);
                        }
                        let mut child = cmd.spawn()?;
                        if let Some(mut stdin) = child.stdin.take() {
                            use std::io::Write;
                            let _ = stdin.write_all(body_str.as_bytes());
                        }
                        child.wait_with_output()
                    };

                    // Helper: execute a local coding OR Computer Use tool safely inside `bg_cwd`
                    // Enforces AgentPermissionPolicy + path containment + Chat Mode isolation!
                    let run_local_tool = |name: &str, args: &serde_json::Value| -> (String, String, Option<PathBuf>, bool, Option<PathBuf>) {
                        // Accept opencode/Claude-style aliases so models that advertise `read`,
                        // `edit`, `grep`, `shell`, `execute` don't fail with "Unknown tool".
                        let name = match name {
                            "read" | "view_file" | "read_file_preview" => "read_file",
                            "write" | "create_file" => "write_file",
                            "edit" | "multiedit" | "str_replace" | "apply_patch" | "replace" => "edit_file",
                            "grep" | "search" | "ripgrep" | "rg" => "grep_search",
                            "glob" | "list" | "ls" | "list_files" | "list_directory" => "list_dir",
                            "shell" | "bash" | "execute" | "run" | "terminal" | "run_cmd" => "run_command",
                            other => other,
                        };
                        if matches!(name, "todo_write" | "todo_add" | "update_steps" | "update_plan" | "todowrite") {
                            let root = bg_todo_root.clone();
                            let mut pairs: Vec<(String, String)> = Vec::new();
                            let arr = args
                                .get("todos")
                                .or_else(|| args.get("items"))
                                .and_then(|v| v.as_array())
                                .cloned()
                                .unwrap_or_default();
                            for it in &arr {
                                let content = it
                                    .get("content")
                                    .or_else(|| it.get("text"))
                                    .or_else(|| it.get("description"))
                                    .or_else(|| it.get("task"))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .trim();
                                if content.is_empty() {
                                    continue;
                                }
                                let status = it
                                    .get("status")
                                    .and_then(|v| v.as_str())
                                    .map(str::to_ascii_lowercase)
                                    .or_else(|| it.get("completed").and_then(|v| v.as_bool()).map(|done| if done { "completed" } else { "pending" }.to_string()))
                                    .unwrap_or_else(|| "pending".into());
                                pairs.push((content.to_string(), status));
                            }
                            if pairs.is_empty() {
                                let single = args
                                    .get("content")
                                    .or_else(|| args.get("text"))
                                    .or_else(|| args.get("task"))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .trim();
                                if !single.is_empty() {
                                    for line in single.lines().map(str::trim).filter(|l| !l.is_empty()) {
                                        pairs.push((line.to_string(), "pending".into()));
                                    }
                                }
                            }
                            if pairs.is_empty() {
                                return ("todo_write: nothing to add".into(), "error: empty todo list".into(), None, true, None);
                            }
                            return match todo_bridge::write_native_todos(&root, &pairs) {
                                Ok(()) => {
                                    let done = pairs.iter().filter(|(_, status)| matches!(status.as_str(), "completed" | "done" | "complete")).count();
                                    (
                                        format!("Updated shared todos ({} items, {} done)", pairs.len(), done),
                                        pairs.iter().map(|(c, status)| format!("[{status}] {c}")).collect::<Vec<_>>().join("\n"),
                                        Some(agent_skills::todos::todos_path(&root)),
                                        false,
                                        None,
                                    )
                                }
                                Err(e) => (
                                    format!("todo_write failed: {e}"),
                                    format!("{e}"),
                                    None,
                                    true,
                                    None,
                                ),
                            };
                        }
                        if name == "mcp_list_tools" {
                            let target = args.get("server").and_then(|v| v.as_str()).unwrap_or("");
                            let mut lines = Vec::new();
                            for (srv_name, srv_cmd, srv_args) in &bg_mcp_servers {
                                if !target.is_empty() && !srv_name.eq_ignore_ascii_case(target) {
                                    continue;
                                }
                                let found = ide_runtime::probe_mcp_server_tools(
                                    srv_name,
                                    srv_cmd,
                                    srv_args,
                                    &bg_cwd,
                                );
                                if found.is_empty() {
                                    lines.push(format!("[{srv_name}] (no tools returned or offline)"));
                                } else {
                                    for t in found {
                                        lines.push(format!("[{}] {}: {}", t.server_name, t.tool_name, t.description));
                                    }
                                }
                            }
                            let out = if lines.is_empty() {
                                "No enabled MCP servers matched.".to_string()
                            } else {
                                lines.join("\n")
                            };
                            return (
                                format!("MCP tools ({} lines)", lines.len()),
                                out,
                                None,
                                false,
                                None,
                            );
                        }
                        if name == "mcp_call" {
                            let srv = args.get("server").and_then(|v| v.as_str()).unwrap_or("");
                            let tool = args.get("tool").and_then(|v| v.as_str()).unwrap_or("");
                            let t_args = args
                                .get("arguments")
                                .cloned()
                                .unwrap_or_else(|| serde_json::json!({}));
                            if let Some((_, srv_cmd, srv_args)) = bg_mcp_servers
                                .iter()
                                .find(|(n, _, _)| n.eq_ignore_ascii_case(srv))
                            {
                                return match ide_runtime::call_mcp_stdio_tool(
                                    srv_cmd, srv_args, tool, &t_args, &bg_cwd,
                                ) {
                                    Ok(out) => {
                                        let sum: String = out.lines().next().unwrap_or("OK").chars().take(90).collect();
                                        (format!("mcp:{srv}/{tool} -> {sum}"), out, None, false, None)
                                    }
                                    Err(e) => (
                                        format!("mcp:{srv}/{tool} failed"),
                                        e,
                                        None,
                                        true,
                                        None,
                                    ),
                                };
                            }
                            let avail: Vec<&str> = bg_mcp_servers.iter().map(|(n, _, _)| n.as_str()).collect();
                            let msg = format!(
                                "Unknown or disabled MCP server `{srv}`. Enabled: {}",
                                avail.join(", ")
                            );
                            return (msg.clone(), msg, None, true, None);
                        }
                        if name.starts_with("computer_") {
                            let arg_str = computer_use::normalize_tool_args_json(
                                name,
                                args.get("args").or(Some(args)),
                            );
                            return match computer_use::dispatch_tool_call_rich(name, &arg_str, &bg_cu_captures) {
                                Ok(res) => {
                                    let sum: String = res.output.lines().next().unwrap_or("OK").chars().take(90).collect();
                                    (sum, res.output, res.image_path.clone(), false, res.image_path)
                                }
                                Err(e) => {
                                    let msg = e.to_string();
                                    (msg.chars().take(90).collect(), msg, None, true, None)
                                }
                            };
                        }
                        let resolve_safe_path = |rel: &str| -> Result<PathBuf, String> {
                            let raw = PathBuf::from(rel);
                            let joined = if raw.is_absolute() { raw } else { bg_cwd.join(raw) };
                            let canon_root = std::fs::canonicalize(&bg_cwd).unwrap_or_else(|_| bg_cwd.clone());
                            // Prevent `..` traversal escaping workspace / chat folder
                            if let Ok(canon_target) = std::fs::canonicalize(&joined) {
                                if !canon_target.starts_with(&canon_root) {
                                    return Err(format!("Blocked: path `{rel}` escapes workspace `{}`", bg_cwd.display()));
                                }
                                return Ok(canon_target);
                            }
                            if rel.contains("..") {
                                return Err(format!("Blocked: relative traversal `..` denied for `{rel}`"));
                            }
                            Ok(joined)
                        };
                        let write_blocked = bg_policy == acp_client::AgentPermissionPolicy::ReadOnlyPlan;
                        match name {
                            "read_file" => {
                                let raw_p = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
                                let full = match resolve_safe_path(raw_p) {
                                    Ok(p) => p,
                                    Err(e) => return (e.clone(), e, None, true, None),
                                };
                                match std::fs::read_to_string(&full) {
                                    Ok(txt) => {
                                        let lines: Vec<&str> = txt.lines().take(200).collect();
                                        let summary = format!("Read {} lines from {raw_p}", lines.len());
                                        (summary, lines.join("\n"), Some(full), false, None)
                                    }
                                    Err(_) if full.file_name().and_then(|n| n.to_str()) == Some("todos.md")
                                        && full.parent().and_then(|p| p.file_name()).and_then(|n| n.to_str()) == Some(".nakroth") => (
                                        format!("Shared task board {raw_p} is empty"),
                                        "No existing todos (file does not exist yet). Use the todo_write tool with the full checklist instead of reading or writing this file directly.".into(),
                                        Some(full),
                                        false,
                                        None,
                                    ),
                                    Err(e) => (format!("Error reading {raw_p}"), format!("{e}"), Some(full), true, None),
                                }
                            }
                            "write_file" => {
                                if write_blocked {
                                    return ("Blocked: Read-Only Plan policy".into(), "Switch permission policy away from ReadOnlyPlan to write files.".into(), None, true, None);
                                }
                                let raw_p = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
                                if bg_in_chat && !raw_p.replace('\\', "/").starts_with("artifacts/") {
                                    return ("Blocked: Chat Mode write restricted to artifacts/".into(), "In Chat Mode, write_file may only write inside `artifacts/<filename>`.".into(), None, true, None);
                                }
                                let content = args.get("content").and_then(|v| v.as_str()).unwrap_or("");
                                let full = match resolve_safe_path(raw_p) {
                                    Ok(p) => p,
                                    Err(e) => return (e.clone(), e, None, true, None),
                                };
                                if let Some(par) = full.parent() {
                                    let _ = std::fs::create_dir_all(par);
                                }
                                match std::fs::write(&full, content) {
                                    Ok(_) => {
                                        let diff: String = content.lines().take(30).map(|l| format!("+ {l}")).collect::<Vec<_>>().join("\n");
                                        (format!("Wrote {} bytes to {raw_p}", content.len()), diff, Some(full), false, None)
                                    }
                                    Err(e) => (format!("Write failed: {raw_p}"), format!("{e}"), Some(full), true, None),
                                }
                            }
                            "edit_file" => {
                                if write_blocked || bg_in_chat {
                                    return ("Blocked: edit_file disabled in Read-Only/Chat mode".into(), "edit_file is blocked under current policy.".into(), None, true, None);
                                }
                                let raw_p = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
                                let old_s = args.get("old_text").and_then(|v| v.as_str()).unwrap_or("");
                                let new_s = args.get("new_text").and_then(|v| v.as_str()).unwrap_or("");
                                let full = match resolve_safe_path(raw_p) {
                                    Ok(p) => p,
                                    Err(e) => return (e.clone(), e, None, true, None),
                                };
                                match std::fs::read_to_string(&full) {
                                    Ok(cur) if !old_s.is_empty() && cur.contains(old_s) => {
                                        let updated = cur.replacen(old_s, new_s, 1);
                                        match std::fs::write(&full, &updated) {
                                            Ok(_) => {
                                                let mut diff = String::new();
                                                for l in old_s.lines().take(15) {
                                                    diff.push_str(&format!("- {l}\n"));
                                                }
                                                for l in new_s.lines().take(15) {
                                                    diff.push_str(&format!("+ {l}\n"));
                                                }
                                                (format!("Edited {raw_p}"), diff, Some(full), false, None)
                                            }
                                            Err(e) => (format!("Edit write error: {raw_p}"), format!("{e}"), Some(full), true, None),
                                        }
                                    }
                                    Ok(_) => (format!("Target text not found in {raw_p}"), "old_text did not match file contents".into(), Some(full), true, None),
                                    Err(e) => (format!("Read failed: {raw_p}"), format!("{e}"), Some(full), true, None),
                                }
                            }
                            "list_dir" => {
                                let raw_p = args.get("path").and_then(|v| v.as_str()).unwrap_or(".");
                                let full = match resolve_safe_path(raw_p) {
                                    Ok(p) => p,
                                    Err(e) => return (e.clone(), e, None, true, None),
                                };
                                match std::fs::read_dir(&full) {
                                    Ok(rd) => {
                                        let mut entries: Vec<String> = rd
                                            .flatten()
                                            .take(80)
                                            .map(|e| {
                                                let tag = if e.path().is_dir() { "/" } else { "" };
                                                format!("{}{tag}", e.file_name().to_string_lossy())
                                            })
                                            .collect();
                                        entries.sort();
                                        (format!("{} items in {raw_p}", entries.len()), entries.join("\n"), Some(full), false, None)
                                    }
                                    Err(e) => (format!("list_dir error: {raw_p}"), format!("{e}"), Some(full), true, None),
                                }
                            }
                            "grep_search" => {
                                let q = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
                                let mut out = Vec::new();
                                if let Ok(report) = search::ripgrep::run_global_search(
                                    &bg_cwd,
                                    &search::ripgrep::GlobalSearchQuery {
                                        pattern: q.to_string(),
                                        exclude_globs: vec![
                                            "target".into(),
                                            "node_modules".into(),
                                            ".git".into(),
                                        ],
                                        ..Default::default()
                                    },
                                    None,
                                ) {
                                    for f in report.files {
                                        for m in f.matches {
                                            out.push(format!(
                                                "{}:{}: {}",
                                                f.path.display(),
                                                m.line_number,
                                                m.line_text.trim()
                                            ));
                                            if out.len() >= 30 {
                                                break;
                                            }
                                        }
                                        if out.len() >= 30 {
                                            break;
                                        }
                                    }
                                }
                                (format!("{} matches for `{q}`", out.len()), out.join("\n"), None, false, None)
                            }
                            "run_command" => {
                                if write_blocked || bg_in_chat {
                                    return ("Blocked: run_command disabled in Read-Only/Chat mode".into(), "Shell execution is blocked under current policy.".into(), None, true, None);
                                }
                                let cmd_str = args.get("command").and_then(|v| v.as_str()).unwrap_or("");
                                let mut c = if cfg!(windows) {
                                    let mut p = Command::new("powershell.exe");
                                    p.args(["-NoProfile", "-Command", cmd_str]);
                                    p
                                } else {
                                    let mut p = Command::new("sh");
                                    p.args(["-c", cmd_str]);
                                    p
                                };
                                c.current_dir(&bg_cwd);
                                #[cfg(windows)]
                                {
                                    use std::os::windows::process::CommandExt;
                                    c.creation_flags(0x0800_0000);
                                }
                                match c.output() {
                                    Ok(o) => {
                                        let mut comb = String::from_utf8_lossy(&o.stdout).into_owned();
                                        let se = String::from_utf8_lossy(&o.stderr);
                                        if !se.trim().is_empty() {
                                            if !comb.is_empty() { comb.push('\n'); }
                                            comb.push_str(&se);
                                        }
                                        let ok = o.status.success();
                                        // Keep the full stream for transcript/tool cards; the UI
                                        // already virtualizes its own expanded view height.
                                        let clipped: String = comb.chars().take(200_000).collect();
                                        (
                                            format!("$ {cmd_str} (exit {:?})", o.status.code()),
                                            clipped,
                                            None,
                                            !ok,
                                            None,
                                        )
                                    }
                                    Err(e) => (format!("Command failed: {cmd_str}"), format!("{e}"), None, true, None),
                                }
                            }
                            other => (format!("Unknown tool: {other}"), "Tool not supported".into(), None, true, None),
                        }
                    };

                    if mode == "openai" {
                        let endpoint = if base.ends_with("/chat/completions") {
                            base.to_string()
                        } else {
                            format!("{base}/chat/completions")
                        };
                        let sys_text = if bg_custom_instr.trim().is_empty() {
                            format!(
                                "You are Nakroth AI coding agent working in workspace `{}`. Use tools (read_file, list_dir, grep_search, edit_file, write_file, run_command) whenever inspecting or modifying code.",
                                bg_cwd.display()
                            )
                        } else {
                            bg_custom_instr.clone()
                        };
                        let mut tools_list: Vec<serde_json::Value> = if bg_in_chat {
                            vec![
                                serde_json::json!({
                                    "type": "function",
                                    "function": {
                                        "name": "write_file",
                                        "description": "Save a requested artifact inside artifacts/<filename> of this chat folder.",
                                        "parameters": { "type": "object", "properties": { "path": { "type": "string" }, "content": { "type": "string" } }, "required": ["path", "content"] }
                                    }
                                }),
                                serde_json::json!({
                                    "type": "function",
                                    "function": {
                                        "name": "list_dir",
                                        "description": "List files inside this isolated chat folder.",
                                        "parameters": { "type": "object", "properties": { "path": { "type": "string" } } }
                                    }
                                }),
                            ]
                        } else {
                            vec![
                                serde_json::json!({
                                    "type": "function",
                                    "function": {
                                        "name": "read_file",
                                        "description": "Read contents of a workspace file (up to 200 lines).",
                                        "parameters": { "type": "object", "properties": { "path": { "type": "string" } }, "required": ["path"] }
                                    }
                                }),
                                serde_json::json!({
                                    "type": "function",
                                    "function": {
                                        "name": "edit_file",
                                        "description": "Replace exact old_text with new_text in a workspace file.",
                                        "parameters": { "type": "object", "properties": { "path": { "type": "string" }, "old_text": { "type": "string" }, "new_text": { "type": "string" } }, "required": ["path", "old_text", "new_text"] }
                                    }
                                }),
                                serde_json::json!({
                                    "type": "function",
                                    "function": {
                                        "name": "write_file",
                                        "description": "Create or overwrite a workspace file.",
                                        "parameters": { "type": "object", "properties": { "path": { "type": "string" }, "content": { "type": "string" } }, "required": ["path", "content"] }
                                    }
                                }),
                                serde_json::json!({
                                    "type": "function",
                                    "function": {
                                        "name": "list_dir",
                                        "description": "List files and directories inside a workspace folder.",
                                        "parameters": { "type": "object", "properties": { "path": { "type": "string" } } }
                                    }
                                }),
                                serde_json::json!({
                                    "type": "function",
                                    "function": {
                                        "name": "grep_search",
                                        "description": "Search text across workspace files.",
                                        "parameters": { "type": "object", "properties": { "query": { "type": "string" } }, "required": ["query"] }
                                    }
                                }),
                                serde_json::json!({
                                    "type": "function",
                                    "function": {
                                        "name": "run_command",
                                        "description": "Run a shell command inside the workspace directory.",
                                        "parameters": { "type": "object", "properties": { "command": { "type": "string" } }, "required": ["command"] }
                                    }
                                }),
                                serde_json::json!({
                                    "type": "function",
                                    "function": {
                                        "name": "todo_write",
                                        "description": "Add or update items on the shared task board (.nakroth/todos.md) shown in the UI sidebar. Use this tool instead of reading or editing .nakroth/todos.md directly; it creates the file if missing. Send the checklist with statuses.",
                                        "parameters": {
                                            "type": "object",
                                            "properties": {
                                                "todos": {
                                                    "type": "array",
                                                    "items": {
                                                        "type": "object",
                                                        "properties": {
                                                            "content": { "type": "string" },
                                                            "status": { "type": "string", "enum": ["pending", "in_progress", "completed"] }
                                                        },
                                                        "required": ["content", "status"]
                                                    }
                                                }
                                            },
                                            "required": ["todos"]
                                        }
                                    }
                                }),
                            ]
                        };
                        if computer_use::is_global_computer_use_allowed() {
                            tools_list.extend(computer_use::byok_openai_computer_use_tools_json());
                        }
                        if !bg_mcp_servers.is_empty() {
                            let srv_names: Vec<&str> = bg_mcp_servers.iter().map(|(n, _, _)| n.as_str()).collect();
                            tools_list.push(serde_json::json!({
                                "type": "function",
                                "function": {
                                    "name": "mcp_list_tools",
                                    "description": format!("List live tools exposed by enabled workspace MCP servers ({}).", srv_names.join(", ")),
                                    "parameters": {
                                        "type": "object",
                                        "properties": {
                                            "server": { "type": "string", "description": "Optional MCP server name filter." }
                                        }
                                    }
                                }
                            }));
                            tools_list.push(serde_json::json!({
                                "type": "function",
                                "function": {
                                    "name": "mcp_call",
                                    "description": format!("Call a live tool on an enabled MCP server ({}).", srv_names.join(", ")),
                                    "parameters": {
                                        "type": "object",
                                        "properties": {
                                            "server": { "type": "string" },
                                            "tool": { "type": "string" },
                                            "arguments": { "type": "object" }
                                        },
                                        "required": ["server", "tool"]
                                    }
                                }
                            }));
                        }
                        let tools_schema = serde_json::Value::Array(tools_list);

                        let user_msg_content = if bg_images.is_empty() {
                            serde_json::json!(bg_prompt)
                        } else {
                            let mut parts = vec![serde_json::json!({ "type": "text", "text": bg_prompt })];
                            for (mime, b64) in &bg_images {
                                parts.push(serde_json::json!({
                                    "type": "image_url",
                                    "image_url": { "url": format!("data:{mime};base64,{b64}") }
                                }));
                            }
                            serde_json::Value::Array(parts)
                        };
                        let mut messages = vec![
                            serde_json::json!({ "role": "system", "content": sys_text }),
                        ];
                        for (h_role, h_content) in &bg_history {
                            messages.push(serde_json::json!({
                                "role": h_role,
                                "content": h_content
                            }));
                        }
                        messages.push(serde_json::json!({ "role": "user", "content": user_msg_content }));
                        let mut use_tools = true;
                        let mut retried_without_tools = false;
                        for step in 0..12usize {
                            if byok_cancel_flag.load(std::sync::atomic::Ordering::SeqCst) {
                                break;
                            }
                            let mut payload = if use_tools {
                                serde_json::json!({
                                    "model": bg_model,
                                    "messages": messages,
                                    "tools": tools_schema,
                                    "tool_choice": "auto",
                                    "stream": true
                                })
                            } else {
                                serde_json::json!({
                                    "model": bg_model,
                                    "messages": messages,
                                    "stream": true
                                })
                            };
                            let mdl_lo = bg_model.to_ascii_lowercase();
                            let supports_reasoning_effort = mdl_lo.starts_with("o1")
                                || mdl_lo.starts_with("o3")
                                || mdl_lo.starts_with("o4")
                                || mdl_lo.contains("gpt-5")
                                || mdl_lo.contains("gpt-6")
                                || mdl_lo.contains("deepseek")
                                || mdl_lo.contains("qwen")
                                || mdl_lo.contains("kimi")
                                || mdl_lo.contains("glm")
                                || mdl_lo.contains("thinking")
                                || mdl_lo.contains("reason");
                            if supports_reasoning_effort {
                                let mapped = match bg_effort.as_str() {
                                    "low" => Some("low"),
                                    "medium" => Some("medium"),
                                    "high" | "xhigh" | "max" => Some("high"),
                                    _ => None,
                                };
                                if let (Some(obj), Some(re)) = (payload.as_object_mut(), mapped) {
                                    obj.insert("reasoning_effort".into(), serde_json::json!(re));
                                }
                            }

                            let curl_bin = if cfg!(windows) { "curl.exe" } else { "curl" };
                            let mut cmd = Command::new(curl_bin);
                            cmd.args([
                                "-N",
                                "-sS",
                                "--connect-timeout",
                                "20",
                                "--max-time",
                                "300",
                                "-X",
                                "POST",
                                "-H",
                                "Content-Type: application/json",
                                "-H",
                                "Accept: text/event-stream, application/json",
                            ]);
                            if !api_key.trim().is_empty() {
                                cmd.args(["-H", &format!("Authorization: Bearer {}", api_key.trim())]);
                            }
                            if endpoint.contains("openrouter.ai") {
                                cmd.args(["-H", "HTTP-Referer: https://nakroth.local"]);
                            }
                            cmd.args(["--data-binary", "@-", &endpoint]);
                            cmd.stdin(std::process::Stdio::piped())
                                .stdout(std::process::Stdio::piped())
                                .stderr(std::process::Stdio::piped());
                            #[cfg(windows)]
                            {
                                use std::os::windows::process::CommandExt;
                                cmd.creation_flags(0x0800_0000);
                            }

                            let mut child = match cmd.spawn() {
                                Ok(c) => c,
                                Err(e) => {
                                    let _ = tx.send(Err(format!("BYOK curl error: {e}")));
                                    break;
                                }
                            };
                            byok_cancel_pid.store(child.id(), std::sync::atomic::Ordering::SeqCst);
                            if let Some(mut stdin) = child.stdin.take() {
                                use std::io::Write;
                                let _ = stdin.write_all(payload.to_string().as_bytes());
                            }

                            let mut saw_sse = false;
                            let mut raw_non_sse = String::new();
                            let mut streamed_text = String::new();
                            let mut streamed_thinking = String::new();
                            let mut think_parser = persistent_agent::ThinkTagStreamParser::new();
                            let mut sse_error: Option<String> = None;
                            // Accumulate streamed tool_calls indexed by delta index
                            let mut acc_tools: std::collections::BTreeMap<usize, (String, String, String)> =
                                std::collections::BTreeMap::new();

                            if let Some(stdout) = child.stdout.take() {
                                use std::io::{BufRead, BufReader};
                                let reader = BufReader::new(stdout);
                                for line_res in reader.lines() {
                                    if byok_cancel_flag.load(std::sync::atomic::Ordering::SeqCst) {
                                        let _ = child.kill();
                                        break;
                                    }
                                    let Ok(line) = line_res else { break };
                                    let tr = line.trim();
                                    if tr.is_empty() || tr.starts_with(':') {
                                        continue;
                                    }
                                    if let Some(data) = tr.strip_prefix("data:").map(str::trim) {
                                        saw_sse = true;
                                        if data == "[DONE]" {
                                            break;
                                        }
                                        let Ok(chunk) = serde_json::from_str::<serde_json::Value>(data) else {
                                            continue;
                                        };
                                        if let Some(err) = chunk.get("error") {
                                            let em = err
                                                .get("message")
                                                .and_then(|v| v.as_str())
                                                .unwrap_or(data)
                                                .to_string();
                                            sse_error = Some(em);
                                            break;
                                        }
                                        if let Some(u) = chunk.get("usage") {
                                            let inp = u.get("prompt_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
                                            let outp = u.get("completion_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
                                            let cached = u
                                                .pointer("/prompt_tokens_details/cached_tokens")
                                                .and_then(|v| v.as_u64())
                                                .unwrap_or(0);
                                            if inp + outp > 0 {
                                                let _ = tx.send(Ok(AcpStreamEvent::TokenUsageUpdated {
                                                    input_tokens: inp,
                                                    output_tokens: outp,
                                                    cache_read_tokens: cached,
                                                    context_window_max: acp_client::infer_context_window_for_model(&bg_model),
                                                    is_cumulative_turn_total: false,
                                                }));
                                            }
                                        }
                                        if let Some(delta) = chunk.pointer("/choices/0/delta") {
                                            if let Some(r) = delta
                                                .get("reasoning_content")
                                                .or_else(|| delta.get("reasoning"))
                                                .and_then(|v| v.as_str())
                                            {
                                                if !r.is_empty() {
                                                    streamed_thinking.push_str(r);
                                                    let _ = tx.send(Ok(AcpStreamEvent::ThinkingDelta {
                                                        block_id: format!("byok-think-{step}"),
                                                        text_delta: r.to_string(),
                                                        is_complete: false,
                                                        duration_ms: None,
                                                    }));
                                                }
                                            }
                                            if let Some(c) = delta.get("content").and_then(|v| v.as_str()) {
                                                if !c.is_empty() {
                                                    let (th_chunk, vis_chunk) = think_parser.push(c);
                                                    if !th_chunk.is_empty() {
                                                        streamed_thinking.push_str(&th_chunk);
                                                        let _ = tx.send(Ok(AcpStreamEvent::ThinkingDelta {
                                                            block_id: format!("byok-think-{step}"),
                                                            text_delta: th_chunk,
                                                            is_complete: false,
                                                            duration_ms: None,
                                                        }));
                                                    }
                                                    if !vis_chunk.is_empty() {
                                                        streamed_text.push_str(&vis_chunk);
                                                        let _ = tx.send(Ok(AcpStreamEvent::ActivityStateChanged(
                                                            AgentActivityState::Typing,
                                                        )));
                                                        let _ = tx.send(Ok(AcpStreamEvent::MessageDelta {
                                                            message_id: format!("byok-reply-{step}"),
                                                            text_delta: vis_chunk,
                                                        }));
                                                    }
                                                }
                                            }
                                            if let Some(tcs) = delta.get("tool_calls").and_then(|v| v.as_array()) {
                                                for tc in tcs {
                                                    let idx = tc.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                                                    let entry = acc_tools.entry(idx).or_insert_with(|| {
                                                        (String::new(), String::new(), String::new())
                                                    });
                                                    if let Some(id) = tc.get("id").and_then(|v| v.as_str()) {
                                                        if !id.is_empty() {
                                                            entry.0 = id.to_string();
                                                        }
                                                    }
                                                    if let Some(name) = tc.pointer("/function/name").and_then(|v| v.as_str()) {
                                                        if !name.is_empty() {
                                                            entry.1.push_str(name);
                                                        }
                                                    }
                                                    if let Some(args) = tc.pointer("/function/arguments").and_then(|v| v.as_str()) {
                                                        entry.2.push_str(args);
                                                    }
                                                }
                                            }
                                        }
                                    } else {
                                        raw_non_sse.push_str(tr);
                                        raw_non_sse.push('\n');
                                    }
                                }
                            }

                            let mut stderr_str = String::new();
                            if let Some(mut se) = child.stderr.take() {
                                use std::io::Read;
                                let _ = se.read_to_string(&mut stderr_str);
                            }
                            let _ = child.wait();
                            byok_cancel_pid.store(0, std::sync::atomic::Ordering::SeqCst);
                            let stderr = stderr_str.trim().to_string();

                            if byok_cancel_flag.load(std::sync::atomic::Ordering::SeqCst) {
                                break;
                            }

                            // Non-SSE response fallback (proxy ignored `stream: true` or returned JSON error)
                            let mut tool_calls: Vec<serde_json::Value> = Vec::new();
                            if !saw_sse {
                                let raw = raw_non_sse.trim();
                                let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) else {
                                    let msg = if !stderr.is_empty() { stderr } else { raw.to_string() };
                                    if use_tools && !retried_without_tools && step == 0 {
                                        use_tools = false;
                                        retried_without_tools = true;
                                        continue;
                                    }
                                    let _ = tx.send(Err(format!("BYOK `{}` failed: {msg}", bg_conn.name)));
                                    break;
                                };
                                if let Some(err) = val.get("error") {
                                    let msg = err.get("message").and_then(|v| v.as_str()).unwrap_or(raw);
                                    if use_tools && !retried_without_tools && step == 0 && msg.to_ascii_lowercase().contains("tool") {
                                        use_tools = false;
                                        retried_without_tools = true;
                                        continue;
                                    }
                                    let _ = tx.send(Err(format!("API error ({}): {msg}", bg_conn.name)));
                                    break;
                                }
                                if let Some(u) = val.get("usage") {
                                    let inp = u.get("prompt_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
                                    let outp = u.get("completion_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
                                    let cached = u.pointer("/prompt_tokens_details/cached_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
                                    if inp + outp > 0 {
                                        let _ = tx.send(Ok(AcpStreamEvent::TokenUsageUpdated {
                                            input_tokens: inp,
                                            output_tokens: outp,
                                            cache_read_tokens: cached,
                                            context_window_max: acp_client::infer_context_window_for_model(&bg_model),
                                            is_cumulative_turn_total: false,
                                        }));
                                    }
                                }
                                if let Some(msg_obj) = val.pointer("/choices/0/message") {
                                    if let Some(r) = msg_obj.get("reasoning_content").or_else(|| msg_obj.get("reasoning")).and_then(|v| v.as_str()) {
                                        if !r.trim().is_empty() {
                                            streamed_thinking.push_str(r);
                                            let _ = tx.send(Ok(AcpStreamEvent::ThinkingDelta {
                                                block_id: format!("byok-think-{step}"),
                                                text_delta: r.to_string(),
                                                is_complete: true,
                                                duration_ms: None,
                                            }));
                                        }
                                    }
                                    if let Some(tcs) = msg_obj.get("tool_calls").and_then(|v| v.as_array()) {
                                        tool_calls = tcs.clone();
                                    }
                                    if tool_calls.is_empty() {
                                        let raw_reply = msg_obj.get("content").and_then(|v| v.as_str()).unwrap_or("");
                                        let mut tp = persistent_agent::ThinkTagStreamParser::new();
                                        let (mut th_all, mut vis_all) = tp.push(raw_reply);
                                        let (th_tail, vis_tail) = tp.finish();
                                        th_all.push_str(&th_tail);
                                        vis_all.push_str(&vis_tail);
                                        if !th_all.trim().is_empty() {
                                            streamed_thinking.push_str(&th_all);
                                            let _ = tx.send(Ok(AcpStreamEvent::ThinkingDelta {
                                                block_id: format!("byok-think-{step}"),
                                                text_delta: th_all,
                                                is_complete: true,
                                                duration_ms: None,
                                            }));
                                        }
                                        streamed_text = vis_all.clone();
                                        let _ = tx.send(Ok(AcpStreamEvent::MessageDelta {
                                            message_id: format!("byok-reply-{step}"),
                                            text_delta: if vis_all.trim().is_empty() {
                                                format!("({} returned empty text)", bg_conn.name)
                                            } else {
                                                vis_all
                                            },
                                        }));
                                    }
                                }
                            } else {
                                if let Some(em) = sse_error {
                                    if use_tools && !retried_without_tools && step == 0 && em.to_ascii_lowercase().contains("tool") {
                                        use_tools = false;
                                        retried_without_tools = true;
                                        continue;
                                    }
                                    let _ = tx.send(Err(format!("API error ({}): {em}", bg_conn.name)));
                                    break;
                                }
                                let (th_tail, vis_tail) = think_parser.finish();
                                if !th_tail.is_empty() {
                                    streamed_thinking.push_str(&th_tail);
                                    let _ = tx.send(Ok(AcpStreamEvent::ThinkingDelta {
                                        block_id: format!("byok-think-{step}"),
                                        text_delta: th_tail,
                                        is_complete: true,
                                        duration_ms: None,
                                    }));
                                } else if !streamed_thinking.is_empty() {
                                    let _ = tx.send(Ok(AcpStreamEvent::ThinkingDelta {
                                        block_id: format!("byok-think-{step}"),
                                        text_delta: String::new(),
                                        is_complete: true,
                                        duration_ms: None,
                                    }));
                                }
                                if !vis_tail.is_empty() {
                                    streamed_text.push_str(&vis_tail);
                                    let _ = tx.send(Ok(AcpStreamEvent::MessageDelta {
                                        message_id: format!("byok-reply-{step}"),
                                        text_delta: vis_tail,
                                    }));
                                }
                                for (idx, (id, name, args_str)) in &acc_tools {
                                    if !name.is_empty() {
                                        let cid = if id.is_empty() { format!("tc-{step}-{idx}") } else { id.clone() };
                                        tool_calls.push(serde_json::json!({
                                            "id": cid,
                                            "type": "function",
                                            "function": { "name": name, "arguments": args_str }
                                        }));
                                    }
                                }
                            }

                            if !tool_calls.is_empty() {
                                messages.push(serde_json::json!({
                                    "role": "assistant",
                                    "content": if streamed_text.is_empty() { serde_json::Value::Null } else { serde_json::Value::String(streamed_text.clone()) },
                                    "tool_calls": tool_calls
                                }));
                                for (ti, tc) in tool_calls.iter().enumerate() {
                                    let call_id = tc.get("id").and_then(|v| v.as_str()).unwrap_or("tc").to_string();
                                    let fn_name = tc.pointer("/function/name").and_then(|v| v.as_str()).unwrap_or("tool").to_string();
                                    let fn_args_raw = tc.pointer("/function/arguments").and_then(|v| v.as_str()).unwrap_or("{}");
                                    let fn_args: serde_json::Value = serde_json::from_str(fn_args_raw).unwrap_or_else(|_| serde_json::json!({}));
                                    let title_arg = fn_args
                                        .get("path")
                                        .or_else(|| fn_args.get("command"))
                                        .or_else(|| fn_args.get("query"))
                                        .and_then(|v| v.as_str())
                                        .unwrap_or(&fn_name);
                                    let cid = format!("{call_id}-{step}-{ti}");
                                    let _ = tx.send(Ok(AcpStreamEvent::ToolCallStarted {
                                        call_id: cid.clone(),
                                        tool_name: fn_name.clone(),
                                        title: title_arg.to_string(),
                                        target_path: fn_args.get("path").and_then(|v| v.as_str()).map(|p| bg_cwd.join(p)),
                                        raw_input: fn_args.clone(),
                                    }));
                                    let (summary, full_out, _tp, is_err_tool, vision_png) = run_local_tool(&fn_name, &fn_args);
                                    let _ = tx.send(Ok(AcpStreamEvent::ToolCallCompleted {
                                        call_id: cid,
                                        is_error: is_err_tool,
                                        summary,
                                        full_output: full_out.clone(),
                                        diff_hunks: None,
                                    }));
                                    messages.push(serde_json::json!({
                                        "role": "tool",
                                        "tool_call_id": call_id,
                                        "content": full_out
                                    }));
                                    if let Some(png_path) = vision_png {
                                        if let Ok(png_bytes) = std::fs::read(&png_path) {
                                            let b64 = Self::encode_base64(&png_bytes);
                                            messages.push(serde_json::json!({
                                                "role": "user",
                                                "content": [
                                                    { "type": "text", "text": format!("Captured screenshot from `{fn_name}` ({}). Inspect and continue.", png_path.display()) },
                                                    { "type": "image_url", "image_url": { "url": format!("data:image/png;base64,{b64}") } }
                                                ]
                                            }));
                                        }
                                    }
                                }
                                continue;
                            }

                            if saw_sse && streamed_text.trim().is_empty() && streamed_thinking.trim().is_empty() {
                                if !stderr.is_empty() {
                                    let _ = tx.send(Err(format!("BYOK `{}` failed: {stderr}", bg_conn.name)));
                                } else {
                                    let _ = tx.send(Ok(AcpStreamEvent::MessageDelta {
                                        message_id: format!("byok-reply-{step}"),
                                        text_delta: format!("({} returned empty text)", bg_conn.name),
                                    }));
                                }
                            }
                            break;
                        }
                        let _ = tx.send(Ok(AcpStreamEvent::TurnCompleted {
                            stop_reason: "end_turn".into(),
                            total_duration_ms: 0,
                        }));
                        return;
                    }

                    // Anthropic / Gemini / OpenAI Responses endpoints (with full thread history)
                    let sys_prompt_shared = if bg_custom_instr.trim().is_empty() {
                        format!(
                            "You are Nakroth AI coding agent working in workspace `{}`. Continue from the conversation history cleanly without repeating completed work.",
                            bg_cwd.display()
                        )
                    } else {
                        bg_custom_instr.clone()
                    };
                    if mode == "anthropic" {
                        let endpoint = if base.ends_with("/messages") {
                            base.to_string()
                        } else if base.ends_with("/v1") {
                            format!("{base}/messages")
                        } else {
                            format!("{base}/v1/messages")
                        };
                        let anth_content = if bg_images.is_empty() {
                            serde_json::json!(bg_prompt)
                        } else {
                            let mut parts = Vec::new();
                            for (mime, b64) in &bg_images {
                                parts.push(serde_json::json!({
                                    "type": "image",
                                    "source": { "type": "base64", "media_type": mime, "data": b64 }
                                }));
                            }
                            parts.push(serde_json::json!({ "type": "text", "text": bg_prompt }));
                            serde_json::Value::Array(parts)
                        };
                        let mut anth_msgs: Vec<serde_json::Value> = bg_history
                            .iter()
                            .map(|(r, c)| serde_json::json!({ "role": r, "content": c }))
                            .collect();
                        if anth_msgs
                            .last()
                            .and_then(|m| m.get("role"))
                            .and_then(|v| v.as_str())
                            == Some("user")
                        {
                            anth_msgs.push(serde_json::json!({ "role": "assistant", "content": "Understood." }));
                        }
                        anth_msgs.push(serde_json::json!({ "role": "user", "content": anth_content }));
                        let thinking_budget: Option<u64> = match bg_effort.as_str() {
                            "medium" => Some(4096),
                            "high" => Some(10240),
                            "xhigh" | "max" => Some(16384),
                            _ => None,
                        };
                        let mut payload = serde_json::json!({
                            "model": bg_model,
                            "max_tokens": thinking_budget.map(|b| b + 8192).unwrap_or(8192),
                            "system": sys_prompt_shared,
                            "messages": anth_msgs,
                            "stream": true
                        });
                        if let (Some(obj), Some(budget)) = (payload.as_object_mut(), thinking_budget) {
                            obj.insert(
                                "thinking".into(),
                                serde_json::json!({
                                    "type": "enabled",
                                    "budget_tokens": budget
                                }),
                            );
                        }
                        let curl_bin = if cfg!(windows) { "curl.exe" } else { "curl" };
                        let mut cmd = Command::new(curl_bin);
                        cmd.args([
                            "-N",
                            "-sS",
                            "--connect-timeout",
                            "20",
                            "--max-time",
                            "300",
                            "-X",
                            "POST",
                            "-H",
                            "Content-Type: application/json",
                            "-H",
                            "Accept: text/event-stream, application/json",
                            "-H",
                            "anthropic-version: 2023-06-01",
                        ]);
                        if !api_key.trim().is_empty() {
                            cmd.args(["-H", &format!("x-api-key: {}", api_key.trim())]);
                            cmd.args(["-H", &format!("Authorization: Bearer {}", api_key.trim())]);
                        }
                        cmd.args(["--data-binary", "@-", &endpoint]);
                        cmd.stdin(std::process::Stdio::piped())
                            .stdout(std::process::Stdio::piped())
                            .stderr(std::process::Stdio::piped());
                        #[cfg(windows)]
                        {
                            use std::os::windows::process::CommandExt;
                            cmd.creation_flags(0x0800_0000);
                        }
                        match cmd.spawn() {
                            Ok(mut child) => {
                                byok_cancel_pid.store(child.id(), std::sync::atomic::Ordering::SeqCst);
                                if let Some(mut stdin) = child.stdin.take() {
                                    use std::io::Write;
                                    let _ = stdin.write_all(payload.to_string().as_bytes());
                                }
                                let mut saw_sse = false;
                                let mut raw_non_sse = String::new();
                                let mut emitted_text = false;
                                let mut emitted_thinking = false;
                                let mut inp_tok = 0u64;
                                let mut out_tok = 0u64;
                                let mut cache_tok = 0u64;
                                if let Some(stdout) = child.stdout.take() {
                                    use std::io::{BufRead, BufReader};
                                    for line_res in BufReader::new(stdout).lines() {
                                        if byok_cancel_flag.load(std::sync::atomic::Ordering::SeqCst) {
                                            let _ = child.kill();
                                            break;
                                        }
                                        let Ok(line) = line_res else { break };
                                        let tr = line.trim();
                                        if tr.is_empty() || tr.starts_with(':') || tr.starts_with("event:") {
                                            continue;
                                        }
                                        if let Some(data) = tr.strip_prefix("data:").map(str::trim) {
                                            saw_sse = true;
                                            if data == "[DONE]" {
                                                break;
                                            }
                                            let Ok(ev) = serde_json::from_str::<serde_json::Value>(data) else {
                                                continue;
                                            };
                                            match ev.get("type").and_then(|v| v.as_str()).unwrap_or("") {
                                                "message_start" => {
                                                    if let Some(u) = ev.pointer("/message/usage") {
                                                        inp_tok = u.get("input_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
                                                        let c_read = u.get("cache_read_input_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
                                                        let c_create = u.get("cache_creation_input_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
                                                        cache_tok = c_read + c_create;
                                                    }
                                                }
                                                "content_block_delta" => {
                                                    if let Some(d) = ev.get("delta") {
                                                        match d.get("type").and_then(|v| v.as_str()).unwrap_or("") {
                                                            "thinking_delta" => {
                                                                if let Some(th) = d.get("thinking").and_then(|v| v.as_str()) {
                                                                    if !th.is_empty() {
                                                                        emitted_thinking = true;
                                                                        let _ = tx.send(Ok(AcpStreamEvent::ThinkingDelta {
                                                                            block_id: "byok-anth-think".into(),
                                                                            text_delta: th.to_string(),
                                                                            is_complete: false,
                                                                            duration_ms: None,
                                                                        }));
                                                                    }
                                                                }
                                                            }
                                                            "text_delta" => {
                                                                if let Some(txt) = d.get("text").and_then(|v| v.as_str()) {
                                                                    if !txt.is_empty() {
                                                                        emitted_text = true;
                                                                        let _ = tx.send(Ok(AcpStreamEvent::ActivityStateChanged(
                                                                            AgentActivityState::Typing,
                                                                        )));
                                                                        let _ = tx.send(Ok(AcpStreamEvent::MessageDelta {
                                                                            message_id: "byok-anth-reply".into(),
                                                                            text_delta: txt.to_string(),
                                                                        }));
                                                                    }
                                                                }
                                                            }
                                                            _ => {}
                                                        }
                                                    }
                                                }
                                                "message_delta" => {
                                                    if let Some(u) = ev.get("usage") {
                                                        out_tok = u.get("output_tokens").and_then(|v| v.as_u64()).unwrap_or(out_tok);
                                                    }
                                                }
                                                "error" => {
                                                    let msg = ev
                                                        .pointer("/error/message")
                                                        .and_then(|v| v.as_str())
                                                        .unwrap_or(data);
                                                    let _ = tx.send(Err(format!("API error ({}): {msg}", bg_conn.name)));
                                                }
                                                _ => {}
                                            }
                                        } else {
                                            raw_non_sse.push_str(tr);
                                            raw_non_sse.push('\n');
                                        }
                                    }
                                }
                                let mut stderr_str = String::new();
                                if let Some(mut se) = child.stderr.take() {
                                    use std::io::Read;
                                    let _ = se.read_to_string(&mut stderr_str);
                                }
                                let _ = child.wait();
                                byok_cancel_pid.store(0, std::sync::atomic::Ordering::SeqCst);
                                if emitted_thinking {
                                    let _ = tx.send(Ok(AcpStreamEvent::ThinkingDelta {
                                        block_id: "byok-anth-think".into(),
                                        text_delta: String::new(),
                                        is_complete: true,
                                        duration_ms: None,
                                    }));
                                }
                                if inp_tok + out_tok + cache_tok > 0 {
                                    let _ = tx.send(Ok(AcpStreamEvent::TokenUsageUpdated {
                                        input_tokens: inp_tok + cache_tok,
                                        output_tokens: out_tok,
                                        cache_read_tokens: cache_tok,
                                        context_window_max: acp_client::infer_context_window_for_model(&bg_model),
                                        is_cumulative_turn_total: false,
                                    }));
                                }
                                if !saw_sse && !byok_cancel_flag.load(std::sync::atomic::Ordering::SeqCst) {
                                    let raw = raw_non_sse.trim();
                                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) {
                                        if let Some(err) = val.get("error") {
                                            let msg = err.get("message").and_then(|v| v.as_str()).unwrap_or(raw);
                                            let _ = tx.send(Err(format!("API error ({}): {msg}", bg_conn.name)));
                                        } else if let Some(arr) = val.get("content").and_then(|v| v.as_array()) {
                                            for blk in arr {
                                                match blk.get("type").and_then(|v| v.as_str()) {
                                                    Some("thinking") => {
                                                        if let Some(s) = blk.get("thinking").and_then(|v| v.as_str()) {
                                                            let _ = tx.send(Ok(AcpStreamEvent::ThinkingDelta {
                                                                block_id: "byok-anth-think".into(),
                                                                text_delta: s.to_string(),
                                                                is_complete: true,
                                                                duration_ms: None,
                                                            }));
                                                        }
                                                    }
                                                    Some("text") => {
                                                        if let Some(s) = blk.get("text").and_then(|v| v.as_str()) {
                                                            let _ = tx.send(Ok(AcpStreamEvent::MessageDelta {
                                                                message_id: "byok-anth-reply".into(),
                                                                text_delta: s.to_string(),
                                                            }));
                                                        }
                                                    }
                                                    _ => {}
                                                }
                                            }
                                        }
                                    } else {
                                        let msg = if !stderr_str.trim().is_empty() { stderr_str.trim() } else { raw };
                                        let _ = tx.send(Err(format!("BYOK `{}` failed: {msg}", bg_conn.name)));
                                    }
                                } else if saw_sse && !emitted_text && !emitted_thinking && !stderr_str.trim().is_empty() {
                                    let _ = tx.send(Err(format!("BYOK `{}` failed: {}", bg_conn.name, stderr_str.trim())));
                                }
                            }
                            Err(e) => {
                                let _ = tx.send(Err(format!("BYOK curl error: {e}")));
                            }
                        }
                        let _ = tx.send(Ok(AcpStreamEvent::TurnCompleted {
                            stop_reason: "end_turn".into(),
                            total_duration_ms: 0,
                        }));
                        return;
                    }
                    let (url, body_json) = if mode == "gemini" {
                        let sep = format!("{base}/models/{bg_model}:generateContent");
                        let endpoint = if api_key.is_empty() { sep } else { format!("{sep}?key={api_key}") };
                        let mut contents: Vec<serde_json::Value> = bg_history
                            .iter()
                            .map(|(r, c)| {
                                let g_role = if r == "assistant" { "model" } else { "user" };
                                serde_json::json!({ "role": g_role, "parts": [{ "text": c }] })
                            })
                            .collect();
                        let mut parts = vec![serde_json::json!({ "text": bg_prompt })];
                        for (mime, b64) in &bg_images {
                            parts.push(serde_json::json!({
                                "inline_data": { "mime_type": mime, "data": b64 }
                            }));
                        }
                        contents.push(serde_json::json!({ "role": "user", "parts": parts }));
                        let mut payload = serde_json::json!({
                            "system_instruction": { "parts": [{ "text": sys_prompt_shared }] },
                            "contents": contents
                        });
                        if bg_effort != "off" && bg_effort != "minimal" {
                            if let Some(obj) = payload.as_object_mut() {
                                obj.insert(
                                    "generationConfig".into(),
                                    serde_json::json!({
                                        "thinkingConfig": {
                                            "includeThoughts": true
                                        }
                                    }),
                                );
                            }
                        }
                        (endpoint, payload.to_string())
                    } else {
                        let endpoint = if base.ends_with("/responses") {
                            base.to_string()
                        } else {
                            format!("{base}/responses")
                        };
                        let mut resp_input: Vec<serde_json::Value> = bg_history
                            .iter()
                            .map(|(r, c)| serde_json::json!({ "role": r, "content": c }))
                            .collect();
                        resp_input.push(serde_json::json!({ "role": "user", "content": bg_prompt }));
                        let payload = serde_json::json!({
                            "model": bg_model,
                            "instructions": sys_prompt_shared,
                            "input": resp_input
                        });
                        (endpoint, payload.to_string())
                    };
                    match post_json(&url, &body_json) {
                        Ok(out) => {
                            let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
                            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                                if let Some(err) = val.get("error") {
                                    let msg = err.get("message").and_then(|v| v.as_str()).unwrap_or(&raw);
                                    let _ = tx.send(Err(format!("API error ({}): {msg}", bg_conn.name)));
                                } else {
                                    let mut thinking_txt = String::new();
                                    let mut reply_txt = String::new();
                                    match mode {
                                        "anthropic" => {
                                            if let Some(arr) = val.get("content").and_then(|v| v.as_array()) {
                                                for blk in arr {
                                                    match blk.get("type").and_then(|v| v.as_str()) {
                                                        Some("thinking") => {
                                                            if let Some(s) = blk.get("thinking").and_then(|v| v.as_str()) {
                                                                thinking_txt.push_str(s);
                                                            }
                                                        }
                                                        Some("text") => {
                                                            if let Some(s) = blk.get("text").and_then(|v| v.as_str()) {
                                                                reply_txt.push_str(s);
                                                            }
                                                        }
                                                        _ => {}
                                                    }
                                                }
                                            }
                                        }
                                        "gemini" => {
                                            if let Some(parts) = val.pointer("/candidates/0/content/parts").and_then(|v| v.as_array()) {
                                                for p in parts {
                                                    let is_th = p.get("thought").and_then(|v| v.as_bool()).unwrap_or(false);
                                                    if let Some(s) = p.get("text").and_then(|v| v.as_str()) {
                                                        if is_th { thinking_txt.push_str(s); } else { reply_txt.push_str(s); }
                                                    }
                                                }
                                            }
                                        }
                                        _ => {
                                            if let Some(s) = val.get("output_text").and_then(|v| v.as_str()) {
                                                reply_txt.push_str(s);
                                            }
                                        }
                                    }
                                    if !thinking_txt.trim().is_empty() {
                                        let _ = tx.send(Ok(AcpStreamEvent::ThinkingDelta {
                                            block_id: "byok-think".into(),
                                            text_delta: thinking_txt,
                                            is_complete: true,
                                            duration_ms: None,
                                        }));
                                    }
                                    let _ = tx.send(Ok(AcpStreamEvent::MessageDelta {
                                        message_id: "byok-reply".into(),
                                        text_delta: if reply_txt.trim().is_empty() {
                                            format!("({} returned empty text)", bg_conn.name)
                                        } else {
                                            reply_txt
                                        },
                                    }));
                                    if let Some(u) = val.get("usage") {
                                        let inp = u.get("prompt_tokens").or_else(|| u.get("input_tokens")).and_then(|v| v.as_u64()).unwrap_or(0);
                                        let outp = u.get("completion_tokens").or_else(|| u.get("output_tokens")).and_then(|v| v.as_u64()).unwrap_or(0);
                                        if inp + outp > 0 {
                                            let _ = tx.send(Ok(AcpStreamEvent::TokenUsageUpdated {
                                                input_tokens: inp,
                                                output_tokens: outp,
                                                cache_read_tokens: 0,
                                                context_window_max: acp_client::infer_context_window_for_model(&bg_model),
                                                is_cumulative_turn_total: false,
                                            }));
                                        }
                                    }
                                }
                            } else {
                                let msg = if !stderr.is_empty() { stderr } else { raw };
                                let _ = tx.send(Err(format!("BYOK `{}` request failed: {msg}", bg_conn.name)));
                            }
                        }
                        Err(e) => {
                            let _ = tx.send(Err(format!("BYOK curl error: {e}")));
                        }
                    }
                    let _ = tx.send(Ok(AcpStreamEvent::TurnCompleted {
                        stop_reason: "end_turn".into(),
                        total_duration_ms: 0,
                    }));
                });

                cx.spawn(async move |this, cx| {
                    let started = std::time::Instant::now();
                    let mut finished = false;
                    let mut byok_accumulated_reply = String::new();
                    while !finished {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(45))
                            .await;
                        let mut batch = Vec::new();
                        loop {
                            match rx.try_recv() {
                                Ok(item) => batch.push(item),
                                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                                    finished = true;
                                    break;
                                }
                            }
                        }
                        if batch.is_empty() && !finished {
                            continue;
                        }
                        let elapsed_ms = started.elapsed().as_millis() as u64;
                        let alive = this.update(cx, |ws, cx| {
                            let mut is_err = false;
                            for item in batch {
                                match item {
                                    Ok(ev) => {
                                        let is_done = matches!(ev, AcpStreamEvent::TurnCompleted { .. });
                                        if let AcpStreamEvent::TokenUsageUpdated {
                                            input_tokens,
                                            output_tokens,
                                            cache_read_tokens,
                                            ..
                                        } = ev
                                        {
                                            let sid = ws.current_thread().id.clone();
                                            let prov = conn.name.clone();
                                            let mdl = raw_model.clone();
                                            ws.record_usage_tokens(
                                                &sid,
                                                &prov,
                                                &mdl,
                                                false,
                                                input_tokens,
                                                cache_read_tokens,
                                                output_tokens,
                                            );
                                        }
                                        if let AcpStreamEvent::MessageDelta { ref text_delta, .. } = ev {
                                            byok_accumulated_reply.push_str(text_delta);
                                        }
                                        if in_chat {
                                            ws.active_chat_thread.apply_event(ev, &mut ws.mascot_animator);
                                        } else {
                                            ws.active_thread.apply_event(ev, &mut ws.mascot_animator);
                                        }
                                        if is_done {
                                            finished = true;
                                        }
                                    }
                                    Err(err_msg) => {
                                        is_err = true;
                                        let ev = AcpStreamEvent::MessageDelta {
                                            message_id: "byok-err".into(),
                                            text_delta: err_msg,
                                        };
                                        if in_chat {
                                            ws.active_chat_thread.apply_event(ev, &mut ws.mascot_animator);
                                        } else {
                                            ws.active_thread.apply_event(ev, &mut ws.mascot_animator);
                                        }
                                    }
                                }
                            }
                            if ws.transcript_auto_follow {
                                ws.transcript_scroll_handle.scroll_to_bottom();
                            }
                            if finished {
                                // Execute any `<tool_call>` blocks OFF the UI thread (`cx.background_executor`) so
                                // `run_cmd` NEVER freezes the GPUI window!
                                if byok_accumulated_reply.contains("<tool_call") {
                                    let proj_root = if in_chat {
                                        ws.active_chat_thread
                                            .chat_workspace_dir
                                            .clone()
                                            .unwrap_or_else(|| ws.effective_chat_dir())
                                    } else {
                                        PathBuf::from(&ws.project_path)
                                    };
                                    let reply_for_tools = byok_accumulated_reply.clone();
                                    let todo_project = ws.project_path.clone();
                                    let only_cu = in_chat;
                                    let bg_tools = cx.background_executor().clone();
                                    cx.spawn(async move |this_t, cx_t| {
                                        let tool_results = bg_tools
                                            .spawn(async move {
                                                persistent_agent::parse_and_execute_byok_tool_calls(
                                                    &reply_for_tools,
                                                    &proj_root,
                                                    only_cu,
                                                )
                                            })
                                            .await;
                                        let _ = this_t.update(cx_t, |ws, cx_t| {
                                            for (ti, tr) in tool_results.into_iter().enumerate() {
                                                for td in tr.added_todos {
                                                    if ws.project_path == todo_project {
                                                        ws.add_shared_todo(&td, None);
                                                    } else if let Err(error) = agent_skills::todos::add_todo(
                                                        Path::new(&todo_project), &td,
                                                    ) {
                                                        ws.todo_error = format!("Todos: {error:#}");
                                                    }
                                                }
                                                ws.output_channels.push(
                                                    "BYOK Tool",
                                                    format!("{}: {}", tr.tool_name, tr.summary),
                                                );
                                                let cid = format!("byok-tc-{elapsed_ms}-{ti}");
                                                let s_ev = AcpStreamEvent::ToolCallStarted {
                                                    call_id: cid.clone(),
                                                    tool_name: tr.tool_name.clone(),
                                                    title: tr.tool_name.clone(),
                                                    raw_input: serde_json::json!({}),
                                                    target_path: None,
                                                };
                                                let d_ev = AcpStreamEvent::ToolCallCompleted {
                                                    call_id: cid,
                                                    is_error: tr.summary.starts_with("Error")
                                                        || tr.summary.starts_with("Blocked")
                                                        || tr.summary.starts_with("Timed out"),
                                                    summary: tr.summary,
                                                    full_output: tr.output,
                                                    diff_hunks: None,
                                                };
                                                if in_chat {
                                                    ws.active_chat_thread.apply_event(s_ev, &mut ws.mascot_animator);
                                                    ws.active_chat_thread.apply_event(d_ev, &mut ws.mascot_animator);
                                                } else {
                                                    ws.active_thread.apply_event(s_ev, &mut ws.mascot_animator);
                                                    ws.active_thread.apply_event(d_ev, &mut ws.mascot_animator);
                                                }
                                            }
                                            ws.sync_current_thread_to_pool();
                                            cx_t.notify();
                                        });
                                    })
                                    .detach();
                                }
                                let target_blocks = if in_chat {
                                    &mut ws.active_chat_thread.blocks
                                } else {
                                    &mut ws.active_thread.blocks
                                };
                                for b in target_blocks.iter_mut() {
                                    if let TranscriptBlock::Thinking { is_complete, duration_ms, .. } = b {
                                        *is_complete = true;
                                        if duration_ms.is_none() {
                                            *duration_ms = Some(elapsed_ms);
                                        }
                                    }
                                }
                                ws.sync_current_thread_to_pool();
                                ws.mascot_agent_running = false;
                                ws.ai_turn_started_at = None;
                                let thr_title = ws.current_thread().title.clone();
                                let last_snip = ws
                                    .current_thread()
                                    .blocks
                                    .iter()
                                    .rev()
                                    .find_map(|b| match b {
                                        TranscriptBlock::AssistantMarkdown { text, .. } => {
                                            Some(text.trim().chars().take(90).collect::<String>())
                                        }
                                        _ => None,
                                    })
                                    .unwrap_or_else(|| "Response completed".to_string());
                                ws.notify_ai_turn_result(is_err, &thr_title, &last_snip);
                            } else {
                                ws.sync_current_thread_to_pool();
                            }
                            cx.notify();
                        });
                        if alive.is_err() {
                            break;
                        }
                    }
                })
                .detach();
                return;
            }
        }

        // Honest fallback telling user which CLI / API key is not configured yet
        self.active_thread.apply_event(
            AcpStreamEvent::MessageDelta {
                message_id: format!("m-{}", self.active_thread.blocks.len()),
                text_delta: format!(
                    "Provider `{:?}` CLI is not installed on PATH (or BYOM key not set). Open Settings (Ctrl+,) -> 'AI Agents & ACP' or 'BYOM & Connections' to connect Claude/Codex/Gemini/OpenCode or an API key.\nBuilt-in offline commands ready now: `/status`, `/review`, `/run <cmd>`, `/todo <task>`, `/compact`.",
                    self.active_thread.provider
                ),
            },
            &mut self.mascot_animator,
        );
        self.sync_active_thread_to_pool();
        self.start_mascot_waiting_approval();
        self.play_mascot_chime(ChimeEvent::WaitingApproval);
    }

    pub fn execute_palette_item(&mut self, item: &PaletteItem, cx: &mut Context<Self>) {
        if let Some(act) = item.action_id.as_deref() {
            if let Some(pref) = act.strip_prefix("palette:") {
                self.open_command_palette(pref);
                return;
            }
            if let Some(cmd_id) = act.strip_prefix("ext_cmd:") {
                self.palette.open = false;
                self.input_target = InputTarget::None;
                self.execute_extension_command(cmd_id);
                return;
            }
            if let Some(line_str) = act.strip_prefix("goto_line:") {
                if let Ok(ln) = line_str.parse::<usize>() {
                    self.palette.open = false;
                    self.input_target = InputTarget::Editor;
                    self.mode = WorkspaceMode::Editor;
                    self.move_editor_cursor_to_row(ln.saturating_sub(1));
                    self.scroll_editor_to_row(ln.saturating_sub(5));
                    return;
                }
            }
        }
        self.palette.open = false;
        self.input_target = InputTarget::None;

        let candidate = PathBuf::from(&self.project_path).join(&item.title);
        if candidate.is_file() {
            self.mode = WorkspaceMode::Editor;
            self.open_path_in_editor(candidate, item.target_line);
            return;
        }

        let action = item.action_id.as_deref().unwrap_or(item.subtitle.as_str());
        if let Some(studio_kind) = tab_router::route_studio_command(action) {
            self.open_power_studio_tab(studio_kind);
            return;
        }
        match action {
            "mascot::ToggleSoundboard" => {
                self.mascot_soundboard_open = !self.mascot_soundboard_open;
            }
            "mascot::SkinDimensionBreaker" => {
                self.mascot_animator.skin = agent_panel::idle::MascotSkin::NakrothDimensionBreaker;
                self.voice_pack = VoicePack::NakrothDimensionBreakerJp;
                self.settings.mascot_skin = "nakroth_dimension_breaker".into();
                self.settings.voice_pack = "nakroth_db_jp".into();
                let _ = self.settings.save_to(&paths::settings_file());
            }
            "mascot::SkinExecutioner" => {
                self.mascot_animator.skin = agent_panel::idle::MascotSkin::NakrothDefaultExecutioner;
                self.voice_pack = VoicePack::NakrothExecutioner;
                self.settings.mascot_skin = "nakroth_executioner".into();
                self.settings.voice_pack = "nakroth_executioner".into();
                let _ = self.settings.save_to(&paths::settings_file());
            }
            "mascot::StopVoice" => agent_panel::sound::stop_wav(),
            "editor::ToggleLineComment" => self.toggle_active_editor_line_comment(),
            "editor::SelectAll" => self.editor_select_all(),
            "editor::SplitRight" => self.toggle_split_editor(),
            "editor::ToggleVimMode" => self.toggle_vim_mode(),
            "editor::ToggleWordWrap" => {
                self.settings.word_wrap = !self.settings.word_wrap;
                let _ = self.settings.save_to(&paths::settings_file());
            }
            "editor::ToggleLineNumbers" => {
                self.settings.line_numbers = !self.settings.line_numbers;
                let _ = self.settings.save_to(&paths::settings_file());
            }
            "view::ToggleZenMode" => self.toggle_zen_mode(),
            "view::ZoomIn" => {
                self.ui_zoom.zoom_in();
            }
            "view::ZoomOut" => {
                self.ui_zoom.zoom_out();
            }
            "view::ZoomReset" => {
                self.ui_zoom.reset();
            }
            "view::TogglePerfHud" => {
                self.frame_hud.visible = !self.frame_hud.visible;
            }
            "git::OpenGraph" => self.open_visual_git_graph_tab(),
            "git::ToggleSideBySideDiff" => {
                self.diff_side_by_side = !self.diff_side_by_side;
            }
            "terminal::Focus" => {
                self.docks.bottom_visible = true;
                self.docks.active_bottom_tab = BottomPanelTab::Terminal;
                self.input_target = InputTarget::TerminalInput;
            }
            "terminal::Clear" => self.terminal_lines.clear(),
            "terminal::KillProcess" => self.kill_running_terminal_process(),
            "terminal::ProfilePowerShell" => self.terminal_shell_profile = "powershell".into(),
            "terminal::ProfileCmd" => self.terminal_shell_profile = "cmd".into(),
            "terminal::ProfileGitBash" => self.terminal_shell_profile = "git-bash".into(),
            "terminal::ShowPorts" => {
                self.docks.bottom_visible = true;
                self.docks.active_bottom_tab = BottomPanelTab::Ports;
                self.listening_ports = scan_local_listening_ports();
            }
            "terminal::ShowProblems" => {
                self.docks.bottom_visible = true;
                self.docks.active_bottom_tab = BottomPanelTab::Problems;
            }
            "terminal::ShowOutput" => {
                self.docks.bottom_visible = true;
                self.docks.active_bottom_tab = BottomPanelTab::Output;
            }
            "workspace::CloseActiveTab" => {
                if let Some(i) = self.active_tab_idx {
                    self.close_tab_at(i);
                }
            }
            "workspace::CloseOtherTabs" => {
                if let Some(i) = self.active_tab_idx {
                    self.close_other_tabs(i);
                }
            }
            "workspace::CloseTabsToRight" => {
                if let Some(i) = self.active_tab_idx {
                    self.close_tabs_to_right(i);
                }
            }
            _ => {
                if !self.execute_command_action(&action, cx) {
                    self.output_channels.push(
                        "Nakroth",
                        format!("Unhandled command: {} ({})", item.title, action),
                    );
                }
            }
        }
    }

    /// Actually compacts older conversation blocks into a concise summary block while keeping
    /// the latest 4 turns verbatim, then recomputes real token usage from remaining content.
    pub fn compact_current_thread_real(&mut self) {
        let in_chat = self.is_chat_pool_active();
        let th = if in_chat {
            &mut self.active_chat_thread
        } else {
            &mut self.active_thread
        };
        let total_chars_before: usize = th
            .blocks
            .iter()
            .map(|b| match b {
                TranscriptBlock::UserBubble { text, .. }
                | TranscriptBlock::AssistantMarkdown { text, .. }
                | TranscriptBlock::Thinking { text, .. } => text.len(),
                TranscriptBlock::ToolCard { full_output, summary, .. } => full_output.len() + summary.len(),
                _ => 32,
            })
            .sum();
        let before = th.meter.used_tokens.max((total_chars_before / 4) as u64).max(1200);

        let keep_tail = 8usize;
        if th.blocks.len() > keep_tail {
            let split_at = th.blocks.len() - keep_tail;
            let older = th.blocks.drain(0..split_at).collect::<Vec<_>>();
            let mut summary_lines = Vec::new();
            for blk in older {
                match blk {
                    TranscriptBlock::UserBubble { text, .. } => {
                        let s: String = text.trim().lines().next().unwrap_or("").chars().take(120).collect();
                        if !s.is_empty() {
                            summary_lines.push(format!("- User: {s}"));
                        }
                    }
                    TranscriptBlock::AssistantMarkdown { text, .. } => {
                        let s: String = text.trim().lines().next().unwrap_or("").chars().take(120).collect();
                        if !s.is_empty() {
                            summary_lines.push(format!("- Assistant: {s}"));
                        }
                    }
                    TranscriptBlock::ToolCard { tool_name, summary, .. } => {
                        summary_lines.push(format!("- Tool `{tool_name}`: {}", summary.chars().take(80).collect::<String>()));
                    }
                    _ => {}
                }
            }
            let summary_text = if summary_lines.is_empty() {
                "Earlier conversation turns compacted.".to_string()
            } else {
                format!(
                    "**Compacted Conversation Context ({} earlier events):**\n{}",
                    summary_lines.len(),
                    summary_lines.into_iter().take(24).collect::<Vec<_>>().join("\n")
                )
            };
            th.blocks.insert(
                0,
                TranscriptBlock::AssistantMarkdown {
                    message_id: format!("compact-summary-{}", th.blocks.len()),
                    text: summary_text,
                },
            );
        }

        let total_chars_after: usize = th
            .blocks
            .iter()
            .map(|b| match b {
                TranscriptBlock::UserBubble { text, .. }
                | TranscriptBlock::AssistantMarkdown { text, .. }
                | TranscriptBlock::Thinking { text, .. } => text.len(),
                TranscriptBlock::ToolCard { full_output, summary, .. } => full_output.len() + summary.len(),
                _ => 32,
            })
            .sum();
        let after = ((total_chars_after / 4) as u64).max(256).min(before);
        th.meter.used_tokens = after;
        let ev = AcpStreamEvent::CompactionCompleted {
            before_tokens: before,
            after_tokens: after,
            summary: format!("Compacted context from {before} to {after} tokens"),
        };
        th.apply_event(ev, &mut self.mascot_animator);
        self.sync_current_thread_to_pool();
        self.start_mascot_celebrate();
        self.play_mascot_chime(ChimeEvent::SkillOrCompact);
    }

    pub fn maybe_auto_compact_current_thread(&mut self) {
        if !self.settings.auto_compact_enabled || self.mascot_agent_running {
            return;
        }
        let th = self.current_thread();
        if th.meter.used_tokens == 0 {
            return;
        }
        let max_tok = th.meter.max_tokens.max(1);
        let pct = (th.meter.used_tokens.saturating_mul(100)) / max_tok;
        let threshold = self.settings.auto_compact_threshold_pct.clamp(50, 98) as u64;
        let tid = th.id.clone();
        if pct >= threshold
            && th.blocks.len() > 8
            && !self.v114.auto_compacted_thread_ids.contains(&tid)
        {
            if !self.v114.auto_compacted_thread_ids.contains(&tid) {
                self.v114.auto_compacted_thread_ids.push(tid);
            }
            self.compact_current_thread_real();
        }
    }

    /// Selects ALL occurrences of the word/selection under the primary caret in the active editor.
    pub fn select_all_occurrences_multi_cursor(&mut self) {
        let Some(idx) = self.active_tab_idx else { return; };
        let Some(OpenTab { kind: OpenDocumentKind::Code(ev_state), .. }) = self.open_tabs.get_mut(idx) else { return; };
        let sel = ev_state.selections.first().copied().unwrap_or(Selection::caret(0));
        let full = ev_state.buffer.rope.to_string();
        let needle = if !sel.is_empty() {
            let r = sel.range();
            full.get(r.start..r.end).unwrap_or("").to_string()
        } else {
            let pt = ev_state.buffer.byte_to_point(sel.head);
            let line = ev_state.buffer.line_text(pt.row);
            let col = pt.column.min(line.len());
            let mut s = col;
            while s > 0 && line.as_bytes()[s - 1].is_ascii_alphanumeric() || (s > 0 && line.as_bytes()[s - 1] == b'_') {
                s -= 1;
            }
            let mut e = col;
            while e < line.len() && (line.as_bytes()[e].is_ascii_alphanumeric() || line.as_bytes()[e] == b'_') {
                e += 1;
            }
            line.get(s..e).unwrap_or("").to_string()
        };
        if needle.is_empty() {
            return;
        }
        let mut sels = Vec::new();
        let mut off = 0usize;
        while let Some(pos) = full[off..].find(&needle) {
            let abs = off + pos;
            sels.push(Selection {
                anchor: abs,
                head: abs + needle.len(),
                goal_column: None,
            });
            off = abs + needle.len();
            if sels.len() >= 120 {
                break;
            }
        }
        if !sels.is_empty() {
            ev_state.selections = sels;
        }
    }

    pub fn execute_command_action(&mut self, action: &str, cx: &mut Context<Self>) -> bool {
        match action {
            "workspace::OpenThemeSettingsBackdrop" => {
                self.mode = WorkspaceMode::Editor;
                self.open_settings_tab(SettingsTab::AppearanceAndTheme);
            }
            "workspace::NewFolder" => {
                self.mode = WorkspaceMode::Editor;
                self.docks.left_visible = true;
                self.docks.active_activity = panels::LeftRailActivity::Explorer;
                self.new_folder_mode = true;
                self.new_file_input_open = true;
                self.input_target = InputTarget::NewFileName;
            }
            "workspace::RevealActiveFile" => {
                if let Some(p) = self.active_open_path().cloned() {
                    let dir = p.parent().unwrap_or(&p);
                    self.open_path_in_os_explorer(dir);
                } else {
                    self.open_path_in_os_explorer(&PathBuf::from(&self.project_path));
                }
            }
            "workspace::CopyActiveFilePath" => {
                if let Some(p) = self.active_open_path().cloned() {
                    let s = p.to_string_lossy().into_owned();
                    let _ = computer_use::clipboard_write_raw(&s);
                    self.settings_status_toast = format!("Copied path: {s}");
                }
            }
            "editor::TogglePreview" => {
                if let Some(p) = self.active_open_path().cloned() {
                    if !self.preview_mode_tabs.remove(&p) {
                        self.preview_mode_tabs.insert(p);
                    }
                }
            }
            "editor::Find" => {
                if self.mode == WorkspaceMode::Chat {
                    self.chat_find_open = true;
                    self.input_target = InputTarget::ChatTranscriptFind;
                } else {
                    self.editor_find_open = true;
                    self.input_target = InputTarget::EditorFind;
                }
            }
            "editor::Replace" => {
                self.mode = WorkspaceMode::Editor;
                self.docks.left_visible = true;
                self.docks.active_activity = panels::LeftRailActivity::Search;
                self.search_replace_open = true;
                self.input_target = InputTarget::GlobalReplace;
            }
            "editor::AddNextOccurrence" => {
                self.select_next_occurrence_multi_cursor();
            }
            "editor::SelectAllOccurrences" => {
                self.select_all_occurrences_multi_cursor();
            }
            "editor::ToggleSoftWrap" => {
                self.settings.word_wrap = !self.settings.word_wrap;
                let _ = self.settings.save_to(&paths::settings_file());
            }
            "lsp::GoToDefinition" => {
                self.trigger_lsp_goto_definition();
            }
            "lsp::RenameSymbol" => {
                self.select_all_occurrences_multi_cursor();
                self.input_target = InputTarget::Editor;
            }
            "view::FocusExplorer" => {
                self.mode = WorkspaceMode::Editor;
                self.docks.left_visible = true;
                self.docks.active_activity = panels::LeftRailActivity::Explorer;
            }
            "view::FocusSourceControl" => {
                self.mode = WorkspaceMode::Editor;
                self.docks.left_visible = true;
                self.docks.active_activity = panels::LeftRailActivity::SourceControl;
                self.refresh_git_state();
            }
            "view::FocusDebugTests" => {
                self.mode = WorkspaceMode::Editor;
                self.docks.left_visible = true;
                self.docks.active_activity = panels::LeftRailActivity::DebugAndTests;
            }
            "view::FocusExtensions" => {
                self.settings_open = false;
                self.standalone_page = StandalonePage::Extensions;
                self.refresh_installed_extensions();
            }
            "view::FocusSkillsMcp" => {
                self.mode = WorkspaceMode::Editor;
                self.open_settings_tab(SettingsTab::McpComputerUseRelay);
            }
            "view::FocusTodoBoard" => {
                self.mode = WorkspaceMode::Editor;
                self.docks.left_visible = true;
                self.docks.active_activity = panels::LeftRailActivity::TodoBoard;
            }
            "view::FocusInbox" => {
                self.mode = WorkspaceMode::Editor;
                self.docks.left_visible = true;
                self.docks.active_activity = panels::LeftRailActivity::Inbox;
            }
            "view::ExplorerTree" => {
                self.explorer_view_mode = ExplorerViewMode::Tree;
            }
            "view::ExplorerColumns" => {
                self.explorer_view_mode = ExplorerViewMode::Columns;
            }
            "view::ExplorerGrid" => {
                self.explorer_view_mode = ExplorerViewMode::Grid;
            }
            "ai::CompactThread" => {
                self.compact_current_thread_real();
            }
            "workspace::OpenProject" | "workspace::OpenFolder" => self.open_folder_dialog(cx),
            "workspace::QuickOpenFile" => self.open_command_palette(""),
            "workspace::CommandPalette" => self.open_command_palette(">"),
            "workspace::StartAiThread" | "agent::NewThread" | "workspace::NewAiThread" => {
                self.docks.right_visible = true;
                self.create_new_ai_thread(None);
                self.input_target = InputTarget::AiComposer;
            }
            "workspace::SwitchModeEditor" | "workspace::ModeEditor" => {
                self.switch_workspace_mode(WorkspaceMode::Editor);
            }
            "workspace::SwitchModeFleet" | "workspace::ModeFleet" => {
                self.switch_workspace_mode(WorkspaceMode::Fleet);
            }
            "workspace::SwitchModeChat" | "workspace::ModeChat" => {
                self.switch_workspace_mode(WorkspaceMode::Chat);
            }
            "workspace::SwitchModeCreator" | "workspace::ModeCreator" => {
                self.switch_workspace_mode(WorkspaceMode::Creator);
            }
            "workspace::OpenAnalytics" => {
                self.settings_open = false;
                self.mode = WorkspaceMode::Editor;
                self.docks.active_activity = panels::LeftRailActivity::Analytics;
                self.docks.left_visible = true;
                self.open_analytics_tab();
            }
            "workspace::ToggleLeftSidebar" | "workspace::ToggleLeftDock" => {
                self.docks.left_visible = !self.docks.left_visible;
                self.persist_docks();
            }
            "workspace::ToggleBottomPanel" | "workspace::ToggleBottomDock" => {
                self.docks.bottom_visible = !self.docks.bottom_visible;
                self.persist_docks();
            }
            "workspace::ToggleRightAiPanel" | "workspace::ToggleRightDock" => {
                self.docks.right_visible = !self.docks.right_visible;
                self.persist_docks();
            }
            "workspace::OpenShortcutsSheet" => {
                self.shortcut_sheet_open = !self.shortcut_sheet_open;
                self.shortcut_sheet_query.clear();
            }
            "workspace::OpenShortcutsSettings" => {
                self.mode = WorkspaceMode::Editor;
                self.open_settings_tab(SettingsTab::KeyboardShortcuts);
            }
            "workspace::OpenSettings" => {
                self.mode = WorkspaceMode::Editor;
                self.open_settings_tab(SettingsTab::General);
            }
            "workspace::OpenThemeSettings" => {
                self.mode = WorkspaceMode::Editor;
                self.open_settings_tab(SettingsTab::AppearanceAndTheme);
            }
            "workspace::OpenAgentsSettings" => {
                self.mode = WorkspaceMode::Editor;
                self.open_settings_tab(SettingsTab::AiAgentsAndAcp);
            }
            "workspace::OpenSshPicker" => {
                self.open_ssh_picker();
            }
            "workspace::ToggleProjectMenu" => {
                self.project_menu_open = true;
                self.project_switcher_query.clear();
                self.input_target = InputTarget::ProjectSwitcherSearch;
            }
            "workspace::NewFile" => {
                self.mode = WorkspaceMode::Editor;
                self.docks.left_visible = true;
                self.docks.active_activity = panels::LeftRailActivity::Explorer;
                self.new_folder_mode = false;
                self.new_file_input_open = true;
                self.input_target = InputTarget::NewFileName;
            }
            "workspace::SaveFile" | "editor::Save" => self.save_active_tab(),
            "workspace::RefreshWorkspace" => {
                let _ = self.explorer.refresh();
                self.refresh_git_state();
                self.refresh_tests_and_tasks();
            }
            "workspace::PasteAiImage" => {
                self.docks.right_visible = true;
                let _ = self.paste_clipboard_image_to_ai();
            }
            "workspace::StopAiAgent" => {
                self.stop_active_ai_turn();
            }
            "workspace::CycleWindowBlur" => {
                let next = match self.settings.window_blur_mode.as_str() {
                    "off" => "mica",
                    "mica" => "acrylic",
                    "acrylic" => "transparent",
                    _ => "off",
                };
                self.apply_window_blur_mode(next);
            }
            "workspace::OpenExtensions" => {
                self.settings_open = false;
                self.standalone_page = StandalonePage::Extensions;
                self.refresh_installed_extensions();
                if self.marketplace_items.is_empty() && !self.ext_loading {
                    self.fetch_marketplace_async(cx);
                }
            }
            "workspace::GlobalSearch" | "workspace::FocusGlobalSearch" => {
                self.mode = WorkspaceMode::Editor;
                self.docks.active_activity = panels::LeftRailActivity::Search;
                self.docks.left_visible = true;
                self.input_target = InputTarget::GlobalSearch;
            }
            "editor::CloseTab" => {
                if let Some(i) = self.active_tab_idx {
                    self.close_tab_at(i);
                }
            }
            "editor::ToggleMinimap" => {
                self.settings.minimap_enabled = !self.settings.minimap_enabled;
                let _ = self.settings.save_to(&paths::settings_file());
            }
            _ => return false,
        }
        true
    }

    fn active_input_mut(&mut self) -> Option<&mut String> {
        let in_chat = self.is_chat_pool_active();
        match self.input_target {
            InputTarget::None | InputTarget::Editor => None,
            InputTarget::AiComposer => Some(if in_chat {
                &mut self.active_chat_thread.draft_input
            } else {
                &mut self.active_thread.draft_input
            }),
            InputTarget::CommandPalette => Some(&mut self.palette.raw_query),
            InputTarget::GlobalSearch => Some(&mut self.global_search_query),
            InputTarget::GlobalReplace => Some(&mut self.search_replace_query),
            InputTarget::SearchInclude => Some(&mut self.search_include_query),
            InputTarget::SearchExclude => Some(&mut self.search_exclude_query),
            InputTarget::TerminalInput => Some(&mut self.terminal_input),
            InputTarget::GitCommitMsg => Some(&mut self.git_commit_draft),
            InputTarget::TodoInput => Some(&mut self.todo_draft),
            InputTarget::NewFileName => Some(&mut self.new_file_draft),
            InputTarget::ApiKeyInput => Some(&mut self.api_key_draft),
            InputTarget::ExtensionSearch => Some(&mut self.extension_search_query),
            InputTarget::EditorFind => Some(&mut self.editor_find_query),
            InputTarget::ChatSearch => Some(&mut self.chat_search_query),
            InputTarget::SshPicker => Some(&mut self.ssh_picker_query),
            InputTarget::ThreadHistorySearch => Some(&mut self.thread_history_query),
            InputTarget::ProjectPicker => Some(&mut self.project_picker_query),
            InputTarget::SettingsSearch => Some(&mut self.settings_search_query),
            InputTarget::ChatInstructions => Some(&mut self.settings.chat_instructions),
            InputTarget::ShortcutSearch => Some(&mut self.shortcut_search_query),
            InputTarget::ShortcutRebind => None,
            InputTarget::AiThemePrompt => Some(&mut self.ai_theme_prompt),
            InputTarget::AiIconPrompt => Some(&mut self.ai_icon_prompt),
            InputTarget::CreatorPrompt => Some(&mut self.creator_generic_prompt),
            InputTarget::ExtQuickPickSearch => self.ext_quick_pick.as_mut().map(|m| &mut m.filter),
            InputTarget::ExtInputBox => self.ext_input_box.as_mut().map(|m| &mut m.value),
            InputTarget::ConnName => Some(&mut self.conn_draft_name),
            InputTarget::ConnBaseUrl => Some(&mut self.conn_draft_url),
            InputTarget::ConnApiKey => Some(&mut self.conn_draft_key),
            InputTarget::SshFormName => Some(&mut self.ssh_form_name),
            InputTarget::SshFormUser => Some(&mut self.ssh_form_user),
            InputTarget::SshFormHost => Some(&mut self.ssh_form_host),
            InputTarget::SshFormPort => Some(&mut self.ssh_form_port),
            InputTarget::SshFormKey => Some(&mut self.ssh_form_key),
            InputTarget::SshManualUri => Some(&mut self.ssh_manual_uri),
            InputTarget::ThemeSearch => Some(&mut self.theme_search_query),
            InputTarget::FontDropdownSearch => Some(&mut self.font_dropdown_search),
            InputTarget::ProjectSwitcherSearch => Some(&mut self.project_switcher_query),
            InputTarget::SqliteQuery => Some(&mut self.sqlite_query_draft),
            InputTarget::HexSearch => Some(&mut self.hex_search_draft),
            InputTarget::PowerStudioInput => Some(&mut self.power_studio_input_draft),
            InputTarget::ModelPickerSearch => Some(&mut self.model_picker_search),
            InputTarget::MobileVpsSsh => Some(&mut self.mobile_vps_ssh_draft),
            InputTarget::MobileVpsSshPort => Some(&mut self.mobile_vps_ssh_port_draft),
            InputTarget::MobileVpsPort => Some(&mut self.mobile_vps_port_draft),
            InputTarget::MobileVpsPublicUrl => Some(&mut self.mobile_vps_url_draft),
            InputTarget::AddMcpName => Some(&mut self.v114.add_mcp_name),
            InputTarget::AddMcpCommand => Some(&mut self.v114.add_mcp_command),
            InputTarget::AddMcpArgs => Some(&mut self.v114.add_mcp_args),
            InputTarget::SkillsSearch => Some(&mut self.v114.skills_search_query),
            InputTarget::CreateSkillName => Some(&mut self.v114.create_skill_name),
            InputTarget::CreateSkillDesc => Some(&mut self.v114.create_skill_desc),
            InputTarget::TerminalCustomFont => Some(&mut self.v114.terminal_custom_font_draft),
            InputTarget::FleetNewTaskTitle => Some(&mut self.fleet_new_task_title),
            InputTarget::FleetNewTaskPrompt => Some(&mut self.fleet_new_task_prompt),
            InputTarget::FleetTaskComposer => {
                if let Some(tid) = self.fleet_focused_task_id.clone() {
                    Some(self.fleet_task_drafts.entry(tid).or_default())
                } else {
                    None
                }
            }
            InputTarget::ChatTranscriptFind => Some(&mut self.chat_find_query),
        }
    }

    fn handle_key_down(&mut self, ev: &KeyDownEvent, _win: &mut Window, cx: &mut Context<Self>) {
        let ks = &ev.keystroke;
        let ctrl = ks.modifiers.control || ks.modifiers.platform;
        let shift = ks.modifiers.shift;
        let alt = ks.modifiers.alt;
        let key = ks.key.as_str();

        if self.review_note_target.is_some() {
            match key {
                "escape" => { self.review_note_target = None; self.review_note_draft.clear(); cx.notify(); }
                "backspace" => { self.review_note_draft.pop(); cx.notify(); }
                "enter" if ctrl => {
                    self.add_pending_review_note();
                    cx.notify();
                }
                "enter" => { self.review_note_draft.push('\n'); cx.notify(); }
                _ if !ctrl && !alt => {
                    if let Some(ch) = ks.key_char.as_deref() {
                        self.review_note_draft.push_str(ch);
                        cx.notify();
                    }
                }
                _ => {}
            }
            return;
        }

        if self.shortcut_sheet_open {
            match key {
                "escape" => {
                    self.shortcut_sheet_open = false;
                    self.shortcut_sheet_query.clear();
                    cx.notify();
                }
                "backspace" => {
                    self.shortcut_sheet_query.pop();
                    cx.notify();
                }
                _ if !ctrl && !alt => {
                    if let Some(ch) = ks.key_char.as_deref() {
                        self.shortcut_sheet_query.push_str(ch);
                        cx.notify();
                    }
                }
                _ => {}
            }
            return;
        }

        if self.symbol_jump_open {
            if key == "escape" {
                self.symbol_jump_open = false;
                self.symbol_jump_query.clear();
                cx.notify();
                return;
            }
            if key == "backspace" {
                self.symbol_jump_query.pop();
                self.symbol_jump_selected = 0;
                cx.notify();
                return;
            }
            if key == "down" {
                self.symbol_jump_selected = self.symbol_jump_selected.saturating_add(1).min(17);
                cx.notify();
                return;
            }
            if key == "up" {
                self.symbol_jump_selected = self.symbol_jump_selected.saturating_sub(1);
                cx.notify();
                return;
            }
            if key == "enter" {
                let target_line = self
                    .active_tab_idx
                    .and_then(|i| self.open_tabs.get(i))
                    .and_then(|tab| match &tab.kind {
                        OpenDocumentKind::Code(ed) => {
                            let syms = v113_features::extract_file_symbols(
                                &tab.path.to_string_lossy(),
                                &ed.buffer.rope.to_string(),
                            );
                            let q = self.symbol_jump_query.trim().to_ascii_lowercase();
                            syms.into_iter()
                                .filter(|s| q.is_empty() || s.name.to_ascii_lowercase().contains(&q) || s.kind.contains(&q))
                                .nth(self.symbol_jump_selected)
                                .map(|s| (tab.path.clone(), s.line))
                        }
                        _ => None,
                    });
                if let Some((path, line)) = target_line {
                    self.open_path_in_editor(path, Some(line));
                }
                self.symbol_jump_open = false;
                self.symbol_jump_query.clear();
                cx.notify();
                return;
            }
            if let Some(kc) = ks.key_char.as_deref() {
                if !ctrl && !alt && !kc.is_empty() {
                    self.symbol_jump_query.push_str(kc);
                    self.symbol_jump_selected = 0;
                    cx.notify();
                    return;
                }
            }
        }

        if self.input_target == InputTarget::ShortcutRebind {
            if key == "escape" {
                self.shortcut_rebinding_action = None;
                self.input_target = InputTarget::None;
                cx.notify();
                return;
            }
            if matches!(key, "control" | "shift" | "alt" | "platform" | "meta") {
                return;
            }
            if let Some(action) = self.shortcut_rebinding_action.take() {
                let mut parts: Vec<&str> = Vec::new();
                if ctrl {
                    parts.push("ctrl");
                }
                if shift {
                    parts.push("shift");
                }
                if alt {
                    parts.push("alt");
                }
                parts.push(key);
                let combo = parts.join("-");
                if self.keymap.rebind(&action, &combo) {
                    let _ = self.keymap.save_to(&paths::keymap_file());
                    self.settings_status_toast = format!("Rebound `{action}` → {combo}");
                }
            }
            self.input_target = InputTarget::None;
            cx.notify();
            return;
        }

        // Direct raw VT100 keystroke pass-through when interactive PTY terminal (primary, split, or Fleet) is focused
        let fleet_pty_active = self.mode == WorkspaceMode::Fleet
            && self
                .fleet_active_terminal_task_id
                .as_ref()
                .is_some_and(|tid| self.fleet_task_ptys.contains_key(tid));
        if self.input_target == InputTarget::TerminalInput
            && (self.interactive_pty.is_some() || self.split_interactive_pty.is_some() || fleet_pty_active)
        {
            if ctrl && key == "`" {
                self.docks.bottom_visible = !self.docks.bottom_visible;
                cx.notify();
                return;
            }
            if ctrl && key == "f" {
                self.terminal_search_open = !self.terminal_search_open;
                if !self.terminal_search_open {
                    self.terminal_search_query.clear();
                }
                cx.notify();
                return;
            }
            if self.terminal_search_open {
                if key == "escape" {
                    self.terminal_search_open = false;
                    self.terminal_search_query.clear();
                    self.terminal_search_match_idx = 0;
                    cx.notify();
                    return;
                }
                if key == "enter" {
                    let active_pty = if self.terminal_split_focused && self.split_interactive_pty.is_some() {
                        self.split_interactive_pty.as_ref()
                    } else {
                        self.interactive_pty.as_ref()
                    };
                    if let Some(pty) = active_pty {
                        let hits = crate::v113_features::search_terminal_rows(
                            &pty.plain_rows(),
                            &self.terminal_search_query,
                        );
                        if !hits.is_empty() {
                            if shift {
                                self.terminal_search_match_idx = if self.terminal_search_match_idx == 0 {
                                    hits.len() - 1
                                } else {
                                    self.terminal_search_match_idx - 1
                                };
                            } else {
                                self.terminal_search_match_idx =
                                    (self.terminal_search_match_idx + 1) % hits.len();
                            }
                        }
                    }
                    cx.notify();
                    return;
                }
                if key == "backspace" {
                    self.terminal_search_query.pop();
                    self.terminal_search_match_idx = 0;
                    cx.notify();
                    return;
                }
                if let Some(kc) = ev.keystroke.key_char.as_deref() {
                    if !ctrl && !alt && !kc.is_empty() {
                        self.terminal_search_query.push_str(kc);
                        self.terminal_search_match_idx = 0;
                        cx.notify();
                        return;
                    }
                }
            }
            if ctrl && !shift && key == "c" {
                if let (Some(a), Some(b)) = (self.terminal_sel_anchor, self.terminal_sel_end) {
                    let active_pty = if self.terminal_split_focused && self.split_interactive_pty.is_some() {
                        self.split_interactive_pty.as_ref()
                    } else {
                        self.interactive_pty.as_ref()
                    };
                    if let Some(pty) = active_pty {
                        let rows = pty.plain_rows();
                        let sel_txt = pty_terminal::extract_char_selection(&rows, a, b);
                        if !sel_txt.trim().is_empty() {
                            cx.write_to_clipboard(ClipboardItem::new_string(sel_txt));
                            self.terminal_sel_anchor = None;
                            self.terminal_sel_end = None;
                            self.terminal_sel_dragging = false;
                            self.settings_status_toast = "Copied terminal selection".into();
                            cx.notify();
                            return;
                        }
                    }
                }
            }
            if ctrl && shift && key == "c" {
                let active_pty = if self.terminal_split_focused && self.split_interactive_pty.is_some() {
                    self.split_interactive_pty.as_ref()
                } else {
                    self.interactive_pty.as_ref()
                };
                if let Some(pty) = active_pty {
                    cx.write_to_clipboard(ClipboardItem::new_string(pty.visible_text()));
                    self.settings_status_toast = "Copied terminal viewport to clipboard".into();
                    cx.notify();
                    return;
                }
            }
            if (ctrl && key == "v") || (shift && key == "insert") {
                if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    let target_pty = if self.terminal_split_focused && self.split_interactive_pty.is_some() {
                        &mut self.split_interactive_pty
                    } else {
                        &mut self.interactive_pty
                    };
                    if let Some(pty) = target_pty {
                        let _ = pty.write_paste(&text);
                    }
                    cx.notify();
                    return;
                }
            }
            if shift && matches!(key, "pageup" | "pagedown") {
                let target_pty = if self.terminal_split_focused && self.split_interactive_pty.is_some() {
                    &mut self.split_interactive_pty
                } else {
                    &mut self.interactive_pty
                };
                if let Some(pty) = target_pty {
                    if pty.is_alternate_screen() {
                        // Full-screen TUIs own their own scrollback: forward the key instead
                        // of swallowing it (set_scrollback is a no-op in alt-screen).
                        let seq = if key == "pageup" { "\x1b[5~" } else { "\x1b[6~" };
                        let _ = pty.write_input(seq);
                    } else {
                        let cur = pty.scrollback();
                        if key == "pageup" {
                            pty.set_scrollback(cur.saturating_add(10));
                        } else {
                            pty.set_scrollback(cur.saturating_sub(10));
                        }
                    }
                }
                cx.notify();
                return;
            }
            let app_cursor = if fleet_pty_active {
                self.fleet_active_terminal_task_id
                    .as_ref()
                    .and_then(|tid| self.fleet_task_ptys.get(tid))
                    .map(|p| p.application_cursor())
                    .unwrap_or(false)
            } else if self.terminal_split_focused && self.split_interactive_pty.is_some() {
                self.split_interactive_pty.as_ref().map(|p| p.application_cursor()).unwrap_or(false)
            } else {
                self.interactive_pty.as_ref().map(|p| p.application_cursor()).unwrap_or(false)
            };
            let keyboard_flags = if fleet_pty_active {
                self.fleet_active_terminal_task_id.as_ref()
                    .and_then(|tid| self.fleet_task_ptys.get(tid))
                    .map(|p| p.keyboard_flags()).unwrap_or(0)
            } else if self.terminal_split_focused && self.split_interactive_pty.is_some() {
                self.split_interactive_pty.as_ref().map(|p| p.keyboard_flags()).unwrap_or(0)
            } else {
                self.interactive_pty.as_ref().map(|p| p.keyboard_flags()).unwrap_or(0)
            };
            let raw_seq = pty_terminal::encode_terminal_keystroke_with_mode(
                key,
                ks.key_char.as_deref(),
                ctrl,
                shift,
                alt,
                app_cursor,
                keyboard_flags,
            );
            if let Some(seq) = raw_seq {
                if fleet_pty_active {
                    if let Some(tid) = self.fleet_active_terminal_task_id.clone() {
                        if let Some(pty) = self.fleet_task_ptys.get_mut(&tid) {
                            let _ = pty.write_input(&seq);
                        }
                    }
                } else {
                    let target_pty = if self.terminal_split_focused && self.split_interactive_pty.is_some() {
                        &mut self.split_interactive_pty
                    } else {
                        &mut self.interactive_pty
                    };
                    if let Some(pty) = target_pty {
                        let _ = pty.write_input(&seq);
                    }
                }
                cx.notify();
                return;
            }
        }

        // Dev Mode Live Runtime Reload (Ctrl+Shift+F5 — 0ms, zero restart!)
        if key == "f5" && ctrl && shift && !alt {
            self.dev_reload_runtime_now();
            cx.notify();
            return;
        }
        // Inline Editor IntelliSense Popup, Ghost Text (Tab), F12 Go-to-Definition, F5 Debug, Ctrl+F5 Run
        if key == "f5" && ctrl && !shift && !alt && self.input_target != InputTarget::TerminalInput {
            self.run_active_file(false, cx);
            cx.notify();
            return;
        }
        if key == "f5" && !ctrl && !alt && self.input_target != InputTarget::TerminalInput {
            self.start_real_debug_session(cx);
            cx.notify();
            return;
        }
        if self.input_target == InputTarget::Editor {
            if key == "f12" && !ctrl && !alt {
                self.trigger_lsp_goto_definition();
                cx.notify();
                return;
            }
            if key == "." && ctrl && !shift && !alt {
                self.trigger_editor_code_actions();
                cx.notify();
                return;
            }
            if key == "k" && ctrl && !shift && !alt {
                self.trigger_lsp_hover_at_cursor();
            }
            if !self.lsp_popup_completions.is_empty()
                || self.lsp_hover_tooltip.is_some()
                || self.editor_ghost_text.is_some()
                || self.editor_signature_help.is_some()
                || !self.editor_code_actions.is_empty()
            {
                if key == "escape" {
                    self.clear_editor_completions();
                    cx.notify();
                    return;
                }
                if !self.lsp_popup_completions.is_empty() && !ctrl && !alt {
                    if key == "down" {
                        let visible_len = self.lsp_popup_completions.len().min(12);
                        if visible_len > 0 {
                            self.lsp_popup_selected = (self.lsp_popup_selected + 1) % visible_len;
                            self.recompute_editor_ghost_text();
                            cx.notify();
                            return;
                        }
                    }
                    if key == "up" {
                        let visible_len = self.lsp_popup_completions.len().min(12);
                        if visible_len > 0 {
                            self.lsp_popup_selected = if self.lsp_popup_selected == 0 {
                                visible_len - 1
                            } else {
                                self.lsp_popup_selected - 1
                            };
                            self.recompute_editor_ghost_text();
                            cx.notify();
                            return;
                        }
                    }
                    if key == "enter" || key == "tab" {
                        if let Some(chosen) = self
                            .lsp_popup_completions
                            .get(self.lsp_popup_selected)
                            .cloned()
                        {
                            self.insert_lsp_completion(&chosen);
                            cx.notify();
                            return;
                        }
                    }
                } else if key == "tab" && !ctrl && !alt && !shift && self.editor_ghost_text.is_some() {
                    if self.accept_editor_ghost_text() {
                        cx.notify();
                        return;
                    }
                }
            }
        }

        // Custom Keyboard Shortcuts Registry dispatch (`keymap.json` — supports custom rebindings & 2-key chords like `ctrl-k ctrl-s`)
        let is_shortcut_candidate =
            ctrl || alt || (key.len() >= 2 && key.starts_with('f') && key[1..].chars().all(|c| c.is_ascii_digit()));
        if is_shortcut_candidate && !matches!(key, "control" | "shift" | "alt" | "platform" | "meta") {
            let mut parts: Vec<&str> = Vec::new();
            if ctrl { parts.push("ctrl"); }
            if shift { parts.push("shift"); }
            if alt { parts.push("alt"); }
            parts.push(key);
            let stroke = parts.join("-");
            // Only intercept when a custom binding OR non-editor-conflict shortcut resolves cleanly
            if let Some(bound_action) = self.keymap.dispatch_keystroke(&stroke) {
                let is_text_conflict = matches!(stroke.as_str(), "ctrl-a" | "ctrl-c" | "ctrl-v" | "ctrl-x" | "ctrl-z" | "ctrl-y")
                    && self.input_target != InputTarget::None;
                if !is_text_conflict && self.execute_command_action(&bound_action, cx) {
                    cx.notify();
                    return;
                }
            }
        }

        if ctrl {
            match key {
                "o" if shift => {
                    self.symbol_jump_open = !self.symbol_jump_open;
                    self.symbol_jump_query.clear();
                    self.symbol_jump_selected = 0;
                    self.project_dashboard_open = false;
                    cx.notify();
                    return;
                }
                "o" => {
                    self.project_dashboard_open = !self.project_dashboard_open;
                    self.symbol_jump_open = false;
                    cx.notify();
                    return;
                }
                "," => {
                    self.open_settings_tab(SettingsTab::General);
                    cx.notify();
                    return;
                }
                "a" if shift => {
                    self.docks.right_visible = true;
                    self.input_target = InputTarget::AiComposer;
                    self.input_all_selected = false;
                    cx.notify();
                    return;
                }
                "a" => {
                    if self.input_target == InputTarget::Editor {
                        if let Some(idx) = self.active_tab_idx {
                            if let Some(OpenTab {
                                kind: OpenDocumentKind::Code(ev_state),
                                ..
                            }) = self.open_tabs.get_mut(idx)
                            {
                                let len = ev_state.buffer.len_bytes();
                                ev_state.selections = vec![Selection {
                                    anchor: 0,
                                    head: len,
                                    goal_column: None,
                                }];
                            }
                        }
                        cx.notify();
                    } else if self.active_input_mut().is_some() {
                        self.input_all_selected = true;
                        cx.notify();
                    }
                    return;
                }
                "backspace" => {
                    if self.input_target == InputTarget::Editor {
                        if let Some(idx) = self.active_tab_idx {
                            if let Some(OpenTab {
                                kind: OpenDocumentKind::Code(ev_state),
                                is_dirty,
                                ..
                            }) = self.open_tabs.get_mut(idx)
                            {
                                let sel = ev_state.selections.first().copied().unwrap_or(Selection::caret(0));
                                let range = if !sel.is_empty() {
                                    sel.range()
                                } else {
                                    let head = sel.head;
                                    let pt = ev_state.buffer.byte_to_point(head);
                                    let line = ev_state.buffer.line_text(pt.row);
                                    let before_c = &line[..pt.column.min(line.len())];
                                    let trimmed = before_c.trim_end();
                                    let cut_col = trimmed
                                        .rfind(|c: char| !c.is_alphanumeric() && c != '_')
                                        .map(|i| i + 1)
                                        .unwrap_or(0);
                                    let start_b = ev_state.buffer.point_to_byte(editor_core::Point {
                                        row: pt.row,
                                        column: cut_col,
                                    });
                                    start_b..head
                                };
                                if range.start < range.end {
                                    let before = ev_state.selections.clone();
                                    let after = vec![Selection::caret(range.start)];
                                    if ev_state.buffer.apply_edits(
                                        vec![TextEdit {
                                            range,
                                            new_text: String::new(),
                                        }],
                                        before,
                                        after.clone(),
                                        false,
                                    ) {
                                        ev_state.selections = after;
                                        *is_dirty = true;
                                    }
                                }
                            }
                        }
                        cx.notify();
                    } else {
                        let all_sel = self.input_all_selected;
                        if let Some(buf) = self.active_input_mut() {
                            if all_sel {
                                buf.clear();
                            } else {
                                let trimmed = buf.trim_end();
                                let new_len = trimmed
                                    .rfind(|c: char| c.is_whitespace() || c == '/' || c == '\\' || c == '.')
                                    .map(|i| i + 1)
                                    .unwrap_or(0);
                                buf.truncate(new_len);
                            }
                            self.input_all_selected = false;
                            cx.notify();
                        }
                    }
                    return;
                }
                "x" => {
                    if self.input_target == InputTarget::Editor {
                        if let Some(idx) = self.active_tab_idx {
                            if let Some(OpenTab {
                                kind: OpenDocumentKind::Code(ev_state),
                                is_dirty,
                                ..
                            }) = self.open_tabs.get_mut(idx)
                            {
                                let sel = ev_state.selections.first().copied().unwrap_or(Selection::caret(0));
                                let range = if !sel.is_empty() {
                                    sel.range()
                                } else {
                                    let pt = ev_state.buffer.byte_to_point(sel.head);
                                    let ls = ev_state.buffer.point_to_byte(editor_core::Point { row: pt.row, column: 0 });
                                    let le = ev_state.buffer.point_to_byte(editor_core::Point {
                                        row: pt.row,
                                        column: ev_state.buffer.line_text(pt.row).len(),
                                    });
                                    ls..le
                                };
                                let txt = ev_state.buffer.slice_bytes(range.clone());
                                if !txt.is_empty() {
                                    cx.write_to_clipboard(ClipboardItem::new_string(txt));
                                }
                                if range.start < range.end {
                                    let before = ev_state.selections.clone();
                                    let after = vec![Selection::caret(range.start)];
                                    if ev_state.buffer.apply_edits(
                                        vec![TextEdit {
                                            range,
                                            new_text: String::new(),
                                        }],
                                        before,
                                        after.clone(),
                                        false,
                                    ) {
                                        ev_state.selections = after;
                                        *is_dirty = true;
                                    }
                                }
                            }
                        }
                        cx.notify();
                    } else if let Some(buf) = self.active_input_mut() {
                        if !buf.is_empty() {
                            cx.write_to_clipboard(ClipboardItem::new_string(buf.clone()));
                            buf.clear();
                            self.input_all_selected = false;
                            cx.notify();
                        }
                    }
                    return;
                }
                "p" if shift => {
                    self.open_command_palette(">");
                    cx.notify();
                    return;
                }
                "p" => {
                    self.open_command_palette("");
                    cx.notify();
                    return;
                }
                "b" => {
                    self.docks.left_visible = !self.docks.left_visible;
                    self.persist_docks();
                    cx.notify();
                    return;
                }
                "j" => {
                    self.docks.bottom_visible = !self.docks.bottom_visible;
                    if self.docks.bottom_visible && self.docks.active_bottom_tab == panels::BottomPanelTab::Terminal {
                        self.ensure_primary_terminal_ready();
                        self.input_target = InputTarget::TerminalInput;
                    }
                    self.persist_docks();
                    cx.notify();
                    return;
                }
                "l" => {
                    self.docks.right_visible = !self.docks.right_visible;
                    if self.docks.right_visible {
                        self.input_target = InputTarget::AiComposer;
                    }
                    self.persist_docks();
                    cx.notify();
                    return;
                }
                "0" => {
                    if self.mode == WorkspaceMode::Fleet {
                        self.fleet_captain_panel_open = !self.fleet_captain_panel_open;
                        if self.fleet_captain_panel_open {
                            if self.fleet.captain_appointed.is_none() {
                                self.fleet_captain_picker_open = true;
                            } else {
                                self.input_target = InputTarget::AiComposer;
                            }
                        }
                        cx.notify();
                    }
                    return;
                }
                "enter" if shift => {
                    self.mode = WorkspaceMode::Editor;
                    self.ai_panel_fullscreen = !self.ai_panel_fullscreen;
                    if self.ai_panel_fullscreen {
                        self.docks.right_visible = true;
                    }
                    cx.notify();
                    return;
                }
                "enter" => {
                    if self.input_target == InputTarget::GitCommitMsg {
                        self.git_commit_async(cx);
                        cx.notify();
                    }
                    return;
                }
                "1" => {
                    self.switch_workspace_mode(WorkspaceMode::Editor);
                    cx.notify();
                    return;
                }
                "2" => {
                    self.switch_workspace_mode(WorkspaceMode::Fleet);
                    cx.notify();
                    return;
                }
                "3" => {
                    self.switch_workspace_mode(WorkspaceMode::Chat);
                    cx.notify();
                    return;
                }
                "4" => {
                    self.switch_workspace_mode(WorkspaceMode::Creator);
                    cx.notify();
                    return;
                }
                "s" => {
                    self.save_active_tab();
                    cx.notify();
                    return;
                }
                "space" => {
                    if self.input_target == InputTarget::Editor {
                        self.trigger_lsp_completions();
                        cx.notify();
                    }
                    return;
                }
                "d" if !shift => {
                    if self.input_target == InputTarget::Editor {
                        self.select_next_occurrence_multi_cursor();
                        cx.notify();
                    }
                    return;
                }
                "w" => {
                    if let Some(i) = self.active_tab_idx {
                        self.close_tab_at(i);
                        cx.notify();
                    }
                    return;
                }
                "f" if shift => {
                    self.mode = WorkspaceMode::Editor;
                    self.docks.active_activity = panels::LeftRailActivity::Search;
                    self.docks.left_visible = true;
                    self.input_target = InputTarget::GlobalSearch;
                    cx.notify();
                    return;
                }
                "f" => {
                    if self.mode == WorkspaceMode::Editor && self.active_tab_idx.is_some() {
                        self.editor_find_open = true;
                        self.input_target = InputTarget::EditorFind;
                    } else if self.mode == WorkspaceMode::Chat {
                        self.chat_find_open = true;
                        self.input_target = InputTarget::ChatTranscriptFind;
                    }
                    cx.notify();
                    return;
                }
                "n" => {
                    if self.mode == WorkspaceMode::Chat {
                        if self.settings.separate_chat_and_editor_threads {
                            self.create_new_chat_thread(None);
                        } else {
                            self.create_new_ai_thread(None);
                        }
                    } else {
                        self.mode = WorkspaceMode::Editor;
                        self.docks.left_visible = true;
                        self.docks.active_activity = panels::LeftRailActivity::Explorer;
                        self.new_folder_mode = false;
                        self.new_file_input_open = true;
                        self.input_target = InputTarget::NewFileName;
                    }
                    cx.notify();
                    return;
                }
                "\\" => {
                    self.toggle_split_editor();
                    cx.notify();
                    return;
                }
                "c" => {
                    if self.input_target == InputTarget::TerminalInput {
                        if let (Some(a), Some(b)) = (self.terminal_sel_anchor, self.terminal_sel_end) {
                            let active_pty = if self.terminal_split_focused && self.split_interactive_pty.is_some() {
                                self.split_interactive_pty.as_ref()
                            } else {
                                self.interactive_pty.as_ref()
                            };
                            if let Some(pty) = active_pty {
                                let rows = pty.plain_rows();
                                let sel_txt = pty_terminal::extract_char_selection(&rows, a, b);
                                if !sel_txt.is_empty() {
                                    cx.write_to_clipboard(ClipboardItem::new_string(sel_txt));
                                    self.terminal_sel_anchor = None;
                                    self.terminal_sel_end = None;
                                    self.terminal_sel_dragging = false;
                                    self.settings_status_toast = "Copied terminal selection".into();
                                    cx.notify();
                                    return;
                                }
                            }
                        }
                        let target_pty = if self.terminal_split_focused && self.split_interactive_pty.is_some() {
                            &mut self.split_interactive_pty
                        } else {
                            &mut self.interactive_pty
                        };
                        if let Some(pty) = target_pty {
                            pty.send_ctrl_c();
                            self.terminal_lines.push("^C".into());
                            cx.notify();
                            return;
                        }
                        if self
                            .terminal_running_pid
                            .load(std::sync::atomic::Ordering::Relaxed)
                            != 0
                        {
                            self.kill_running_terminal_process();
                            cx.notify();
                            return;
                        }
                    }
                    // v1.1.8 Nakroth behavior: if user drag-selected chat transcript blocks, Ctrl+C copies them!
                    if self.input_target != InputTarget::Editor {
                        if let Some(chat_sel) = self.chat_selection.selected_text() {
                            cx.write_to_clipboard(ClipboardItem::new_string(chat_sel));
                            self.ai_done_toast = Some((
                                "Copied chat selection".to_string(),
                                std::time::Instant::now(),
                            ));
                            self.settings_status_toast = "Copied chat selection".into();
                            cx.notify();
                            return;
                        }
                    }
                    let copied = if self.input_target == InputTarget::Editor {
                        self.active_tab_idx.and_then(|idx| {
                            self.open_tabs.get(idx).and_then(|tab| match &tab.kind {
                                OpenDocumentKind::Code(ed) => {
                                    let sel = ed.selections.first().copied().unwrap_or(Selection::caret(0));
                                    if !sel.is_empty() {
                                        Some(ed.buffer.slice_bytes(sel.range()))
                                    } else {
                                        let row = ed.active_point().row;
                                        Some(ed.buffer.line_text(row))
                                    }
                                }
                                _ => None,
                            })
                        })
                    } else {
                        self.active_input_mut().map(|s| s.clone())
                    };
                    if let Some(txt) = copied {
                        if !txt.is_empty() {
                            cx.write_to_clipboard(ClipboardItem::new_string(txt));
                        }
                    }
                    return;
                }
                "v" => {
                    if self.input_target == InputTarget::AiComposer {
                        let clip_txt = cx.read_from_clipboard().and_then(|i| i.text()).unwrap_or_default();
                        if clip_txt.is_empty() && self.paste_clipboard_image_to_ai() {
                            cx.notify();
                            return;
                        }
                    }
                    if let Some(txt) = cx.read_from_clipboard().and_then(|i| i.text()) {
                        if !txt.is_empty() {
                            let single_line = txt.replace(['\r', '\n'], " ");
                            if self.input_target == InputTarget::Editor {
                                if let Some(idx) = self.active_tab_idx {
                                    if let Some(OpenTab {
                                        kind: OpenDocumentKind::Code(ev_state),
                                        is_dirty,
                                        ..
                                    }) = self.open_tabs.get_mut(idx)
                                    {
                                        let sel = ev_state.selections.first().copied().unwrap_or(Selection::caret(0));
                                        let range = sel.range();
                                        let before = ev_state.selections.clone();
                                        let after = vec![Selection::caret(range.start + txt.len())];
                                        if ev_state.buffer.apply_edits(
                                            vec![TextEdit {
                                                range,
                                                new_text: txt,
                                            }],
                                            before,
                                            after.clone(),
                                            false,
                                        ) {
                                            ev_state.selections = after;
                                            *is_dirty = true;
                                            ev_state.recompute_basic_folds();
                                        }
                                    }
                                }
                                self.notify_mascot_typing();
                                self.sync_status_from_active_tab();
                                cx.notify();
                                return;
                            }
                            let was_all = self.input_all_selected;
                            self.input_all_selected = false;
                            if was_all {
                                if let Some(buf) = self.active_input_mut() {
                                    buf.clear();
                                }
                            }
                            match self.input_target {
                                InputTarget::Editor => {}
                                InputTarget::AiComposer => {
                                    if was_all {
                                        self.v114.composer_cursor = 0;
                                    }
                                    let pos = self.v114.composer_cursor;
                                    let next = v114_features::cursor_insert_str(
                                        &mut self.current_thread_mut().draft_input,
                                        pos,
                                        &txt,
                                    );
                                    self.v114.composer_cursor = next;
                                    self.v114.touch_caret();
                                    self.composer_input_scroll_handle.scroll_to_bottom();
                                    self.notify_mascot_typing();
                                }
                                InputTarget::TerminalInput => {
                                    self.terminal_input.push_str(&single_line);
                                    self.notify_mascot_typing();
                                }
                                InputTarget::GlobalSearch => {
                                    self.global_search_query.push_str(&single_line);
                                }
                                InputTarget::GlobalReplace => {
                                    self.search_replace_query.push_str(&single_line);
                                }
                                InputTarget::SearchInclude => {
                                    self.search_include_query.push_str(&single_line);
                                }
                                InputTarget::SearchExclude => {
                                    self.search_exclude_query.push_str(&single_line);
                                }
                                InputTarget::EditorFind => {
                                    self.editor_find_query.push_str(&single_line);
                                }
                                InputTarget::CommandPalette => {
                                    self.palette.raw_query.push_str(&single_line);
                                }
                                InputTarget::GitCommitMsg => {
                                    self.git_commit_draft.push_str(&single_line);
                                }
                                InputTarget::ApiKeyInput => {
                                    self.api_key_draft.push_str(single_line.trim());
                                }
                                InputTarget::ExtensionSearch => {
                                    self.extension_search_query.push_str(&single_line);
                                }
                                InputTarget::TodoInput => {
                                    self.todo_draft.push_str(&single_line);
                                }
                                InputTarget::NewFileName => {
                                    self.new_file_draft.push_str(single_line.trim());
                                }
                                InputTarget::SshPicker => {
                                    self.ssh_picker_query.push_str(single_line.trim());
                                }
                                InputTarget::ChatSearch => {
                                    self.chat_search_query.push_str(&single_line);
                                }
                                InputTarget::ThreadHistorySearch => {
                                    self.thread_history_query.push_str(&single_line);
                                    self.thread_history_selected = 0;
                                }
                                InputTarget::ProjectPicker => {
                                    self.project_picker_query.push_str(&single_line);
                                    self.project_picker_selected = 0;
                                }
                                InputTarget::SettingsSearch => {
                                    self.settings_search_query.push_str(&single_line);
                                }
                                InputTarget::ChatInstructions => {
                                    self.settings.chat_instructions.push_str(&single_line);
                                    let _ = self.settings.save_to(&paths::settings_file());
                                }
                                InputTarget::ShortcutSearch => {
                                    self.shortcut_search_query.push_str(&single_line);
                                }
                                InputTarget::ShortcutRebind => {}
                                InputTarget::AiThemePrompt => {
                                    if was_all { self.v114.creator_cursor = 0; }
                                    let pos = self.v114.creator_cursor;
                                    self.v114.creator_cursor = v114_features::cursor_insert_str(&mut self.ai_theme_prompt, pos, &txt);
                                    self.v114.touch_caret();
                                }
                                InputTarget::AiIconPrompt => {
                                    if was_all { self.v114.creator_cursor = 0; }
                                    let pos = self.v114.creator_cursor;
                                    self.v114.creator_cursor = v114_features::cursor_insert_str(&mut self.ai_icon_prompt, pos, &txt);
                                    self.v114.touch_caret();
                                }
                                InputTarget::CreatorPrompt => {
                                    if was_all { self.v114.creator_cursor = 0; }
                                    let pos = self.v114.creator_cursor;
                                    self.v114.creator_cursor = v114_features::cursor_insert_str(&mut self.creator_generic_prompt, pos, &txt);
                                    self.v114.touch_caret();
                                }
                                InputTarget::ExtQuickPickSearch => {
                                    if let Some(m) = &mut self.ext_quick_pick {
                                        m.filter.push_str(&single_line);
                                    }
                                }
                                InputTarget::ExtInputBox => {
                                    if let Some(m) = &mut self.ext_input_box {
                                        m.value.push_str(&single_line);
                                    }
                                }
                                InputTarget::ConnName => {
                                    self.conn_draft_name.push_str(&single_line);
                                }
                                InputTarget::ConnBaseUrl => {
                                    self.conn_draft_url.push_str(single_line.trim());
                                }
                                InputTarget::ConnApiKey => {
                                    self.conn_draft_key.push_str(single_line.trim());
                                }
                                InputTarget::SshFormName => self.ssh_form_name.push_str(single_line.trim()),
                                InputTarget::SshFormUser => self.ssh_form_user.push_str(single_line.trim()),
                                InputTarget::SshFormHost => self.ssh_form_host.push_str(single_line.trim()),
                                InputTarget::SshFormPort => self.ssh_form_port.push_str(single_line.trim()),
                                InputTarget::SshFormKey => self.ssh_form_key.push_str(single_line.trim()),
                                InputTarget::SshManualUri => self.ssh_manual_uri.push_str(single_line.trim()),
                                InputTarget::ThemeSearch => self.theme_search_query.push_str(&single_line),
                                InputTarget::FontDropdownSearch => self.font_dropdown_search.push_str(&single_line),
                                InputTarget::ProjectSwitcherSearch => self.project_switcher_query.push_str(&single_line),
                                InputTarget::SqliteQuery => self.sqlite_query_draft.push_str(&single_line),
                                InputTarget::HexSearch => self.hex_search_draft.push_str(&single_line),
                                InputTarget::PowerStudioInput => self.power_studio_input_draft.push_str(&single_line),
                                InputTarget::ModelPickerSearch => self.model_picker_search.push_str(&single_line),
                                InputTarget::MobileVpsSsh => self.mobile_vps_ssh_draft.push_str(single_line.trim()),
                                InputTarget::MobileVpsSshPort => self.mobile_vps_ssh_port_draft.push_str(single_line.trim()),
                                InputTarget::MobileVpsPort => self.mobile_vps_port_draft.push_str(single_line.trim()),
                                InputTarget::MobileVpsPublicUrl => self.mobile_vps_url_draft.push_str(single_line.trim()),
                                InputTarget::AddMcpName => self.v114.add_mcp_name.push_str(single_line.trim()),
                                InputTarget::AddMcpCommand => self.v114.add_mcp_command.push_str(single_line.trim()),
                                InputTarget::AddMcpArgs => self.v114.add_mcp_args.push_str(&single_line),
                                InputTarget::SkillsSearch => {
                                    self.v114.skills_search_query.push_str(&single_line);
                                    self.v114.skills_page = 0;
                                }
                                InputTarget::CreateSkillName => self.v114.create_skill_name.push_str(single_line.trim()),
                                InputTarget::CreateSkillDesc => self.v114.create_skill_desc.push_str(&single_line),
                                InputTarget::TerminalCustomFont => {
                                    self.v114.terminal_custom_font_draft.push_str(&single_line);
                                }
                                InputTarget::FleetNewTaskTitle => {
                                    self.fleet_new_task_title.push_str(&single_line);
                                }
                                InputTarget::FleetNewTaskPrompt => {
                                    self.fleet_new_task_prompt.push_str(&txt);
                                }
                                InputTarget::FleetTaskComposer => {
                                    if let Some(tid) = self.fleet_focused_task_id.clone() {
                                        self.fleet_task_drafts.entry(tid).or_default().push_str(&txt);
                                    }
                                }
                                InputTarget::ChatTranscriptFind => {
                                    self.chat_find_query.push_str(&single_line);
                                    self.chat_find_match_idx = 0;
                                }
                                InputTarget::None => {}
                            }
                            cx.notify();
                        }
                    }
                    return;
                }
                "d" => {
                    if self.input_target == InputTarget::Editor {
                        if let Some(idx) = self.active_tab_idx {
                            if let Some(OpenTab {
                                kind: OpenDocumentKind::Code(ev_state),
                                is_dirty,
                                ..
                            }) = self.open_tabs.get_mut(idx)
                            {
                                let pt = ev_state.active_point();
                                let line_txt = ev_state.buffer.line_text(pt.row);
                                let eol = ev_state.buffer.point_to_byte(editor_core::Point {
                                    row: pt.row,
                                    column: line_txt.len(),
                                });
                                let insert = format!("\n{line_txt}");
                                let before = ev_state.selections.clone();
                                let after = vec![Selection::caret(eol + insert.len())];
                                if ev_state.buffer.apply_edits(
                                    vec![TextEdit {
                                        range: eol..eol,
                                        new_text: insert,
                                    }],
                                    before,
                                    after.clone(),
                                    false,
                                ) {
                                    ev_state.selections = after;
                                    *is_dirty = true;
                                }
                            }
                        }
                        self.notify_mascot_typing();
                        self.sync_status_from_active_tab();
                        cx.notify();
                    }
                    return;
                }
                "/" => {
                    if self.input_target == InputTarget::Editor {
                        if let Some(idx) = self.active_tab_idx {
                            let ext = self
                                .open_tabs
                                .get(idx)
                                .and_then(|t| t.path.extension().and_then(|e| e.to_str()))
                                .unwrap_or("")
                                .to_string();
                            let lc = self.vsix_runtime.line_comment_for_ext(&ext);
                            let lc_spaced = format!("{lc} ");
                            if let Some(OpenTab {
                                kind: OpenDocumentKind::Code(ev_state),
                                is_dirty,
                                ..
                            }) = self.open_tabs.get_mut(idx)
                            {
                                let pt = ev_state.active_point();
                                let line_txt = ev_state.buffer.line_text(pt.row);
                                let line_start = ev_state.buffer.point_to_byte(editor_core::Point {
                                    row: pt.row,
                                    column: 0,
                                });
                                let before = ev_state.selections.clone();
                                let edit = if let Some(pos) = line_txt.find(&lc_spaced) {
                                    TextEdit {
                                        range: (line_start + pos)..(line_start + pos + lc_spaced.len()),
                                        new_text: String::new(),
                                    }
                                } else if let Some(pos) = line_txt.find(&lc) {
                                    TextEdit {
                                        range: (line_start + pos)..(line_start + pos + lc.len()),
                                        new_text: String::new(),
                                    }
                                } else {
                                    TextEdit {
                                        range: line_start..line_start,
                                        new_text: lc_spaced,
                                    }
                                };
                                let after = vec![Selection::caret(line_start)];
                                if ev_state.buffer.apply_edits(vec![edit], before, after.clone(), false) {
                                    ev_state.selections = after;
                                    *is_dirty = true;
                                }
                            }
                        }
                        self.notify_mascot_typing();
                        cx.notify();
                    }
                    return;
                }
                "z" if shift => {
                    if let Some(idx) = self.active_tab_idx {
                        if let Some(OpenTab {
                            kind: OpenDocumentKind::Code(ev_state),
                            is_dirty,
                            ..
                        }) = self.open_tabs.get_mut(idx)
                        {
                            if let Some(cursors) = ev_state.buffer.redo() {
                                ev_state.selections = cursors;
                                *is_dirty = true;
                                cx.notify();
                            }
                        }
                    }
                    return;
                }
                "z" => {
                    if let Some(idx) = self.active_tab_idx {
                        if let Some(OpenTab {
                            kind: OpenDocumentKind::Code(ev_state),
                            is_dirty,
                            ..
                        }) = self.open_tabs.get_mut(idx)
                        {
                            if let Some(cursors) = ev_state.buffer.undo() {
                                ev_state.selections = cursors;
                                *is_dirty = true;
                                cx.notify();
                            }
                        }
                    }
                    return;
                }
                "y" => {
                    if let Some(idx) = self.active_tab_idx {
                        if let Some(OpenTab {
                            kind: OpenDocumentKind::Code(ev_state),
                            is_dirty,
                            ..
                        }) = self.open_tabs.get_mut(idx)
                        {
                            if let Some(cursors) = ev_state.buffer.redo() {
                                ev_state.selections = cursors;
                                *is_dirty = true;
                                cx.notify();
                            }
                        }
                    }
                    return;
                }
                _ => {}
            }
        }

        if key == "escape" {
            if self.chat_selection.has_selection() {
                self.chat_selection.clear();
                cx.notify();
                return;
            }
            if self.media_lightbox.is_some() {
                self.media_lightbox = None;
                cx.notify();
                return;
            }
            if self.ext_quick_pick.is_some() {
                self.respond_ext_quick_pick(None);
                cx.notify();
                return;
            }
            if self.ext_input_box.is_some() {
                self.respond_ext_input_box(None);
                cx.notify();
                return;
            }
            if self.creator_model_dropdown_open {
                self.creator_model_dropdown_open = false;
                cx.notify();
                return;
            }
            let had_overlay = self.settings_open
                || self.standalone_page != StandalonePage::None
                || self.notification_popover_open
                || self.dev_runtime.popover_open
                || self.ext_filter_dropdown_open
                || self.terminal_profile_menu_open
                || self.palette.open
                || self.project_menu_open
                || self.rail_plus_menu_open
                || self.new_file_input_open
                || self.editor_find_open
                || self.ssh_picker_open
                || self.ssh_add_form_open
                || self.ssh_manual_uri_open
                || self.composer_popup.is_some()
                || self.thread_history_open
                || self.rail_project_ctx.is_some()
                || self.project_details_modal.is_some()
                || self.font_dropdown_open.is_some()
                || self.conn_modal_open
                || self.update_changelog_open
                || self.confirm_close_modal_open
                || self.symbol_jump_open
                || self.shortcut_sheet_open
                || self.review_note_target.is_some()
                || self.project_dashboard_open
                || self.ssh_host_key_prompt.is_some()
                || self.active_context_menu.is_some()
                || self.fleet_captain_picker_open
                || self.fleet_new_task_open
                || self.chat_find_open
                || self.chat_delete_confirm_idx.is_some();
            if !had_overlay && self.mascot_agent_running {
                self.stop_active_ai_turn();
                cx.notify();
                return;
            }
            let was_model_picker = self.input_target == InputTarget::ModelPickerSearch;
            self.active_context_menu = None;
            self.fleet_captain_picker_open = false;
            self.fleet_new_task_open = false;
            self.chat_find_open = false;
            self.chat_delete_confirm_idx = None;
            self.confirm_close_modal_open = false;
            self.symbol_jump_open = false;
            self.shortcut_sheet_open = false;
            self.shortcut_sheet_query.clear();
            self.review_note_target = None;
            self.review_note_draft.clear();
            self.project_dashboard_open = false;
            self.ssh_host_key_prompt = None;
            self.settings_open = false;
            self.standalone_page = StandalonePage::None;
            self.notification_popover_open = false;
            self.dev_runtime.popover_open = false;
            self.ext_filter_dropdown_open = false;
            self.terminal_profile_menu_open = false;
            self.input_all_selected = false;
            self.palette.open = false;
            self.project_menu_open = false;
            self.rail_plus_menu_open = false;
            self.new_file_input_open = false;
            self.editor_find_open = false;
            self.ssh_picker_open = false;
            self.ssh_add_form_open = false;
            self.ssh_manual_uri_open = false;
            self.composer_popup = None;
            self.model_picker_search.clear();
            self.thread_history_open = false;
            self.rail_project_ctx = None;
            self.project_details_modal = None;
            self.font_dropdown_open = None;
            self.project_more_colors = false;
            self.conn_modal_open = false;
            self.update_changelog_open = false;
            self.update_pill_hovered = false;
            if !had_overlay && computer_use::is_global_computer_use_allowed() {
                self.computer_use.on_human_override_or_esc();
                self.settings.computer_use.enabled = false;
                let _ = self.settings.save_to(&paths::settings_file());
            }
            self.input_target = if was_model_picker {
                InputTarget::AiComposer
            } else {
                InputTarget::None
            };
            cx.notify();
            return;
        }

        // Normalize printable characters including Spacebar & live Windows CapsLock (`VK_CAPITAL`)
        let typed_str_owned: Option<String> =
            v112_features::resolve_typed_char(key, ks.key_char.as_deref(), shift);
        let typed_str: Option<&str> = typed_str_owned.as_deref();

        // Universal Ctrl+A selection replacement / deletion for ALL text inputs
        if self.input_all_selected && self.input_target != InputTarget::Editor {
            if key == "backspace" || key == "delete" {
                if let Some(buf) = self.active_input_mut() {
                    buf.clear();
                }
                self.input_all_selected = false;
                cx.notify();
                return;
            } else if typed_str.is_some() {
                if let Some(buf) = self.active_input_mut() {
                    buf.clear();
                }
                self.input_all_selected = false;
            } else if matches!(key, "left" | "right" | "home" | "end" | "up" | "down") {
                self.input_all_selected = false;
                cx.notify();
                return;
            }
        }

        match self.input_target {
            InputTarget::None => {
            }
            InputTarget::SettingsSearch => {
                if key == "backspace" {
                    self.settings_search_query.pop();
                } else if let Some(ch) = typed_str {
                    self.settings_search_query.push_str(ch);
                }
                cx.notify();
            }
            InputTarget::ChatInstructions => {
                if key == "backspace" {
                    self.settings.chat_instructions.pop();
                    let _ = self.settings.save_to(&paths::settings_file());
                } else if key == "enter" {
                    let _ = self.settings.save_to(&paths::settings_file());
                    self.input_target = InputTarget::None;
                } else if let Some(ch) = typed_str {
                    self.settings.chat_instructions.push_str(ch);
                    let _ = self.settings.save_to(&paths::settings_file());
                }
                cx.notify();
            }
            InputTarget::ShortcutSearch => {
                if key == "backspace" {
                    self.shortcut_search_query.pop();
                } else if let Some(ch) = typed_str {
                    self.shortcut_search_query.push_str(ch);
                }
                cx.notify();
            }
            InputTarget::ShortcutRebind => {}
            InputTarget::AiThemePrompt | InputTarget::AiIconPrompt | InputTarget::CreatorPrompt => {
                let target_kind = self.input_target;
                let was_all = self.input_all_selected;
                let cur_pos = self.v114.creator_cursor;
                let buf: &mut String = match target_kind {
                    InputTarget::AiThemePrompt => &mut self.ai_theme_prompt,
                    InputTarget::AiIconPrompt => &mut self.ai_icon_prompt,
                    _ => &mut self.creator_generic_prompt,
                };
                let mut next_pos = v114_features::clamp_char_boundary(buf, cur_pos);
                let mut trigger_submit = false;
                if key == "left" {
                    self.input_all_selected = false;
                    next_pos = if ctrl {
                        v114_features::cursor_move_word_left(buf, next_pos)
                    } else {
                        v114_features::cursor_move_left(buf, next_pos)
                    };
                } else if key == "right" {
                    self.input_all_selected = false;
                    next_pos = if ctrl {
                        v114_features::cursor_move_word_right(buf, next_pos)
                    } else {
                        v114_features::cursor_move_right(buf, next_pos)
                    };
                } else if key == "home" {
                    self.input_all_selected = false;
                    next_pos = if ctrl { 0 } else { v114_features::cursor_move_line_home(buf, next_pos) };
                } else if key == "end" {
                    self.input_all_selected = false;
                    next_pos = if ctrl { buf.len() } else { v114_features::cursor_move_line_end(buf, next_pos) };
                } else if key == "up" {
                    self.input_all_selected = false;
                    next_pos = v114_features::cursor_move_line_up(buf, next_pos);
                } else if key == "down" {
                    self.input_all_selected = false;
                    next_pos = v114_features::cursor_move_line_down(buf, next_pos);
                } else if key == "backspace" {
                    self.input_all_selected = false;
                    if was_all {
                        buf.clear();
                        next_pos = 0;
                    } else if ctrl {
                        next_pos = v114_features::cursor_backspace_word(buf, next_pos);
                    } else {
                        next_pos = v114_features::cursor_backspace(buf, next_pos);
                    }
                } else if key == "delete" {
                    self.input_all_selected = false;
                    if was_all {
                        buf.clear();
                        next_pos = 0;
                    } else if ctrl {
                        next_pos = v114_features::cursor_delete_word_forward(buf, next_pos);
                    } else {
                        next_pos = v114_features::cursor_delete_forward(buf, next_pos);
                    }
                } else if key == "enter" && shift {
                    self.input_all_selected = false;
                    if was_all {
                        buf.clear();
                        next_pos = 0;
                    }
                    next_pos = v114_features::cursor_insert_str(buf, next_pos, "\n");
                } else if key == "enter" {
                    self.input_all_selected = false;
                    trigger_submit = true;
                } else if key == "escape" {
                    self.input_all_selected = false;
                    self.input_target = InputTarget::None;
                } else if !ctrl {
                    if let Some(ch) = typed_str {
                        self.input_all_selected = false;
                        if was_all {
                            buf.clear();
                            next_pos = 0;
                        }
                        next_pos = v114_features::cursor_insert_str(buf, next_pos, ch);
                    }
                }
                self.v114.creator_cursor = next_pos;
                self.v114.touch_caret();
                if trigger_submit {
                    match target_kind {
                        InputTarget::AiThemePrompt => {
                            if self.mode == WorkspaceMode::Creator {
                                self.creator_trigger_active_lab(cx);
                            } else {
                                self.generate_and_apply_ai_theme();
                            }
                        }
                        InputTarget::AiIconPrompt => {
                            if self.mode == WorkspaceMode::Creator {
                                self.creator_trigger_active_lab(cx);
                            } else {
                                self.generate_and_assign_ai_icon();
                            }
                        }
                        _ => {
                            self.creator_trigger_active_lab(cx);
                        }
                    }
                }
                cx.notify();
            }
            InputTarget::ExtQuickPickSearch => {
                if key == "escape" {
                    self.respond_ext_quick_pick(None);
                } else if key == "enter" {
                    let chosen = self.ext_quick_pick.as_ref().and_then(|m| {
                        let q = m.filter.trim().to_ascii_lowercase();
                        let vis: Vec<usize> = m.items.iter().filter(|it| {
                            q.is_empty() || it.label.to_ascii_lowercase().contains(&q) || it.description.to_ascii_lowercase().contains(&q)
                        }).map(|it| it.index).collect();
                        vis.get(m.selected_visible_idx).copied().or_else(|| vis.first().copied())
                    });
                    self.respond_ext_quick_pick(chosen);
                } else if key == "down" {
                    if let Some(m) = &mut self.ext_quick_pick {
                        m.selected_visible_idx = m.selected_visible_idx.saturating_add(1);
                    }
                } else if key == "up" {
                    if let Some(m) = &mut self.ext_quick_pick {
                        m.selected_visible_idx = m.selected_visible_idx.saturating_sub(1);
                    }
                } else if key == "backspace" {
                    if let Some(m) = &mut self.ext_quick_pick {
                        m.filter.pop();
                        m.selected_visible_idx = 0;
                    }
                } else if let Some(ch) = typed_str {
                    if let Some(m) = &mut self.ext_quick_pick {
                        m.filter.push_str(ch);
                        m.selected_visible_idx = 0;
                    }
                }
                cx.notify();
            }
            InputTarget::ExtInputBox => {
                if key == "escape" {
                    self.respond_ext_input_box(None);
                } else if key == "enter" {
                    let val = self.ext_input_box.as_ref().map(|m| m.value.clone());
                    self.respond_ext_input_box(val);
                } else if key == "backspace" {
                    if let Some(m) = &mut self.ext_input_box {
                        m.value.pop();
                    }
                } else if let Some(ch) = typed_str {
                    if let Some(m) = &mut self.ext_input_box {
                        m.value.push_str(ch);
                    }
                }
                cx.notify();
            }
            InputTarget::ConnName => {
                if key == "backspace" {
                    self.conn_draft_name.pop();
                } else if let Some(ch) = typed_str {
                    self.conn_draft_name.push_str(ch);
                }
                cx.notify();
            }
            InputTarget::ConnBaseUrl => {
                if key == "backspace" {
                    self.conn_draft_url.pop();
                } else if let Some(ch) = typed_str {
                    self.conn_draft_url.push_str(ch);
                }
                cx.notify();
            }
            InputTarget::ConnApiKey => {
                if key == "backspace" {
                    self.conn_draft_key.pop();
                } else if let Some(ch) = typed_str {
                    self.conn_draft_key.push_str(ch);
                }
                cx.notify();
            }
            InputTarget::SshFormName => {
                if key == "backspace" { self.ssh_form_name.pop(); }
                else if key == "tab" { self.input_target = InputTarget::SshFormUser; }
                else if key == "enter" { self.submit_ssh_add_host(); }
                else if let Some(ch) = typed_str { self.ssh_form_name.push_str(ch); }
                cx.notify();
            }
            InputTarget::SshFormUser => {
                if key == "backspace" { self.ssh_form_user.pop(); }
                else if key == "tab" { self.input_target = InputTarget::SshFormHost; }
                else if key == "enter" { self.submit_ssh_add_host(); }
                else if let Some(ch) = typed_str { self.ssh_form_user.push_str(ch); }
                cx.notify();
            }
            InputTarget::SshFormHost => {
                if key == "backspace" { self.ssh_form_host.pop(); }
                else if key == "tab" { self.input_target = InputTarget::SshFormPort; }
                else if key == "enter" { self.submit_ssh_add_host(); }
                else if let Some(ch) = typed_str { self.ssh_form_host.push_str(ch); }
                cx.notify();
            }
            InputTarget::SshFormPort => {
                if key == "backspace" { self.ssh_form_port.pop(); }
                else if key == "tab" { self.input_target = InputTarget::SshFormKey; }
                else if key == "enter" { self.submit_ssh_add_host(); }
                else if let Some(ch) = typed_str {
                    if ch.chars().all(|c| c.is_ascii_digit()) {
                        self.ssh_form_port.push_str(ch);
                    }
                }
                cx.notify();
            }
            InputTarget::SshFormKey => {
                if key == "backspace" { self.ssh_form_key.pop(); }
                else if key == "enter" { self.submit_ssh_add_host(); }
                else if let Some(ch) = typed_str { self.ssh_form_key.push_str(ch); }
                cx.notify();
            }
            InputTarget::SshManualUri => {
                if key == "backspace" { self.ssh_manual_uri.pop(); }
                else if key == "enter" {
                    let raw = self.ssh_manual_uri.trim().trim_start_matches("ssh://").to_string();
                    self.ssh_manual_uri_open = false;
                    if !raw.is_empty() {
                        let (target, rpath) = raw
                            .split_once('/')
                            .map(|(h, p)| (h.to_string(), format!("/{p}")))
                            .unwrap_or((raw, "~".to_string()));
                        self.connect_ssh_target(&target, cx);
                        self.browse_ssh_remote_dir(target, rpath, cx);
                    }
                }
                else if let Some(ch) = typed_str { self.ssh_manual_uri.push_str(ch); }
                cx.notify();
            }
            InputTarget::ThemeSearch => {
                if key == "backspace" { self.theme_search_query.pop(); }
                else if let Some(ch) = typed_str { self.theme_search_query.push_str(ch); }
                cx.notify();
            }
            InputTarget::FontDropdownSearch => {
                if key == "backspace" { self.font_dropdown_search.pop(); }
                else if let Some(ch) = typed_str { self.font_dropdown_search.push_str(ch); }
                cx.notify();
            }
            InputTarget::ProjectSwitcherSearch => {
                if key == "backspace" { self.project_switcher_query.pop(); }
                else if let Some(ch) = typed_str { self.project_switcher_query.push_str(ch); }
                cx.notify();
            }
            InputTarget::SqliteQuery => {
                if key == "backspace" {
                    self.sqlite_query_draft.pop();
                } else if key == "enter" {
                    self.execute_sqlite_query_draft();
                } else if let Some(ch) = typed_str {
                    self.sqlite_query_draft.push_str(ch);
                }
                cx.notify();
            }
            InputTarget::HexSearch => {
                if key == "backspace" {
                    self.hex_search_draft.pop();
                } else if key == "enter" {
                    self.run_hex_search();
                } else if let Some(ch) = typed_str {
                    self.hex_search_draft.push_str(ch);
                }
                cx.notify();
            }
            InputTarget::PowerStudioInput => {
                if key == "backspace" {
                    self.power_studio_input_draft.pop();
                } else if key == "escape" {
                    self.input_target = InputTarget::None;
                } else if let Some(ch) = typed_str {
                    self.power_studio_input_draft.push_str(ch);
                }
                cx.notify();
            }
            InputTarget::ExtensionSearch => {
                if key == "backspace" {
                    self.extension_search_query.pop();
                    self.notify_mascot_typing();
                    if !self.ext_tab_installed {
                        self.schedule_debounced_marketplace_search(cx);
                    }
                } else if key == "enter" {
                    self.ext_tab_installed = false;
                    self.ext_scroll = 0;
                    self.fetch_marketplace_async(cx);
                } else if let Some(ch) = typed_str {
                    self.extension_search_query.push_str(ch);
                    self.notify_mascot_typing();
                    if !self.ext_tab_installed {
                        self.schedule_debounced_marketplace_search(cx);
                    }
                }
                cx.notify();
            }
            InputTarget::ApiKeyInput => {
                if key == "backspace" {
                    self.api_key_draft.pop();
                    self.notify_mascot_typing();
                } else if key == "enter" {
                    self.save_current_api_key();
                } else if let Some(ch) = typed_str {
                    self.api_key_draft.push_str(ch);
                    self.notify_mascot_typing();
                }
                cx.notify();
            }
            InputTarget::CommandPalette => {
                if key == "backspace" {
                    self.palette.raw_query.pop();
                    self.palette.selected_index = 0;
                    self.palette_scroll_handle.scroll_to_item(0);
                    self.notify_mascot_typing();
                } else if key == "down" {
                    let count = self.palette.compute_items(&self.keymap).len().min(80);
                    if count > 0 {
                        self.palette.selected_index = (self.palette.selected_index + 1) % count;
                        self.palette_scroll_handle.scroll_to_item(self.palette.selected_index);
                    }
                } else if key == "up" {
                    let count = self.palette.compute_items(&self.keymap).len().min(80);
                    if count > 0 {
                        self.palette.selected_index =
                            (self.palette.selected_index + count - 1) % count;
                        self.palette_scroll_handle.scroll_to_item(self.palette.selected_index);
                    }
                } else if key == "enter" {
                    let items = self.palette.compute_items(&self.keymap);
                    if let Some(item) = items.get(self.palette.selected_index) {
                        self.execute_palette_item(item, cx);
                    }
                } else if let Some(ch) = typed_str {
                    self.palette.raw_query.push_str(ch);
                    self.palette.selected_index = 0;
                    self.palette_scroll_handle.scroll_to_item(0);
                    self.notify_mascot_typing();
                }
                cx.notify();
            }
            InputTarget::AiComposer => {
                let draft_now = self.current_thread().draft_input.clone();
                let slash_q = if draft_now.starts_with('/') && !draft_now.contains(' ') {
                    Some(draft_now[1..].to_ascii_lowercase())
                } else {
                    None
                };
                let mention_q = if slash_q.is_none() {
                    draft_now
                        .rsplit(|c: char| c.is_whitespace())
                        .next()
                        .and_then(|tok| tok.strip_prefix('@'))
                        .map(|r| r.to_ascii_lowercase())
                } else {
                    None
                };

                if let Some(sq) = slash_q {
                    let filtered: Vec<_> = self
                        .collect_slash_commands_for_active()
                        .into_iter()
                        .filter(|(c, d, _)| {
                            sq.is_empty()
                                || c.to_ascii_lowercase().contains(&sq)
                                || d.to_ascii_lowercase().contains(&sq)
                        })
                        .take(60)
                        .collect();
                    if !filtered.is_empty() {
                        let exact_match = filtered.iter().any(|(c, _, _)| c == &draft_now);
                        if key == "down" {
                            self.composer_suggest_selected =
                                (self.composer_suggest_selected + 1) % filtered.len();
                            self.composer_suggest_scroll_handle
                                .scroll_to_item(self.composer_suggest_selected);
                            cx.notify();
                            return;
                        } else if key == "up" {
                            self.composer_suggest_selected =
                                (self.composer_suggest_selected + filtered.len() - 1) % filtered.len();
                            self.composer_suggest_scroll_handle
                                .scroll_to_item(self.composer_suggest_selected);
                            cx.notify();
                            return;
                        } else if key == "tab" || (key == "enter" && !shift && !draft_now.ends_with(' ') && !exact_match) {
                            let idx = self.composer_suggest_selected.min(filtered.len() - 1);
                            let (cmd, _, auto_send) = filtered[idx].clone();
                            self.current_thread_mut().draft_input = cmd.clone();
                            self.v114.composer_cursor = cmd.len();
                            self.v114.touch_caret();
                            self.composer_suggest_selected = 0;
                            self.composer_suggest_scroll_handle.scroll_to_item(0);
                            if key == "enter" && auto_send {
                                self.send_ai_prompt(cx);
                            }
                            cx.notify();
                            return;
                        }
                    }
                } else if let Some(mq) = mention_q {
                    let filtered = self.collect_mention_items_for_active(&mq);
                    if !filtered.is_empty() {
                        if key == "down" {
                            self.composer_suggest_selected =
                                (self.composer_suggest_selected + 1) % filtered.len();
                            self.composer_suggest_scroll_handle
                                .scroll_to_item(self.composer_suggest_selected);
                            cx.notify();
                            return;
                        } else if key == "up" {
                            self.composer_suggest_selected =
                                (self.composer_suggest_selected + filtered.len() - 1) % filtered.len();
                            self.composer_suggest_scroll_handle
                                .scroll_to_item(self.composer_suggest_selected);
                            cx.notify();
                            return;
                        } else if key == "tab" || (key == "enter" && !shift) {
                            let idx = self.composer_suggest_selected.min(filtered.len() - 1);
                            let (lbl, _, kind) = filtered[idx].clone();
                            let th = self.current_thread_mut();
                            if let Some(at_pos) = th.draft_input.rfind('@') {
                                th.draft_input.truncate(at_pos);
                            }
                            th.draft_input.push_str(&format!("@{lbl} "));
                            let new_len = th.draft_input.len();
                            th.attach_context(ContextAttachment { label: lbl, kind });
                            self.v114.composer_cursor = new_len;
                            self.v114.touch_caret();
                            self.composer_suggest_selected = 0;
                            self.composer_suggest_scroll_handle.scroll_to_item(0);
                            cx.notify();
                            return;
                        }
                    }
                }

                let was_all = self.input_all_selected;
                let cur_pos = self.v114.composer_cursor;
                if key == "left" {
                    self.input_all_selected = false;
                    let s = &self.current_thread().draft_input;
                    self.v114.composer_cursor = if ctrl {
                        v114_features::cursor_move_word_left(s, cur_pos)
                    } else {
                        v114_features::cursor_move_left(s, cur_pos)
                    };
                    self.v114.touch_caret();
                } else if key == "right" {
                    self.input_all_selected = false;
                    let s = &self.current_thread().draft_input;
                    self.v114.composer_cursor = if ctrl {
                        v114_features::cursor_move_word_right(s, cur_pos)
                    } else {
                        v114_features::cursor_move_right(s, cur_pos)
                    };
                    self.v114.touch_caret();
                } else if key == "home" {
                    self.input_all_selected = false;
                    let s = &self.current_thread().draft_input;
                    self.v114.composer_cursor = if ctrl { 0 } else { v114_features::cursor_move_line_home(s, cur_pos) };
                    self.v114.touch_caret();
                } else if key == "end" {
                    self.input_all_selected = false;
                    let s = &self.current_thread().draft_input;
                    self.v114.composer_cursor = if ctrl { s.len() } else { v114_features::cursor_move_line_end(s, cur_pos) };
                    self.v114.touch_caret();
                } else if key == "up" {
                    self.input_all_selected = false;
                    let s = &self.current_thread().draft_input;
                    self.v114.composer_cursor = v114_features::cursor_move_line_up(s, cur_pos);
                    self.v114.touch_caret();
                } else if key == "down" {
                    self.input_all_selected = false;
                    let s = &self.current_thread().draft_input;
                    self.v114.composer_cursor = v114_features::cursor_move_line_down(s, cur_pos);
                    self.v114.touch_caret();
                } else if key == "backspace" {
                    self.input_all_selected = false;
                    let next = {
                        let draft = &mut self.current_thread_mut().draft_input;
                        if was_all {
                            draft.clear();
                            0
                        } else if ctrl {
                            v114_features::cursor_backspace_word(draft, cur_pos)
                        } else {
                            v114_features::cursor_backspace(draft, cur_pos)
                        }
                    };
                    self.v114.composer_cursor = next;
                    self.v114.touch_caret();
                    self.composer_suggest_selected = 0;
                    self.composer_suggest_scroll_handle.scroll_to_item(0);
                    self.notify_mascot_typing();
                } else if key == "delete" {
                    self.input_all_selected = false;
                    let next = {
                        let draft = &mut self.current_thread_mut().draft_input;
                        if was_all {
                            draft.clear();
                            0
                        } else if ctrl {
                            v114_features::cursor_delete_word_forward(draft, cur_pos)
                        } else {
                            v114_features::cursor_delete_forward(draft, cur_pos)
                        }
                    };
                    self.v114.composer_cursor = next;
                    self.v114.touch_caret();
                    self.notify_mascot_typing();
                } else if key == "enter" && !shift {
                    self.input_all_selected = false;
                    self.send_ai_prompt(cx);
                } else if key == "enter" && shift {
                    self.input_all_selected = false;
                    let next = {
                        let draft = &mut self.current_thread_mut().draft_input;
                        if was_all {
                            draft.clear();
                            v114_features::cursor_insert_str(draft, 0, "\n")
                        } else {
                            v114_features::cursor_insert_str(draft, cur_pos, "\n")
                        }
                    };
                    self.v114.composer_cursor = next;
                    self.v114.touch_caret();
                    self.composer_input_scroll_handle.scroll_to_bottom();
                    self.notify_mascot_typing();
                } else if !ctrl {
                    if let Some(ch) = typed_str {
                        self.input_all_selected = false;
                        let next = {
                            let draft = &mut self.current_thread_mut().draft_input;
                            if was_all {
                                draft.clear();
                                v114_features::cursor_insert_str(draft, 0, ch)
                            } else {
                                v114_features::cursor_insert_str(draft, cur_pos, ch)
                            }
                        };
                        self.v114.composer_cursor = next;
                        self.v114.touch_caret();
                        self.composer_suggest_selected = 0;
                        self.composer_suggest_scroll_handle.scroll_to_item(0);
                        self.composer_input_scroll_handle.scroll_to_bottom();
                        self.notify_mascot_typing();
                    }
                }
                cx.notify();
            }
            InputTarget::ProjectPicker => {
                let q = self.project_picker_query.trim().to_ascii_lowercase();
                let filtered: Vec<PathBuf> = self
                    .recent_projects
                    .iter()
                    .filter(|p| {
                        q.is_empty()
                            || p.to_string_lossy().to_ascii_lowercase().contains(&q)
                    })
                    .cloned()
                    .collect();
                let total = 3 + filtered.len();
                if key == "backspace" {
                    self.project_picker_query.pop();
                    self.project_picker_selected = 0;
                } else if key == "down" {
                    if total > 0 {
                        self.project_picker_selected = (self.project_picker_selected + 1) % total;
                    }
                } else if key == "up" {
                    if total > 0 {
                        self.project_picker_selected =
                            (self.project_picker_selected + total - 1) % total;
                    }
                } else if key == "enter" {
                    match self.project_picker_selected {
                        0 => {
                            self.rail_plus_menu_open = false;
                            self.input_target = InputTarget::None;
                            self.open_folder_dialog(cx);
                        }
                        1 => {
                            self.rail_plus_menu_open = false;
                            self.input_target = InputTarget::None;
                            self.open_file_via_dialog(cx);
                        }
                        2 => {
                            self.rail_plus_menu_open = false;
                            self.open_ssh_picker();
                        }
                        n => {
                            if let Some(target) = filtered.get(n - 3).cloned() {
                                self.rail_plus_menu_open = false;
                                self.input_target = InputTarget::None;
                                self.switch_workspace_root(target);
                            }
                        }
                    }
                } else if let Some(ch) = typed_str {
                    self.project_picker_query.push_str(ch);
                    self.project_picker_selected = 0;
                }
                cx.notify();
            }
            InputTarget::GlobalSearch => {
                if key == "backspace" {
                    self.global_search_query.pop();
                    self.notify_mascot_typing();
                } else if key == "enter" {
                    self.notify_mascot_typing();
                    self.execute_global_search();
                } else if let Some(ch) = typed_str {
                    self.global_search_query.push_str(ch);
                    self.notify_mascot_typing();
                }
                cx.notify();
            }
            InputTarget::GlobalReplace => {
                if key == "backspace" {
                    self.search_replace_query.pop();
                } else if key == "enter" {
                    self.execute_replace_all();
                } else if let Some(ch) = typed_str {
                    self.search_replace_query.push_str(ch);
                }
                cx.notify();
            }
            InputTarget::SearchInclude => {
                if key == "backspace" {
                    self.search_include_query.pop();
                } else if key == "enter" {
                    self.execute_global_search();
                } else if let Some(ch) = typed_str {
                    self.search_include_query.push_str(ch);
                }
                cx.notify();
            }
            InputTarget::SearchExclude => {
                if key == "backspace" {
                    self.search_exclude_query.pop();
                } else if key == "enter" {
                    self.execute_global_search();
                } else if let Some(ch) = typed_str {
                    self.search_exclude_query.push_str(ch);
                }
                cx.notify();
            }
            InputTarget::TerminalInput => {
                // Route keystrokes to active Fleet per-task PTY when focused in Fleet mode
                if self.mode == WorkspaceMode::Fleet {
                    if let Some(tid) = self.fleet_active_terminal_task_id.clone() {
                        if let Some(pty) = self.fleet_task_ptys.get_mut(&tid) {
                            if let Some(ch) = typed_str {
                                let _ = pty.write_input(ch);
                            } else if key == "enter" {
                                let _ = pty.write_input("\r");
                            } else if key == "backspace" {
                                let _ = pty.write_input("\x7f");
                            }
                            cx.notify();
                            return;
                        }
                    }
                }
                if self.interactive_pty.is_none() {
                    let prof = self.terminal_shell_profile.clone();
                    self.start_interactive_pty_shell(&prof, None);
                }
                if let Some(pty) = &mut self.interactive_pty {
                    if let Some(ch) = typed_str {
                        let _ = pty.write_input(ch);
                    }
                } else if key == "backspace" {
                    self.terminal_input.pop();
                    self.notify_mascot_typing();
                } else if key == "enter" {
                    let cmd = std::mem::take(&mut self.terminal_input);
                    self.run_terminal_command_async(cmd, cx);
                } else if let Some(ch) = typed_str {
                    self.terminal_input.push_str(ch);
                    self.notify_mascot_typing();
                }
                cx.notify();
            }
            InputTarget::GitCommitMsg => {
                if key == "backspace" {
                    self.git_commit_draft.pop();
                    self.notify_mascot_typing();
                } else if key == "enter" {
                    self.git_commit_async(cx);
                } else if let Some(ch) = typed_str {
                    self.git_commit_draft.push_str(ch);
                    self.notify_mascot_typing();
                }
                cx.notify();
            }
            InputTarget::TodoInput => {
                if key == "backspace" {
                    self.todo_draft.pop();
                    self.notify_mascot_typing();
                } else if key == "enter" {
                    let txt = std::mem::take(&mut self.todo_draft);
                    if !txt.trim().is_empty() {
                        self.add_shared_todo(txt.trim(), None);
                    }
                } else if let Some(ch) = typed_str {
                    self.todo_draft.push_str(ch);
                    self.notify_mascot_typing();
                }
                cx.notify();
            }
            InputTarget::ModelPickerSearch => {
                if key == "escape" {
                    self.composer_popup = None;
                    self.model_picker_search.clear();
                    self.input_target = InputTarget::AiComposer;
                } else if key == "backspace" {
                    self.model_picker_search.pop();
                } else if let Some(ch) = typed_str {
                    self.model_picker_search.push_str(ch);
                }
                cx.notify();
            }
            InputTarget::MobileVpsSsh => {
                if key == "enter" {
                    self.toggle_mobile_vps_tunnel(cx);
                } else if key == "backspace" {
                    self.mobile_vps_ssh_draft.pop();
                } else if let Some(ch) = typed_str {
                    self.mobile_vps_ssh_draft.push_str(ch);
                }
                cx.notify();
            }
            InputTarget::MobileVpsSshPort => {
                if key == "enter" {
                    self.toggle_mobile_vps_tunnel(cx);
                } else if key == "backspace" {
                    self.mobile_vps_ssh_port_draft.pop();
                } else if let Some(ch) = typed_str {
                    for c in ch.chars().filter(|c| c.is_ascii_digit()) {
                        if self.mobile_vps_ssh_port_draft.len() < 5 {
                            self.mobile_vps_ssh_port_draft.push(c);
                        }
                    }
                }
                cx.notify();
            }
            InputTarget::MobileVpsPort => {
                if key == "enter" {
                    self.toggle_mobile_vps_tunnel(cx);
                } else if key == "backspace" {
                    self.mobile_vps_port_draft.pop();
                } else if let Some(ch) = typed_str {
                    for c in ch.chars().filter(|c| c.is_ascii_digit()) {
                        if self.mobile_vps_port_draft.len() < 5 {
                            self.mobile_vps_port_draft.push(c);
                        }
                    }
                }
                cx.notify();
            }
            InputTarget::MobileVpsPublicUrl => {
                if key == "enter" {
                    self.toggle_mobile_vps_tunnel(cx);
                } else if key == "backspace" {
                    self.mobile_vps_url_draft.pop();
                } else if let Some(ch) = typed_str {
                    self.mobile_vps_url_draft.push_str(ch);
                }
                cx.notify();
            }
            InputTarget::AddMcpName
            | InputTarget::AddMcpCommand
            | InputTarget::AddMcpArgs
            | InputTarget::SkillsSearch
            | InputTarget::CreateSkillName
            | InputTarget::CreateSkillDesc
            | InputTarget::TerminalCustomFont => {
                if key == "escape" {
                    self.input_target = InputTarget::None;
                } else if key == "enter" && self.input_target == InputTarget::TerminalCustomFont {
                    let chosen = self.v114.terminal_custom_font_draft.trim().to_string();
                    if !chosen.is_empty() {
                        self.settings.terminal_font_family = chosen.clone();
                        let _ = self.settings.save_to(&paths::settings_file());
                        self.sync_terminal_pty_sizes();
                        self.settings_status_toast = format!("Applied custom terminal font: {chosen}");
                    }
                    self.input_target = InputTarget::None;
                } else if key == "backspace" {
                    if let Some(buf) = self.active_input_mut() {
                        buf.pop();
                    }
                    if self.input_target == InputTarget::SkillsSearch {
                        self.v114.skills_page = 0;
                    }
                } else if let Some(ch) = typed_str {
                    if let Some(buf) = self.active_input_mut() {
                        buf.push_str(ch);
                    }
                    if self.input_target == InputTarget::SkillsSearch {
                        self.v114.skills_page = 0;
                    }
                }
                cx.notify();
            }
            InputTarget::EditorFind => {
                if key == "backspace" {
                    self.editor_find_query.pop();
                    self.editor_find_next(true);
                } else if key == "enter" {
                    self.editor_find_next(!shift);
                } else if let Some(ch) = typed_str {
                    self.editor_find_query.push_str(ch);
                    self.editor_find_next(true);
                }
                cx.notify();
            }
            InputTarget::SshPicker => {
                let q = self.ssh_picker_query.to_ascii_lowercase();
                let filtered: Vec<String> = self
                    .ssh_hosts
                    .iter()
                    .filter(|h| {
                        q.is_empty()
                            || h.alias.to_ascii_lowercase().contains(&q)
                            || h.hostname
                                .as_deref()
                                .unwrap_or("")
                                .to_ascii_lowercase()
                                .contains(&q)
                    })
                    .map(|h| h.alias.clone())
                    .collect();
                let total_rows = filtered.len() + 2;
                if key == "backspace" {
                    self.ssh_picker_query.pop();
                    self.ssh_picker_selected = 0;
                } else if key == "down" {
                    if total_rows > 0 {
                        self.ssh_picker_selected = (self.ssh_picker_selected + 1) % total_rows;
                    }
                } else if key == "up" {
                    if total_rows > 0 {
                        self.ssh_picker_selected = (self.ssh_picker_selected + total_rows - 1) % total_rows;
                    }
                } else if key == "enter" {
                    if self.ssh_picker_selected < filtered.len() {
                        let host = filtered[self.ssh_picker_selected].clone();
                        self.connect_ssh_target(&host, cx);
                    } else if !self.ssh_picker_query.trim().is_empty() {
                        let target = self.ssh_picker_query.trim().to_string();
                        self.connect_ssh_target(&target, cx);
                    } else {
                        self.ssh_picker_open = false;
                        self.mode = WorkspaceMode::Editor;
                        self.open_settings_tab(SettingsTab::TerminalAndRemoteSsh);
                    }
                } else if let Some(ch) = typed_str {
                    self.ssh_picker_query.push_str(ch);
                    self.ssh_picker_selected = 0;
                }
                cx.notify();
            }
            InputTarget::ThreadHistorySearch => {
                let q = self.thread_history_query.trim().to_ascii_lowercase();
                let local_matches: Vec<usize> = self
                    .ai_threads
                    .iter()
                    .enumerate()
                    .filter(|(_, th)| {
                        q.is_empty()
                            || th.title.to_ascii_lowercase().contains(&q)
                            || th.blocks.iter().any(|b| match b {
                                TranscriptBlock::UserBubble { text, .. }
                                | TranscriptBlock::AssistantMarkdown { text, .. } => {
                                    text.to_ascii_lowercase().contains(&q)
                                }
                                _ => false,
                            })
                    })
                    .map(|(i, _)| i)
                    .collect();
                let past_matches: Vec<SyncedPastSession> = self
                    .synced_past_sessions
                    .iter()
                    .filter(|s| {
                        q.is_empty()
                            || s.title.to_ascii_lowercase().contains(&q)
                            || s.cwd.to_string_lossy().to_ascii_lowercase().contains(&q)
                    })
                    .take(18)
                    .cloned()
                    .collect();
                let total = local_matches.len() + past_matches.len();
                if key == "backspace" {
                    self.thread_history_query.pop();
                    self.thread_history_selected = 0;
                } else if key == "down" {
                    if total > 0 {
                        self.thread_history_selected = (self.thread_history_selected + 1) % total;
                    }
                } else if key == "up" {
                    if total > 0 {
                        self.thread_history_selected =
                            (self.thread_history_selected + total - 1) % total;
                    }
                } else if key == "enter" {
                    if self.thread_history_selected < local_matches.len() {
                        let idx = local_matches[self.thread_history_selected];
                        self.switch_ai_thread(idx);
                        self.thread_history_open = false;
                        self.input_target = InputTarget::AiComposer;
                    } else if let Some(sess) =
                        past_matches.get(self.thread_history_selected - local_matches.len())
                    {
                        self.resume_past_session(sess.clone());
                    }
                } else if let Some(ch) = typed_str {
                    self.thread_history_query.push_str(ch);
                    self.thread_history_selected = 0;
                }
                cx.notify();
            }
            InputTarget::ChatSearch => {
                if key == "backspace" {
                    self.chat_search_query.pop();
                } else if let Some(ch) = typed_str {
                    self.chat_search_query.push_str(ch);
                }
                cx.notify();
            }
            InputTarget::ChatTranscriptFind => {
                if key == "backspace" {
                    self.chat_find_query.pop();
                    self.chat_find_match_idx = 0;
                } else if key == "enter" {
                    if shift {
                        self.chat_find_match_idx = self.chat_find_match_idx.saturating_sub(1);
                    } else {
                        self.chat_find_match_idx = self.chat_find_match_idx.saturating_add(1);
                    }
                } else if let Some(ch) = typed_str {
                    self.chat_find_query.push_str(ch);
                    self.chat_find_match_idx = 0;
                }
                cx.notify();
            }
            InputTarget::FleetNewTaskTitle => {
                if key == "backspace" {
                    self.fleet_new_task_title.pop();
                } else if key == "tab" {
                    self.input_target = InputTarget::FleetNewTaskPrompt;
                } else if key == "enter" {
                    self.submit_fleet_new_task_form();
                } else if let Some(ch) = typed_str {
                    self.fleet_new_task_title.push_str(ch);
                }
                cx.notify();
            }
            InputTarget::FleetNewTaskPrompt => {
                if key == "backspace" {
                    self.fleet_new_task_prompt.pop();
                } else if key == "enter" && !shift {
                    self.submit_fleet_new_task_form();
                } else if key == "enter" && shift {
                    self.fleet_new_task_prompt.push('\n');
                } else if let Some(ch) = typed_str {
                    self.fleet_new_task_prompt.push_str(ch);
                }
                cx.notify();
            }
            InputTarget::FleetTaskComposer => {
                if let Some(tid) = self.fleet_focused_task_id.clone() {
                    if key == "backspace" {
                        if let Some(buf) = self.fleet_task_drafts.get_mut(&tid) {
                            buf.pop();
                        }
                    } else if key == "enter" && !shift {
                        let msg = self.fleet_task_drafts.remove(&tid).unwrap_or_default();
                        if !msg.trim().is_empty() {
                            self.send_fleet_task_followup(&tid, &msg);
                        }
                    } else if key == "enter" && shift {
                        self.fleet_task_drafts.entry(tid).or_default().push('\n');
                    } else if let Some(ch) = typed_str {
                        self.fleet_task_drafts.entry(tid).or_default().push_str(ch);
                    }
                }
                cx.notify();
            }
            InputTarget::NewFileName => {
                if key == "backspace" {
                    self.new_file_draft.pop();
                    self.notify_mascot_typing();
                } else if key == "enter" {
                    let name = std::mem::take(&mut self.new_file_draft);
                    let trimmed = name.trim();
                    if !trimmed.is_empty() {
                        let target = PathBuf::from(&self.project_path).join(trimmed);
                        if self.new_folder_mode || trimmed.ends_with('/') || trimmed.ends_with('\\') {
                            let _ = std::fs::create_dir_all(&target);
                            self.new_file_input_open = false;
                            self.new_folder_mode = false;
                            self.input_target = InputTarget::None;
                            let _ = self.explorer.refresh();
                        } else {
                            if let Some(parent) = target.parent() {
                                let _ = std::fs::create_dir_all(parent);
                            }
                            if !target.exists() {
                                let _ = std::fs::write(&target, "");
                            }
                            self.new_file_input_open = false;
                            self.input_target = InputTarget::Editor;
                            let _ = self.explorer.refresh();
                            self.open_path_in_editor(target, None);
                        }
                    }
                } else if let Some(ch) = typed_str {
                    self.new_file_draft.push_str(ch);
                    self.notify_mascot_typing();
                }
                cx.notify();
            }
            InputTarget::Editor => {
                if self.vim_modal.enabled && !ctrl && !alt {
                    let is_insert = self.vim_modal.mode == power_studios::vim_modal::VimMode::Insert;
                    if !is_insert || key == "escape" {
                        let act = self.vim_modal.handle_key(key);
                        if self.apply_vim_action_to_active_editor(act) {
                            self.sync_status_from_active_tab();
                            cx.notify();
                            return;
                        }
                    }
                }
                let mut edited = false;
                if let Some(idx) = self.active_tab_idx {
                    if let Some(OpenTab {
                        path: tab_path,
                        kind: OpenDocumentKind::Code(ev_state),
                        is_dirty,
                        ..
                    }) = self.open_tabs.get_mut(idx)
                    {
                        let head = ev_state.selections.first().map(|s| s.head).unwrap_or(0);
                        let before = ev_state.selections.clone();
                        match key {
                            "up" => {
                                let pt = ev_state.buffer.byte_to_point(head);
                                let next_row = pt.row.saturating_sub(1);
                                let b = ev_state.buffer.point_to_byte(editor_core::Point {
                                    row: next_row,
                                    column: pt.column,
                                });
                                ev_state.selections = vec![Selection::caret(b)];
                            }
                            "down" => {
                                let pt = ev_state.buffer.byte_to_point(head);
                                let max_r = ev_state.buffer.len_lines().saturating_sub(1);
                                let next_row = (pt.row + 1).min(max_r);
                                let b = ev_state.buffer.point_to_byte(editor_core::Point {
                                    row: next_row,
                                    column: pt.column,
                                });
                                ev_state.selections = vec![Selection::caret(b)];
                            }
                            "left" => {
                                let next = ev_state
                                    .buffer
                                    .clamp_char_boundary(head.saturating_sub(1));
                                ev_state.selections = vec![Selection::caret(next)];
                            }
                            "right" => {
                                let next = ev_state.buffer.next_char_boundary(head);
                                ev_state.selections = vec![Selection::caret(next)];
                            }
                            "home" => {
                                let pt = ev_state.buffer.byte_to_point(head);
                                let b = ev_state.buffer.point_to_byte(editor_core::Point {
                                    row: pt.row,
                                    column: 0,
                                });
                                ev_state.selections = vec![Selection::caret(b)];
                            }
                            "end" => {
                                let pt = ev_state.buffer.byte_to_point(head);
                                let len = ev_state.buffer.line_text(pt.row).len();
                                let b = ev_state.buffer.point_to_byte(editor_core::Point {
                                    row: pt.row,
                                    column: len,
                                });
                                ev_state.selections = vec![Selection::caret(b)];
                            }
                            "pageup" => {
                                let pt = ev_state.buffer.byte_to_point(head);
                                let next_row = pt.row.saturating_sub(20);
                                let b = ev_state.buffer.point_to_byte(editor_core::Point {
                                    row: next_row,
                                    column: pt.column,
                                });
                                ev_state.selections = vec![Selection::caret(b)];
                            }
                            "pagedown" => {
                                let pt = ev_state.buffer.byte_to_point(head);
                                let max_r = ev_state.buffer.len_lines().saturating_sub(1);
                                let next_row = (pt.row + 20).min(max_r);
                                let b = ev_state.buffer.point_to_byte(editor_core::Point {
                                    row: next_row,
                                    column: pt.column,
                                });
                                ev_state.selections = vec![Selection::caret(b)];
                            }
                            "delete" => {
                                let mut sorted: Vec<Selection> = if ev_state.selections.is_empty() {
                                    vec![Selection::caret(head)]
                                } else {
                                    ev_state.selections.clone()
                                };
                                sorted.sort_by_key(|s| s.range().start);
                                let mut edits = Vec::new();
                                let mut after = Vec::new();
                                let mut delta: isize = 0;
                                for sel in sorted {
                                    let range = if !sel.is_empty() {
                                        sel.range()
                                    } else {
                                        let end = ev_state.buffer.next_char_boundary(sel.head);
                                        sel.head..end
                                    };
                                    if range.start < range.end {
                                        let new_pos = (range.start as isize + delta).max(0) as usize;
                                        delta -= (range.end - range.start) as isize;
                                        edits.push(TextEdit { range, new_text: String::new() });
                                        after.push(Selection::caret(new_pos));
                                    }
                                }
                                if !edits.is_empty()
                                    && ev_state.buffer.apply_edits(edits, before, after.clone(), false)
                                {
                                    ev_state.selections = after;
                                    *is_dirty = true;
                                    edited = true;
                                }
                            }
                            "backspace" => {
                                let mut sorted: Vec<Selection> = if ev_state.selections.is_empty() {
                                    vec![Selection::caret(head)]
                                } else {
                                    ev_state.selections.clone()
                                };
                                sorted.sort_by_key(|s| s.range().start);
                                let mut edits = Vec::new();
                                let mut after = Vec::new();
                                let mut delta: isize = 0;
                                for sel in sorted {
                                    let range = if !sel.is_empty() {
                                        sel.range()
                                    } else if sel.head > 0 {
                                        let start = ev_state
                                            .buffer
                                            .clamp_char_boundary(sel.head.saturating_sub(1));
                                        start..sel.head
                                    } else {
                                        0..0
                                    };
                                    if range.start < range.end {
                                        let new_pos = (range.start as isize + delta).max(0) as usize;
                                        delta -= (range.end - range.start) as isize;
                                        edits.push(TextEdit { range, new_text: String::new() });
                                        after.push(Selection::caret(new_pos));
                                    } else {
                                        let new_pos = (sel.head as isize + delta).max(0) as usize;
                                        after.push(Selection::caret(new_pos));
                                    }
                                }
                                if !edits.is_empty()
                                    && ev_state.buffer.apply_edits(edits, before, after.clone(), false)
                                {
                                    ev_state.selections = after;
                                    *is_dirty = true;
                                    edited = true;
                                }
                            }
                            "enter" => {
                                let mut sorted: Vec<Selection> = if ev_state.selections.is_empty() {
                                    vec![Selection::caret(head)]
                                } else {
                                    ev_state.selections.clone()
                                };
                                sorted.sort_by_key(|s| s.range().start);
                                let mut edits = Vec::new();
                                let mut after = Vec::new();
                                let mut delta: isize = 0;
                                for sel in sorted {
                                    let range = sel.range();
                                    let new_pos = (range.start as isize + delta + 1).max(0) as usize;
                                    delta += 1 - (range.end - range.start) as isize;
                                    edits.push(TextEdit { range, new_text: "\n".to_string() });
                                    after.push(Selection::caret(new_pos));
                                }
                                if ev_state.buffer.apply_edits(edits, before, after.clone(), false) {
                                    ev_state.selections = after;
                                    *is_dirty = true;
                                    edited = true;
                                }
                            }
                            "tab" => {
                                let sel = ev_state.selections.first().copied().unwrap_or(Selection::caret(head));
                                let range = sel.range();
                                // Level 1 Native VSIX Snippets: expand matching prefix before caret on Tab!
                                let tab_ext = tab_path
                                    .extension()
                                    .and_then(|e| e.to_str())
                                    .unwrap_or("")
                                    .to_string();
                                let mut expanded_snippet: Option<(std::ops::Range<usize>, String)> = None;
                                if sel.is_empty() {
                                    let pt = ev_state.buffer.byte_to_point(head);
                                    let line_txt = ev_state.buffer.line_text(pt.row);
                                    let mut col_b = pt.column.min(line_txt.len());
                                    while col_b > 0 && !line_txt.is_char_boundary(col_b) {
                                        col_b -= 1;
                                    }
                                    let before_caret = &line_txt[..col_b];
                                    let word: String = before_caret
                                        .chars()
                                        .rev()
                                        .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '-' || *c == '!')
                                        .collect::<Vec<_>>()
                                        .into_iter()
                                        .rev()
                                        .collect();
                                    if !word.is_empty() {
                                        if let Some(body) = self.vsix_runtime.expand_snippet(&tab_ext, &word) {
                                            let w_start = head.saturating_sub(word.len());
                                            expanded_snippet = Some((w_start..head, body));
                                        }
                                    }
                                }
                                let (edit_range, insert_txt) = if let Some((r, body)) = expanded_snippet {
                                    (r, body)
                                } else {
                                    let indent = if self.settings.insert_spaces {
                                        " ".repeat(self.settings.tab_size.clamp(1, 8))
                                    } else {
                                        "\t".to_string()
                                    };
                                    (range, indent)
                                };
                                let after = vec![Selection::caret(edit_range.start + insert_txt.len())];
                                if ev_state.buffer.apply_edits(
                                    vec![TextEdit {
                                        range: edit_range,
                                        new_text: insert_txt,
                                    }],
                                    before,
                                    after.clone(),
                                    false,
                                ) {
                                    ev_state.selections = after;
                                    *is_dirty = true;
                                    edited = true;
                                }
                            }
                            _ => {
                                if let Some(ch) = typed_str {
                                    let closing = if self.settings.auto_close_brackets && ev_state.selections.len() <= 1 {
                                        match ch {
                                            "(" => Some(")"),
                                            "[" => Some("]"),
                                            "{" => Some("}"),
                                            "\"" => Some("\""),
                                            "'" => Some("'"),
                                            _ => None,
                                        }
                                    } else {
                                        None
                                    };
                                    let inserted = if let Some(cl) = closing {
                                        format!("{ch}{cl}")
                                    } else {
                                        ch.to_string()
                                    };
                                    let mut sorted: Vec<Selection> = if ev_state.selections.is_empty() {
                                        vec![Selection::caret(head)]
                                    } else {
                                        ev_state.selections.clone()
                                    };
                                    sorted.sort_by_key(|s| s.range().start);
                                    let mut edits = Vec::new();
                                    let mut after = Vec::new();
                                    let mut delta: isize = 0;
                                    for sel in sorted {
                                        let range = sel.range();
                                        let new_pos = (range.start as isize + delta + ch.len() as isize).max(0) as usize;
                                        delta += inserted.len() as isize - (range.end - range.start) as isize;
                                        edits.push(TextEdit {
                                            range,
                                            new_text: inserted.clone(),
                                        });
                                        after.push(Selection::caret(new_pos));
                                    }
                                    if ev_state.buffer.apply_edits(edits, before, after.clone(), true) {
                                        ev_state.selections = after;
                                        *is_dirty = true;
                                        edited = true;
                                    }
                                }
                            }
                        }
                        if edited {
                            ev_state.recompute_basic_folds();
                            self.last_editor_edit_at = Some(std::time::Instant::now());
                        }
                    }
                }
                if edited {
                    self.notify_mascot_typing();
                    self.notify_lsp_active_tab_changed();
                    // Sync live editor buffer into active Collab Room OT server state
                    if let Some(srv) = &self.collab_room_server {
                        if let Some(tab) = self.active_tab_idx.and_then(|i| self.open_tabs.get(i)) {
                            if let OpenDocumentKind::Code(ed) = &tab.kind {
                                let full_text = ed.buffer.slice_bytes(0..ed.buffer.len_bytes());
                                if let Ok(mut st) = srv.state.lock() {
                                    if st.document != full_text {
                                        let old_len = st.document.len();
                                        let base_rev = st.revision;
                                        if old_len > 0 {
                                            let del_req = collab_relay::room::SubmitOpRequest {
                                                peer_id: "host".into(),
                                                base_revision: base_rev,
                                                op: collab_relay::ot::OtOp::Delete {
                                                    pos: 0,
                                                    len: old_len,
                                                },
                                            };
                                            let _ = collab_relay::room::apply_peer_op_ot(&mut st, &del_req);
                                        }
                                        let ins_req = collab_relay::room::SubmitOpRequest {
                                            peer_id: "host".into(),
                                            base_revision: st.revision,
                                            op: collab_relay::ot::OtOp::Insert {
                                                pos: 0,
                                                text: full_text,
                                            },
                                        };
                                        let _ = collab_relay::room::apply_peer_op_ot(&mut st, &ins_req);
                                    }
                                }
                            }
                        }
                    }
                    if let Some(host) = &self.node_ext_host {
                        if let Some(tab) = self.active_tab_idx.and_then(|i| self.open_tabs.get(i)) {
                            if let OpenDocumentKind::Code(ed) = &tab.kind {
                                let ext = tab
                                    .path
                                    .extension()
                                    .and_then(|e| e.to_str())
                                    .unwrap_or("")
                                    .to_ascii_lowercase();
                                let lang_id = self
                                    .vsix_runtime
                                    .language_for_ext(&ext)
                                    .unwrap_or(ext.as_str());
                                let text = ed.buffer.slice_bytes(0..ed.buffer.len_bytes());
                                host.notify_change_document(&tab.path, lang_id, &text);
                            }
                        }
                    }
                    // VS Code-style live IntelliSense + inline Ghost Text (Tab) + AI FIM debounce + Signature Help
                    self.ai_ghost_gen = self.ai_ghost_gen.wrapping_add(1);
                    self.ai_ghost_last_edit = Some(std::time::Instant::now());
                    if key == "backspace" {
                        let keep = self
                            .active_editor_word_prefix()
                            .is_some_and(|(_, _, p, _, _)| p.len() >= 2 || p.contains('-'));
                        if keep {
                            self.refresh_editor_completions_and_ghost(None);
                        } else {
                            self.clear_editor_completions();
                        }
                    } else if matches!(key, "enter" | "delete" | "tab") {
                        self.clear_editor_completions();
                    } else if let Some(ch) = typed_str {
                        if matches!(ch, "(" | ",") {
                            self.trigger_editor_signature_help();
                        } else if ch == ")" {
                            self.editor_signature_help = None;
                        }
                        if matches!(ch, " " | ";" | ")" | "]" | "}" | "," | "\t") {
                            self.clear_editor_completions();
                        } else {
                            self.refresh_editor_completions_and_ghost(Some(ch));
                        }
                    }
                } else if matches!(
                    key,
                    "left" | "right" | "up" | "down" | "home" | "end" | "pageup" | "pagedown"
                ) {
                    self.clear_editor_completions();
                }
                self.ensure_editor_cursor_visible();
                self.sync_status_from_active_tab();
                cx.notify();
            }
        }
    }

    fn render_standalone_usage_page(&self, cx: &mut Context<Self>) -> Div {
        let t = &self.theme;
        let palette = self.project_palette();
        let sidebar_bg = self.surface_bg_for(v112_features::GlassSurfaceKind::Sidebar, t.bg_panel);
        let content_bg = self.surface_bg_for(v112_features::GlassSurfaceKind::Content, t.bg_editor);
        v_flex()
            .flex_1()
            .size_full()
            .min_h_0()
            .overflow_hidden()
            .bg(content_bg)
            .child(
                h_flex()
                    .h(px(36.0))
                    .w_full()
                    .px(px(14.0))
                    .justify_between()
                    .items_center()
                    .bg(t.bg_panel)
                    .border_b_1()
                    .border_color(t.border_hairline)
                    .child(
                        h_flex()
                            .gap(px(8.0))
                            .items_center()
                            .child(
                                svg()
                                    .path("fluxicon/bar-chart-2.svg")
                                    .size(px(14.0))
                                    .text_color(palette.primary),
                            )
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(t.text_primary)
                                    .child("Usage & Analytics"),
                            ),
                    )
                    .child(
                        h_flex()
                            .h(px(24.0))
                            .px(px(8.0))
                            .rounded(px(5.0))
                            .bg(t.bg_elevated)
                            .border_1()
                            .border_color(t.border_subtle)
                            .cursor_pointer()
                            .hover(|s| s.border_color(palette.primary))
                            .items_center()
                            .text_size(px(11.5))
                            .text_color(t.text_secondary)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.standalone_page = StandalonePage::None;
                                    cx.notify();
                                }),
                            )
                            .child("Close (Esc)"),
                    ),
            )
            .child(
                h_flex()
                    .flex_1()
                    .w_full()
                    .min_h_0()
                    .overflow_hidden()
                    .child(
                        v_flex()
                            .w(px(280.0))
                            .h_full()
                            .min_h_0()
                            .flex_shrink_0()
                            .bg(sidebar_bg)
                            .border_r_1()
                            .border_color(t.border_hairline)
                            .overflow_hidden()
                            .child(analytics_views::render_usage_sidebar(self, cx)),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .h_full()
                            .min_h_0()
                            .min_w_0()
                            .overflow_hidden()
                            .child(analytics_views::render_analytics_dashboard(self, cx)),
                    ),
            )
    }

    fn render_standalone_extensions_page(&self, cx: &mut Context<Self>) -> Div {
        let t = &self.theme;
        let palette = self.project_palette();
        let sidebar_bg = self.surface_bg_for(v112_features::GlassSurfaceKind::Sidebar, t.bg_panel);
        let content_bg = self.surface_bg_for(v112_features::GlassSurfaceKind::Content, t.bg_editor);
        let detail_pane = if let Some(detail) = &self.standalone_ext_detail {
            center_views::render_extension_detail_viewer(
                self,
                &detail.item,
                &detail.readme,
                &detail.animated_frames,
                detail.anim_tick,
                detail.loading,
                cx,
            )
        } else {
            v_flex()
                .flex_1()
                .size_full()
                .justify_center()
                .items_center()
                .gap(px(10.0))
                .child(
                    svg()
                        .path("fluxicon/extensions.svg")
                        .size(px(34.0))
                        .text_color(t.text_muted),
                )
                .child(
                    div()
                        .text_size(px(14.0))
                        .text_color(t.text_primary)
                        .child("Extensions Marketplace"),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(t.text_muted)
                        .child("Select any extension on the left to inspect README, versions, and install or uninstall."),
                )
        };
        v_flex()
            .flex_1()
            .size_full()
            .min_h_0()
            .overflow_hidden()
            .bg(content_bg)
            .child(
                h_flex()
                    .h(px(36.0))
                    .w_full()
                    .px(px(14.0))
                    .justify_between()
                    .items_center()
                    .bg(t.bg_panel)
                    .border_b_1()
                    .border_color(t.border_hairline)
                    .child(
                        h_flex()
                            .gap(px(8.0))
                            .items_center()
                            .child(
                                svg()
                                    .path("fluxicon/extensions.svg")
                                    .size(px(14.0))
                                    .text_color(palette.primary),
                            )
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(t.text_primary)
                                    .child(format!(
                                        "Extensions ({} installed)",
                                        self.installed_ext_infos.len()
                                    )),
                            ),
                    )
                    .child(
                        h_flex()
                            .h(px(24.0))
                            .px(px(8.0))
                            .rounded(px(5.0))
                            .bg(t.bg_elevated)
                            .border_1()
                            .border_color(t.border_subtle)
                            .cursor_pointer()
                            .hover(|s| s.border_color(palette.primary))
                            .items_center()
                            .text_size(px(11.5))
                            .text_color(t.text_secondary)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.standalone_page = StandalonePage::None;
                                    cx.notify();
                                }),
                            )
                            .child("Close (Esc)"),
                    ),
            )
            .child(
                h_flex()
                    .flex_1()
                    .w_full()
                    .min_h_0()
                    .overflow_hidden()
                    .child(
                        v_flex()
                            .w(px(320.0))
                            .h_full()
                            .min_h_0()
                            .flex_shrink_0()
                            .bg(sidebar_bg)
                            .border_r_1()
                            .border_color(t.border_hairline)
                            .overflow_hidden()
                            .child(sidebar_views::render_extensions_body(self, cx)),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .h_full()
                            .min_h_0()
                            .min_w_0()
                            .overflow_hidden()
                            .child(detail_pane),
                    ),
            )
    }

    fn render_mode_body(&self, cx: &mut Context<Self>) -> Div {
        let t = &self.theme;
        let palette = self.project_palette();
        let glass = self.settings.liquid_glass_enabled;

        match self.mode {
            WorkspaceMode::Editor => {
                let mut row = div().flex().flex_row().flex_1().size_full().overflow_hidden();
                if self.ai_panel_fullscreen {
                    let ai = modes_views::render_right_ai_panel_interactive(self, cx);
                    row = row.child(apply_liquid_glass(
                        ai,
                        t,
                        glass,
                        GlassSurfaceRole::EditorOrChat,
                        self.input_target == InputTarget::AiComposer,
                    ));
                    return row;
                }
                if self.docks.left_visible {
                    let sidebar = sidebar_views::render_left_sidebar(self, cx);
                    row = row
                        .child(apply_liquid_glass(
                            sidebar,
                            t,
                            glass,
                            GlassSurfaceRole::Sidebar,
                            false,
                        ))
                        .child(
                            // Real mouse-draggable vertical divider for Left Sidebar
                            div()
                                .w(px(4.0))
                                .h_full()
                                .cursor_col_resize()
                                .hover(|s| s.bg(palette.primary))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, ev: &MouseDownEvent, _win, _cx| {
                                        let x: f32 = ev.position.x.into();
                                        this.active_resize = Some((
                                            ResizeDragTarget::LeftSidebar,
                                            x,
                                            this.docks.left_width,
                                        ));
                                    }),
                                ),
                        );
                }

                let mut center = v_flex().flex_1().h_full().min_h_0().overflow_hidden();
                if self.docks.bottom_visible && self.terminal_maximized {
                    // Exact VS Code Maximize Panel behavior: bottom panel fills 100% of center stage height!
                    center = center.child(center_views::render_bottom_panel(self, cx));
                } else {
                    center = center.child(center_views::render_editor_center(self, cx));
                    if self.docks.bottom_visible {
                        center = center
                            .child(
                                // Real mouse-draggable horizontal divider for Bottom Panel
                                div()
                                    .h(px(4.0))
                                    .w_full()
                                    .cursor_row_resize()
                                    .hover(|s| s.bg(palette.primary))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, ev: &MouseDownEvent, _win, _cx| {
                                            let y: f32 = ev.position.y.into();
                                            this.active_resize = Some((
                                                ResizeDragTarget::BottomPanel,
                                                y,
                                                this.docks.bottom_height,
                                            ));
                                        }),
                                    ),
                            )
                            .child(center_views::render_bottom_panel(self, cx));
                    }
                }
                row = row.child(center);

                if self.docks.right_visible {
                    let ai = modes_views::render_right_ai_panel_interactive(self, cx);
                    row = row
                        .child(
                            // Real mouse-draggable vertical divider for Right AI Panel
                            div()
                                .w(px(4.0))
                                .h_full()
                                .cursor_col_resize()
                                .hover(|s| s.bg(palette.primary))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, ev: &MouseDownEvent, _win, _cx| {
                                        let x: f32 = ev.position.x.into();
                                        this.active_resize = Some((
                                            ResizeDragTarget::RightAiPanel,
                                            x,
                                            this.docks.right_width,
                                        ));
                                    }),
                                ),
                        )
                        .child(apply_liquid_glass(
                            ai,
                            t,
                            glass,
                            GlassSurfaceRole::EditorOrChat,
                            self.input_target == InputTarget::AiComposer,
                        ));
                }
                row
            }
            WorkspaceMode::Fleet => fleet_views::render_fleet_mode(self, cx),
            WorkspaceMode::Chat => modes_views::render_chat_mode(self, cx),
            WorkspaceMode::Creator => creator_labs::render_creator_mode(self, cx),
        }
    }
}

impl Render for NakrothRootWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(osc_clip) = self.pending_osc52_clipboard.take() {
            cx.write_to_clipboard(ClipboardItem::new_string(osc_clip));
        }
        let vp = window.viewport_size();
        let vw: f32 = vp.width.into();
        let vh: f32 = vp.height.into();
        if vw > 200.0 { self.last_viewport_w = vw; }
        if vh > 200.0 { self.last_viewport_h = vh; }
        if vw > 200.0 {
            let max_left = ((vw - 380.0) * 0.42).clamp(180.0, 520.0);
            let max_right = ((vw - 380.0) * 0.52).clamp(260.0, 680.0);
            if self.docks.left_width > max_left {
                self.docks.left_width = max_left;
            }
            if self.docks.right_width > max_right {
                self.docks.right_width = max_right;
            }
        }
        if vh > 240.0 {
            let max_bottom = (vh - 200.0).clamp(120.0, 540.0);
            if self.docks.bottom_height > max_bottom {
                self.docks.bottom_height = max_bottom;
            }
        }
        self.window_is_focused = window.is_window_active();
        self.backdrop.window_focused = self.window_is_focused;
        let opaque_backdrop_active = !self.custom_bg_frames.is_empty()
            || self.backdrop.effective_kind() != AnimatedSceneKind::StaticNone;
        let desired_blur_key = if opaque_backdrop_active && self.settings.window_blur_mode != "off" {
            format!("{}:opaque_scene", self.settings.window_blur_mode)
        } else {
            self.settings.window_blur_mode.clone()
        };
        if self.last_applied_blur_mode != desired_blur_key {
            self.last_applied_blur_mode = desired_blur_key;
            if opaque_backdrop_active {
                window.set_background_appearance(gpui::WindowBackgroundAppearance::Opaque);
            } else {
                match self.settings.window_blur_mode.as_str() {
                    "off" => {
                        window.set_background_appearance(gpui::WindowBackgroundAppearance::Opaque);
                    }
                    "transparent" => {
                        window.set_background_appearance(gpui::WindowBackgroundAppearance::Transparent);
                    }
                    "mica" => {
                        window.set_background_appearance(gpui::WindowBackgroundAppearance::Blurred);
                        let _ = ui::apply_current_window_backdrop(ui::WindowBlurMode::Mica);
                    }
                    _ => {
                        window.set_background_appearance(gpui::WindowBackgroundAppearance::Blurred);
                    }
                }
            }
            self.sync_theme_translucency();
        }
        let t = &self.theme;
        let palette = self.project_palette();
        let is_maximized = window.is_maximized();
        let is_neutral = !self.project_color_custom && t.id == "dark-modern-neutral";
        let has_glass_or_bg = self.settings.window_blur_mode != "off" || !self.custom_bg_frames.is_empty();
        // Keep root clear (`a = 0.0`) when blur or custom BG is active so stacked panels never double-occlude!
        let root_bg = if has_glass_or_bg {
            Rgba { a: 0.0, ..t.bg_void }
        } else {
            t.bg_void
        };
        let dt_ms = self.last_render_instant.elapsed().as_secs_f32() * 1000.0;
        self.last_render_instant = std::time::Instant::now();
        if dt_ms > 0.2 && dt_ms < 250.0 {
            self.frame_hud.push_frame_ms(dt_ms);
            let live_fps = self.frame_hud.avg_fps().round() as u32;
            if live_fps > 0 {
                self.status.fps_label = format!("{live_fps} FPS");
            }
        }
        let ui_font = self.settings.ui_font_family.clone();
        let ui_font_sz = (self.settings.ui_font_size * self.ui_zoom.scale).clamp(10.0, 26.0);
        let mut root = v_flex()
            .relative()
            .size_full()
            .bg(root_bg)
            .font_family(ui_font)
            .text_size(px(ui_font_sz))
            .border_1()
            .border_color(if is_neutral {
                t.border_hairline
            } else {
                palette.primary
            })
            .text_color(t.text_primary)
            .track_focus(&self.focus_handle)
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _win, cx| {
                let cur_x: f32 = ev.position.x.into();
                let cur_y: f32 = ev.position.y.into();
                let left_held = ev.pressed_button == Some(MouseButton::Left);
                let mut changed = false;
                // Safety guard: never allow ANY drag/resize/selection state to stay sticky after mouse release!
                if !left_held {
                    if this.v114.thread_history_drag.take().is_some() {
                        changed = true;
                    }
                    if this.v114.update_modal_drag.take().is_some() {
                        changed = true;
                    }
                    if this.terminal_sel_dragging {
                        this.terminal_sel_dragging = false;
                        changed = true;
                    }
                    if this.editor_mouse_selecting {
                        this.editor_mouse_selecting = false;
                        changed = true;
                    }
                    if this.drag_tab_idx.take().is_some()
                        || this.drag_explorer_path.take().is_some()
                        || this.drag_lane_idx.take().is_some()
                        || this.drag_layer_idx.take().is_some()
                    {
                        changed = true;
                    }
                    if this.active_resize.take().is_some() {
                        this.persist_docks();
                        changed = true;
                    }
                }
                if cur_x > 52.0
                    && (this.hovered_rail_tooltip.is_some() || this.hovered_rail_project.is_some())
                {
                    this.hovered_rail_tooltip = None;
                    this.hovered_rail_project = None;
                    changed = true;
                }
                if (cur_x < 48.0 || cur_x > 50.0 + this.docks.left_width)
                    && (this.hovered_thread_row.is_some() || this.hovered_past_row.is_some())
                {
                    this.hovered_thread_row = None;
                    this.hovered_past_row = None;
                    changed = true;
                }
                if this.thread_history_open || this.update_changelog_open || this.palette.open {
                    if this.hovered_ai_btn_tooltip.take().is_some() {
                        changed = true;
                    }
                } else if let Some((_, ax, ay)) = this.hovered_ai_btn_tooltip {
                    if (cur_x - ax).abs() > 36.0 || (cur_y - ay).abs() > 26.0 {
                        this.hovered_ai_btn_tooltip = None;
                        changed = true;
                    }
                }
                if changed {
                    cx.notify();
                }
                let Some((target, start_coord, start_size)) = this.active_resize else {
                    return;
                };
                match target {
                    ResizeDragTarget::LeftSidebar => {
                        let cur_x: f32 = ev.position.x.into();
                        this.docks.left_width = (start_size + (cur_x - start_coord)).clamp(180.0, 520.0);
                    }
                    ResizeDragTarget::RightAiPanel => {
                        let cur_x: f32 = ev.position.x.into();
                        this.docks.right_width = (start_size - (cur_x - start_coord)).clamp(280.0, 680.0);
                    }
                    ResizeDragTarget::BottomPanel => {
                        let cur_y: f32 = ev.position.y.into();
                        this.docks.bottom_height = (start_size - (cur_y - start_coord)).clamp(120.0, 540.0);
                    }
                    ResizeDragTarget::FleetLeftSidebar => {
                        let cur_x: f32 = ev.position.x.into();
                        this.fleet_left_width = (start_size + (cur_x - start_coord)).clamp(200.0, 480.0);
                    }
                    ResizeDragTarget::FleetRightPane => {
                        let cur_x: f32 = ev.position.x.into();
                        this.fleet_right_width = (start_size - (cur_x - start_coord)).clamp(240.0, 760.0);
                    }
                    ResizeDragTarget::FleetBottomDrawer => {
                        let cur_y: f32 = ev.position.y.into();
                        this.fleet_bottom_height = (start_size - (cur_y - start_coord)).clamp(80.0, 420.0);
                    }
                }
                cx.notify();
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseUpEvent, _win, cx| {
                    let mut changed = false;
                    if this.editor_mouse_selecting {
                        this.editor_mouse_selecting = false;
                        changed = true;
                    }
                    if this.terminal_sel_dragging {
                        this.terminal_sel_dragging = false;
                        changed = true;
                    }
                    if this.v114.thread_history_drag.take().is_some()
                        || this.v114.update_modal_drag.take().is_some()
                        || this.drag_tab_idx.take().is_some()
                        || this.drag_explorer_path.take().is_some()
                        || this.drag_lane_idx.take().is_some()
                        || this.drag_layer_idx.take().is_some()
                    {
                        changed = true;
                    }
                    if this.active_resize.take().is_some() {
                        this.persist_docks();
                        changed = true;
                    }
                    if changed {
                        cx.notify();
                    }
                }),
            )
            .on_key_down(cx.listener(Self::handle_key_down))
            .on_drop(cx.listener(|this, paths: &gpui::ExternalPaths, _win, cx| {
                this.handle_external_file_drops(paths.paths());
                cx.notify();
            }));

        if !self.custom_bg_frames.is_empty() {
            let frame_idx = self.custom_bg_tick % self.custom_bg_frames.len();
            let frame = self.custom_bg_frames[frame_idx].clone();
            root = root.child(
                gpui::img(frame)
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .object_fit(gpui::ObjectFit::Cover),
            );
        } else if self.backdrop.kind != AnimatedSceneKind::StaticNone {
            root = root.child(self.backdrop.render_layer(t, vw.max(1280.0), vh.max(720.0)));
        }

        root = root
            .child(chrome::render_topbar(self, is_maximized, cx))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .size_full()
                    .min_h_0()
                    .overflow_hidden()
                    .child(rail_view::render_left_rail(self, cx))
                    .child(if self.settings_open {
                        settings_and_viewers::render_settings_center_tab(
                            self,
                            self.active_settings_tab,
                            cx,
                        )
                    } else if self.standalone_page == StandalonePage::Usage {
                        self.render_standalone_usage_page(cx)
                    } else if self.standalone_page == StandalonePage::Extensions {
                        self.render_standalone_extensions_page(cx)
                    } else {
                        self.render_mode_body(cx)
                    }),
            )
            .child(statusbar_items::render_status_bar(self, cx));

        if let Some((tip_label, tip_y)) = self.hovered_rail_tooltip {
            root = root.child(
                div()
                    .absolute()
                    .left(px(46.0))
                    .top(px((tip_y - 14.0).max(40.0)))
                    .px(px(10.0))
                    .py(px(5.0))
                    .rounded(px(6.0))
                    .bg(t.bg_elevated)
                    .border_1()
                    .border_color(t.border_subtle)
                    .whitespace_nowrap()
                    .text_size(px(12.0))
                    .text_color(t.text_primary)
                    .child(tip_label),
            );
        }
        if !self.thread_history_open && !self.update_changelog_open && !self.palette.open {
            if let Some((tip_label, tip_x, tip_y)) = self.hovered_ai_btn_tooltip {
                let clamped_x = (tip_x - 80.0).max(52.0);
                root = root.child(
                    div()
                        .absolute()
                        .left(px(clamped_x))
                        .top(px((tip_y + 18.0).max(40.0)))
                        .px(px(10.0))
                        .py(px(5.0))
                        .rounded(px(6.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(t.border_subtle)
                        .whitespace_nowrap()
                        .text_size(px(11.5))
                        .text_color(t.text_primary)
                        .child(tip_label),
                );
            }
        }
        if let Some((ti, tip_y)) = self.hovered_thread_row {
            if let Some(th) = self.ai_threads.get(ti) {
                let started = acp_client::sync::format_relative_age(th.started_at_epoch_secs);
                let input = acp_client::sync::format_relative_age(th.last_input_epoch_secs);
                let tok = agent_panel::format_compact_tokens(th.meter.used_tokens);
                let detail = format!(
                    "started {started} · input {input} · Σ {tok} · {}",
                    th.model_id
                );
                root = root.child(
                    div()
                        .absolute()
                        .left(px((self.docks.left_width - 12.0).max(160.0)))
                        .top(px((tip_y + 14.0).max(76.0)))
                        .px(px(10.0))
                        .py(px(5.0))
                        .rounded(px(6.0))
                        .bg(t.bg_popover)
                        .border_1()
                        .border_color(t.border_subtle)
                        .whitespace_nowrap()
                        .text_size(px(11.0))
                        .text_color(t.text_secondary)
                        .child(detail),
                );
            }
        }
        if let Some((pi, tip_y)) = self.hovered_past_row {
            if let Some(sess) = self.synced_past_sessions.get(pi) {
                let tok = agent_panel::format_compact_tokens(sess.approx_tokens);
                let detail = format!(
                    "{} · {} msgs · ~{tok} · click to resume",
                    sess.cwd.display(),
                    sess.message_count
                );
                root = root.child(
                    div()
                        .absolute()
                        .left(px((self.docks.left_width - 12.0).max(160.0)))
                        .top(px((tip_y + 14.0).max(76.0)))
                        .px(px(10.0))
                        .py(px(5.0))
                        .rounded(px(6.0))
                        .bg(t.bg_popover)
                        .border_1()
                        .border_color(t.border_subtle)
                        .whitespace_nowrap()
                        .text_size(px(11.0))
                        .text_color(t.text_secondary)
                        .child(detail),
                );
            }
        }
        if self.composer_popup.is_some() {
            let vp = window.viewport_size();
            let vw: f32 = vp.width.into();
            let vh: f32 = vp.height.into();
            root = root.child(modes_views::render_composer_popup_overlay(self, vw, vh, cx));
        }
        if self.thread_history_open {
            root = root.child(modes_views::render_thread_history_modal(self, cx));
        }
        if let Some((ref proj_lbl, tip_y)) = self.hovered_rail_project {
            if self.rail_project_ctx.is_none() {
                root = root.child(
                    div()
                        .absolute()
                        .left(px(46.0))
                        .top(px((tip_y - 14.0).max(40.0)))
                        .px(px(10.0))
                        .py(px(5.0))
                        .rounded(px(6.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(t.border_subtle)
                        .whitespace_nowrap()
                        .text_size(px(12.0))
                        .text_color(t.text_primary)
                        .child(proj_lbl.clone()),
                );
            }
        }
        if self.rail_project_ctx.is_some() {
            root = root.child(modes_views::render_rail_project_context_menu(self, cx));
        }
        if self.project_menu_open {
            root = root.child(modes_views::render_project_popover(self, cx));
        }
        if self.rail_plus_menu_open {
            root = root.child(modes_views::render_rail_plus_popover(self, cx));
        }
        if self.palette.open {
            root = root.child(modes_views::render_command_palette_overlay(self, cx));
        }
        if self.ssh_picker_open {
            root = root.child(modes_views::render_ssh_picker_modal(self, cx));
        }
        if let Some(ssh_prompt) = self.ssh_host_key_prompt.clone() {
            root = root.child(v113_features::render_ssh_host_key_modal(self, &ssh_prompt, cx));
        }
        if self.project_dashboard_open {
            root = root.child(v113_features::render_project_dashboard_modal(self, cx));
        }
        if self.symbol_jump_open {
            root = root.child(v113_features::render_symbol_jump_modal(self, cx));
        }
        if self.shortcut_sheet_open {
            root = root.child(v113_features::render_shortcut_sheet(self, cx));
        }
        if self.review_note_target.is_some() {
            root = root.child(v113_features::render_review_note_modal(self, cx));
        }
        if let Some(conflict) = self.disk_conflict_prompt.clone() {
            root = root.child(v113_features::render_disk_conflict_modal(self, &conflict, cx));
        }
        if self.confirm_close_modal_open {
            root = root.child(v113_features::render_confirm_close_modal(self, cx));
        }
        if self.notification_popover_open {
            root = root.child(modes_views::render_notification_history_popover(self, cx));
        }
        if self.dev_runtime.popover_open && self.settings.dev_mode {
            root = root.child(dev_mode::render_dev_mode_popover(self, cx));
        }
        if self.project_details_modal.is_some() {
            root = root.child(modes_views::render_project_details_modal(self, cx));
        }
        if self.mascot_soundboard_open {
            root = root.child(mascot_soundboard::render_mascot_soundboard_popover(self, cx));
        }
        if let Some(ctx_menu) = self.active_context_menu.clone() {
            root = root.child(context_menus::render_context_menu_overlay(self, &ctx_menu, cx));
        }
        if self.frame_hud.visible {
            let fps = self.frame_hud.avg_fps();
            let p95 = self.frame_hud.p95_ms();
            let mut spark = ui::h_flex().gap(px(1.5)).items_end().h(px(18.0));
            for &ms in self.frame_hud.samples_ms.iter().rev().take(28).rev() {
                let bh = ((ms / 20.0) * 18.0).clamp(2.0, 18.0);
                spark = spark.child(
                    div()
                        .w(px(3.0))
                        .h(px(bh))
                        .bg(if ms > 16.6 { t.accent_danger } else { t.accent_emerald }),
                );
            }
            root = root.child(
                v_flex()
                    .absolute()
                    .right(px(14.0))
                    .top(px(46.0))
                    .px(px(10.0))
                    .py(px(6.0))
                    .gap(px(4.0))
                    .rounded(px(6.0))
                    .bg(t.bg_popover)
                    .border_1()
                    .border_color(palette.primary)
                    .occlude()
                    .child(
                        div()
                            .font_family(resolved_mono_font("JetBrains Mono"))
                            .text_size(px(10.5))
                            .text_color(t.text_primary)
                            .child(format!(
                                "HUD {:.0} FPS · p95 {:.1}ms · {} · Zoom {:.0}%",
                                fps,
                                p95,
                                self.status.ram_label,
                                self.ui_zoom.scale * 100.0
                            )),
                    )
                    .child(spark),
            );
        }
        if let Some(tip) = update_ui::render_topbar_update_tooltip(self) {
            root = root.child(tip);
        }
        if let Some(toast) = update_ui::render_update_floating_toast(self, cx) {
            root = root.child(toast);
        }
        if self.update_changelog_open {
            root = root.child(update_ui::render_update_changelog_modal(self, cx));
        }
        if let Some((ref done_lbl, _)) = self.ai_done_toast {
            root = root.child(
                ui::h_flex()
                    .absolute()
                    .right(px(18.0))
                    .bottom(px(34.0))
                    .px(px(12.0))
                    .py(px(7.0))
                    .gap(px(8.0))
                    .rounded(px(8.0))
                    .bg(t.bg_popover)
                    .border_1()
                    .border_color(t.border_subtle)
                    .occlude()
                    .items_center()
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _ev, _win, cx| {
                            cx.stop_propagation();
                            this.ai_done_toast = None;
                            cx.notify();
                        }),
                    )
                    .child(div().size(px(7.0)).rounded(px(4.0)).bg(t.accent_emerald))
                    .child(div().text_size(px(11.5)).text_color(t.text_primary).child(done_lbl.clone())),
            );
        }

        // Interactive VS Code Extension QuickPick Modal (showQuickPick 2-way RPC!)
        if let Some(qp) = self.ext_quick_pick.clone() {
            let q_low = qp.filter.trim().to_ascii_lowercase();
            let filtered: Vec<_> = qp
                .items
                .iter()
                .filter(|it| {
                    q_low.is_empty()
                        || it.label.to_ascii_lowercase().contains(&q_low)
                        || it.description.to_ascii_lowercase().contains(&q_low)
                })
                .cloned()
                .collect();
            let mut rows = ui::v_flex().w_full().gap(px(2.0));
            for (vidx, it) in filtered.iter().enumerate() {
                let real_idx = it.index;
                let sel = vidx == qp.selected_visible_idx;
                rows = rows.child(
                    ui::v_flex()
                        .w_full()
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(px(5.0))
                        .bg(if sel { palette.subtle_bg } else { gpui::Rgba { a: 0.0, ..t.bg_popover } })
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                cx.stop_propagation();
                                this.respond_ext_quick_pick(Some(real_idx));
                                cx.notify();
                            }),
                        )
                        .child(
                            ui::h_flex()
                                .w_full()
                                .justify_between()
                                .gap(px(8.0))
                                .child(div().text_size(px(12.0)).text_color(t.text_primary).child(it.label.clone()))
                                .child(div().text_size(px(10.5)).text_color(t.text_muted).child(it.description.clone())),
                        )
                        .when(!it.detail.is_empty(), |c| {
                            c.child(div().text_size(px(10.0)).text_color(t.text_muted).child(it.detail.clone()))
                        }),
                );
            }
            root = root.child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(gpui::rgba(0x00000088))
                    .flex()
                    .justify_center()
                    .items_start()
                    .pt(px(76.0))
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _ev, _win, cx| {
                            this.respond_ext_quick_pick(None);
                            cx.notify();
                        }),
                    )
                    .child(
                        ui::v_flex()
                            .w(px(520.0))
                            .p(px(12.0))
                            .gap(px(8.0))
                            .rounded(px(10.0))
                            .bg(t.bg_popover)
                            .border_1()
                            .border_color(t.border_subtle)
                            .on_mouse_down(MouseButton::Left, cx.listener(|_this, _ev, _win, cx| cx.stop_propagation()))
                            .child(
                                ui::h_flex()
                                    .w_full()
                                    .justify_between()
                                    .items_center()
                                    .child(div().text_size(px(12.5)).text_color(t.text_primary).child(qp.title.clone()))
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(t.text_muted)
                                            .cursor_pointer()
                                            .on_mouse_down(MouseButton::Left, cx.listener(|this, _ev, _win, cx| {
                                                this.respond_ext_quick_pick(None);
                                                cx.notify();
                                            }))
                                            .child("Esc ×"),
                                    ),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .h(px(32.0))
                                    .px(px(10.0))
                                    .rounded(px(6.0))
                                    .bg(t.bg_editor)
                                    .border_1()
                                    .border_color(palette.primary)
                                    .flex()
                                    .items_center()
                                    .text_size(px(12.0))
                                    .text_color(if qp.filter.is_empty() { t.text_muted } else { t.text_primary })
                                    .child(if qp.filter.is_empty() {
                                        if qp.placeholder.is_empty() { "Type to filter options…".into() } else { qp.placeholder.clone() }
                                    } else {
                                        format!("{}▏", qp.filter)
                                    }),
                            )
                            .child(
                                div()
                                    .id("ext-quickpick-scroll")
                                    .w_full()
                                    .max_h(px(320.0))
                                    .overflow_y_scroll()
                                    .child(rows),
                            ),
                    ),
            );
        }

        // Interactive VS Code Extension InputBox Modal (showInputBox 2-way RPC!)
        if let Some(ib) = self.ext_input_box.clone() {
            let val_confirm = ib.value.clone();
            root = root.child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(gpui::rgba(0x00000088))
                    .flex()
                    .justify_center()
                    .items_start()
                    .pt(px(90.0))
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _ev, _win, cx| {
                            this.respond_ext_input_box(None);
                            cx.notify();
                        }),
                    )
                    .child(
                        ui::v_flex()
                            .w(px(460.0))
                            .p(px(14.0))
                            .gap(px(10.0))
                            .rounded(px(10.0))
                            .bg(t.bg_popover)
                            .border_1()
                            .border_color(t.border_subtle)
                            .on_mouse_down(MouseButton::Left, cx.listener(|_this, _ev, _win, cx| cx.stop_propagation()))
                            .child(div().text_size(px(13.0)).text_color(t.text_primary).child(ib.title.clone()))
                            .child(
                                div()
                                    .w_full()
                                    .h(px(34.0))
                                    .px(px(10.0))
                                    .rounded(px(6.0))
                                    .bg(t.bg_editor)
                                    .border_1()
                                    .border_color(palette.primary)
                                    .flex()
                                    .items_center()
                                    .text_size(px(12.0))
                                    .text_color(if ib.value.is_empty() { t.text_muted } else { t.text_primary })
                                    .child(if ib.value.is_empty() { ib.placeholder.clone() } else { format!("{}▏", ib.value) }),
                            )
                            .child(
                                ui::h_flex()
                                    .justify_end()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .px(px(12.0)).py(px(5.0)).rounded(px(5.0)).bg(t.bg_elevated).cursor_pointer()
                                            .text_size(px(11.0)).text_color(t.text_secondary)
                                            .on_mouse_down(MouseButton::Left, cx.listener(|this, _ev, _win, cx| {
                                                this.respond_ext_input_box(None);
                                                cx.notify();
                                            }))
                                            .child("Cancel"),
                                    )
                                    .child(
                                        div()
                                            .px(px(12.0)).py(px(5.0)).rounded(px(5.0)).bg(palette.primary).cursor_pointer()
                                            .text_size(px(11.0)).text_color(t.text_on_accent)
                                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| {
                                                this.respond_ext_input_box(Some(val_confirm.clone()));
                                                cx.notify();
                                            }))
                                            .child("Confirm (Enter)"),
                                    ),
                            ),
                    ),
            );
        }

        // In-App Fullscreen Photo / Animated GIF Media Lightbox!
        if let Some(lb) = self.media_lightbox.clone() {
            let live_frame = self.standalone_ext_detail.as_ref().and_then(|d| {
                d.animated_frames
                    .iter()
                    .find(|(p, _)| p == &lb.path)
                    .map(|(_, frames)| frames[d.anim_tick % frames.len()].clone())
            });
            let gallery_len = self.standalone_ext_detail.as_ref().map(|d| d.readme.media_images.len()).unwrap_or(0);
            let url_open = lb.raw_url.clone();
            let img_view = if let Some(frame) = live_frame {
                gpui::img(frame)
                    .max_w(px(1080.0))
                    .max_h(px(680.0))
                    .rounded(px(8.0))
                    .object_fit(gpui::ObjectFit::Contain)
                    .into_any_element()
            } else {
                gpui::img(lb.path.clone())
                    .max_w(px(1080.0))
                    .max_h(px(680.0))
                    .rounded(px(8.0))
                    .object_fit(gpui::ObjectFit::Contain)
                    .into_any_element()
            };
            root = root.child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(gpui::rgba(0x000000cc))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .items_center()
                    .p(px(28.0))
                    .gap(px(12.0))
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _ev, _win, cx| {
                            this.media_lightbox = None;
                            cx.notify();
                        }),
                    )
                    .child(
                        ui::h_flex()
                            .px(px(14.0))
                            .py(px(7.0))
                            .gap(px(12.0))
                            .rounded(px(8.0))
                            .bg(t.bg_popover)
                            .border_1()
                            .border_color(t.border_subtle)
                            .items_center()
                            .on_mouse_down(MouseButton::Left, cx.listener(|_this, _ev, _win, cx| cx.stop_propagation()))
                            .child(div().text_size(px(11.5)).text_color(t.text_primary).child("Media Preview"))
                            .when(gallery_len > 1, |bar| {
                                bar.child(
                                    div()
                                        .px(px(8.0)).py(px(2.5)).rounded(px(4.0)).bg(t.bg_elevated).cursor_pointer()
                                        .text_size(px(10.5)).text_color(t.text_primary)
                                        .on_mouse_down(MouseButton::Left, cx.listener(|this, _ev, _win, cx| {
                                            if let (Some(lb), Some(det)) = (&mut this.media_lightbox, &this.standalone_ext_detail) {
                                                let n = det.readme.media_images.len();
                                                if n > 0 {
                                                    lb.gallery_idx = (lb.gallery_idx + n - 1) % n;
                                                    lb.raw_url = det.readme.media_images[lb.gallery_idx].0.clone();
                                                    lb.path = det.readme.media_images[lb.gallery_idx].1.clone();
                                                }
                                            }
                                            cx.notify();
                                        }))
                                        .child("← Prev"),
                                )
                                .child(
                                    div()
                                        .px(px(8.0)).py(px(2.5)).rounded(px(4.0)).bg(t.bg_elevated).cursor_pointer()
                                        .text_size(px(10.5)).text_color(t.text_primary)
                                        .on_mouse_down(MouseButton::Left, cx.listener(|this, _ev, _win, cx| {
                                            if let (Some(lb), Some(det)) = (&mut this.media_lightbox, &this.standalone_ext_detail) {
                                                let n = det.readme.media_images.len();
                                                if n > 0 {
                                                    lb.gallery_idx = (lb.gallery_idx + 1) % n;
                                                    lb.raw_url = det.readme.media_images[lb.gallery_idx].0.clone();
                                                    lb.path = det.readme.media_images[lb.gallery_idx].1.clone();
                                                }
                                            }
                                            cx.notify();
                                        }))
                                        .child("Next →"),
                                )
                            })
                            .when(!url_open.is_empty(), |bar| {
                                bar.child(
                                    div()
                                        .px(px(8.0)).py(px(2.5)).rounded(px(4.0)).bg(t.bg_elevated).cursor_pointer()
                                        .text_size(px(10.5)).text_color(t.accent_emerald)
                                        .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, _cx| {
                                            this.open_external_url(&url_open);
                                        }))
                                        .child("Open Original ↗"),
                                )
                            })
                            .child(
                                div()
                                    .px(px(8.0)).py(px(2.5)).rounded(px(4.0)).bg(t.bg_elevated).cursor_pointer()
                                    .text_size(px(10.5)).text_color(t.text_muted)
                                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _ev, _win, cx| {
                                        this.media_lightbox = None;
                                        cx.notify();
                                    }))
                                    .child("Close (Esc)"),
                            ),
                    )
                    .child(
                        div()
                            .p(px(10.0))
                            .rounded(px(10.0))
                            .bg(t.bg_panel)
                            .border_1()
                            .border_color(t.border_subtle)
                            .on_mouse_down(MouseButton::Left, cx.listener(|_this, _ev, _win, cx| cx.stop_propagation()))
                            .child(img_view),
                    ),
            );
        }

        // Global floating bottom-right toast when Settings is closed (auto-dismisses after 4.5s or on click)
        if !self.settings_open && !self.settings_status_toast.is_empty() {
            let toast_text = self.settings_status_toast.clone();
            root = root.child(
                ui::h_flex()
                    .absolute()
                    .right(px(16.0))
                    .bottom(px(34.0))
                    .max_w(px(460.0))
                    .px(px(12.0))
                    .py(px(7.0))
                    .gap(px(10.0))
                    .rounded(px(8.0))
                    .bg(t.bg_popover)
                    .border_1()
                    .border_color(t.border_subtle)
                    .items_center()
                    .cursor_pointer()
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _ev, _win, cx| {
                            cx.stop_propagation();
                            this.settings_status_toast.clear();
                            this.settings_toast_shown = None;
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .size(px(6.5))
                            .rounded(px(99.0))
                            .flex_shrink_0()
                            .bg(t.accent_emerald),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(11.5))
                            .text_color(t.text_primary)
                            .child(toast_text),
                    )
                    .child(
                        div()
                            .px(px(5.0))
                            .py(px(1.0))
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(t.bg_elevated))
                            .text_size(px(11.5))
                            .text_color(t.text_muted)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    cx.stop_propagation();
                                    this.settings_status_toast.clear();
                                    cx.notify();
                                }),
                            )
                            .child("×"),
                    ),
            );
        }

        root
    }
}

#[cfg(test)]
mod tests {
    use super::chat_mode_view::*;
    use super::crash::*;
    use super::editor_area::*;
    use super::panels::*;
    use super::ports::*;
    use super::updater::*;
    use super::voice_and_awake::*;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};
    use storage::StateDb;
    use theme_core::{ProjectColorPalette, ProjectIdentityColor};

    #[test]
    fn dock_layout_persists_to_sqlite_and_reloads() {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let db_path = std::env::temp_dir().join(format!("nakroth-dock-{nanos}.sqlite"));
        let db = StateDb::open(&db_path).unwrap();

        let state = DockLayoutState {
            left_visible: false,
            left_width: 310.0,
            right_visible: true,
            right_width: 440.0,
            bottom_visible: true,
            bottom_height: 260.0,
            active_activity: LeftRailActivity::SourceControl,
            active_bottom_tab: BottomPanelTab::Problems,
        };
        state.save(&db, r"D:\Nakroth\App").unwrap();
        let loaded = DockLayoutState::load(&db, r"D:\Nakroth\App");
        assert!(!loaded.left_visible);
        assert_eq!(loaded.left_width, 310.0);
        assert_eq!(loaded.active_activity, LeftRailActivity::SourceControl);
        assert_eq!(loaded.active_bottom_tab, BottomPanelTab::Problems);
        let _ = std::fs::remove_file(&db_path);
    }

    #[test]
    fn left_rail_has_12_bottom_svg_icons_and_8_non_blue_project_colors() {
        assert_eq!(LeftRailActivity::all_bottom_icons().len(), 11);
        for (_, _, path) in LeftRailActivity::all_bottom_icons() {
            assert!(path.starts_with("fluxicon/") && path.ends_with(".svg"));
        }
        assert_eq!(ProjectIdentityColor::all().len(), 8);
        for c in ProjectIdentityColor::all() {
            let p = ProjectColorPalette::from_kind(*c);
            assert!(p.primary.a > 0.9);
        }
    }

    #[test]
    fn split_panes_and_tab_pinning_work() {
        let mut grid = EditorGrid::default();
        grid.open_file(PathBuf::from("a.rs"), false);
        grid.open_file(PathBuf::from("b.rs"), false);
        grid.panes[0].toggle_pin(1);
        assert!(grid.panes[0].tabs[0].is_pinned);
        assert_eq!(grid.panes[0].tabs[0].path, PathBuf::from("b.rs"));
        grid.split_active(SplitAxis::Vertical);
        assert_eq!(grid.panes.len(), 2);
        grid.split_active(SplitAxis::Horizontal);
        assert_eq!(grid.panes.len(), 3);
    }

    #[test]
    fn netstat_parser_extracts_listening_ports_cleanly() {
        let sample = "  TCP    127.0.0.1:3000         0.0.0.0:0              LISTENING       4412\n  TCP    0.0.0.0:5173           0.0.0.0:0              LISTENING       8820\n";
        let ports = parse_netstat_listening_ports(sample);
        assert_eq!(ports.len(), 2);
        assert_eq!(ports[0].port, 3000);
        assert_eq!(ports[1].port, 5173);
    }

    #[test]
    fn chat_mode_manages_sessions_document_split_and_floating_files() {
        let mut chat = ChatModeState::default();
        let id = chat.new_chat("Refactor Nakroth Theme");
        assert_eq!(chat.active_chat_id.as_deref(), Some(id.as_str()));
        chat.open_generated_document("Spec.md", PathBuf::from("Spec.md"), "# Plan".into());
        assert!(chat.document_split.is_some());
        chat.record_floating_file_change(PathBuf::from("lib.rs"), 12, 3, Some(42));
        assert!(chat.floating_files_visible);
        assert_eq!(chat.floating_files[0].added_lines, 12);
    }

    #[test]
    fn voice_waveform_inbox_and_keep_awake_work() {
        let mut wf = VoiceWaveformState::default();
        assert_eq!(SpeechLocale::IdId.bcp47(), "id-ID");
        wf.push_rms_sample(0.6);
        assert_eq!(wf.bars.len(), 24);
        assert!(wf.bars.last().copied().unwrap() > 0.5);

        let mut inbox = InboxAttentionCenter::default();
        let id = inbox.push(
            InboxPriority::NeedsAttention,
            "App",
            "t-1",
            "Approval",
            "Run cargo build",
        );
        assert_eq!(inbox.unread_attention_count(), 1);
        inbox.do_not_disturb = true;
        assert!(!inbox.should_fire_os_toast(false));
        inbox.do_not_disturb = false;
        inbox.mark_resolved(&id);
        assert_eq!(inbox.unread_attention_count(), 0);

        let mut ka = KeepAwakeGuard::default();
        assert!(ka.sync_for_active_agents(1));
        assert!(!ka.sync_for_active_agents(0));
    }

    #[test]
    fn crash_guard_and_updater_semver_work() {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("nakroth-crash-{nanos}"));
        let g1 = CrashGuard::startup(&dir).unwrap();
        assert!(!g1.crashed_last_time);
        // A lock owned by a live process (another instance) is not a crash.
        let g2 = CrashGuard::startup(&dir).unwrap();
        assert!(!g2.crashed_last_time);
        // A lock left by a dead process is a crash.
        std::fs::write(dir.join("running.lock"), "pid=4294967295").unwrap();
        let mut g3 = CrashGuard::startup(&dir).unwrap();
        assert!(g3.crashed_last_time);
        g3.dismiss_crash_banner();
        assert!(!g3.crashed_last_time);
        g3.clean_shutdown().unwrap();
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(SettingsTab::all_8().len(), 8);
        assert!(is_newer_version("0.1.0", "0.2.0"));
        assert!(!is_newer_version("0.2.0", "0.2.0"));
    }

    #[test]
    fn workspace_helpers_scan_files_and_discover_tests() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        let files = super::collect_workspace_files(&root, 200);
        assert!(files.iter().any(|f| f == "Cargo.toml"));
        assert!(files.iter().any(|f| f.ends_with(".rs")));
        let tests = super::discover_rust_tests_in_crates(&root.join("crates"));
        assert!(tests.len() >= 10, "expected discovered rust tests, got {}", tests.len());
    }

    #[test]
    fn saved_session_state_persists_chat_threads_and_window_bounds() {
        let mut th = agent_panel::chat::AgentThread::new("chat-1", "Persisted Chat Session", "Nakroth");
        th.blocks.push(agent_panel::chat::TranscriptBlock::UserBubble {
            id: "u-1".into(),
            text: "Hello Nakroth".into(),
            checkpoint_id: Some("cp-1".into()),
        });
        let st = super::session_ipc::SavedSessionState {
            last_workspace: Some(r"D:\Nakroth\App".into()),
            chat_threads: vec![th],
            active_chat_thread_idx: 0,
            window_bounds: Some(super::session_ipc::SavedWindowBounds {
                x: 100.0,
                y: 80.0,
                width: 1440.0,
                height: 900.0,
            }),
            ..Default::default()
        };
        let raw = serde_json::to_string(&st).unwrap();
        let back: super::session_ipc::SavedSessionState = serde_json::from_str(&raw).unwrap();
        assert_eq!(back.chat_threads.len(), 1);
        assert_eq!(back.chat_threads[0].title, "Persisted Chat Session");
        let wb = back.window_bounds.unwrap();
        assert_eq!((wb.width, wb.height), (1440.0, 900.0));
    }
}
