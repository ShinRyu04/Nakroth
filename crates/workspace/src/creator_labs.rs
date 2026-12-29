//! Top-Level **Creator Mode** (5th Mode: `Editor · Fleet · Chat · Studio · Creator`):
//! Full-window pro creative studio (Linear / Raycast / Figma aesthetic):
//! - Left 4-Group Rail with 16 100%-verified `assets/fluxicon/*.svg` icons
//! - Global Engine Bar (`Instant Local` + 6 strictly isolated AI Agents) + Floating Scrollable Model Picker
//! - Strict `.min_w_0().overflow_hidden()` layout discipline (ZERO right-edge overflow at any width)
//! - Modern 2-Row Prompt Composer (input on top, Enhance + Enter hint + sleek CTA below)
//! - 16 genuinely active Labs with rich live visual previews & unified A/B Compare Vault!

use crate::creative_ai::{
    custom_icons_dir, custom_themes_dir, list_custom_icon_files, load_all_custom_themes, slugify,
    synthesize_ai_theme, synthesize_and_save_ai_icon, synthesize_brand_logo_kit,
    wcag_contrast_ratio, ICON_MIX_CATEGORIES,
};
use crate::{InputTarget, NakrothRootWindow};

#[derive(Default)]
pub(super) struct PromptDrafts(std::collections::HashMap<(u8, bool), String>);

impl PromptDrafts {
    fn switch(&mut self, prompt: &mut String, from: (u8, u8), to: (u8, u8)) {
        // Mock formats share one dataset topic. Regex has a different input contract.
        let key = |(lab, tab)| (lab, lab == 10 && tab == 4);
        if key(from) != key(to) {
            self.0.insert(key(from), std::mem::take(prompt));
            *prompt = self.0.remove(&key(to)).unwrap_or_default();
        }
    }
}

impl NakrothRootWindow {
    pub(super) fn switch_creator_tool(&mut self, lab: u8, tab: u8) {
        self.creator_prompt_drafts.switch(
            &mut self.creator_generic_prompt,
            (self.ai_creator_mode, self.creator_sub_tab),
            (lab, tab),
        );
        self.ai_creator_mode = lab;
        self.creator_sub_tab = tab;
        self.creator_status_line.clear();
        self.creator_model_dropdown_open = false;
        if matches!(self.input_target, InputTarget::CreatorPrompt | InputTarget::AiIconPrompt | InputTarget::AiThemePrompt) {
            self.input_target = InputTarget::None;
            self.input_all_selected = false;
        }
        self.v114.creator_cursor = self.creator_generic_prompt.len();
    }
}
use gpui::prelude::FluentBuilder;
use gpui::*;
use std::path::Path;
use ui::{h_flex, v_flex};

/// All 16 Creator Labs with 100%-verified SVG icon paths from `assets/fluxicon/`.
pub const CREATOR_LABS: &[(u8, &str, &str, &str, &str)] = &[
    // VISUAL & BRAND
    (0, "VISUAL & BRAND", "Full Identity Pack", "fluxicon/sparkles.svg", "1-click Theme + 8 Icons + Logo + Palette"),
    (1, "VISUAL & BRAND", "Theme Forge", "fluxicon/shader.svg", "Custom IDE theme + Live Mini-IDE preview"),
    (2, "VISUAL & BRAND", "Icon & Pack Lab", "fluxicon/image.svg", "Single SVG or Full 8-Icon Pack + Stage"),
    (3, "VISUAL & BRAND", "Brand & Logo Kit", "fluxicon/svg.svg", "Visual Logo SVG, Favicon, Banner & Badges"),
    (4, "VISUAL & BRAND", "Palette & Tokens", "fluxicon/eye.svg", "WCAG 2.1 Contrast + CSS / Tailwind / JSON"),
    (5, "VISUAL & BRAND", "CSS Visual Lab", "fluxicon/css.svg", "Gradient, Glassmorphism & Shadow studio"),
    // BUILD & DATA
    (7, "BUILD & DATA", "Diagram & Flow", "fluxicon/brand-drawio.svg", "Mermaid Flowchart, Sequence & ERD"),
    (8, "BUILD & DATA", "Quick Starter", "fluxicon/play.svg", "HTML Go Live, React, Rust & FastAPI"),
    (9, "BUILD & DATA", "API & Schema Forge", "fluxicon/sql.svg", "SQL + TS + Rust + OpenAPI 4-in-1"),
    (10, "BUILD & DATA", "Mock Data & Regex", "fluxicon/json.svg", "JSON/CSV/SQL/TS Mock + Live Regex Tester"),
    // DOCS & GIT
    (11, "DOCS & GIT", "README & Docs", "fluxicon/readme.svg", "Auto-scan workspace → README / License"),
    (12, "DOCS & GIT", "Git PR & Release", "fluxicon/diff.svg", "Scoped git diff/log → PR & Changelog"),
    // AI & VAULT
    (13, "AI & VAULT", "Skill & Rule Forge", "fluxicon/brand-claude.svg", "Create SKILL.md, AGENTS.md & Prompts"),
    (14, "AI & VAULT", "Fleet Blueprint", "fluxicon/columns-3.svg", "Build Fleet Squad → Launch Fleet"),
    (15, "AI & VAULT", "Vault & Looks", "fluxicon/archive.svg", "A/B Compare History & Workspace Looks"),
];

/// Dynamic theme-synced accent color (follows active IDE theme — never hardcoded crimson!).
fn theme_accent(ws: &NakrothRootWindow) -> Rgba {
    let a = ws.theme.accent_primary;
    let sat = (a.r.max(a.g).max(a.b) - a.r.min(a.g).min(a.b)).abs();
    if sat < 0.06 {
        ws.project_palette().primary
    } else {
        Rgba { a: 1.0, ..a }
    }
}

fn theme_accent_soft(accent: Rgba) -> Rgba {
    Rgba { a: 0.16, ..accent }
}

fn theme_accent_hover(accent: Rgba) -> Rgba {
    Rgba {
        r: (accent.r + 0.08).min(1.0),
        g: (accent.g + 0.08).min(1.0),
        b: (accent.b + 0.08).min(1.0),
        a: 1.0,
    }
}

/// Auto-contrast foreground on accent CTA buttons (dark ink on bright accents, white on deep accents).
fn theme_on_accent(accent: Rgba) -> Rgba {
    let luma = 0.2126 * accent.r + 0.7152 * accent.g + 0.0722 * accent.b;
    if luma > 0.54 {
        rgba(0x0b0b0fff)
    } else {
        rgba(0xffffffff)
    }
}

fn localized_creator_group(grp: &str) -> String {
    match grp {
        "VISUAL & BRAND" => i18n::t("creator.grp_visual"),
        "BUILD & DATA" => i18n::t("creator.grp_build"),
        "DOCS & GIT" => i18n::t("creator.grp_docs"),
        "AI & VAULT" => i18n::t("creator.grp_ai"),
        other => other.to_string(),
    }
}

fn localized_creator_lab(idx: u8) -> (String, String) {
    let (tk, sk) = match idx {
        0 => ("creator.lab_identity", "creator.lab_identity_sub"),
        1 => ("creator.lab_theme", "creator.lab_theme_sub"),
        2 => ("creator.lab_icons", "creator.lab_icons_sub"),
        3 => ("creator.lab_brand", "creator.lab_brand_sub"),
        4 => ("creator.lab_palette", "creator.lab_palette_sub"),
        5 => ("creator.lab_css", "creator.lab_css_sub"),
        6 => ("creator.lab_ui", "creator.lab_ui_sub"),
        7 => ("creator.lab_diagram", "creator.lab_diagram_sub"),
        8 => ("creator.lab_starter", "creator.lab_starter_sub"),
        9 => ("creator.lab_schema", "creator.lab_schema_sub"),
        10 => ("creator.lab_mock", "creator.lab_mock_sub"),
        11 => ("creator.lab_docs", "creator.lab_docs_sub"),
        12 => ("creator.lab_git", "creator.lab_git_sub"),
        13 => ("creator.lab_skill", "creator.lab_skill_sub"),
        14 => ("creator.lab_fleet", "creator.lab_fleet_sub"),
        _ => ("creator.lab_vault", "creator.lab_vault_sub"),
    };
    (i18n::t(tk), i18n::t(sk))
}

/// Active Creator Engines: Instant Local + ONLY installed & enabled CLI agents (using canonical `agent_key_for_provider`!) + separate BYOK API!
fn active_creator_engines(ws: &NakrothRootWindow) -> Vec<(String, String)> {
    let mut engines: Vec<(String, String)> = vec![("local".into(), i18n::t("creator.instant_local"))];
    for p in &ws.synced_providers {
        if !p.installed {
            continue;
        }
        if matches!(
            p.kind,
            acp_client::AgentProviderKind::NativeOllamaLocal
                | acp_client::AgentProviderKind::NativeAnthropic
                | acp_client::AgentProviderKind::NativeOpenAi
                | acp_client::AgentProviderKind::NativeDeepSeek
                | acp_client::AgentProviderKind::NativeCustomOpenAiCompatible { .. }
        ) {
            continue;
        }
        let canon_key = acp_client::sync::agent_key_for_provider(&p.kind);
        let is_disabled = ws
            .settings
            .disabled_agents
            .iter()
            .any(|d| d.eq_ignore_ascii_case(canon_key));
        if is_disabled {
            continue;
        }
        let label: &str = match p.kind {
            acp_client::AgentProviderKind::ClaudeCodeCli => "Claude",
            acp_client::AgentProviderKind::OmpCli => "OMP",
            acp_client::AgentProviderKind::OpenCodeCli => "OpenCode",
            acp_client::AgentProviderKind::CodexCli => "Codex",
            acp_client::AgentProviderKind::AntigravityCli => "Antigravity",
            acp_client::AgentProviderKind::GeminiCli => "Gemini",
            acp_client::AgentProviderKind::PiCli => "Pi",
            acp_client::AgentProviderKind::GitHubCopilotCli => "Copilot",
            acp_client::AgentProviderKind::HermesCli => "Hermes",
            acp_client::AgentProviderKind::QwenCodeCli => "Qwen",
            acp_client::AgentProviderKind::KimiCli => "Kimi",
            acp_client::AgentProviderKind::GrokCli => "Grok",
            acp_client::AgentProviderKind::GooseCli => "Goose",
            acp_client::AgentProviderKind::AiderCli => "Aider",
            acp_client::AgentProviderKind::CursorAgentCli => "Cursor",
            acp_client::AgentProviderKind::DshTuiCli => "DSH TUI",
            _ => continue,
        };
        if !engines.iter().any(|(k, _)| k == canon_key) {
            engines.push((canon_key.to_string(), label.to_string()));
        }
    }
    if !ws.settings.saved_connections.is_empty() {
        engines.push((
            "byok".to_string(),
            format!("BYOK API ({})", ws.settings.saved_connections.len()),
        ));
    }
    engines
}

fn format_svg_pretty(raw: &str) -> String {
    raw.replace("><", ">\n<")
}

pub fn enhance_creator_prompt(lab_idx: u8, raw: &str) -> String {
    let base = raw.trim();
    if base.is_empty() {
        return match lab_idx {
            0 | 1 => "Obsidian Midnight Emerald matte dark theme with crisp syntax contrast and balanced surfaces".into(),
            2 => "Minimal geometric cyber neon vector icon with clean 1.8px stroke and subtle glow".into(),
            3 => "Nakroth Studio modern geometric emblem with crisp monochrome and crimson accent".into(),
            6 => "Modern dark SaaS analytics dashboard with KPI cards, revenue chart, sidebar nav, and live activity feed".into(),
            7 => "User Login -> OAuth2 Gateway -> Auth Service -> Redis Session -> Postgres DB -> Dashboard".into(),
            9 => "User, Product, Order, Payment".into(),
            _ => "Clean production-ready modern engineering template with clear structure and zero boilerplate".into(),
        };
    }
    match lab_idx {
        0 | 1 => format!("{base} — cohesive matte dark surfaces, crisp syntax legibility, accessible AA contrast"),
        2 => format!("{base} — crisp 24x24 vector SVG, geometric silhouette, balanced 1.8px stroke weight"),
        3 => format!("{base} — scalable geometric SVG mark, clean typography, matching favicon & social banner"),
        6 => format!("{base} — responsive layout with clear visual hierarchy, interactive cards, and polished states"),
        7 => format!("{base} — clean directional Mermaid architecture with explicit services and data stores"),
        9 => format!("{base} (with id, created_at, updated_at, relations, and clean REST CRUD endpoints)"),
        _ => format!("{base} — clean, modular, production-ready with concise comments"),
    }
}

pub fn generate_api_schema_4in1(input: &str) -> (String, String, String, String) {
    let raw = if input.trim().is_empty() { "User, Product, Order" } else { input.trim() };
    let entities: Vec<String> = raw
        .split(|c: char| c == ',' || c == ';' || c == '\n')
        .map(|s| {
            let clean: String = s
                .trim()
                .split_whitespace()
                .next()
                .unwrap_or("")
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .collect();
            let mut ch = clean.chars();
            match ch.next() {
                Some(f) => f.to_ascii_uppercase().to_string() + ch.as_str(),
                None => String::new(),
            }
        })
        .filter(|s| !s.is_empty())
        .take(6)
        .collect();
    let entities = if entities.is_empty() { vec!["User".into(), "Order".into()] } else { entities };

    let mut sql = String::from("-- Nakroth Creator · SQL Schema\n\n");
    let mut ts = String::from("// Nakroth Creator · TypeScript Interfaces\n\n");
    let mut rs = String::from("// Nakroth Creator · Rust Serde Models\nuse serde::{Deserialize, Serialize};\n\n");
    let mut openapi = String::from("openapi: 3.1.0\ninfo:\n  title: Nakroth Generated API\n  version: 1.0.0\npaths:\n");

    for ent in &entities {
        let tbl = ent.to_ascii_lowercase() + "s";
        sql.push_str(&format!(
            "CREATE TABLE IF NOT EXISTS {tbl} (\n  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),\n  name TEXT NOT NULL,\n  status TEXT NOT NULL DEFAULT 'active',\n  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()\n);\n\n"
        ));
        ts.push_str(&format!(
            "export interface {ent} {{\n  id: string;\n  name: string;\n  status: 'active' | 'archived';\n  createdAt: string;\n}}\n\n"
        ));
        rs.push_str(&format!(
            "#[derive(Debug, Clone, Serialize, Deserialize)]\npub struct {ent} {{\n    pub id: String,\n    pub name: String,\n    pub status: String,\n    pub created_at: String,\n}}\n\n"
        ));
        openapi.push_str(&format!(
            "  /api/v1/{tbl}:\n    get:\n      summary: List {ent}\n      responses: {{ '200': {{ description: OK }} }}\n    post:\n      summary: Create {ent}\n      responses: {{ '201': {{ description: Created }} }}\n"
        ));
    }
    (sql, ts, rs, openapi)
}

pub fn generate_mock_dataset(topic: &str, format_idx: u8, count: usize) -> String {
    let n = count.clamp(3, 20);
    let label = if topic.trim().is_empty() { "users" } else { topic.trim() };
    let tbl = slugify(label, "records").replace('-', "_");
    let names = [
        "Raka Pratama", "Nadia Putri", "Bima Saputra", "Aulia Rahman", "Dina Kartika",
        "Fajar Nugroho", "Siti Rahma", "Reza Mahendra", "Tania Wijaya", "Ilham Santoso",
    ];
    let roles = ["admin", "engineer", "designer", "analyst", "operator"];
    match format_idx {
        1 => {
            let mut out = String::from("id,name,email,role,amount_idr,active\n");
            for i in 0..n {
                let nm = names[i % names.len()];
                let slug = nm.to_ascii_lowercase().replace(' ', ".");
                out.push_str(&format!("{},{},{}@nakroth.dev,{},{},{}\n", i + 1, nm, slug, roles[i % roles.len()], (i + 1) * 125_000, i % 4 != 3));
            }
            out
        }
        2 => {
            let mut out = format!("-- Mock seed for `{tbl}` ({n} rows)\nINSERT INTO {tbl} (id, name, email, role, amount_idr, active) VALUES\n");
            for i in 0..n {
                let nm = names[i % names.len()];
                let slug = nm.to_ascii_lowercase().replace(' ', ".");
                let end = if i + 1 == n { ";" } else { "," };
                out.push_str(&format!("  ({}, '{}', '{}@nakroth.dev', '{}', {}, {}){end}\n", i + 1, nm, slug, roles[i % roles.len()], (i + 1) * 125_000, i % 4 != 3));
            }
            out
        }
        3 => {
            let mut out = format!("export const mock_{tbl} = [\n");
            for i in 0..n {
                let nm = names[i % names.len()];
                let slug = nm.to_ascii_lowercase().replace(' ', ".");
                out.push_str(&format!("  {{ id: {}, name: \"{}\", email: \"{}@nakroth.dev\", role: \"{}\", amountIdr: {} }},\n", i + 1, nm, slug, roles[i % roles.len()], (i + 1) * 125_000));
            }
            out.push_str("] as const;\n");
            out
        }
        _ => {
            let mut out = String::from("[\n");
            for i in 0..n {
                let nm = names[i % names.len()];
                let slug = nm.to_ascii_lowercase().replace(' ', ".");
                let comma = if i + 1 == n { "" } else { "," };
                out.push_str(&format!("  {{\n    \"id\": {},\n    \"name\": \"{}\",\n    \"email\": \"{}@nakroth.dev\",\n    \"role\": \"{}\",\n    \"amount_idr\": {}\n  }}{comma}\n", i + 1, nm, slug, roles[i % roles.len()], (i + 1) * 125_000));
            }
            out.push_str("]\n");
            out
        }
    }
}

pub fn evaluate_live_regex(pattern: &str, sample: &str) -> Result<Vec<String>, String> {
    if pattern.trim().is_empty() {
        return Ok(Vec::new());
    }
    let re = regex::Regex::new(pattern).map_err(|e| format!("Invalid regex: {e}"))?;
    Ok(re
        .find_iter(sample)
        .take(30)
        .map(|m| format!("[{}..{}] `{}`", m.start(), m.end(), m.as_str()))
        .collect())
}

pub fn generate_mermaid_diagram(prompt: &str, kind_idx: u8) -> String {
    let p = prompt.trim();
    match kind_idx {
        1 => format!(
            "sequenceDiagram\n    autonumber\n    actor User\n    participant App as Frontend UI\n    participant API as Gateway API\n    participant DB as Database\n    User->>App: Trigger ({})\n    App->>API: POST /action (JWT)\n    API->>DB: Query / Mutate\n    DB-->>API: Result OK\n    API-->>App: 200 JSON\n    App-->>User: Live UI Update\n",
            if p.is_empty() { "Auth & Sync" } else { p }
        ),
        2 => format!(
            "flowchart LR\n    Client[\"Client App\"] --> Edge[\"Edge Gateway\"]\n    Edge --> Auth[\"Auth Service\"]\n    Edge --> Core[\"Core API ({})\"]\n    Core --> Cache[(\"Redis\")]\n    Core --> DB[(\"Postgres\")]\n",
            if p.is_empty() { "Microservices" } else { p }
        ),
        3 => "erDiagram\n    USER ||--o{ ORDER : places\n    ORDER ||--|{ ORDER_ITEM : contains\n    PRODUCT ||--o{ ORDER_ITEM : linked_to\n    USER {\n        uuid id PK\n        string email\n    }\n    ORDER {\n        uuid id PK\n        int total_idr\n    }\n".to_string(),
        _ => {
            let steps: Vec<&str> = if p.contains("->") {
                p.split("->").map(str::trim).filter(|s| !s.is_empty()).collect()
            } else {
                vec!["User Request", "Validate Input", "Process Logic", "Persist State", "Return Response"]
            };
            let mut out = String::from("flowchart TD\n");
            for (i, st) in steps.iter().enumerate() {
                let safe = st.replace('"', "'");
                out.push_str(&format!("    N{i}[\"{safe}\"]\n"));
                if i > 0 {
                    out.push_str(&format!("    N{} --> N{i}\n", i - 1));
                }
            }
            out
        }
    }
}

pub fn generate_quick_starter(prompt: &str, template_idx: u8, accent_hex: &str) -> (String, String) {
    let title = if prompt.trim().is_empty() { "Nakroth App" } else { prompt.trim() };
    let slug = slugify(title, "starter");
    let col = if accent_hex.starts_with('#') { accent_hex } else { "#e11d48" };
    match template_idx {
        1 => (
            format!("{slug}.tsx"),
            format!(
                "import React, {{ useState }} from 'react';\n\nexport function StarterWidget() {{\n  const [count, setCount] = useState(0);\n  return (\n    <section className=\"p-6 rounded-xl bg-zinc-950 border border-zinc-800 text-zinc-100\">\n      <h2 className=\"text-xl font-semibold\">{title}</h2>\n      <p className=\"text-sm text-zinc-400 mt-1\">Built with Nakroth Creator</p>\n      <button\n        onClick={{() => setCount((c) => c + 1)}}\n        className=\"mt-4 px-4 py-2 rounded-lg text-sm font-medium\"\n        style={{{{ backgroundColor: '{col}', color: '#fff' }}}}\n      >\n        Clicks: {{count}}\n      </button>\n    </section>\n  );\n}}\n"
            ),
        ),
        2 => (
            format!("{slug}.rs"),
            format!(
                "//! {title} — Nakroth Creator\n\n#[derive(Debug, Clone)]\npub struct ServiceConfig {{\n    pub name: String,\n    pub enabled: bool,\n}}\n\nimpl Default for ServiceConfig {{\n    fn default() -> Self {{\n        Self {{ name: \"{title}\".into(), enabled: true }}\n    }}\n}}\n"
            ),
        ),
        3 => (
            format!("{slug}_api.py"),
            format!(
                "from fastapi import FastAPI\nfrom pydantic import BaseModel\n\napp = FastAPI(title=\"{title}\")\n\nclass Item(BaseModel):\n    name: str\n    active: bool = True\n\n@app.get(\"/health\")\ndef health():\n    return {{\"status\": \"ok\", \"service\": \"{title}\"}}\n"
            ),
        ),
        _ => (
            format!("{slug}.html"),
            format!(
                "<!doctype html>\n<html lang=\"en\">\n<head>\n  <meta charset=\"utf-8\" />\n  <title>{title}</title>\n  <style>\n    body {{\n      background: #09090b;\n      color: #f4f4f5;\n      font-family: 'Segoe UI', sans-serif;\n      min-height: 100vh;\n      display: grid;\n      place-items: center;\n      margin: 0;\n    }}\n    .card {{\n      max-width: 600px;\n      background: #111115;\n      border: 1px solid #27272a;\n      border-radius: 16px;\n      padding: 32px;\n    }}\n    button {{\n      background: {col};\n      color: #fff;\n      border: 0;\n      padding: 10px 18px;\n      border-radius: 8px;\n      cursor: pointer;\n    }}\n  </style>\n</head>\n<body>\n  <main class=\"card\">\n    <h1>{title}</h1>\n    <p>Click Go Live in Nakroth Status Bar for live reload preview.</p>\n    <button onclick=\"this.textContent='Live!'\">Test Click</button>\n  </main>\n</body>\n</html>\n"
            ),
        ),
    }
}

pub fn scan_and_generate_docs(workspace_root: &Path, project_name: &str, doc_kind: u8) -> (String, String) {
    let has_cargo = workspace_root.join("Cargo.toml").is_file();
    let has_pkg = workspace_root.join("package.json").is_file();
    let has_py = workspace_root.join("pyproject.toml").is_file() || workspace_root.join("requirements.txt").is_file();
    let mut stack = Vec::new();
    if has_cargo { stack.push("Rust (Cargo)"); }
    if has_pkg { stack.push("Node.js / TypeScript"); }
    if has_py { stack.push("Python"); }
    if stack.is_empty() { stack.push("Multi-Language Workspace"); }

    let mut top_entries = Vec::new();
    if let Ok(rd) = std::fs::read_dir(workspace_root) {
        for e in rd.flatten().take(16) {
            let nm = e.file_name().to_string_lossy().into_owned();
            if !nm.starts_with('.') && nm != "target" && nm != "node_modules" {
                let mark = if e.path().is_dir() { "/" } else { "" };
                top_entries.push(format!("- `{nm}{mark}`"));
            }
        }
    }
    top_entries.sort();

    match doc_kind {
        1 => (
            "LICENSE".to_string(),
            format!("MIT License\n\nCopyright (c) 2026 {project_name}\n\nPermission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the \"Software\"), to deal in the Software without restriction.\n"),
        ),
        2 => (
            "CHANGELOG.md".to_string(),
            format!("# Changelog — {project_name}\n\n## [Unreleased]\n### Added\n- New features & improvements.\n\n### Fixed\n- Stability & UI polish.\n"),
        ),
        _ => {
            let run_cmd = if has_cargo {
                "```bash\ncargo test\ncargo run\n```"
            } else if has_pkg {
                "```bash\nnpm install\nnpm run dev\n```"
            } else if has_py {
                "```bash\npip install -r requirements.txt\npython main.py\n```"
            } else {
                "```bash\n# Open in Nakroth IDE\n```"
            };
            (
                "README.md".to_string(),
                format!(
                    "# {project_name}\n\n> Auto-generated documentation by **Nakroth Creator Studio**.\n\n## Tech Stack\n- {}\n\n## Workspace Structure\n{}\n\n## Quick Start\n{}\n\n## License\nMIT\n",
                    stack.join(" · "),
                    if top_entries.is_empty() { "- `./`".to_string() } else { top_entries.join("\n") },
                    run_cmd
                ),
            )
        }
    }
}

/// Checks whether `workspace_root` itself is inside a dedicated git repo (NOT accidentally inheriting `D:\`).
pub fn workspace_has_own_git_repo(workspace_root: &Path) -> bool {
    if workspace_root.join(".git").exists() {
        return true;
    }
    let mut cmd = std::process::Command::new("git");
    cmd.args(["rev-parse", "--show-toplevel"]).current_dir(workspace_root);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let Ok(out) = cmd.output() else { return false };
    if !out.status.success() {
        return false;
    }
    let top = String::from_utf8_lossy(&out.stdout).trim().replace('/', "\\");
    // Reject drive-root accidental git repos like `D:\` when workspace is `D:\Zephyr`
    top.len() > 3
}

/// Reads scoped git status/diff/log strictly inside the active workspace (NEVER leaks parent drive files!).
pub fn generate_git_pr_or_release(workspace_root: &Path, kind_idx: u8) -> String {
    if !workspace_has_own_git_repo(workspace_root) {
        return format!(
            "Workspace `{}` does not have its own Git repository yet.\n\nClick 'Initialize Git Repo (git init)' on the left to start tracking changes cleanly inside this folder.",
            workspace_root.display()
        );
    }
    let run_git = |args: &[&str]| -> String {
        let mut cmd = std::process::Command::new("git");
        cmd.args(args).current_dir(workspace_root);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        cmd.output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default()
    };
    let status = run_git(&["status", "--short", "--", "."]);
    let diff_stat = run_git(&["diff", "--stat", "--", "."]);
    let log = run_git(&["log", "-n", "10", "--oneline"]);
    let changed_count = status.lines().count();
    match kind_idx {
        1 => {
            let first = status.lines().next().unwrap_or("workspace updates");
            format!("feat: update {changed_count} file(s) ({first})\n\n{}", if diff_stat.is_empty() { &status } else { &diff_stat })
        }
        2 => format!(
            "## Release Notes\n\n### Highlights\n{}\n\n### Working Tree Summary\n```\n{}\n```\n",
            if log.is_empty() { "- Initial release".to_string() } else { log.lines().map(|l| format!("- {l}")).collect::<Vec<_>>().join("\n") },
            if status.is_empty() { "Clean working tree".to_string() } else { status }
        ),
        _ => format!(
            "## Summary\n- Updated {changed_count} file(s) in workspace.\n\n## Changed Files\n```\n{}\n```\n\n## Recent Commits\n{}\n\n## Test Plan\n- [ ] Run unit tests\n- [ ] Manual smoke verification\n",
            if diff_stat.is_empty() {
                if status.is_empty() { "(clean working tree)".to_string() } else { status }
            } else {
                diff_stat
            },
            if log.is_empty() { "- No commits yet".to_string() } else { log.lines().take(6).map(|l| format!("- {l}")).collect::<Vec<_>>().join("\n") }
        ),
    }
}

pub fn generate_skill_or_rule(prompt: &str, kind_idx: u8) -> (String, String) {
    let title = if prompt.trim().is_empty() { "Custom Nakroth Workflow" } else { prompt.trim() };
    let slug = slugify(title, "custom-skill");
    match kind_idx {
        1 => (
            "AGENTS.md".to_string(),
            format!("# Project Agent Rules ({title})\n\n## Core Standards\n- Keep edits minimal, idiomatic, and verified with targeted tests.\n- Follow existing project architecture and naming conventions.\n\n## Domain Focus\n- {title}\n"),
        ),
        2 => (
            format!("{slug}.prompt.md"),
            format!("# /{slug}\n\nYou are an expert engineer assisting with: **{title}**.\n\n1. Inspect relevant files first.\n2. Implement cleanly with zero stubs.\n3. Verify with tests and report evidence.\n"),
        ),
        _ => (
            format!("{slug}/SKILL.md"),
            format!("---\nname: {slug}\ndescription: {title}\n---\n\n# {title}\n\n## When to Use\nActivate whenever working on **{title}**.\n\n## Steps\n1. Inspect code & constraints.\n2. Apply clean changes.\n3. Verify before finishing.\n"),
        ),
    }
}

pub fn generate_css_visual(style_idx: u8, accent_hex: &str) -> (String, String) {
    let col = if accent_hex.starts_with('#') { accent_hex } else { "#e11d48" };
    match style_idx {
        1 => (
            format!(".glass-card {{\n  background: rgba(18, 18, 22, 0.72);\n  backdrop-filter: blur(18px) saturate(140%);\n  border: 1px solid {col}44;\n  border-radius: 14px;\n  box-shadow: 0 20px 50px rgba(0, 0, 0, 0.55);\n}}"),
            format!("bg-zinc-950/75 backdrop-blur-xl\nborder border-[{col}]/30 rounded-2xl shadow-2xl"),
        ),
        2 => (
            format!(".elevated-surface {{\n  background: #141419;\n  border: 1px solid #27272a;\n  border-radius: 12px;\n  box-shadow: 0 14px 36px rgba(0,0,0,0.55);\n}}"),
            format!("bg-[#141419] border border-zinc-800\nrounded-xl shadow-2xl ring-1 ring-[{col}]/20"),
        ),
        3 => (
            format!(".neon-frame {{\n  background: #0d0d11;\n  border: 1.5px solid {col};\n  border-radius: 12px;\n  box-shadow: 0 0 24px {col}44;\n}}"),
            format!("bg-[#0d0d11] border border-[{col}]\nrounded-xl shadow-[0_0_24px_{col}44]"),
        ),
        _ => (
            format!(".hero-gradient {{\n  background:\n    radial-gradient(circle at 18% 20%, {col}33, transparent 55%),\n    linear-gradient(135deg, #09090b 0%, #14141a 100%);\n  border: 1px solid #27272a;\n  border-radius: 14px;\n}}"),
            format!("bg-gradient-to-br from-[#09090b] via-[#14141a] to-[{col}]/20\nborder border-zinc-800 rounded-2xl"),
        ),
    }
}

/// Renders the full-window Top-Level **`Creator` Mode** (Pro UI/UX, ZERO Overflow, Isolated AI Models).
pub fn render_creator_mode(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let panel_bg = Rgba { a: 1.0, ..t.bg_panel };
    let elev_bg = Rgba { a: 1.0, ..t.bg_elevated };
    let edit_bg = Rgba { a: 1.0, ..t.bg_editor };
    let accent = theme_accent(ws);
    let accent_soft = theme_accent_soft(accent);
    let lab = ws.ai_creator_mode;

    // 1. Comfortable Left Creator Rail (260px, clear 36px rows, 16px icons, 13px labels)
    let mut rail = v_flex()
        .id("creator-left-rail")
        .w(px(260.0))
        .h_full()
        .flex_shrink_0()
        .bg(panel_bg)
        .border_r_1()
        .border_color(t.border_hairline)
        .px(px(12.0))
        .py(px(12.0))
        .gap(px(4.0))
        .overflow_y_scroll();

    let mut last_group = "";
    for &(idx, grp, _title, icon_p, _desc) in CREATOR_LABS {
        let (loc_title, _) = localized_creator_lab(idx);
        if grp != last_group {
            last_group = grp;
            rail = rail.child(
                div()
                    .pt(if idx == 0 { px(2.0) } else { px(14.0) })
                    .pb(px(5.0))
                    .px(px(10.0))
                    .text_size(px(10.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text_muted)
                    .child(localized_creator_group(grp)),
            );
        }
        let active = lab == idx;
        rail = rail.child(
            h_flex()
                .w_full()
                .h(px(36.0))
                .px(px(10.0))
                .gap(px(10.0))
                .rounded(px(7.0))
                .bg(if active { elev_bg } else { Rgba { a: 0.0, ..panel_bg } })
                .items_center()
                .cursor_pointer()
                .hover(|s| s.bg(elev_bg))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        if this.ai_creator_mode != idx {
                            this.switch_creator_tool(idx, 0);
                        }
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .w(px(3.0))
                        .h(px(18.0))
                        .rounded(px(2.0))
                        .bg(if active { accent } else { Rgba { a: 0.0, ..panel_bg } }),
                )
                .child(svg().path(icon_p).size(px(16.0)).flex_shrink_0().text_color(if active { t.text_primary } else { t.text_muted }))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_size(px(13.0))
                        .text_color(if active { t.text_primary } else { t.text_secondary })
                        .child(loc_title),
                ),
        );
    }

    // 2. Refined Compact Top Header Bar + Active Installed Engine Selector (OpenCode & BYOK separated!)
    let (_, _, _, lab_icon, _) = CREATOR_LABS
        .iter()
        .find(|x| x.0 == lab)
        .copied()
        .unwrap_or(CREATOR_LABS[0]);
    let (lab_title, lab_subtitle) = localized_creator_lab(lab);

    let active_engs = active_creator_engines(ws);
    let mut engine_row = h_flex().gap(px(4.0)).flex_wrap().items_center();
    for (ekey, elbl) in &active_engs {
        let act = ws.ai_creator_agent == *ekey;
        let ek = ekey.clone();
        engine_row = engine_row.child(
            div()
                .h(px(24.0))
                .px(px(8.0))
                .rounded(px(5.0))
                .bg(if act { accent_soft } else { edit_bg })
                .border_1()
                .border_color(if act { accent } else { t.border_hairline })
                .cursor_pointer()
                .hover(|s| s.border_color(t.border_subtle))
                .flex()
                .items_center()
                .text_size(px(10.0))
                .text_color(if act { t.text_primary } else { t.text_muted })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.ai_creator_agent = ek.clone();
                        this.ai_creator_model = if ek == "local" {
                            "Built-in Pure Rust".to_string()
                        } else if ek == "byok" {
                            this.creator_available_models_for_engine()
                                .into_iter()
                                .next()
                                .unwrap_or_else(|| "Default".to_string())
                        } else {
                            "Default".to_string()
                        };
                        this.creator_model_dropdown_open = false;
                        cx.notify();
                    }),
                )
                .child(elbl.clone()),
        );
    }
    if ws.settings.saved_connections.is_empty() {
        engine_row = engine_row.child(
            div()
                .h(px(24.0))
                .px(px(8.0))
                .rounded(px(5.0))
                .bg(edit_bg)
                .border_1()
                .border_color(t.border_hairline)
                .cursor_pointer()
                .hover(|s| s.border_color(accent))
                .flex()
                .items_center()
                .text_size(px(10.0))
                .text_color(t.text_muted)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.open_settings_tab(crate::crash::SettingsTab::ByomAndConnections);
                        this.conn_modal_open = true;
                        this.conn_modal_step = 0;
                        cx.notify();
                    }),
                )
                .child("+ BYOK"),
        );
    }

    let is_local = ws.ai_creator_agent == "local";
    let model_list = ws.creator_available_models_for_engine();
    let model_pill = if is_local {
        h_flex()
            .h(px(24.0))
            .px(px(9.0))
            .gap(px(5.0))
            .rounded(px(5.0))
            .bg(edit_bg)
            .border_1()
            .border_color(t.border_hairline)
            .items_center()
            .child(div().size(px(6.0)).rounded(px(3.0)).bg(t.accent_emerald))
            .child(div().text_size(px(10.0)).text_color(t.text_secondary).child(i18n::t("creator.local_badge")))
    } else {
        h_flex()
            .h(px(24.0))
            .px(px(9.0))
            .gap(px(5.0))
            .rounded(px(5.0))
            .bg(elev_bg)
            .border_1()
            .border_color(if ws.creator_model_dropdown_open { accent } else { t.border_subtle })
            .cursor_pointer()
            .items_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _ev, _win, cx| {
                    this.creator_model_dropdown_open = !this.creator_model_dropdown_open;
                    cx.notify();
                }),
            )
            .child(div().text_size(px(9.5)).text_color(t.text_muted).child(format!("{} {}:", ws.ai_creator_agent.to_ascii_uppercase(), i18n::t("creator.model"))))
            .child(
                div()
                    .max_w(px(190.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(px(10.0))
                    .text_color(t.text_primary)
                    .child(format!("{} ▾", ws.ai_creator_model)),
            )
    };

    let top_header = v_flex()
        .w_full()
        .min_w_0()
        .px(px(20.0))
        .py(px(12.0))
        .gap(px(10.0))
        .bg(panel_bg)
        .border_b_1()
        .border_color(t.border_hairline)
        .child(
            h_flex()
                .w_full()
                .min_w_0()
                .justify_between()
                .items_center()
                .flex_wrap()
                .gap(px(8.0))
                .child(
                    h_flex()
                        .gap(px(10.0))
                        .items_center()
                        .min_w_0()
                        .child(
                            h_flex()
                                .size(px(30.0))
                                .rounded(px(7.0))
                                .bg(elev_bg)
                                .border_1()
                                .border_color(t.border_subtle)
                                .justify_center()
                                .items_center()
                                .child(svg().path(lab_icon).size(px(15.0)).text_color(accent)),
                        )
                        .child(
                            v_flex()
                                .gap(px(1.0))
                                .min_w_0()
                                .child(div().text_size(px(15.0)).text_color(t.text_primary).child(lab_title))
                                .child(div().text_size(px(10.5)).text_color(t.text_muted).child(lab_subtitle)),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(6.0))
                        .items_center()
                        .flex_shrink_0()
                        .child(
                            div()
                                .h(px(26.0))
                                .px(px(9.0))
                                .rounded(px(5.0))
                                .bg(elev_bg)
                                .border_1()
                                .border_color(t.border_hairline)
                                .cursor_pointer()
                                .hover(|s| s.border_color(t.accent_secondary))
                                .flex()
                                .items_center()
                                .text_size(px(10.5))
                                .text_color(t.accent_secondary)
                                .on_mouse_down(MouseButton::Left, cx.listener(|this, _ev, _win, cx| { this.surprise_me_ai_creator(); cx.notify(); }))
                                .child(i18n::t("creator.surprise_me")),
                        )
                        .child(
                            div()
                                .h(px(26.0))
                                .px(px(9.0))
                                .rounded(px(5.0))
                                .bg(elev_bg)
                                .border_1()
                                .border_color(t.border_hairline)
                                .cursor_pointer()
                                .hover(|s| s.border_color(t.border_subtle))
                                .flex()
                                .items_center()
                                .text_size(px(10.5))
                                .text_color(t.text_secondary)
                                .on_mouse_down(MouseButton::Left, cx.listener(|this, _ev, _win, cx| { this.save_workspace_look_preset(); cx.notify(); }))
                                .child(i18n::t("creator.save_look")),
                        )
                        .child(
                            div()
                                .h(px(26.0))
                                .px(px(9.0))
                                .rounded(px(5.0))
                                .bg(if ws.ai_creator_mode == 15 { theme_accent_soft(accent) } else { elev_bg })
                                .border_1()
                                .border_color(if ws.ai_creator_mode == 15 { accent } else { t.border_hairline })
                                .cursor_pointer()
                                .hover(|s| s.border_color(accent))
                                .flex()
                                .items_center()
                                .text_size(px(10.5))
                                .text_color(if ws.ai_creator_mode == 15 { t.text_primary } else { t.text_secondary })
                                .on_mouse_down(MouseButton::Left, cx.listener(|this, _ev, _win, cx| {
                                    this.switch_creator_tool(15, 0);
                                    cx.notify();
                                }))
                                .child(i18n::tr("↺ Rollback")),
                        )
                        .child(
                            div()
                                .h(px(26.0))
                                .px(px(9.0))
                                .rounded(px(5.0))
                                .bg(elev_bg)
                                .border_1()
                                .border_color(t.border_hairline)
                                .cursor_pointer()
                                .hover(|s| s.border_color(t.border_subtle))
                                .flex()
                                .items_center()
                                .text_size(px(10.5))
                                .text_color(t.text_secondary)
                                .on_mouse_down(MouseButton::Left, cx.listener(|this, _ev, _win, cx| {
                                    let dir = if this.ai_creator_mode <= 1 { custom_themes_dir() } else { custom_icons_dir() };
                                    this.open_path_in_os_explorer(&dir);
                                    cx.notify();
                                }))
                                .child(i18n::t("creator.open_folder")),
                        ),
                ),
        )
        .child(
            h_flex()
                .w_full()
                .min_w_0()
                .justify_between()
                .items_center()
                .flex_wrap()
                .gap(px(6.0))
                .child(
                    h_flex()
                        .gap(px(6.0))
                        .items_center()
                        .flex_wrap()
                        .child(div().text_size(px(10.0)).text_color(t.text_muted).child(format!("{}:", i18n::t("creator.engine"))))
                        .child(engine_row),
                )
                .child(model_pill),
        );

    let status_banner = if ws.creator_ai_busy {
        Some(
            v_flex()
                .w_full()
                .px(px(14.0))
                .py(px(10.0))
                .gap(px(6.0))
                .rounded(px(8.0))
                .bg(accent_soft)
                .border_1()
                .border_color(accent)
                .child(
                    h_flex()
                        .gap(px(8.0))
                        .items_center()
                        .child(div().size(px(8.0)).rounded(px(4.0)).bg(accent))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child(i18n::t("creator.generating")),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .whitespace_normal()
                        .text_size(px(12.5))
                        .text_color(t.text_primary)
                        .child(ws.creator_status_line.clone()),
                ),
        )
    } else if !ws.creator_status_line.is_empty() {
        let status_copy = ws.creator_status_line.clone();
        Some(
            v_flex()
                .w_full()
                .px(px(14.0))
                .py(px(10.0))
                .gap(px(6.0))
                .rounded(px(8.0))
                .bg(rgba(0x11241dff))
                .border_1()
                .border_color(t.accent_emerald)
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_size(px(11.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.accent_emerald)
                                .child("Creator AI Output"),
                        )
                        .child(
                            h_flex()
                                .gap(px(8.0))
                                .items_center()
                                .child(
                                    div()
                                        .px(px(8.0))
                                        .py(px(2.5))
                                        .rounded(px(4.0))
                                        .bg(t.bg_elevated)
                                        .cursor_pointer()
                                        .text_size(px(11.0))
                                        .text_color(t.text_primary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |_this, _ev, _win, cx| {
                                                cx.write_to_clipboard(ClipboardItem::new_string(status_copy.clone()));
                                            }),
                                        )
                                        .child("Copy"),
                                )
                                .child(
                                    div()
                                        .px(px(6.0))
                                        .text_size(px(12.5))
                                        .text_color(t.text_muted)
                                        .cursor_pointer()
                                        .on_mouse_down(MouseButton::Left, cx.listener(|this, _ev, _win, cx| { this.creator_status_line.clear(); cx.notify(); }))
                                        .child("×"),
                                ),
                        ),
                )
                .child(
                    div()
                        .id("creator-ai-output-scroll")
                        .w_full()
                        .max_h(px(150.0))
                        .overflow_y_scroll()
                        .on_scroll_wheel(cx.listener(|_this, _ev, _win, cx| cx.stop_propagation()))
                        .whitespace_normal()
                        .text_size(px(12.5))
                        .text_color(t.text_primary)
                        .child(ws.creator_status_line.clone()),
                ),
        )
    } else {
        None
    };

    let stage = match lab {
        0 => render_lab_full_identity(ws, cx),
        1 => render_lab_theme_forge(ws, cx),
        2 => render_lab_icon_and_pack(ws, cx),
        3 => render_lab_brand_logo(ws, cx),
        4 => render_lab_palette_tokens(ws, cx),
        5 => render_lab_css_visual(ws, cx),
        7 => render_lab_diagram_flow(ws, cx),
        8 => render_lab_quick_starter(ws, cx),
        9 => render_lab_api_schema(ws, cx),
        10 => render_lab_mock_regex(ws, cx),
        11 => render_lab_readme_docs(ws, cx),
        12 => render_lab_git_pr(ws, cx),
        13 => render_lab_skill_rule(ws, cx),
        14 => render_lab_fleet_blueprint(ws, cx),
        _ => render_lab_vault(ws, cx),
    };

    let mut main_col = v_flex()
        .relative()
        .flex_1()
        .min_w_0()
        .h_full()
        .overflow_hidden()
        .bg(edit_bg)
        .child(top_header)
        .child(
            div()
                .id("creator-stage-scroll")
                .flex_1()
                .w_full()
                .min_w_0()
                .min_h_0()
                .overflow_y_scroll()
                .p(px(20.0))
                .child(
                    v_flex()
                        .w_full()
                        .min_w_0()
                        .gap(px(14.0))
                        .when_some(status_banner, |col, b| col.child(b))
                        .child(stage),
                ),
        );

    // Floating Model Picker Popover (strictly isolated per engine — never pushes stage layout!)
    if ws.creator_model_dropdown_open && !is_local {
        let mut mlist = v_flex().w_full().gap(px(2.0));
        for m in model_list {
            let is_sel = ws.ai_creator_model == m;
            let mc = m.clone();
            mlist = mlist.child(
                h_flex()
                    .h(px(26.0))
                    .flex_shrink_0()
                    .px(px(9.0))
                    .rounded(px(4.0))
                    .bg(if is_sel { accent_soft } else { Rgba { a: 0.0, ..t.bg_popover } })
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .hover(|s| s.bg(elev_bg))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            cx.stop_propagation();
                            this.ai_creator_model = mc.clone();
                            this.creator_model_dropdown_open = false;
                            cx.notify();
                        }),
                    )
                    .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_size(px(10.5)).text_color(if is_sel { t.text_primary } else { t.text_secondary }).child(m))
                    .child(div().text_size(px(10.0)).text_color(accent).child(if is_sel { "✓" } else { "" })),
            );
        }
        main_col = main_col.child(
            v_flex()
                .absolute()
                .top(px(86.0))
                .right(px(20.0))
                .w(px(270.0))
                .p(px(6.0))
                .rounded(px(8.0))
                .bg(t.bg_popover)
                .border_1()
                .border_color(t.border_subtle)
                .occlude()
                .gap(px(4.0))
                .child(
                    h_flex()
                        .px(px(6.0))
                        .py(px(2.0))
                        .justify_between()
                        .items_center()
                        .child(div().text_size(px(9.5)).text_color(t.text_muted).child(format!("{} MODELS ONLY", ws.ai_creator_agent.to_ascii_uppercase())))
                        .child(
                            div().text_size(px(10.0)).text_color(t.text_muted).cursor_pointer()
                                .on_mouse_down(MouseButton::Left, cx.listener(|this, _ev, _win, cx| { this.creator_model_dropdown_open = false; cx.notify(); }))
                                .child("×"),
                        ),
                )
                .child(
                    div()
                        .id("creator-model-popover-scroll")
                        .w_full()
                        .max_h(px(230.0))
                        .overflow_y_scroll()
                        .child(mlist),
                ),
        );
    }

    h_flex()
        .size_full()
        .min_w_0()
        .min_h_0()
        .overflow_hidden()
        .bg(edit_bg)
        .child(rail)
        .child(main_col)
}

/// Spacious Multiline Creator AI Prompt Composer with blinking cursor & full wrapping (never clipped!).
fn render_prompt_bar(
    ws: &NakrothRootWindow,
    target: InputTarget,
    value: &str,
    placeholder: &str,
    action_label: &str,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let accent = theme_accent(ws);
    let focused = ws.input_target == target;
    let disp = crate::v114_features::format_text_with_caret(
        value,
        ws.v114.creator_cursor,
        focused,
        ws.v114.caret_visible,
        placeholder,
    );
    let is_ai = ws.ai_creator_agent != "local";
    let btn_txt = if ws.creator_ai_busy {
        i18n::t("creator.generating")
    } else if is_ai {
        format!("{action_label} · {}", ws.ai_creator_agent.to_ascii_uppercase())
    } else {
        action_label.to_string()
    };

    v_flex()
        .w_full()
        .min_w_0()
        .p(px(14.0))
        .gap(px(10.0))
        .rounded(px(10.0))
        .bg(t.bg_editor)
        .border_1()
        .border_color(if focused { accent } else { t.border_subtle })
        .child(
            h_flex()
                .w_full()
                .min_w_0()
                .gap(px(10.0))
                .items_start()
                .cursor_text()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.input_target = target;
                        this.input_all_selected = false;
                        let cur_len = match target {
                            InputTarget::AiThemePrompt => this.ai_theme_prompt.len(),
                            InputTarget::AiIconPrompt => this.ai_icon_prompt.len(),
                            _ => this.creator_generic_prompt.len(),
                        };
                        if this.v114.creator_cursor > cur_len {
                            this.v114.creator_cursor = cur_len;
                        }
                        this.v114.touch_caret();
                        cx.notify();
                    }),
                )
                .child(
                    div().pt(px(3.0)).child(
                        svg()
                            .path("fluxicon/composer.svg")
                            .size(px(16.0))
                            .flex_shrink_0()
                            .text_color(if focused { accent } else { t.text_muted }),
                    ),
                )
                .child(
                    div()
                        .id("creator-prompt-input-scroll")
                        .flex_1()
                        .min_w_0()
                        .min_h(px(84.0))
                        .max_h(px(180.0))
                        .overflow_y_scroll()
                        .on_scroll_wheel(cx.listener(|_this, _ev, _win, cx| cx.stop_propagation()))
                        .whitespace_normal()
                        .rounded(px(5.0))
                        .p(px(4.0))
                        .bg(if focused && ws.input_all_selected {
                            Rgba { a: 0.22, ..accent }
                        } else {
                            Rgba { a: 0.0, ..t.bg_editor }
                        })
                        .text_size(px(13.5))
                        .text_color(if value.is_empty() && !focused { t.text_muted } else { t.text_primary })
                        .child(disp),
                ),
        )
        .child(
            h_flex()
                .w_full()
                .min_w_0()
                .justify_between()
                .items_center()
                .flex_wrap()
                .gap(px(8.0))
                .pt(px(8.0))
                .border_t_1()
                .border_color(t.border_hairline)
                .child(
                    h_flex()
                        .gap(px(8.0))
                        .items_center()
                        .child(
                            div()
                                .h(px(30.0))
                                .px(px(11.0))
                                .rounded(px(6.0))
                                .bg(t.bg_elevated)
                                .border_1()
                                .border_color(t.border_subtle)
                                .cursor_pointer()
                                .hover(|s| s.border_color(accent))
                                .flex()
                                .items_center()
                                .text_size(px(11.5))
                                .text_color(t.text_primary)
                                .on_mouse_down(MouseButton::Left, cx.listener(|this, _ev, _win, cx| { this.creator_enhance_active_prompt(); cx.notify(); }))
                                .child(i18n::t("creator.enhance")),
                        )
                        .child(
                            div()
                                .h(px(30.0))
                                .px(px(10.0))
                                .rounded(px(6.0))
                                .bg(t.bg_elevated)
                                .border_1()
                                .border_color(t.border_hairline)
                                .cursor_pointer()
                                .hover(|s| s.border_color(t.border_subtle))
                                .flex()
                                .items_center()
                                .text_size(px(11.5))
                                .text_color(t.text_secondary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        match target {
                                            InputTarget::AiThemePrompt => this.ai_theme_prompt.clear(),
                                            InputTarget::AiIconPrompt => this.ai_icon_prompt.clear(),
                                            _ => this.creator_generic_prompt.clear(),
                                        }
                                        this.v114.creator_cursor = 0;
                                        this.v114.touch_caret();
                                        cx.notify();
                                    }),
                                )
                                .child("Clear"),
                        )
                        .child(div().text_size(px(11.0)).text_color(t.text_muted).child("←→ move · Shift+Enter newline · Enter ↵")),
                )
                .child(
                    div()
                        .h(px(32.0))
                        .px(px(16.0))
                        .rounded(px(6.0))
                        .bg(theme_accent(ws))
                        .cursor_pointer()
                        .hover(|s| s.bg(theme_accent_hover(theme_accent(ws))))
                        .flex()
                        .items_center()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme_on_accent(theme_accent(ws)))
                        .on_mouse_down(MouseButton::Left, cx.listener(|this, _ev, _win, cx| { this.creator_trigger_active_lab(cx); cx.notify(); }))
                        .child(btn_txt),
                ),
        )
}

fn render_accent_swatches(
    ws: &NakrothRootWindow,
    current_hex: &str,
    for_theme: bool,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let swatches: &[(&str, &str, u32)] = &[
        ("#e11d48", "Crimson", 0xe11d48ff),
        ("#34d399", "Emerald", 0x34d399ff),
        ("#f59e0b", "Amber", 0xf59e0bff),
        ("#a855f7", "Violet", 0xa855f7ff),
        ("#22d3ee", "Cyan", 0x22d3eeff),
        ("#f472b6", "Sakura", 0xf472b6ff),
        ("#fb923c", "Copper", 0xfb923cff),
        ("#c8c8d2", "Zinc", 0xc8c8d2ff),
    ];
    let mut row = h_flex().w_full().min_w_0().gap(px(5.0)).flex_wrap().items_center();
    for &(hex, lbl, col_u32) in swatches {
        let sel = current_hex.eq_ignore_ascii_case(hex);
        let h_s = hex.to_string();
        row = row.child(
            h_flex()
                .h(px(24.0))
                .px(px(7.0))
                .gap(px(5.0))
                .rounded(px(5.0))
                .bg(if sel { t.bg_elevated } else { t.bg_editor })
                .border_1()
                .border_color(if sel { rgba(col_u32) } else { t.border_hairline })
                .cursor_pointer()
                .items_center()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        if for_theme {
                            this.ai_theme_accent_hex = h_s.clone();
                        } else {
                            this.ai_icon_color_hex = h_s.clone();
                        }
                        cx.notify();
                    }),
                )
                .child(div().size(px(9.0)).rounded(px(3.0)).bg(rgba(col_u32)))
                .child(div().text_size(px(10.0)).text_color(if sel { t.text_primary } else { t.text_secondary }).child(lbl)),
        );
    }
    row
}

fn render_mini_ide_preview(th: &theme_core::NakrothTheme) -> Div {
    let mut ansi_strip = h_flex().gap(px(4.0)).items_center();
    for c in th.ansi.iter().take(8) {
        ansi_strip = ansi_strip.child(div().w(px(14.0)).h(px(8.0)).rounded(px(2.0)).bg(*c));
    }
    v_flex()
        .w_full()
        .min_w_0()
        .rounded(px(8.0))
        .overflow_hidden()
        .border_1()
        .border_color(th.border_subtle)
        .bg(th.bg_void)
        .child(
            h_flex()
                .h(px(28.0))
                .px(px(10.0))
                .bg(th.bg_void)
                .border_b_1()
                .border_color(th.border_hairline)
                .justify_between()
                .items_center()
                .child(
                    h_flex()
                        .gap(px(5.0))
                        .items_center()
                        .child(div().size(px(7.0)).rounded(px(4.0)).bg(th.accent_danger))
                        .child(div().size(px(7.0)).rounded(px(4.0)).bg(th.accent_secondary))
                        .child(div().size(px(7.0)).rounded(px(4.0)).bg(th.accent_emerald))
                        .child(div().ml(px(6.0)).text_size(px(10.0)).text_color(th.text_secondary).child(format!("Nakroth — {}", th.name))),
                )
                .child(div().px(px(6.0)).py(px(1.5)).rounded(px(3.0)).bg(rgba(0x11241dff)).text_size(px(9.0)).text_color(th.accent_emerald).child(i18n::t("creator.live_preview"))),
        )
        .child(
            h_flex()
                .w_full()
                .h(px(184.0))
                .child(
                    v_flex()
                        .w(px(116.0))
                        .h_full()
                        .flex_shrink_0()
                        .p(px(8.0))
                        .gap(px(4.0))
                        .bg(th.bg_panel)
                        .border_r_1()
                        .border_color(th.border_hairline)
                        .child(div().text_size(px(9.0)).text_color(th.text_muted).child(i18n::tr("EXPLORER")))
                        .child(div().px(px(4.0)).py(px(2.0)).rounded(px(3.0)).bg(th.bg_elevated).text_size(px(10.0)).text_color(th.text_primary).child("▸ src/main.rs"))
                        .child(div().px(px(4.0)).text_size(px(10.0)).text_color(th.text_secondary).child("  theme.json"))
                        .child(div().px(px(4.0)).text_size(px(10.0)).text_color(th.text_secondary).child("  Cargo.toml"))
                        .child(div().px(px(4.0)).text_size(px(10.0)).text_color(th.accent_emerald).child("  M README.md")),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .bg(th.bg_editor)
                        .child(
                            h_flex()
                                .h(px(24.0))
                                .px(px(8.0))
                                .gap(px(8.0))
                                .bg(th.bg_panel)
                                .border_b_1()
                                .border_color(th.border_hairline)
                                .items_center()
                                .child(div().px(px(7.0)).py(px(2.0)).rounded(px(3.0)).bg(th.bg_editor).text_size(px(10.0)).text_color(th.text_primary).child("main.rs"))
                                .child(div().text_size(px(10.0)).text_color(th.text_muted).child("theme.json")),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .p(px(10.0))
                                .gap(px(4.0))
                                .font_family(crate::resolved_mono_font("JetBrains Mono"))
                                .text_size(px(10.5))
                                .child(div().text_color(th.syntax.comment).child("// Live syntax & surface contrast"))
                                .child(
                                    h_flex().gap(px(5.0))
                                        .child(div().text_color(th.syntax.keyword).child("pub fn"))
                                        .child(div().text_color(th.syntax.function).child("forge_theme"))
                                        .child(div().text_color(th.syntax.punctuation).child("("))
                                        .child(div().text_color(th.syntax.variable).child("vibe"))
                                        .child(div().text_color(th.syntax.operator).child(":"))
                                        .child(div().text_color(th.syntax.type_name).child("&str"))
                                        .child(div().text_color(th.syntax.punctuation).child(") {")),
                                )
                                .child(
                                    h_flex().pl(px(14.0)).gap(px(5.0))
                                        .child(div().text_color(th.syntax.keyword).child("let"))
                                        .child(div().text_color(th.syntax.variable).child("name"))
                                        .child(div().text_color(th.syntax.operator).child("="))
                                        .child(div().text_color(th.syntax.string).child(format!("\"{}\"", th.name)))
                                        .child(div().text_color(th.syntax.punctuation).child(";")),
                                )
                                .child(
                                    h_flex().pl(px(14.0)).gap(px(5.0))
                                        .child(div().text_color(th.syntax.keyword).child("let"))
                                        .child(div().text_color(th.syntax.variable).child("fps"))
                                        .child(div().text_color(th.syntax.operator).child("="))
                                        .child(div().text_color(th.syntax.number).child("120"))
                                        .child(div().text_color(th.syntax.punctuation).child(";")),
                                )
                                .child(div().text_color(th.syntax.punctuation).child("}")),
                        )
                        .child(
                            h_flex()
                                .h(px(26.0))
                                .px(px(10.0))
                                .bg(th.bg_panel)
                                .border_t_1()
                                .border_color(th.border_hairline)
                                .justify_between()
                                .items_center()
                                .child(div().font_family(crate::resolved_mono_font("JetBrains Mono")).text_size(px(9.5)).text_color(th.text_muted).child("TERMINAL ANSI"))
                                .child(ansi_strip),
                        ),
                ),
        )
        .child(
            h_flex()
                .h(px(20.0))
                .px(px(10.0))
                .bg(th.bg_void)
                .border_t_1()
                .border_color(th.border_hairline)
                .justify_between()
                .items_center()
                .child(div().text_size(px(9.0)).text_color(th.accent_emerald).child("● master · Go Live"))
                .child(div().text_size(px(9.0)).text_color(th.text_muted).child("Rust · UTF-8 · Nakroth")),
        )
}

fn render_lab_full_identity(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let prompt_preview = if ws.ai_theme_prompt.trim().is_empty() { "Obsidian Emerald" } else { ws.ai_theme_prompt.trim() };
    let acc = if ws.ai_theme_accent_hex.is_empty() { None } else { Some(ws.ai_theme_accent_hex.as_str()) };
    let (_, _, prev_th) = synthesize_ai_theme(prompt_preview, acc, ws.ai_theme_surface_mode);

    let left = v_flex()
        .flex_1()
        .min_w_0()
        .p(px(16.0))
        .gap(px(12.0))
        .rounded(px(10.0))
        .bg(t.bg_panel)
        .border_1()
        .border_color(t.border_hairline)
        .child(div().text_size(px(13.0)).text_color(t.text_primary).child(i18n::tr("1-Click Full Identity Package")))
        .child(div().text_size(px(11.0)).text_color(t.text_muted).child(i18n::tr("One vibe builds & applies IDE Theme + 8-Icon Pack + Brand Logo SVG + Palette + saves a Workspace Look Preset.")))
        .child(render_prompt_bar(
            ws,
            InputTarget::AiThemePrompt,
            &ws.ai_theme_prompt,
            "Enter vibe or brand name (e.g. 'Tokyo Cyberpunk', 'Matcha Obsidian')...",
            "Forge Identity",
            cx,
        ))
        .child(v_flex().gap(px(5.0)).child(div().text_size(px(10.5)).text_color(t.text_muted).child(i18n::t("creator.primary_accent"))).child(render_accent_swatches(ws, &ws.ai_theme_accent_hex, true, cx)))
        .child(
            v_flex()
                .p(px(10.0))
                .gap(px(5.0))
                .rounded(px(6.0))
                .bg(t.bg_editor)
                .border_1()
                .border_color(t.border_hairline)
                .child(div().text_size(px(10.0)).text_color(t.text_muted).child(i18n::tr("INCLUDED IN THIS 1-CLICK BUNDLE")))
                .child(div().text_size(px(10.5)).text_color(t.text_secondary).child(i18n::tr("✓ Balanced Color Theme applied live to Editor, UI & Terminal")))
                .child(div().text_size(px(10.5)).text_color(t.text_secondary).child(i18n::tr("✓ Full 8-Category Vector Icon Pack activated in Icon Mixer")))
                .child(div().text_size(px(10.5)).text_color(t.text_secondary).child(i18n::tr("✓ Brand SVG Logo + Favicon saved into custom creations")))
                .child(div().text_size(px(10.5)).text_color(t.text_secondary).child(i18n::tr("✓ Workspace Look Preset saved in Vault for 1-click switching"))),
        );

    let right = v_flex()
        .flex_1()
        .min_w_0()
        .gap(px(10.0))
        .child(render_mini_ide_preview(&prev_th));

    h_flex().w_full().min_w_0().gap(px(16.0)).items_start().child(left).child(right)
}

fn render_lab_theme_forge(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let accent = theme_accent(ws);
    let accent_soft = theme_accent_soft(accent);
    let prev_prompt = if ws.ai_theme_prompt.trim().is_empty() { "Obsidian Emerald" } else { ws.ai_theme_prompt.trim() };
    let acc_opt = if ws.ai_theme_accent_hex.trim().is_empty() { None } else { Some(ws.ai_theme_accent_hex.trim()) };
    let (_, prev_json, prev_th) = synthesize_ai_theme(prev_prompt, acc_opt, ws.ai_theme_surface_mode);

    let mut surf_row = h_flex().gap(px(5.0)).flex_wrap();
    for (idx, lbl) in [(0u8, "Pitch Black"), (1, "Deep Slate"), (2, "Warm Charcoal"), (3, "Soft Light")] {
        let act = ws.ai_theme_surface_mode == idx;
        surf_row = surf_row.child(
            div()
                .h(px(26.0)).px(px(10.0)).rounded(px(5.0))
                .bg(if act { accent_soft } else { t.bg_editor })
                .border_1().border_color(if act { accent } else { t.border_hairline })
                .cursor_pointer().flex().items_center().text_size(px(10.5))
                .text_color(if act { t.text_primary } else { t.text_muted })
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| { this.ai_theme_surface_mode = idx; cx.notify(); }))
                .child(lbl),
        );
    }

    let mut vibe_row = h_flex().gap(px(5.0)).flex_wrap();
    for vibe in ["Tokyo Cyberpunk", "Matcha Forest", "Sakura Midnight", "Volcano Gold", "Stealth Obsidian", "Nord Ocean", "Warm Paper Light"] {
        let vs = vibe.to_string();
        vibe_row = vibe_row.child(
            div()
                .h(px(24.0)).px(px(8.0)).rounded(px(4.0))
                .bg(t.bg_editor).border_1().border_color(t.border_hairline)
                .cursor_pointer().hover(|s| s.border_color(accent))
                .flex().items_center().text_size(px(10.0)).text_color(t.text_secondary)
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| {
                    this.ai_theme_prompt = vs.clone();
                    this.ai_theme_accent_hex.clear();
                    this.ai_theme_surface_mode = if vs.to_ascii_lowercase().contains("light") { 3 } else { 0 };
                    this.creator_trigger_active_lab(cx);
                    cx.notify();
                }))
                .child(vibe),
        );
    }

    let custom_themes = load_all_custom_themes();
    let mut saved_row = h_flex().w_full().gap(px(6.0)).flex_wrap();
    for ct in &custom_themes {
        let cid = ct.id.clone();
        let cid_del = ct.id.clone();
        let is_active = ws.settings.theme == ct.id;
        saved_row = saved_row.child(
            h_flex()
                .h(px(28.0)).px(px(8.0)).gap(px(6.0)).rounded(px(5.0))
                .bg(if is_active { accent_soft } else { t.bg_editor })
                .border_1().border_color(if is_active { accent } else { t.border_hairline })
                .items_center().cursor_pointer()
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| { this.switch_theme(&cid); cx.notify(); }))
                .child(div().size(px(10.0)).rounded(px(3.0)).bg(ct.accent_primary))
                .child(div().text_size(px(10.5)).text_color(t.text_primary).child(ct.name.clone()))
                .child(
                    div().text_size(px(10.5)).text_color(t.text_muted).hover(|s| s.text_color(t.accent_danger))
                        .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| { cx.stop_propagation(); this.delete_custom_ai_theme(&cid_del); cx.notify(); }))
                        .child("×"),
                ),
        );
    }

    let json_copy = prev_json.clone();
    let left = v_flex()
        .flex_1().min_w_0().p(px(16.0)).gap(px(11.0)).rounded(px(10.0)).bg(t.bg_panel).border_1().border_color(t.border_hairline)
        .child(render_prompt_bar(ws, InputTarget::AiThemePrompt, &ws.ai_theme_prompt, "Describe mood, palette, or #hex (e.g. 'Midnight Matcha #34d399')...", &i18n::t("creator.create_apply"), cx))
        .child(v_flex().gap(px(4.0)).child(div().text_size(px(10.5)).text_color(t.text_muted).child(i18n::t("creator.surface_mode"))).child(surf_row))
        .child(v_flex().gap(px(4.0)).child(div().text_size(px(10.5)).text_color(t.text_muted).child(i18n::tr("Accent Color"))).child(render_accent_swatches(ws, &ws.ai_theme_accent_hex, true, cx)))
        .child(v_flex().gap(px(4.0)).child(div().text_size(px(10.5)).text_color(t.text_muted).child(i18n::t("creator.quick_vibes"))).child(vibe_row))
        .when(!custom_themes.is_empty(), |col| {
            col.child(v_flex().pt(px(4.0)).gap(px(5.0)).child(div().text_size(px(10.5)).text_color(t.text_muted).child(format!("Saved Custom Themes ({}):", custom_themes.len()))).child(saved_row))
        });

    let right = v_flex()
        .flex_1().min_w_0().gap(px(8.0))
        .child(render_mini_ide_preview(&prev_th))
        .child(
            h_flex().justify_end().gap(px(6.0)).child(
                div().h(px(26.0)).px(px(10.0)).rounded(px(5.0)).bg(t.bg_elevated).border_1().border_color(t.border_subtle)
                    .cursor_pointer().flex().items_center().text_size(px(10.5)).text_color(t.text_primary)
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(json_copy.clone()));
                        this.creator_status_line = "Copied Theme JSON to clipboard!".into();
                        cx.notify();
                    }))
                    .child(i18n::t("creator.copy_theme_json")),
            ),
        );

    h_flex().w_full().min_w_0().gap(px(16.0)).items_start().child(left).child(right)
}

fn render_lab_icon_and_pack(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let accent = theme_accent(ws);
    let accent_soft = theme_accent_soft(accent);
    let pack_mode = ws.creator_sub_tab == 1;

    let mut cat_pills = h_flex().gap(px(5.0)).flex_wrap();
    for &(cat_key, cat_lbl, _, _) in ICON_MIX_CATEGORIES {
        let act = ws.ai_icon_target_cat == cat_key;
        let k = cat_key.to_string();
        cat_pills = cat_pills.child(
            div().h(px(24.0)).px(px(8.0)).rounded(px(4.0))
                .bg(if act { accent_soft } else { t.bg_editor })
                .border_1().border_color(if act { accent } else { t.border_hairline })
                .cursor_pointer().flex().items_center().text_size(px(10.0))
                .text_color(if act { t.text_primary } else { t.text_muted })
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| { this.ai_icon_target_cat = k.clone(); cx.notify(); }))
                .child(cat_lbl),
        );
    }

    let mut style_row = h_flex().gap(px(5.0)).flex_wrap();
    for (s_lbl, kw) in [("Minimal Outline", "minimal"), ("Neon Glow", "neon glow"), ("Solid Duotone", "solid fill"), ("Cyber Sharp", "cyber bolt")] {
        let kw_s = kw.to_string();
        style_row = style_row.child(
            div().h(px(24.0)).px(px(8.0)).rounded(px(4.0))
                .bg(t.bg_editor).border_1().border_color(t.border_hairline)
                .cursor_pointer().hover(|s| s.border_color(accent))
                .flex().items_center().text_size(px(10.0)).text_color(t.text_secondary)
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| {
                    if !this.ai_icon_prompt.to_ascii_lowercase().contains(&kw_s) {
                        if !this.ai_icon_prompt.is_empty() { this.ai_icon_prompt.push(' '); }
                        this.ai_icon_prompt.push_str(&kw_s);
                    }
                    cx.notify();
                }))
                .child(s_lbl),
        );
    }

    let custom_files = list_custom_icon_files();
    let mut gallery = h_flex().gap(px(6.0)).flex_wrap();
    for (fname, fpath) in custom_files.iter().take(20) {
        let fn_apply = fname.clone();
        let fn_del = fpath.clone();
        let fn_copy = fpath.clone();
        gallery = gallery.child(
            h_flex()
                .h(px(30.0)).px(px(8.0)).gap(px(6.0)).rounded(px(6.0))
                .bg(t.bg_editor).border_1().border_color(t.border_hairline)
                .items_center().cursor_pointer().hover(|s| s.border_color(accent))
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| {
                    let cat = this.ai_icon_target_cat.clone();
                    this.settings.icon_mix_rules.insert(cat.clone(), format!("custom:{fn_apply}"));
                    this.settings.icon_mix_enabled = true;
                    let _ = this.settings.save_to(&paths::settings_file());
                    this.creator_status_line = format!("Assigned `{fn_apply}` to `{cat}`");
                    cx.notify();
                }))
                .child(img(fpath.clone()).size(px(16.0)).object_fit(gpui::ObjectFit::Contain))
                .child(div().text_size(px(10.0)).text_color(t.text_secondary).child(fname.trim_end_matches(".svg").to_string()))
                .child(
                    div().text_size(px(9.5)).text_color(t.text_muted).hover(|s| s.text_color(t.accent_emerald))
                        .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| {
                            cx.stop_propagation();
                            if let Ok(raw) = std::fs::read_to_string(&fn_copy) {
                                cx.write_to_clipboard(ClipboardItem::new_string(raw));
                                this.creator_status_line = "Copied SVG source to clipboard!".into();
                            }
                            cx.notify();
                        }))
                        .child(i18n::tr("Copy")),
                )
                .child(
                    div().text_size(px(10.5)).text_color(t.text_muted).hover(|s| s.text_color(t.accent_danger))
                        .on_mouse_down(MouseButton::Left, cx.listener(move |_this, _ev, _win, cx| {
                            cx.stop_propagation();
                            let _ = std::fs::remove_file(&fn_del);
                            cx.notify();
                        }))
                        .child("×"),
                ),
        );
    }

    // Live SVG preview path — ALWAYS shows a real SVG stage even before user saves first icon!
    let preview_svg_path = if let Some((_, p)) = custom_files.first() {
        Some(p.clone())
    } else {
        let p_prompt = if ws.ai_icon_prompt.trim().is_empty() { "neon folder" } else { ws.ai_icon_prompt.trim() };
        synthesize_and_save_ai_icon(p_prompt, &ws.ai_icon_color_hex).ok().map(|(_, path, _)| path)
    };

    let mut stage_grid = h_flex().w_full().min_w_0().gap(px(8.0)).flex_wrap();
    for &(_k, lbl, sample, is_dir) in ICON_MIX_CATEGORIES {
        let ic = ws.render_file_or_folder_icon(Path::new(sample), is_dir, false, 18.0);
        stage_grid = stage_grid.child(
            h_flex()
                .w(px(146.0)).h(px(36.0)).px(px(9.0)).gap(px(8.0)).rounded(px(6.0))
                .bg(t.bg_editor).border_1().border_color(t.border_hairline).items_center()
                .child(ic)
                .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_size(px(10.5)).text_color(t.text_primary).child(lbl)),
        );
    }

    let icon_cta_lbl = if pack_mode { "Generate 8-Pack".to_string() } else { i18n::t("creator.generate_svg") };
    let left = v_flex()
        .flex_1().min_w_0().p(px(16.0)).gap(px(11.0)).rounded(px(10.0)).bg(t.bg_panel).border_1().border_color(t.border_hairline)
        .child(
            h_flex().gap(px(6.0))
                .child(div().h(px(26.0)).px(px(10.0)).rounded(px(5.0)).bg(if !pack_mode { accent_soft } else { t.bg_editor }).border_1().border_color(if !pack_mode { accent } else { t.border_hairline }).cursor_pointer().flex().items_center().text_size(px(10.5)).text_color(t.text_primary).on_mouse_down(MouseButton::Left, cx.listener(|this, _ev, _win, cx| { this.creator_sub_tab = 0; cx.notify(); })).child(i18n::tr("Single Vector Icon (.svg)")))
                .child(div().h(px(26.0)).px(px(10.0)).rounded(px(5.0)).bg(if pack_mode { accent_soft } else { t.bg_editor }).border_1().border_color(if pack_mode { accent } else { t.border_hairline }).cursor_pointer().flex().items_center().text_size(px(10.5)).text_color(t.text_primary).on_mouse_down(MouseButton::Left, cx.listener(|this, _ev, _win, cx| { this.creator_sub_tab = 1; cx.notify(); })).child(i18n::tr("Full 8-Category Icon Pack"))),
        )
        .child(render_prompt_bar(ws, InputTarget::AiIconPrompt, &ws.ai_icon_prompt, if pack_mode { "Describe unified 8-icon pack..." } else { "Describe icon (e.g. 'neon folder', 'rust gear', 'diamond')..." }, &icon_cta_lbl, cx))
        .child(v_flex().gap(px(4.0)).child(div().text_size(px(10.5)).text_color(t.text_muted).child(i18n::tr("Stroke / Accent Color"))).child(render_accent_swatches(ws, &ws.ai_icon_color_hex, false, cx)))
        .child(v_flex().gap(px(4.0)).child(div().text_size(px(10.5)).text_color(t.text_muted).child(i18n::tr("Style Modifiers"))).child(style_row))
        .when(!pack_mode, |c| c.child(v_flex().gap(px(4.0)).child(div().text_size(px(10.5)).text_color(t.text_muted).child(i18n::tr("Assign to Category"))).child(cat_pills)))
        .when(!custom_files.is_empty(), |c| c.child(v_flex().gap(px(5.0)).pt(px(4.0)).child(div().text_size(px(10.5)).text_color(t.text_muted).child(format!("Saved SVG Library ({}):", custom_files.len()))).child(gallery)));

    let right = v_flex()
        .flex_1().min_w_0().p(px(16.0)).gap(px(12.0)).rounded(px(10.0)).bg(t.bg_panel).border_1().border_color(t.border_hairline)
        .child(div().text_size(px(12.5)).text_color(t.text_primary).child(i18n::tr("Live SVG Stage & Explorer Scale Preview")))
        .when_some(preview_svg_path, |col, p| {
            col.child(
                h_flex()
                    .w_full().p(px(16.0)).gap(px(22.0)).rounded(px(8.0)).bg(t.bg_editor).border_1().border_color(t.border_hairline)
                    .items_end().justify_center()
                    .child(v_flex().items_center().gap(px(4.0)).child(img(p.clone()).size(px(64.0)).object_fit(gpui::ObjectFit::Contain)).child(div().text_size(px(9.5)).text_color(t.text_muted).child("64px")))
                    .child(v_flex().items_center().gap(px(4.0)).child(img(p.clone()).size(px(32.0)).object_fit(gpui::ObjectFit::Contain)).child(div().text_size(px(9.5)).text_color(t.text_muted).child("32px")))
                    .child(v_flex().items_center().gap(px(4.0)).child(img(p.clone()).size(px(20.0)).object_fit(gpui::ObjectFit::Contain)).child(div().text_size(px(9.5)).text_color(t.text_muted).child("20px")))
                    .child(v_flex().items_center().gap(px(4.0)).child(img(p).size(px(16.0)).object_fit(gpui::ObjectFit::Contain)).child(div().text_size(px(9.5)).text_color(t.text_muted).child("16px"))),
            )
        })
        .child(div().text_size(px(10.5)).text_color(t.text_muted).child(i18n::tr("Live 8-Category Explorer Preview (Active Icon Mix):")))
        .child(stage_grid);

    h_flex().w_full().min_w_0().gap(px(16.0)).items_start().child(left).child(right)
}

fn render_code_preview_card(
    ws: &NakrothRootWindow,
    title: &str,
    code: String,
    save_rel_path: Option<String>,
    extra_btn: Option<(&'static str, Box<dyn Fn(&mut NakrothRootWindow, &mut Context<NakrothRootWindow>) + 'static>)>,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let accent = theme_accent(ws);
    let accent_soft = theme_accent_soft(accent);
    let copy_txt = code.clone();
    let save_code = code.clone();
    let mut actions = h_flex().gap(px(6.0)).flex_wrap().items_center();
    actions = actions.child(
        div()
            .h(px(25.0)).px(px(9.0)).rounded(px(5.0)).bg(t.bg_elevated).border_1().border_color(t.border_subtle)
            .cursor_pointer().flex().items_center().text_size(px(10.0)).text_color(t.text_primary)
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copy_txt.clone()));
                this.creator_status_line = "Copied generated output to clipboard!".into();
                cx.notify();
            }))
            .child(i18n::tr("Copy")),
    );
    if let Some(rel) = save_rel_path {
        let rel_c = rel.clone();
        actions = actions.child(
            div()
                .h(px(25.0)).px(px(9.0)).rounded(px(5.0)).bg(accent_soft).border_1().border_color(accent)
                .cursor_pointer().flex().items_center().text_size(px(10.0)).text_color(t.text_primary)
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| {
                    this.creator_write_file_to_workspace(&rel_c, &save_code, true);
                    cx.notify();
                }))
                .child(format!("Save `{rel}`")),
        );
    }
    if let Some((blbl, bfn)) = extra_btn {
        actions = actions.child(
            div()
                .h(px(25.0)).px(px(10.0)).rounded(px(5.0)).bg(theme_accent(ws)).cursor_pointer().hover(|s| s.bg(theme_accent_hover(theme_accent(ws))))
                .flex().items_center().text_size(px(10.0)).text_color(rgba(0xffffffff))
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| { bfn(this, cx); cx.notify(); }))
                .child(blbl),
        );
    }

    v_flex()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .p(px(16.0))
        .gap(px(10.0))
        .rounded(px(10.0))
        .bg(t.bg_panel)
        .border_1()
        .border_color(t.border_hairline)
        .child(
            h_flex()
                .w_full()
                .min_w_0()
                .justify_between()
                .items_center()
                .flex_wrap()
                .gap(px(6.0))
                .child(div().min_w_0().overflow_hidden().whitespace_nowrap().text_size(px(12.0)).text_color(t.text_primary).child(title.to_string()))
                .child(actions),
        )
        .child(
            div()
                .id("creator-code-preview-scroll")
                .w_full()
                .min_w_0()
                .max_h(px(380.0))
                .overflow_y_scroll()
                .overflow_x_hidden()
                .p(px(11.0))
                .rounded(px(6.0))
                .bg(t.bg_editor)
                .border_1()
                .border_color(t.border_hairline)
                .font_family(crate::resolved_mono_font("JetBrains Mono"))
                .text_size(px(10.5))
                .text_color(t.text_secondary)
                .child(code),
        )
}

// Lab 3: Brand & Logo Kit — NOW WITH REAL VISUAL SVG STAGE + PRETTY-PRINTED MULTI-LINE SVG (ZERO OVERFLOW!)
fn render_lab_brand_logo(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let accent = theme_accent(ws);
    let accent_soft = theme_accent_soft(accent);
    let name = if ws.creator_generic_prompt.trim().is_empty() { &ws.project_name } else { ws.creator_generic_prompt.trim() };
    let (logo_svg, fav_svg, banner_svg, badges_md) = synthesize_brand_logo_kit(name, &ws.ai_icon_color_hex, ws.creator_sub_tab);

    // Save live visual preview SVGs to cache so GPUI renders ACTUAL crisp vector images!
    let prev_dir = paths::app_data_dir().join("cache").join("creator-brand");
    let _ = std::fs::create_dir_all(&prev_dir);
    let logo_prev_path = prev_dir.join(format!("logo-{}.svg", ws.creator_sub_tab));
    let banner_prev_path = prev_dir.join(format!("banner-{}.svg", ws.creator_sub_tab));
    let _ = std::fs::write(&logo_prev_path, &logo_svg);
    let _ = std::fs::write(&banner_prev_path, &banner_svg);

    let pretty_code = if !ws.creator_output_text.is_empty() && ws.creator_output_lab == 3 {
        format_svg_pretty(&ws.creator_output_text)
    } else {
        format!("<!-- logo.svg -->\n{}\n\n<!-- README Badges -->\n{badges_md}", format_svg_pretty(&logo_svg))
    };

    let l_c = logo_svg.clone();
    let f_c = fav_svg.clone();
    let b_c = banner_svg.clone();

    let left = v_flex()
        .flex_1().min_w_0().p(px(16.0)).gap(px(11.0)).rounded(px(10.0)).bg(t.bg_panel).border_1().border_color(t.border_hairline)
        .child(render_prompt_bar(ws, InputTarget::CreatorPrompt, &ws.creator_generic_prompt, "Brand / Project name (e.g. 'Nakroth Cloud')...", "Generate Kit", cx))
        .child(v_flex().gap(px(4.0)).child(div().text_size(px(10.5)).text_color(t.text_muted).child(i18n::tr("Brand Color"))).child(render_accent_swatches(ws, &ws.ai_icon_color_hex, false, cx)))
        .child(
            v_flex().gap(px(4.0)).child(div().text_size(px(10.5)).text_color(t.text_muted).child(i18n::tr("Emblem Geometry"))).child(
                h_flex().gap(px(6.0)).flex_wrap().children([(0u8, "Monogram Gradient"), (1, "Diamond Emblem"), (2, "Crest Shield")].into_iter().map(|(si, sl)| {
                    let act = ws.creator_sub_tab == si;
                    div()
                        .h(px(26.0)).px(px(10.0)).rounded(px(5.0))
                        .bg(if act { accent_soft } else { t.bg_editor })
                        .border_1().border_color(if act { accent } else { t.border_hairline })
                        .cursor_pointer().flex().items_center().text_size(px(10.5)).text_color(t.text_primary)
                        .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| { this.creator_sub_tab = si; cx.notify(); }))
                        .child(sl)
                })),
            ),
        )
        .child(
            div()
                .h(px(32.0)).px(px(12.0)).rounded(px(6.0)).bg(t.bg_elevated).border_1().border_color(t.accent_emerald)
                .cursor_pointer().hover(|s| s.bg(rgba(0x11241dff))).flex().items_center().justify_center().text_size(px(11.0)).text_color(t.accent_emerald)
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| {
                    this.creator_write_file_to_workspace("assets/brand/logo.svg", &l_c, false);
                    this.creator_write_file_to_workspace("assets/brand/favicon.svg", &f_c, false);
                    this.creator_write_file_to_workspace("assets/brand/banner.svg", &b_c, true);
                    this.creator_status_line = "Exported logo.svg, favicon.svg & banner.svg to assets/brand/!".into();
                    cx.notify();
                }))
                .child(i18n::tr("Export Full Kit to `assets/brand/`")),
        );

    let visual_stage = v_flex()
        .w_full().min_w_0().p(px(14.0)).gap(px(10.0)).rounded(px(10.0)).bg(t.bg_panel).border_1().border_color(t.border_hairline)
        .child(div().text_size(px(12.0)).text_color(t.text_primary).child(i18n::tr("Live Visual Brand Preview (Logo · Favicon · Banner)")))
        .child(
            h_flex()
                .w_full().min_w_0().gap(px(12.0)).items_center().flex_wrap()
                .child(
                    v_flex().p(px(12.0)).rounded(px(8.0)).bg(t.bg_editor).border_1().border_color(t.border_hairline).items_center().gap(px(5.0))
                        .child(img(logo_prev_path.clone()).size(px(68.0)).object_fit(gpui::ObjectFit::Contain))
                        .child(div().text_size(px(9.5)).text_color(t.text_muted).child("logo.svg (64px)")),
                )
                .child(
                    v_flex().p(px(12.0)).rounded(px(8.0)).bg(t.bg_editor).border_1().border_color(t.border_hairline).items_center().gap(px(5.0))
                        .child(img(logo_prev_path).size(px(32.0)).object_fit(gpui::ObjectFit::Contain))
                        .child(div().text_size(px(9.5)).text_color(t.text_muted).child("favicon.svg (32px)")),
                )
                .child(
                    v_flex().flex_1().min_w(px(180.0)).p(px(8.0)).rounded(px(8.0)).bg(t.bg_editor).border_1().border_color(t.border_hairline).items_center().gap(px(4.0))
                        .child(img(banner_prev_path).w_full().h(px(74.0)).object_fit(gpui::ObjectFit::Contain))
                        .child(div().text_size(px(9.5)).text_color(t.text_muted).child("banner.svg (1200×400)")),
                ),
        );

    let right = v_flex()
        .flex_1().min_w_0().overflow_hidden().gap(px(12.0))
        .child(visual_stage)
        .child(render_code_preview_card(ws, "SVG Source & README Badges", pretty_code, Some("assets/brand/logo.svg".into()), None, cx));

    h_flex().w_full().min_w_0().gap(px(16.0)).items_start().child(left).child(right)
}

fn render_lab_palette_tokens(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let accent = theme_accent(ws);
    let accent_soft = theme_accent_soft(accent);
    let acc = if ws.ai_icon_color_hex.starts_with('#') { ws.ai_icon_color_hex.as_str() } else { "#e11d48" };
    let bg = if ws.ai_theme_surface_mode == 3 { "#faf9f6" } else { "#09090b" };
    let panel = if ws.ai_theme_surface_mode == 3 { "#f2efe9" } else { "#111115" };
    let fg = if ws.ai_theme_surface_mode == 3 { "#18181b" } else { "#f4f4f5" };
    let ratio_text = wcag_contrast_ratio(fg, bg);
    let ratio_acc = wcag_contrast_ratio(acc, bg);
    let badge_for = |r: f32| if r >= 7.0 { "AAA" } else if r >= 4.5 { "AA" } else if r >= 3.0 { "AA Large" } else { "Low" };

    let tokens_code = match ws.creator_sub_tab {
        1 => format!("@theme {{\n  --color-void: {bg};\n  --color-panel: {panel};\n  --color-foreground: {fg};\n  --color-accent: {acc};\n  --color-emerald: #10b981;\n  --color-amber: #f59e0b;\n  --color-danger: #ef4444;\n}}"),
        2 => format!("{{\n  \"void\": \"{bg}\",\n  \"panel\": \"{panel}\",\n  \"foreground\": \"{fg}\",\n  \"accent\": \"{acc}\",\n  \"emerald\": \"#10b981\",\n  \"amber\": \"#f59e0b\",\n  \"danger\": \"#ef4444\"\n}}"),
        _ => format!(":root {{\n  --bg-void: {bg};\n  --bg-panel: {panel};\n  --text-primary: {fg};\n  --accent-primary: {acc};\n  --accent-success: #10b981;\n  --accent-warning: #f59e0b;\n  --accent-danger: #ef4444;\n}}"),
    };

    let mut swatches_preview = h_flex().gap(px(8.0)).flex_wrap();
    for (lbl, hex) in [("Void", bg), ("Panel", panel), ("Text", fg), ("Accent", acc), ("Success", "#10b981"), ("Warning", "#f59e0b")] {
        let col = theme_core::parse_hex_rgba(hex).unwrap_or(t.accent_emerald);
        swatches_preview = swatches_preview.child(
            v_flex()
                .w(px(82.0)).p(px(6.0)).gap(px(4.0)).rounded(px(6.0)).bg(t.bg_editor).border_1().border_color(t.border_hairline)
                .child(div().w_full().h(px(26.0)).rounded(px(4.0)).bg(col))
                .child(div().text_size(px(10.0)).text_color(t.text_primary).child(lbl))
                .child(div().font_family(crate::resolved_mono_font("JetBrains Mono")).text_size(px(9.0)).text_color(t.text_muted).child(hex.to_string())),
        );
    }

    let left = v_flex()
        .flex_1().min_w_0().p(px(16.0)).gap(px(11.0)).rounded(px(10.0)).bg(t.bg_panel).border_1().border_color(t.border_hairline)
        .child(div().text_size(px(12.5)).text_color(t.text_primary).child(i18n::tr("Palette & Real-Time WCAG 2.1 Contrast")))
        .child(render_accent_swatches(ws, &ws.ai_icon_color_hex, false, cx))
        .child(swatches_preview)
        .child(
            h_flex().gap(px(8.0)).flex_wrap()
                .child(div().px(px(9.0)).py(px(4.0)).rounded(px(5.0)).bg(rgba(0x11241dff)).border_1().border_color(t.accent_emerald).text_size(px(10.5)).text_color(t.accent_emerald).child(format!("Text / Bg: {:.2}:1 ({})", ratio_text, badge_for(ratio_text))))
                .child(div().px(px(9.0)).py(px(4.0)).rounded(px(5.0)).bg(t.bg_editor).border_1().border_color(t.border_subtle).text_size(px(10.5)).text_color(t.text_primary).child(format!("Accent / Bg: {:.2}:1 ({})", ratio_acc, badge_for(ratio_acc)))),
        )
        .child(
            h_flex().gap(px(6.0)).flex_wrap().children([(0u8, "CSS Variables"), (1, "Tailwind @theme"), (2, "JSON Tokens")].into_iter().map(|(fi, fl)| {
                let act = ws.creator_sub_tab == fi;
                div().h(px(25.0)).px(px(9.0)).rounded(px(5.0)).bg(if act { accent_soft } else { t.bg_editor }).border_1().border_color(if act { accent } else { t.border_hairline }).cursor_pointer().flex().items_center().text_size(px(10.0)).text_color(t.text_primary)
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| { this.creator_sub_tab = fi; cx.notify(); }))
                    .child(fl)
            })),
        );

    let acc_apply = acc.to_string();
    let right = render_code_preview_card(
        ws,
        "Export Design Tokens",
        tokens_code,
        Some("tokens.css".into()),
        Some(("Apply as IDE Theme", Box::new(move |this, _cx| {
            this.ai_theme_accent_hex = acc_apply.clone();
            this.ai_theme_prompt = format!("Palette {acc_apply}");
            this.generate_and_apply_ai_theme();
        }))),
        cx,
    );
    h_flex().w_full().min_w_0().gap(px(16.0)).items_start().child(left).child(right)
}

// Lab 5: CSS Visual Lab — genuinely distinct interactive visual preview per preset!
fn render_lab_css_visual(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let accent = theme_accent(ws);
    let accent_soft = theme_accent_soft(accent);
    let pick_col = theme_core::parse_hex_rgba(&ws.ai_icon_color_hex).unwrap_or(accent);
    let pick_soft = Rgba { a: 0.16, ..pick_col };
    let (css_code, tw_code) = generate_css_visual(ws.creator_sub_tab, &ws.ai_icon_color_hex);
    let full_out = format!("/* CSS */\n{css_code}\n\n/* Tailwind */\n{tw_code}");

    let preview_card = match ws.creator_sub_tab {
        1 => v_flex()
            .w_full().p(px(18.0)).gap(px(8.0)).rounded(px(14.0))
            .bg(Rgba { a: 0.72, ..t.bg_elevated }).border_1().border_color(Rgba { a: 0.45, ..pick_col })
            .child(div().px(px(8.0)).py(px(2.0)).w(px(110.0)).rounded(px(99.0)).bg(pick_soft).text_size(px(9.5)).text_color(pick_col).child(i18n::tr("GLASSMORPHISM")))
            .child(div().text_size(px(15.0)).text_color(t.text_primary).child(i18n::tr("Frosted Glass Card")))
            .child(div().text_size(px(11.0)).text_color(t.text_secondary).child(i18n::tr("Translucent backdrop-blur surface with subtle tinted border."))),
        2 => v_flex()
            .w_full().p(px(18.0)).gap(px(8.0)).rounded(px(12.0))
            .bg(rgba(0x141419ff)).border_1().border_color(t.border_subtle)
            .child(div().text_size(px(15.0)).text_color(t.text_primary).child(i18n::tr("Elevated Depth Surface")))
            .child(div().text_size(px(11.0)).text_color(t.text_muted).child(i18n::tr("Crisp matte elevation with soft drop shadow & accent focus ring.")))
            .child(h_flex().gap(px(8.0)).pt(px(4.0)).child(div().px(px(10.0)).py(px(4.0)).rounded(px(5.0)).bg(pick_col).text_size(px(10.0)).text_color(rgba(0xffffffff)).child(i18n::tr("Primary Action"))).child(div().px(px(10.0)).py(px(4.0)).rounded(px(5.0)).bg(t.bg_elevated).text_size(px(10.0)).text_color(t.text_secondary).child(i18n::tr("Secondary")))),
        3 => v_flex()
            .w_full().p(px(18.0)).gap(px(8.0)).rounded(px(12.0))
            .bg(rgba(0x0b0b0fff)).border_2().border_color(pick_col)
            .child(div().text_size(px(15.0)).text_color(pick_col).child(i18n::tr("Neon Border Glow Frame")))
            .child(div().text_size(px(11.0)).text_color(t.text_secondary).child(i18n::tr("High-contrast cyber frame for hero badges, pricing cards & active panels."))),
        _ => v_flex()
            .w_full().p(px(18.0)).gap(px(8.0)).rounded(px(14.0))
            .bg(pick_soft).border_1().border_color(t.border_subtle)
            .child(div().text_size(px(10.0)).text_color(pick_col).child(i18n::tr("HERO MESH GRADIENT")))
            .child(div().text_size(px(16.0)).text_color(t.text_primary).child(i18n::tr("Launch Faster With Nakroth")))
            .child(div().text_size(px(11.0)).text_color(t.text_secondary).child(i18n::tr("Radial accent glow blended smoothly into matte obsidian dark."))),
    };

    let left = v_flex()
        .flex_1().min_w_0().p(px(16.0)).gap(px(11.0)).rounded(px(10.0)).bg(t.bg_panel).border_1().border_color(t.border_hairline)
        .child(div().text_size(px(12.5)).text_color(t.text_primary).child(i18n::tr("CSS Visual Generator")))
        .child(render_accent_swatches(ws, &ws.ai_icon_color_hex, false, cx))
        .child(
            h_flex().gap(px(6.0)).flex_wrap().children([(0u8, "Hero Gradient"), (1, "Glassmorphism"), (2, "Elevated Shadow"), (3, "Neon Border")].into_iter().map(|(si, sl)| {
                let act = ws.creator_sub_tab == si;
                div().h(px(26.0)).px(px(10.0)).rounded(px(5.0)).bg(if act { accent_soft } else { t.bg_editor }).border_1().border_color(if act { accent } else { t.border_hairline }).cursor_pointer().flex().items_center().text_size(px(10.5)).text_color(t.text_primary)
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| { this.creator_sub_tab = si; cx.notify(); }))
                    .child(sl)
            })),
        )
        .child(preview_card);

    let right = render_code_preview_card(ws, "Generated CSS & Tailwind", full_out, Some("styles-preview.css".into()), None, cx);
    h_flex().w_full().min_w_0().gap(px(16.0)).items_start().child(left).child(right)
}

fn render_lab_diagram_flow(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let accent = theme_accent(ws);
    let accent_soft = theme_accent_soft(accent);
    let code = if !ws.creator_output_text.is_empty() && ws.creator_output_lab == 7 {
        ws.creator_output_text.clone()
    } else {
        generate_mermaid_diagram(&ws.creator_generic_prompt, ws.creator_sub_tab)
    };
    let left = v_flex()
        .flex_1().min_w_0().p(px(16.0)).gap(px(11.0)).rounded(px(10.0)).bg(t.bg_panel).border_1().border_color(t.border_hairline)
        .child(render_prompt_bar(ws, InputTarget::CreatorPrompt, &ws.creator_generic_prompt, "Describe steps (e.g. 'Login -> OAuth -> Redis -> Postgres')...", "Generate Diagram", cx))
        .child(
            h_flex().gap(px(6.0)).flex_wrap().children([(0u8, "Flowchart"), (1, "Sequence"), (2, "Architecture"), (3, "ERD Database")].into_iter().map(|(di, dl)| {
                let act = ws.creator_sub_tab == di;
                div().h(px(25.0)).px(px(9.0)).rounded(px(5.0)).bg(if act { accent_soft } else { t.bg_editor }).border_1().border_color(if act { accent } else { t.border_hairline }).cursor_pointer().flex().items_center().text_size(px(10.0)).text_color(t.text_primary)
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| { this.creator_sub_tab = di; this.creator_output_text.clear(); cx.notify(); }))
                    .child(dl)
            })),
        );

    let right = render_code_preview_card(
        ws,
        "Mermaid Diagram Preview",
        code,
        Some("architecture.mmd".into()),
        None,
        cx,
    );
    h_flex().w_full().min_w_0().gap(px(16.0)).items_start().child(left).child(right)
}

fn render_lab_quick_starter(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let accent = theme_accent(ws);
    let accent_soft = theme_accent_soft(accent);
    let (fname, default_code) = generate_quick_starter(&ws.creator_generic_prompt, ws.creator_sub_tab, &ws.ai_icon_color_hex);
    let code = if !ws.creator_output_text.is_empty() && ws.creator_output_lab == 8 { ws.creator_output_text.clone() } else { default_code };
    let left = v_flex()
        .flex_1().min_w_0().p(px(16.0)).gap(px(11.0)).rounded(px(10.0)).bg(t.bg_panel).border_1().border_color(t.border_hairline)
        .child(render_prompt_bar(ws, InputTarget::CreatorPrompt, &ws.creator_generic_prompt, "App or component name (e.g. 'Coffee Shop Landing')...", "Generate Starter", cx))
        .child(
            h_flex().gap(px(6.0)).flex_wrap().children([(0u8, "HTML Landing (Go Live!)"), (1, "React/TS Component"), (2, "Rust Module"), (3, "Python FastAPI")].into_iter().map(|(ti, tl)| {
                let act = ws.creator_sub_tab == ti;
                div().h(px(26.0)).px(px(9.0)).rounded(px(5.0)).bg(if act { accent_soft } else { t.bg_editor }).border_1().border_color(if act { accent } else { t.border_hairline }).cursor_pointer().flex().items_center().text_size(px(10.0)).text_color(t.text_primary)
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| { this.creator_sub_tab = ti; this.creator_output_text.clear(); cx.notify(); }))
                    .child(tl)
            })),
        );
    let right = render_code_preview_card(ws, &format!("Starter File: {fname}"), code, Some(fname), None, cx);
    h_flex().w_full().min_w_0().gap(px(16.0)).items_start().child(left).child(right)
}

fn render_lab_api_schema(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let accent = theme_accent(ws);
    let accent_soft = theme_accent_soft(accent);
    let (sql, ts, rs, openapi) = generate_api_schema_4in1(&ws.creator_generic_prompt);
    let (code, fname) = match ws.creator_sub_tab {
        1 => (ts, "schema.types.ts"),
        2 => (rs, "models.rs"),
        3 => (openapi, "openapi.yaml"),
        _ => (sql, "migration.sql"),
    };
    let final_code = if !ws.creator_output_text.is_empty() && ws.creator_output_lab == 9 { ws.creator_output_text.clone() } else { code };
    let left = v_flex()
        .flex_1().min_w_0().p(px(16.0)).gap(px(11.0)).rounded(px(10.0)).bg(t.bg_panel).border_1().border_color(t.border_hairline)
        .child(render_prompt_bar(ws, InputTarget::CreatorPrompt, &ws.creator_generic_prompt, "Entities separated by commas (e.g. 'User, Product, Order, Payment')...", "Forge 4 Schemas", cx))
        .child(
            h_flex().gap(px(6.0)).flex_wrap().children([(0u8, "SQL CREATE TABLE"), (1, "TypeScript Interface"), (2, "Rust Struct"), (3, "OpenAPI 3.1")].into_iter().map(|(si, sl)| {
                let act = ws.creator_sub_tab == si;
                div().h(px(26.0)).px(px(9.0)).rounded(px(5.0)).bg(if act { accent_soft } else { t.bg_editor }).border_1().border_color(if act { accent } else { t.border_hairline }).cursor_pointer().flex().items_center().text_size(px(10.0)).text_color(t.text_primary)
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| { this.creator_sub_tab = si; this.creator_output_text.clear(); cx.notify(); }))
                    .child(sl)
            })),
        );
    let right = render_code_preview_card(ws, &format!("Output: {fname}"), final_code, Some(fname.into()), None, cx);
    h_flex().w_full().min_w_0().gap(px(16.0)).items_start().child(left).child(right)
}

fn render_lab_mock_regex(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let accent = theme_accent(ws);
    let accent_soft = theme_accent_soft(accent);
    let regex_mode = ws.creator_sub_tab == 4;
    let mock_code = generate_mock_dataset(&ws.creator_generic_prompt, ws.creator_sub_tab.min(3), 8);
    let sample_txt = if ws.creator_regex_sample.is_empty() {
        "Contact: admin@nakroth.dev, +6281234567890, order #NK-2026-042, ip 192.168.1.45, color #e11d48"
    } else {
        ws.creator_regex_sample.as_str()
    };
    let rx_pat = if ws.creator_generic_prompt.is_empty() { r"[\w.+-]+@[\w-]+\.[\w.-]+" } else { ws.creator_generic_prompt.as_str() };
    let rx_eval = evaluate_live_regex(rx_pat, sample_txt);

    let left = v_flex()
        .flex_1().min_w_0().p(px(16.0)).gap(px(10.0)).rounded(px(10.0)).bg(t.bg_panel).border_1().border_color(t.border_hairline)
        .child(
            h_flex().gap(px(5.0)).flex_wrap().children([(0u8, "Mock JSON"), (1, "Mock CSV"), (2, "Mock SQL"), (3, "Mock TS"), (4, "Live Regex Tester")].into_iter().map(|(mi, ml)| {
                let act = ws.creator_sub_tab == mi;
                div().h(px(25.0)).px(px(9.0)).rounded(px(5.0)).bg(if act { accent_soft } else { t.bg_editor }).border_1().border_color(if act { accent } else { t.border_hairline }).cursor_pointer().flex().items_center().text_size(px(10.0)).text_color(t.text_primary)
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| { this.switch_creator_tool(10, mi); cx.notify(); }))
                    .child(ml)
            })),
        )
        .child(render_prompt_bar(ws, InputTarget::CreatorPrompt, &ws.creator_generic_prompt, if regex_mode { "Regex pattern (e.g. \\+62\\d{9,13})..." } else { "Dataset topic (e.g. 'customers', 'orders')..." }, if regex_mode { "Evaluate Regex" } else { "Generate Mock" }, cx))
        .when(regex_mode, |c| {
            let mut presets = h_flex().gap(px(5.0)).flex_wrap();
            for (lbl, pat) in [
                ("Email", r"[\w.+-]+@[\w-]+\.[\w.-]+"),
                ("Phone ID (+62/08)", r"(\+62|08)\d{8,12}"),
                ("Order ID", r"#?[A-Z]{2}-\d{4}-\d{3}"),
                ("IPv4", r"\b(?:\d{1,3}\.){3}\d{1,3}\b"),
                ("Hex Color", r"#[0-9a-fA-F]{6}\b"),
            ] {
                let ps = pat.to_string();
                presets = presets.child(
                    div().px(px(8.0)).py(px(3.0)).rounded(px(4.0)).bg(t.bg_editor).border_1().border_color(t.border_hairline)
                        .cursor_pointer().hover(|s| s.border_color(accent)).text_size(px(9.5)).text_color(t.text_secondary)
                        .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| { this.creator_generic_prompt = ps.clone(); this.v114.creator_cursor = ps.len(); cx.notify(); }))
                        .child(lbl),
                );
            }
            let mut sample_btns = h_flex().gap(px(5.0)).flex_wrap();
            for (slbl, stxt) in [
                ("Default Mixed", "Contact: admin@nakroth.dev, +6281234567890, order #NK-2026-042, ip 192.168.1.45, color #e11d48"),
                ("Server Log", "2026-11-26 ERROR 10.0.0.12 user@corp.io status=500 #ff1f4b"),
                ("Indonesia Phone", "WA: +6281122334455 | CS: 085712345678 | Ext: 021"),
            ] {
                let st_s = stxt.to_string();
                sample_btns = sample_btns.child(
                    div().px(px(7.0)).py(px(2.5)).rounded(px(4.0)).bg(t.bg_elevated).border_1().border_color(t.border_hairline)
                        .cursor_pointer().text_size(px(9.5)).text_color(t.text_muted)
                        .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| { this.creator_regex_sample = st_s.clone(); cx.notify(); }))
                        .child(slbl),
                );
            }
            c.child(v_flex().gap(px(4.0)).child(div().text_size(px(10.0)).text_color(t.text_muted).child(i18n::tr("Regex Presets:"))).child(presets))
                .child(v_flex().gap(px(4.0)).child(div().text_size(px(10.0)).text_color(t.text_muted).child(i18n::tr("Sample Text Presets:"))).child(sample_btns))
                .child(div().p(px(8.0)).rounded(px(5.0)).bg(t.bg_editor).border_1().border_color(t.border_hairline).text_size(px(10.0)).text_color(t.text_secondary).child(sample_txt.to_string()))
        });

    let right_out = if regex_mode {
        match rx_eval {
            Ok(ms) if ms.is_empty() => format!("Pattern: /{rx_pat}/\nSample:  {sample_txt}\n\n0 matches found."),
            Ok(ms) => format!("Pattern: /{rx_pat}/\n✓ Found {} match(es):\n\n{}", ms.len(), ms.join("\n")),
            Err(e) => e,
        }
    } else if !ws.creator_output_text.is_empty() && ws.creator_output_lab == 10 {
        ws.creator_output_text.clone()
    } else {
        mock_code
    };
    let save_name = match ws.creator_sub_tab {
        1 => Some("mock_data.csv".into()),
        2 => Some("mock_seed.sql".into()),
        3 => Some("mock_data.ts".into()),
        4 => None,
        _ => Some("mock_data.json".into()),
    };
    let right = render_code_preview_card(ws, if regex_mode { "Live Regex Match Result" } else { "Generated Mock Dataset" }, right_out, save_name, None, cx);
    h_flex().w_full().min_w_0().gap(px(16.0)).items_start().child(left).child(right)
}

fn render_lab_readme_docs(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let accent = theme_accent(ws);
    let accent_soft = theme_accent_soft(accent);
    let (fname, gen) = scan_and_generate_docs(Path::new(&ws.project_path), &ws.project_name, ws.creator_sub_tab);
    let shown = if !ws.creator_output_text.is_empty() && ws.creator_output_lab == 11 { ws.creator_output_text.clone() } else { gen };
    let left = v_flex()
        .flex_1().min_w_0().p(px(16.0)).gap(px(10.0)).rounded(px(10.0)).bg(t.bg_panel).border_1().border_color(t.border_hairline)
        .child(div().text_size(px(12.5)).text_color(t.text_primary).child(i18n::tr("Workspace Auto-Scanner Docs Forge")))
        .child(div().text_size(px(10.5)).text_color(t.text_muted).child(format!("Workspace: {}", ws.project_path)))
        .child(
            h_flex().gap(px(6.0)).flex_wrap().children([(0u8, "README.md"), (1, "LICENSE (MIT)"), (2, "CHANGELOG.md")].into_iter().map(|(di, dl)| {
                let act = ws.creator_sub_tab == di;
                div().h(px(26.0)).px(px(10.0)).rounded(px(5.0)).bg(if act { accent_soft } else { t.bg_editor }).border_1().border_color(if act { accent } else { t.border_hairline }).cursor_pointer().flex().items_center().text_size(px(10.5)).text_color(t.text_primary)
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| { this.creator_sub_tab = di; this.creator_output_text.clear(); cx.notify(); }))
                    .child(dl)
            })),
        )
        .child(render_prompt_bar(ws, InputTarget::CreatorPrompt, &ws.creator_generic_prompt, "Optional extra notes to include in docs...", "Generate Docs", cx));
    let right = render_code_preview_card(ws, &format!("Preview: {fname}"), shown, Some(fname), None, cx);
    h_flex().w_full().min_w_0().gap(px(16.0)).items_start().child(left).child(right)
}

// Lab 12: Scoped Git PR & Release Notes (NEVER leaks parent drive files + 1-click git init!)
fn render_lab_git_pr(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let accent = theme_accent(ws);
    let accent_soft = theme_accent_soft(accent);
    let has_git = workspace_has_own_git_repo(Path::new(&ws.project_path));
    let shown = if !ws.creator_output_text.is_empty() && ws.creator_output_lab == 12 {
        ws.creator_output_text.clone()
    } else {
        generate_git_pr_or_release(Path::new(&ws.project_path), ws.creator_sub_tab)
    };
    let left = v_flex()
        .flex_1().min_w_0().p(px(16.0)).gap(px(10.0)).rounded(px(10.0)).bg(t.bg_panel).border_1().border_color(t.border_hairline)
        .child(div().text_size(px(12.5)).text_color(t.text_primary).child(i18n::tr("Scoped Git PR, Commit & Release Notes")))
        .child(div().text_size(px(10.5)).text_color(t.text_muted).child(if has_git {
            format!("Connected to Git repository in {}", ws.project_path)
        } else {
            format!("No local .git repository found inside {}", ws.project_path)
        }))
        .when(!has_git, |c| {
            c.child(
                div()
                    .h(px(30.0)).px(px(12.0)).rounded(px(6.0)).bg(rgba(0x11241dff)).border_1().border_color(t.accent_emerald)
                    .cursor_pointer().flex().items_center().justify_center().text_size(px(11.0)).text_color(t.accent_emerald)
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _ev, _win, cx| {
                        let mut cmd = std::process::Command::new("git");
                        cmd.arg("init").current_dir(&this.project_path);
                        #[cfg(windows)]
                        {
                            use std::os::windows::process::CommandExt;
                            cmd.creation_flags(0x0800_0000);
                        }
                        let ok = cmd.output().map(|o| o.status.success()).unwrap_or(false);
                        this.creator_status_line = if ok {
                            "Initialized Git repository in current workspace!".into()
                        } else {
                            "git init failed (ensure git is in PATH)".into()
                        };
                        this.creator_output_text.clear();
                        cx.notify();
                    }))
                    .child(i18n::tr("Initialize Git Repo (`git init`)")),
            )
        })
        .child(
            h_flex().gap(px(6.0)).flex_wrap().children([(0u8, "PR Description"), (1, "Conventional Commit"), (2, "Release Notes")].into_iter().map(|(gi, gl)| {
                let act = ws.creator_sub_tab == gi;
                div().h(px(26.0)).px(px(10.0)).rounded(px(5.0)).bg(if act { accent_soft } else { t.bg_editor }).border_1().border_color(if act { accent } else { t.border_hairline }).cursor_pointer().flex().items_center().text_size(px(10.5)).text_color(t.text_primary)
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| { this.creator_sub_tab = gi; this.creator_output_text.clear(); cx.notify(); }))
                    .child(gl)
            })),
        )
        .child(render_prompt_bar(ws, InputTarget::CreatorPrompt, &ws.creator_generic_prompt, "Optional PR notes or version tag (e.g. 'v1.2.0')...", "Refresh / Polish", cx));

    let right = render_code_preview_card(ws, "Generated Git Output", shown, None, None, cx);
    h_flex().w_full().min_w_0().gap(px(16.0)).items_start().child(left).child(right)
}

fn render_lab_skill_rule(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let accent = theme_accent(ws);
    let accent_soft = theme_accent_soft(accent);
    let (fname, gen) = generate_skill_or_rule(&ws.creator_generic_prompt, ws.creator_sub_tab);
    let shown = if !ws.creator_output_text.is_empty() && ws.creator_output_lab == 13 { ws.creator_output_text.clone() } else { gen };
    let left = v_flex()
        .flex_1().min_w_0().p(px(16.0)).gap(px(10.0)).rounded(px(10.0)).bg(t.bg_panel).border_1().border_color(t.border_hairline)
        .child(render_prompt_bar(ws, InputTarget::CreatorPrompt, &ws.creator_generic_prompt, "Describe agent skill or rule (e.g. 'Rust GPUI Performance Auditor')...", "Forge Skill", cx))
        .child(
            h_flex().gap(px(6.0)).flex_wrap().children([(0u8, "SKILL.md"), (1, "AGENTS.md Rules"), (2, "Custom Slash Prompt")].into_iter().map(|(si, sl)| {
                let act = ws.creator_sub_tab == si;
                div().h(px(26.0)).px(px(10.0)).rounded(px(5.0)).bg(if act { accent_soft } else { t.bg_editor }).border_1().border_color(if act { accent } else { t.border_hairline }).cursor_pointer().flex().items_center().text_size(px(10.5)).text_color(t.text_primary)
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| { this.creator_sub_tab = si; this.creator_output_text.clear(); cx.notify(); }))
                    .child(sl)
            })),
        );
    let save_path = if ws.creator_sub_tab == 1 { "AGENTS.md".to_string() } else { format!(".nakroth/skills/{fname}") };
    let right = render_code_preview_card(ws, &format!("Artifact: {save_path}"), shown, Some(save_path), None, cx);
    h_flex().w_full().min_w_0().gap(px(16.0)).items_start().child(left).child(right)
}

fn render_lab_fleet_blueprint(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let squads: [(&str, &str, &[(&str, u32)]); 4] = [
        ("Fullstack Squad (3 Lanes)", "Architect + Frontend UI + Backend & Tests", &[("Architect · Claude", 0xe87d52ff), ("Frontend · Gemini", 0x14b8a6ff), ("Backend · Codex", 0x10b981ff)]),
        ("Security & Bug Audit Trio", "Static Auditor + Exploit Verifier + Patch Engineer", &[("Auditor · Claude", 0xe87d52ff), ("Verifier · OMP", 0xa855f7ff), ("Patcher · Codex", 0x10b981ff)]),
        ("Fast Refactor & QA Duo", "Core Refactor + Regression Test Suite", &[("Refactor · Claude", 0xe87d52ff), ("QA Tests · OMP", 0xa855f7ff)]),
        ("UI & Live Web Pair", "Design & CSS + JS/API Integration", &[("UI Designer · Gemini", 0x14b8a6ff), ("API Builder · Claude", 0xe87d52ff)]),
    ];

    let mut grid = h_flex().w_full().min_w_0().gap(px(12.0)).flex_wrap();
    for (sidx, (sname, sdesc, members)) in squads.iter().enumerate() {
        let mut pills = h_flex().gap(px(6.0)).flex_wrap();
        for &(m_lbl, dot_col) in *members {
            pills = pills.child(
                h_flex().px(px(8.0)).py(px(3.5)).gap(px(5.0)).rounded(px(5.0)).bg(t.bg_editor).border_1().border_color(t.border_hairline).items_center()
                    .child(div().size(px(6.0)).rounded(px(3.0)).bg(rgba(dot_col)))
                    .child(div().text_size(px(10.0)).text_color(t.text_secondary).child(m_lbl)),
            );
        }
        grid = grid.child(
            v_flex()
                .w(px(340.0)).p(px(16.0)).gap(px(10.0)).rounded(px(10.0)).bg(t.bg_panel).border_1().border_color(t.border_hairline)
                .child(div().text_size(px(13.5)).text_color(t.text_primary).child(*sname))
                .child(div().text_size(px(11.0)).text_color(t.text_muted).child(*sdesc))
                .child(pills)
                .child(
                    div()
                        .mt(px(4.0)).h(px(30.0)).px(px(12.0)).rounded(px(6.0))
                        .bg(t.bg_elevated).border_1().border_color(theme_accent(ws))
                        .cursor_pointer().hover(|s| s.bg(theme_accent(ws)))
                        .flex().items_center().justify_center().text_size(px(10.5)).text_color(rgba(0xffffffff))
                        .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| { this.creator_launch_fleet_blueprint(sidx, cx); cx.notify(); }))
                        .child(i18n::tr("Launch Squad in Fleet →")),
                ),
        );
    }
    grid
}

fn render_lab_vault(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let accent = theme_accent(ws);
    let versions = crate::v114_features::load_creator_versions(Path::new(&ws.project_path));

    let mut versions_list = v_flex().w_full().min_w_0().gap(px(6.0));
    if versions.is_empty() {
        versions_list = versions_list.child(
            div()
                .text_size(px(11.0))
                .text_color(t.text_muted)
                .child(i18n::tr("No workflow or artifact versions saved yet. Every file, skill, rule, or config written by Creator Mode is automatically versioned here with 1-click rollback.")),
        );
    } else {
        for rec in versions.iter().rev().take(16) {
            let vid = rec.id.clone();
            let vid_diff = rec.id.clone();
            let rel_open = rec.rel_path.clone();
            let is_virtual = rec.rel_path.starts_with("nakroth://");
            let diff_open = ws.v114.creator_diff_open_id.as_deref() == Some(rec.id.as_str());
            let age = acp_client::sync::format_relative_age(rec.created_epoch_secs);
            let status_txt = if rec.rolled_back {
                "Rolled back".to_string()
            } else if rec.existed_before {
                format!("v{} · modified · {} B · {age}", rec.version, rec.new_size_bytes)
            } else {
                format!("v{} · created · {} B · {age}", rec.version, rec.new_size_bytes)
            };
            let mut card = v_flex()
                .w_full()
                .min_w_0()
                .px(px(10.0))
                .py(px(7.0))
                .gap(px(7.0))
                .rounded(px(7.0))
                .bg(t.bg_editor)
                .border_1()
                .border_color(if rec.rolled_back {
                    t.border_hairline
                } else {
                    t.border_subtle
                })
                .child(
                    h_flex()
                        .w_full()
                        .min_w_0()
                        .gap(px(10.0))
                        .items_center()
                        .justify_between()
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .gap(px(8.0))
                                .items_center()
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .px(px(6.0))
                                        .py(px(2.0))
                                        .rounded(px(4.0))
                                        .bg(if rec.rolled_back {
                                            t.bg_elevated
                                        } else {
                                            theme_accent_soft(accent)
                                        })
                                        .text_size(px(10.0))
                                        .text_color(if rec.rolled_back { t.text_muted } else { accent })
                                        .child(format!("v{}", rec.version)),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .text_size(px(11.5))
                                                .text_color(t.text_primary)
                                                .overflow_hidden()
                                                .whitespace_nowrap()
                                                .child(rec.rel_path.clone()),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(9.5))
                                                .text_color(t.text_muted)
                                                .overflow_hidden()
                                                .whitespace_nowrap()
                                                .child(format!("{} · {}", rec.label, status_txt)),
                                        ),
                                ),
                        )
                        .child(
                            h_flex()
                                .flex_shrink_0()
                                .gap(px(6.0))
                                .items_center()
                                .child(
                                    div()
                                        .h(px(24.0))
                                        .px(px(8.0))
                                        .rounded(px(5.0))
                                        .bg(if diff_open { theme_accent_soft(accent) } else { t.bg_elevated })
                                        .border_1()
                                        .border_color(if diff_open { accent } else { t.border_hairline })
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .text_size(px(10.0))
                                        .text_color(if diff_open { t.text_primary } else { t.text_secondary })
                                        .hover(|s| s.text_color(t.text_primary))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, _win, cx| {
                                                if this.v114.creator_diff_open_id.as_deref() == Some(vid_diff.as_str()) {
                                                    this.v114.creator_diff_open_id = None;
                                                } else {
                                                    this.v114.creator_diff_open_id = Some(vid_diff.clone());
                                                }
                                                cx.notify();
                                            }),
                                        )
                                        .child(if diff_open { i18n::tr("Hide Diff") } else { i18n::tr("Diff") }),
                                )
                                .when(!is_virtual, |el| {
                                    el.child(
                                        div()
                                            .h(px(24.0))
                                            .px(px(8.0))
                                            .rounded(px(5.0))
                                            .bg(t.bg_elevated)
                                            .border_1()
                                            .border_color(t.border_hairline)
                                            .cursor_pointer()
                                            .flex()
                                            .items_center()
                                            .text_size(px(10.0))
                                            .text_color(t.text_secondary)
                                            .hover(|s| s.text_color(t.text_primary))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _ev, _win, cx| {
                                                    let p = std::path::PathBuf::from(&this.project_path).join(&rel_open);
                                                    if p.is_file() {
                                                        this.mode = theme_core::WorkspaceMode::Editor;
                                                        this.open_path_in_editor(p, None);
                                                    } else {
                                                        this.settings_status_toast = format!("File `{rel_open}` no longer exists on disk");
                                                    }
                                                    cx.notify();
                                                }),
                                            )
                                            .child(i18n::tr("Open")),
                                    )
                                })
                                .child(
                                    div()
                                        .h(px(24.0))
                                        .px(px(9.0))
                                        .rounded(px(5.0))
                                        .bg(if rec.rolled_back {
                                            t.bg_panel
                                        } else {
                                            theme_accent_soft(accent)
                                        })
                                        .border_1()
                                        .border_color(if rec.rolled_back {
                                            t.border_hairline
                                        } else {
                                            accent
                                        })
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .text_size(px(10.0))
                                        .text_color(if rec.rolled_back { t.text_muted } else { t.text_primary })
                                        .hover(|s| s.bg(accent).text_color(theme_on_accent(accent)))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, _win, cx| {
                                                this.creator_rollback_version(&vid);
                                                cx.notify();
                                            }),
                                        )
                                        .child(if rec.rolled_back {
                                            i18n::tr("Restore Again")
                                        } else {
                                            i18n::tr("↺ Rollback")
                                        }),
                                ),
                        ),
                );
            if diff_open {
                let diff_lines = crate::v114_features::compute_compact_diff_lines(
                    rec.previous_content.as_deref(),
                    &rec.new_content_preview,
                );
                let mono = crate::resolved_mono_font("JetBrains Mono");
                let mut diff_box = v_flex()
                    .w_full()
                    .p(px(8.0))
                    .gap(px(2.0))
                    .rounded(px(5.0))
                    .bg(t.bg_void)
                    .border_1()
                    .border_color(t.border_hairline);
                for (kind, line_txt) in diff_lines {
                    let (fg, bg) = match kind {
                        '-' => (t.accent_danger, rgba(0xef444418)),
                        '+' => (t.accent_emerald, rgba(0x10b98118)),
                        _ => (t.text_muted, rgba(0x00000000)),
                    };
                    diff_box = diff_box.child(
                        div()
                            .w_full()
                            .px(px(6.0))
                            .py(px(1.5))
                            .rounded(px(3.0))
                            .bg(bg)
                            .font_family(mono.clone())
                            .text_size(px(10.0))
                            .text_color(fg)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(format!("{kind} {line_txt}")),
                    );
                }
                card = card.child(diff_box);
            }
            versions_list = versions_list.child(card);
        }
    }

    let mut hist_grid = h_flex().w_full().min_w_0().gap(px(8.0)).flex_wrap();
    if ws.ai_creator_history.is_empty() {
        hist_grid = hist_grid.child(div().text_size(px(11.0)).text_color(t.text_muted).child(i18n::tr("No creations recorded in this session yet. Generate a Theme, Icon, Logo, Diagram, or Skill to A/B compare here.")));
    } else {
        for (hidx, item) in ws.ai_creator_history.iter().enumerate().rev().take(12) {
            let swatch = theme_core::parse_hex_rgba(&item.accent_hex).unwrap_or(accent);
            let meta = format!("{} · {}", item.kind, item.model_used);
            hist_grid = hist_grid.child(
                h_flex()
                    .w(px(240.0)).p(px(10.0)).gap(px(9.0)).rounded(px(7.0)).bg(t.bg_editor).border_1().border_color(t.border_hairline)
                    .cursor_pointer().hover(|s| s.border_color(accent)).items_center()
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| { this.creator_apply_history_item(hidx); cx.notify(); }))
                    .child(div().size(px(16.0)).flex_shrink_0().rounded(px(4.0)).bg(swatch))
                    .child(
                        v_flex().flex_1().min_w_0()
                            .child(div().text_size(px(11.0)).text_color(t.text_primary).overflow_hidden().whitespace_nowrap().child(item.title.clone()))
                            .child(div().text_size(px(9.5)).text_color(t.text_muted).overflow_hidden().whitespace_nowrap().child(meta)),
                    ),
            );
        }
    }

    let mut looks_grid = h_flex().w_full().min_w_0().gap(px(8.0)).flex_wrap();
    if ws.settings.workspace_look_presets.is_empty() {
        looks_grid = looks_grid.child(div().text_size(px(11.0)).text_color(t.text_muted).child(i18n::tr("Click '+ Save Look' in the top bar to save your active Theme + Icon Pack + Icon Mixer bundle.")));
    } else {
        for (pidx, preset) in ws.settings.workspace_look_presets.iter().enumerate() {
            looks_grid = looks_grid.child(
                h_flex()
                    .h(px(34.0)).px(px(11.0)).gap(px(8.0)).rounded(px(6.0)).bg(t.bg_editor).border_1().border_color(t.border_subtle)
                    .cursor_pointer().hover(|s| s.border_color(accent)).items_center()
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| { this.apply_workspace_look_preset(pidx); cx.notify(); }))
                    .child(div().text_size(px(11.0)).text_color(t.text_primary).child(preset.name.clone()))
                    .child(div().text_size(px(9.5)).text_color(t.text_muted).child(preset.theme_id.clone()))
                    .child(
                        div().text_size(px(11.0)).text_color(t.text_muted).hover(|s| s.text_color(t.accent_danger))
                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| {
                                cx.stop_propagation();
                                if pidx < this.settings.workspace_look_presets.len() {
                                    this.settings.workspace_look_presets.remove(pidx);
                                    let _ = this.settings.save_to(&paths::settings_file());
                                }
                                cx.notify();
                            }))
                            .child("×"),
                    ),
            );
        }
    }

    v_flex()
        .w_full().min_w_0().gap(px(14.0))
        .child(
            v_flex()
                .w_full()
                .p(px(16.0))
                .gap(px(9.0))
                .rounded(px(10.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_hairline)
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_size(px(13.0))
                                .text_color(t.text_primary)
                                .child(i18n::tr("Workflow & Artifact Versioning (1-Click Rollback)")),
                        )
                        .child(
                            div()
                                .text_size(px(10.0))
                                .text_color(t.text_muted)
                                .child(format!("{} snapshots · .nakroth/creator-versions.json", versions.len())),
                        ),
                )
                .child(versions_list),
        )
        .child(v_flex().w_full().p(px(16.0)).gap(px(9.0)).rounded(px(10.0)).bg(t.bg_panel).border_1().border_color(t.border_hairline).child(div().text_size(px(13.0)).text_color(t.text_primary).child(i18n::tr("A/B Compare History"))).child(hist_grid))
        .child(v_flex().w_full().p(px(16.0)).gap(px(9.0)).rounded(px(10.0)).bg(t.bg_panel).border_1().border_color(t.border_hairline).child(div().text_size(px(13.0)).text_color(t.text_primary).child(i18n::tr("Saved Workspace Look Presets"))).child(looks_grid))
}

#[cfg(test)]
mod tests {
    use crate::creative_ai::{synthesize_brand_logo_kit, wcag_contrast_ratio};
    use super::{evaluate_live_regex, format_svg_pretty, generate_api_schema_4in1, generate_mock_dataset, CREATOR_LABS};

    #[::core::prelude::v1::test]
    fn regex_diagram_and_dataset_drafts_are_isolated() {
        let mut drafts = super::PromptDrafts::default();
        let mut text = "orders".to_string();
        drafts.switch(&mut text, (10, 0), (10, 2));
        assert_eq!(text, "orders");
        drafts.switch(&mut text, (10, 2), (10, 4));
        assert!(text.is_empty());
        text.push_str(r"\d+");
        drafts.switch(&mut text, (10, 4), (7, 0));
        assert!(text.is_empty());
        text.push_str("A -> B");
        drafts.switch(&mut text, (7, 0), (10, 0));
        assert_eq!(text, "orders");
        drafts.switch(&mut text, (10, 0), (10, 4));
        assert_eq!(text, r"\d+");
        drafts.switch(&mut text, (10, 4), (7, 0));
        assert_eq!(text, "A -> B");
    }

    #[::core::prelude::v1::test]
    fn api_schema_4in1_and_mock_and_regex_and_wcag_work() {
        assert_eq!(CREATOR_LABS.len(), 15);
        let (sql, ts, rs, oa) = generate_api_schema_4in1("User, Order");
        assert!(sql.contains("CREATE TABLE IF NOT EXISTS users"));
        assert!(ts.contains("export interface Order"));
        assert!(rs.contains("pub struct User"));
        assert!(oa.contains("/api/v1/orders"));

        let json_mock = generate_mock_dataset("orders", 0, 5);
        assert!(json_mock.starts_with('[') && json_mock.contains("@nakroth.dev"));
        let csv_mock = generate_mock_dataset("orders", 1, 4);
        assert!(csv_mock.starts_with("id,name,email"));

        let matches = evaluate_live_regex(r"[\w.+-]+@[\w-]+\.[\w.-]+", "hi a@b.com and c@d.dev").unwrap();
        assert_eq!(matches.len(), 2);

        let ratio = wcag_contrast_ratio("#ffffff", "#09090b");
        assert!(ratio > 15.0);

        let (logo, fav, banner, badges) = synthesize_brand_logo_kit("Nakroth", "#e11d48", 0);
        assert!(format_svg_pretty(&logo).contains('\n'));
        assert!(fav.contains("<svg") && banner.contains("Nakroth") && badges.contains("shields.io"));
    }
}
