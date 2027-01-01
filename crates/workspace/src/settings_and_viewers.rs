use agent_panel::idle::MascotSkin;
use agent_panel::sound::VoicePack;
use flux_viewers::fluxdoc::{AlertKind, FluxBlock, FluxDocument};
use flux_viewers::notebook::NotebookDocument;
use gpui::{div, img, prelude::*, px, rgba, svg, ClipboardItem, Context, Div, MouseButton, MouseMoveEvent, Rgba};
use review_view::{FileReviewSession, HunkDecision};
use settings_core::UiDensity;
use theme_core::{ProjectColorPalette, ProjectIdentityColor};
use ui::{h_flex, kbd_badge, v_flex, AnimatedSceneKind};

use crate::crash::SettingsTab;
use crate::{InputTarget, NakrothRootWindow};

pub fn blend_tint(base: Rgba, accent: Rgba, ratio: f32) -> Rgba {
    let r = ratio.clamp(0.0, 1.0);
    Rgba {
        r: base.r * (1.0 - r) + accent.r * r,
        g: base.g * (1.0 - r) + accent.g * r,
        b: base.b * (1.0 - r) + accent.b * r,
        a: base.a,
    }
}

/// Clean Split Settings View (Exact Screenshot 1 Navigation Layout):
/// Left Sidebar: `SETTINGS` (`General`, `Code Editor`, `Theme`, `Icons`, `Shortcuts`) + Agent/System section.
/// Right Pane: Spacious interactive controls persisted directly to `settings.json`.
pub fn render_settings_center_tab(
    ws: &NakrothRootWindow,
    active_tab: SettingsTab,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();

    let q = ws.settings_search_query.trim().to_ascii_lowercase();
    let search_focused = ws.input_target == InputTarget::SettingsSearch;
    let total_mcp = ws.discovered_mcp_servers.len();
    let enabled_mcp = ws
        .discovered_mcp_servers
        .iter()
        .filter(|s| !ws.settings.disabled_mcp_servers.iter().any(|d| d == &s.name))
        .count();
    let total_skills = ws.discovered_global_skills_total.max(ws.discovered_global_skills.len());
    let enabled_skills = ws
        .discovered_global_skills
        .iter()
        .filter(|s| {
            !ws.settings
                .disabled_skills
                .iter()
                .any(|d| d.eq_ignore_ascii_case(&s.name))
        })
        .count();

    let nav_row = |tab_kind: SettingsTab,
                   label: String,
                   icon: &'static str,
                   badge: Option<String>,
                   cx: &mut Context<NakrothRootWindow>| {
        let active = active_tab == tab_kind;
        let mut row = h_flex()
            .w_full()
            .h(px(ws.density_row_h(34.0)))
            .px(px(10.0))
            .gap(px(10.0))
            .rounded(px(6.0))
            .bg(if active { palette.subtle_bg } else { Rgba { a: 0.0, ..t.bg_panel } })
            .border_1()
            .border_color(if active { palette.primary } else { Rgba { a: 0.0, ..t.bg_panel } })
            .cursor_pointer()
            .hover(|s| s.bg(t.bg_elevated))
            .items_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    this.open_settings_tab(tab_kind);
                    cx.notify();
                }),
            )
            .child(
                svg()
                    .path(icon)
                    .size(px(15.0))
                    .text_color(if active { palette.primary } else { t.text_muted }),
            )
            .child(
                div()
                    .flex_1()
                    .text_size(px(13.0))
                    .text_color(if active {
                        t.text_primary
                    } else {
                        t.text_secondary
                    })
                    .child(label),
            );
        if let Some(b) = badge {
            row = row.child(div().text_size(px(11.0)).text_color(t.text_muted).child(b));
        }
        row
    };

    let mut tab_rail = v_flex()
        .id("settings-left-rail-scroll")
        .w(px(236.0))
        .h_full()
        .min_h_0()
        .overflow_y_scroll()
        .bg(t.bg_panel)
        .border_r_1()
        .border_color(t.border_hairline)
        .px(px(14.0))
        .py(px(16.0))
        .gap(px(4.0))
        .child(
            h_flex()
                .w_full()
                .px(px(6.0))
                .pb(px(8.0))
                .justify_between()
                .items_center()
                .child(
                    div()
                        .text_size(px(15.0))
                        .text_color(t.text_primary)
                        .child(i18n::t("settings.title")),
                )
                .child(
                    h_flex()
                        .px(px(8.0))
                        .py(px(3.0))
                        .gap(px(4.0))
                        .rounded(px(5.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(t.border_subtle)
                        .cursor_pointer()
                        .hover(|s| s.border_color(palette.primary))
                        .text_size(px(11.0))
                        .text_color(t.text_secondary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.settings_open = false;
                                cx.notify();
                            }),
                        )
                        .child(i18n::t("settings.back")),
                ),
        )
        .child(
            h_flex()
                .h(px(30.0))
                .w_full()
                .mb(px(8.0))
                .px(px(8.0))
                .gap(px(6.0))
                .rounded(px(6.0))
                .bg(t.bg_editor)
                .border_1()
                .border_color(if search_focused { palette.primary } else { t.border_subtle })
                .items_center()
                .cursor_text()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.input_target = InputTarget::SettingsSearch;
                        cx.notify();
                    }),
                )
                .child(svg().path("fluxicon/search.svg").size(px(12.5)).text_color(t.text_muted))
                .child(
                    div()
                        .flex_1()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_size(px(11.5))
                        .text_color(if ws.settings_search_query.is_empty() {
                            t.text_muted
                        } else {
                            t.text_primary
                        })
                        .child(if ws.settings_search_query.is_empty() {
                            if search_focused {
                                "│ Search settings".to_string()
                            } else {
                                "Search settings".to_string()
                            }
                        } else if search_focused {
                            format!("{}│", ws.settings_search_query)
                        } else {
                            ws.settings_search_query.clone()
                        }),
                ),
        );

    const SETTINGS_SEARCH_INDEX: &[(&str, SettingsTab, &str)] = &[
        ("Language & Locale", SettingsTab::General, "english indonesia mandarin chinese 中文 locale"),
        ("UI Density", SettingsTab::General, "compact comfortable spacious density spacing"),
        ("Auto-Save", SettingsTab::General, "autosave delay save automatically"),
        ("Chat Mode & Directory", SettingsTab::General, "separate chat editor threads folder directory idle stop"),
        ("Custom Chat Instructions", SettingsTab::General, "system prompt instructions chat"),
        ("Notifications & Audio", SettingsTab::General, "notifications alerts sound chimes memtrim ram"),
        ("Open settings.json / Reset", SettingsTab::General, "json config file reset defaults"),
        ("Editor Font Family & Size", SettingsTab::EditorAndLsp, "font family size line height typography"),
        ("Tab Size & Indentation", SettingsTab::EditorAndLsp, "tab size spaces indent"),
        ("Minimap / Word Wrap / Line Numbers", SettingsTab::EditorAndLsp, "minimap wrap line numbers sticky scroll"),
        ("Format on Save / Brackets / Cursor", SettingsTab::EditorAndLsp, "format save brackets trim whitespace cursor"),
        ("Language Servers (LSP)", SettingsTab::EditorAndLsp, "lsp rust-analyzer pyright typescript gopls clangd zls lua update install"),
        ("Color Theme & Import .json", SettingsTab::AppearanceAndTheme, "theme color dark light vscode import json swatch"),
        ("UI Font Family & Size", SettingsTab::AppearanceAndTheme, "ui font size interface"),
        ("Project Color / Backdrop / Glass", SettingsTab::AppearanceAndTheme, "project color backdrop scene aurora rain liquid glass"),
        ("Mascot Skin & Voice Pack", SettingsTab::AppearanceAndTheme, "mascot nakroth voice executioner dimension breaker"),
        ("File Icon Pack / Material Icons", SettingsTab::Icons, "icon pack material vscode icons vsix mixer"),
        ("Computer Use (Win32 Desktop, Screen, Mouse, Keyboard, Clipboard)", SettingsTab::ComputerUse, "computer use win32 automation screen capture mouse keyboard clipboard window blocked apps safety"),
        ("Discord Rich Presence", SettingsTab::General, "discord rpc rich presence playing nakroth privacy"),
        ("Keyboard Shortcuts & Rebind", SettingsTab::KeyboardShortcuts, "keybindings hotkeys rebind shortcut"),
        ("AI Agents (Claude, Codex, Gemini)", SettingsTab::AiAgentsAndAcp, "agent claude codex opencode gemini cli"),
        ("API Keys & BYOK Connections", SettingsTab::ByomAndConnections, "api key openai anthropic byok connection model"),
        ("MCP Servers", SettingsTab::McpComputerUseRelay, "mcp server connector tools stdio http"),
        ("Skills & SKILL.md Packs", SettingsTab::Skills, "skills skill.md claude codex antigravity omp project create"),
        ("Phone Connection / Mobile Relay", SettingsTab::PhoneConnection, "phone qr mobile relay"),
        ("Integrated Terminal & Shell Profile", SettingsTab::TerminalAndRemoteSsh, "terminal shell powershell bash cmd wsl font cursor scrollback ghostty"),
        ("Remote SSH & WSL2", SettingsTab::TerminalAndRemoteSsh, "ssh config wsl distro remote"),
        ("About Nakroth & Updates", SettingsTab::About, "version update logs config folder system info toolchain"),
    ];

    let tab_matches_query = |tab_kind: SettingsTab, label: &str| -> bool {
        if q.is_empty() {
            return true;
        }
        if label.to_ascii_lowercase().contains(&q) {
            return true;
        }
        SETTINGS_SEARCH_INDEX.iter().any(|(title, tab, kw)| {
            *tab == tab_kind
                && (title.to_ascii_lowercase().contains(&q) || kw.to_ascii_lowercase().contains(&q))
        })
    };

    if !q.is_empty() {
        let mut quick_hits = v_flex().gap(px(2.0)).pb(px(6.0));
        let mut hit_count = 0usize;
        for &(title, target_tab, kw) in SETTINGS_SEARCH_INDEX {
            if title.to_ascii_lowercase().contains(&q) || kw.to_ascii_lowercase().contains(&q) {
                hit_count += 1;
                if hit_count <= 7 {
                    quick_hits = quick_hits.child(
                        div()
                            .w_full()
                            .px(px(8.0))
                            .py(px(4.0))
                            .rounded(px(5.0))
                            .bg(if active_tab == target_tab {
                                palette.subtle_bg
                            } else {
                                t.bg_editor
                            })
                            .cursor_pointer()
                            .hover(|s| s.bg(t.bg_elevated))
                            .text_size(px(11.0))
                            .text_color(t.text_primary)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    this.open_settings_tab(target_tab);
                                    cx.notify();
                                }),
                            )
                            .child(title),
                    );
                }
            }
        }
        if hit_count > 0 {
            tab_rail = tab_rail
                .child(
                    div()
                        .px(px(8.0))
                        .pb(px(2.0))
                        .text_size(px(10.0))
                        .text_color(palette.primary)
                        .child(format!("MATCHES ({hit_count})")),
                )
                .child(quick_hits)
                .child(div().my(px(4.0)).h(px(1.0)).w_full().bg(t.border_hairline));
        }
    }

    let localized_tab_label = |tab_kind: SettingsTab, fallback: &str| -> String {
        let key = match tab_kind {
            SettingsTab::General => "settings.general",
            SettingsTab::AppearanceAndTheme => "settings.appearance",
            SettingsTab::EditorAndLsp => "settings.editor_lsp",
            SettingsTab::Icons => "settings.icons",
            SettingsTab::ComputerUse => "Computer Use",
            SettingsTab::AiAgentsAndAcp => "settings.agents_acp",
            SettingsTab::ByomAndConnections => "settings.byom",
            SettingsTab::TerminalAndRemoteSsh => "settings.terminal_ssh",
            SettingsTab::McpComputerUseRelay => "settings.mcp_servers",
            SettingsTab::Skills => "settings.skills",
            SettingsTab::PhoneConnection => "settings.phone",
            SettingsTab::KeyboardShortcuts => "settings.shortcuts",
            SettingsTab::About => "settings.about",
        };
        let translated = i18n::t(key);
        if translated == key {
            fallback.to_string()
        } else {
            translated
        }
    };

    tab_rail = tab_rail.child(
        div()
            .px(px(8.0))
            .pb(px(4.0))
            .text_size(px(10.5))
            .text_color(t.text_muted)
            .child(i18n::t("settings.sec_editor")),
    );

    for &(tab_kind, label, icon) in SettingsTab::nav_primary() {
        let disp = localized_tab_label(tab_kind, label);
        if !tab_matches_query(tab_kind, label) && !tab_matches_query(tab_kind, &disp) {
            continue;
        }
        tab_rail = tab_rail.child(nav_row(tab_kind, disp, icon, None, cx));
    }

    tab_rail = tab_rail
        .child(div().my(px(8.0)).h(px(1.0)).w_full().bg(t.border_hairline))
        .child(
            div()
                .px(px(8.0))
                .pb(px(4.0))
                .text_size(px(10.5))
                .text_color(t.text_muted)
                .child(i18n::t("settings.sec_ai")),
        );

    for &(tab_kind, label, icon) in SettingsTab::nav_agents_and_system() {
        let disp = localized_tab_label(tab_kind, label);
        if !tab_matches_query(tab_kind, label) && !tab_matches_query(tab_kind, &disp) {
            continue;
        }
        let badge = if tab_kind == SettingsTab::McpComputerUseRelay && total_mcp > 0 {
            Some(format!("{enabled_mcp}/{total_mcp}"))
        } else if tab_kind == SettingsTab::Skills && total_skills > 0 {
            Some(format!("{enabled_skills}/{total_skills}"))
        } else if tab_kind == SettingsTab::ComputerUse {
            Some(if ws.computer_use.ensure_allowed().is_ok() {
                "ON".to_string()
            } else {
                "OFF".to_string()
            })
        } else {
            None
        };
        tab_rail = tab_rail.child(nav_row(tab_kind, disp, icon, badge, cx));
    }

    let body = match active_tab {
        SettingsTab::General => render_settings_general(ws, cx),
        SettingsTab::AppearanceAndTheme => render_settings_appearance(ws, cx),
        SettingsTab::EditorAndLsp => render_settings_editor_lsp(ws, cx),
        SettingsTab::Icons => render_settings_icons(ws, cx),
        SettingsTab::ComputerUse => render_settings_computer_use(ws, cx),
        SettingsTab::AiAgentsAndAcp => crate::settings_agents::render_settings_ai_agents_v2(ws, cx),
        SettingsTab::ByomAndConnections => crate::settings_agents::render_settings_connections_v2(ws, cx),
        SettingsTab::TerminalAndRemoteSsh => render_settings_ssh_wsl(ws, cx),
        SettingsTab::McpComputerUseRelay => crate::settings_agents::render_settings_connectors_v2(ws, cx),
        SettingsTab::Skills => crate::settings_agents::render_settings_skills_v2(ws, cx),
        SettingsTab::PhoneConnection => crate::settings_agents::render_settings_phone_connection(ws, cx),
        SettingsTab::KeyboardShortcuts => render_settings_keymaps(ws, cx),
        SettingsTab::About => render_settings_about(ws, cx),
    };

    let mut right_inner = v_flex()
        .w_full()
        .min_w_0()
        .px(px(28.0))
        .py(px(22.0))
        .pb(px(64.0))
        .gap(px(16.0));
    if !ws.settings_status_toast.is_empty() {
        right_inner = right_inner.child(
            h_flex()
                .w_full()
                .px(px(12.0))
                .py(px(8.0))
                .rounded(px(6.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.accent_emerald)
                .justify_between()
                .items_center()
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(t.accent_emerald)
                        .child(ws.settings_status_toast.clone()),
                )
                .child(
                    div()
                        .px(px(6.0))
                        .cursor_pointer()
                        .text_size(px(11.5))
                        .text_color(t.text_muted)
                        .hover(|s| s.text_color(t.text_primary))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.settings_status_toast.clear();
                                cx.notify();
                            }),
                        )
                        .child("×"),
                ),
        );
    }
    right_inner = right_inner.child(body);

    div()
        .flex()
        .flex_row()
        .flex_1()
        .size_full()
        .min_h_0()
        .bg(t.bg_editor)
        .overflow_hidden()
        .child(tab_rail.flex_shrink_0())
        .child(
            div()
                .id("settings-right-scroll")
                .flex_1()
                .min_w_0()
                .h_full()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&ws.settings_scroll_handle)
                .child(right_inner),
        )
}

fn render_settings_general(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let chat_dir_display = if ws.settings.chat_directory.trim().is_empty() {
        format!("{} (default)", ws.effective_chat_dir().display())
    } else {
        ws.settings.chat_directory.clone()
    };

    let lang_choices: [(&str, &str, &str); 7] = [
        ("en", "EN", "English"),
        ("id", "ID", "Bahasa Indonesia"),
        ("zh", "ZH", "中文 (Mandarin)"),
        ("vi", "VI", "Tiếng Việt"),
        ("th", "TH", "ภาษาไทย"),
        ("ja", "JA", "日本語"),
        ("nb", "NB", "Norsk bokmål (extensions)"),
    ];
    let (cur_lang_badge, cur_lang_label) = lang_choices
        .iter()
        .find(|(c, _, _)| *c == ws.settings.locale)
        .map(|(_, b, l)| (*b, *l))
        .unwrap_or(("EN", "English"));
    let lang_open = ws.v114.lang_dropdown_open;

    let lang_dropdown_trigger = h_flex()
        .h(px(30.0))
        .min_w(px(196.0))
        .px(px(10.0))
        .gap(px(8.0))
        .justify_between()
        .items_center()
        .rounded(px(6.0))
        .bg(if lang_open { palette.subtle_bg } else { t.bg_elevated })
        .border_1()
        .border_color(if lang_open { palette.primary } else { t.border_subtle })
        .cursor_pointer()
        .hover(|s| s.border_color(palette.primary))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _ev, _win, cx| {
                this.v114.lang_dropdown_open = !this.v114.lang_dropdown_open;
                cx.notify();
            }),
        )
        .child(
            h_flex()
                .gap(px(7.0))
                .items_center()
                .child(
                    div()
                        .px(px(5.0))
                        .py(px(1.5))
                        .rounded(px(3.5))
                        .bg(t.bg_editor)
                        .text_size(px(9.5))
                        .text_color(palette.primary)
                        .child(cur_lang_badge),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(t.text_primary)
                        .child(cur_lang_label),
                ),
        )
        .child(
            svg()
                .path(if lang_open {
                    "fluxicon/chevron-up.svg"
                } else {
                    "fluxicon/chevron-down.svg"
                })
                .size(px(12.0))
                .text_color(t.text_muted),
        );

    let mut lang_menu = h_flex()
        .w_full()
        .p(px(8.0))
        .gap(px(6.0))
        .flex_wrap()
        .rounded(px(7.0))
        .bg(t.bg_editor)
        .border_1()
        .border_color(t.border_subtle);
    for (code, badge, lbl) in lang_choices {
        let active = ws.settings.locale == code;
        lang_menu = lang_menu.child(
            h_flex()
                .h(px(30.0))
                .min_w(px(164.0))
                .px(px(10.0))
                .gap(px(7.0))
                .justify_between()
                .items_center()
                .rounded(px(5.0))
                .bg(if active { palette.subtle_bg } else { t.bg_panel })
                .border_1()
                .border_color(if active { palette.primary } else { t.border_hairline })
                .cursor_pointer()
                .hover(|s| s.border_color(palette.primary))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.settings.locale = code.to_string();
                        i18n::set_locale(i18n::Locale::from_code(code));
                        let _ = this.settings.save_to(&paths::settings_file());
                        this.v114.lang_dropdown_open = false;
                        this.settings_status_toast = format!("Language applied: {lbl}");
                        cx.notify();
                    }),
                )
                .child(
                    h_flex()
                        .gap(px(6.0))
                        .items_center()
                        .child(
                            div()
                                .text_size(px(9.5))
                                .text_color(if active { palette.primary } else { t.text_muted })
                                .child(badge),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(t.text_primary)
                                .child(lbl),
                        ),
                )
                .when(active, |el| {
                    el.child(div().text_size(px(11.0)).text_color(palette.primary).child("✓"))
                }),
        );
    }

    let mut idle_row = h_flex().gap(px(6.0)).items_center();
    for (mins, lbl) in [(0u32, "Off"), (15, "15 min"), (30, "30 min"), (60, "60 min")] {
        let active = ws.settings.chat_idle_stop_mins == mins;
        idle_row = idle_row.child(
            div()
                .h(px(26.0))
                .px(px(10.0))
                .rounded(px(5.0))
                .bg(if active { palette.subtle_bg } else { t.bg_elevated })
                .border_1()
                .border_color(if active { palette.primary } else { t.border_subtle })
                .cursor_pointer()
                .flex()
                .items_center()
                .text_size(px(11.5))
                .text_color(t.text_primary)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.settings.chat_idle_stop_mins = mins;
                        let _ = this.settings.save_to(&paths::settings_file());
                        cx.notify();
                    }),
                )
                .child(lbl),
        );
    }

    let mut density_row = h_flex().gap(px(6.0)).items_center();
    for (dens, lbl) in [
        (UiDensity::Compact, "Compact"),
        (UiDensity::Comfortable, "Comfortable"),
        (UiDensity::Spacious, "Spacious"),
    ] {
        let active = ws.settings.ui_density == dens;
        density_row = density_row.child(
            div()
                .h(px(28.0))
                .px(px(11.0))
                .rounded(px(5.0))
                .bg(if active { palette.subtle_bg } else { t.bg_elevated })
                .border_1()
                .border_color(if active { palette.primary } else { t.border_subtle })
                .cursor_pointer()
                .flex()
                .items_center()
                .text_size(px(11.5))
                .text_color(t.text_primary)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.settings.ui_density = dens;
                        let _ = this.settings.save_to(&paths::settings_file());
                        this.settings_status_toast = format!("UI density applied: {lbl}");
                        cx.notify();
                    }),
                )
                .child(lbl),
        );
    }

    let mut autosave_row = h_flex().gap(px(6.0)).items_center();
    for (ms, lbl) in [(0u64, "Off"), (500, "500 ms"), (1000, "1 sec"), (3000, "3 sec")] {
        let active = ws.settings.auto_save_delay_ms == ms;
        autosave_row = autosave_row.child(
            div()
                .h(px(28.0))
                .px(px(10.0))
                .rounded(px(5.0))
                .bg(if active { palette.subtle_bg } else { t.bg_elevated })
                .border_1()
                .border_color(if active { palette.primary } else { t.border_subtle })
                .cursor_pointer()
                .flex()
                .items_center()
                .text_size(px(11.5))
                .text_color(t.text_primary)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.settings.auto_save_delay_ms = ms;
                        let _ = this.settings.save_to(&paths::settings_file());
                        cx.notify();
                    }),
                )
                .child(lbl),
        );
    }

    let instr_focused = ws.input_target == InputTarget::ChatInstructions;
    let instr_display = if ws.settings.chat_instructions.is_empty() {
        if instr_focused {
            "│ ".to_string() + &i18n::tr("Optional custom instructions prepended to standalone Chat Mode sessions...")
        } else {
            i18n::tr("Optional custom instructions prepended to standalone Chat Mode sessions...")
        }
    } else if instr_focused {
        format!("{}│", ws.settings.chat_instructions)
    } else {
        ws.settings.chat_instructions.clone()
    };

    v_flex()
        .w_full()
        .min_w_0()
        .gap(px(16.0))
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .child(
                    div()
                        .text_size(px(18.0))
                        .text_color(t.text_primary)
                        .child(i18n::t("settings.general")),
                )
                .child(
                    h_flex()
                        .gap(px(8.0))
                        .child(
                            div()
                                .h(px(28.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .bg(t.bg_elevated)
                                .border_1()
                                .border_color(t.border_subtle)
                                .cursor_pointer()
                                .hover(|s| s.border_color(palette.primary))
                                .flex()
                                .items_center()
                                .text_size(px(11.5))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.open_settings_json_file();
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::t("settings.open_json")),
                        )
                        .child(
                            div()
                                .h(px(28.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .bg(t.bg_elevated)
                                .border_1()
                                .border_color(t.border_subtle)
                                .cursor_pointer()
                                .hover(|s| s.border_color(t.accent_danger))
                                .flex()
                                .items_center()
                                .text_size(px(11.5))
                                .text_color(t.text_secondary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.reset_settings_to_defaults();
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::t("settings.reset_defaults")),
                        ),
                ),
        )
        .child(
            v_flex()
                .w_full()
                .p(px(14.0))
                .rounded(px(8.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_subtle)
                .gap(px(12.0))
                .child(div().text_size(px(12.5)).text_color(t.text_primary).child(i18n::tr("Language, Density & Auto-Save")))
                .child(
                    v_flex()
                        .w_full()
                        .gap(px(8.0))
                        .child(
                            h_flex()
                                .w_full()
                                .justify_between()
                                .items_center()
                                .gap(px(12.0))
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .gap(px(2.0))
                                        .child(div().text_size(px(12.0)).text_color(t.text_primary).child(i18n::t("settings.language")))
                                        .child(div().text_size(px(11.0)).text_color(t.text_muted).child(i18n::t("settings.language_desc"))),
                                )
                                .child(lang_dropdown_trigger),
                        )
                        .when(lang_open, |el| el.child(lang_menu)),
                )
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .child(
                            v_flex()
                                .gap(px(2.0))
                                .child(div().text_size(px(12.0)).text_color(t.text_primary).child(i18n::t("settings.ui_density")))
                                .child(div().text_size(px(11.0)).text_color(t.text_muted).child(i18n::t("settings.ui_density_desc"))),
                        )
                        .child(density_row),
                )
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .child(
                            v_flex()
                                .gap(px(2.0))
                                .child(div().text_size(px(12.0)).text_color(t.text_primary).child(i18n::t("settings.auto_save")))
                                .child(div().text_size(px(11.0)).text_color(t.text_muted).child(i18n::t("settings.auto_save_desc"))),
                        )
                        .child(autosave_row),
                ),
        )
        .child(
            // Exact Nakroth Chat Mode settings group!
            v_flex()
                .p(px(14.0))
                .rounded(px(8.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_subtle)
                .gap(px(12.0))
                .child(div().text_size(px(12.5)).text_color(t.text_primary).child(i18n::tr("Chat Mode (Separate from Editor Threads)")))
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .child(
                            v_flex()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .text_color(t.text_primary)
                                        .child(i18n::tr("Separate Mode Chat & Mode Editor sessions")),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(t.text_muted)
                                        .child(i18n::tr("Keep standalone Mode Chat threads isolated from project Editor AI threads.")),
                                ),
                        )
                        .child(
                            div()
                                .h(px(28.0))
                                .px(px(12.0))
                                .rounded(px(6.0))
                                .bg(if ws.settings.separate_chat_and_editor_threads {
                                    palette.primary
                                } else {
                                    t.bg_elevated
                                })
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .text_size(px(11.5))
                                .text_color(if ws.settings.separate_chat_and_editor_threads {
                                    t.text_on_accent
                                } else {
                                    t.text_secondary
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.settings.separate_chat_and_editor_threads =
                                            !this.settings.separate_chat_and_editor_threads;
                                        let _ = this.settings.save_to(&paths::settings_file());
                                        cx.notify();
                                    }),
                                )
                                .child(if ws.settings.separate_chat_and_editor_threads {
                                    "Separated (ON)"
                                } else {
                                    "Shared (OFF)"
                                }),
                        ),
                )
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            v_flex()
                                .flex_1()
                                .overflow_hidden()
                                .gap(px(2.0))
                                .child(div().text_size(px(12.0)).text_color(t.text_primary).child(i18n::tr("Chat directory")))
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(t.text_muted)
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .child(chat_dir_display),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .h(px(28.0))
                                        .px(px(10.0))
                                        .rounded(px(5.0))
                                        .bg(t.bg_elevated)
                                        .border_1()
                                        .border_color(t.border_subtle)
                                        .cursor_pointer()
                                        .hover(|s| s.border_color(palette.primary))
                                        .flex()
                                        .items_center()
                                        .text_size(px(11.5))
                                        .text_color(t.text_primary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                this.pick_chat_directory_dialog(cx);
                                                cx.notify();
                                            }),
                                        )
                                        .child(i18n::tr("Pick folder…")),
                                )
                                .child(
                                    div()
                                        .h(px(28.0))
                                        .px(px(10.0))
                                        .rounded(px(5.0))
                                        .bg(t.bg_elevated)
                                        .border_1()
                                        .border_color(t.border_subtle)
                                        .cursor_pointer()
                                        .hover(|s| s.bg(t.bg_popover))
                                        .flex()
                                        .items_center()
                                        .text_size(px(11.5))
                                        .text_color(t.text_secondary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                this.settings.chat_directory.clear();
                                                let _ = this.settings.save_to(&paths::settings_file());
                                                cx.notify();
                                            }),
                                        )
                                        .child(i18n::tr("Reset")),
                                ),
                        ),
                )
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .child(
                            v_flex()
                                .gap(px(2.0))
                                .child(div().text_size(px(12.0)).text_color(t.text_primary).child(i18n::tr("Stop idle chat agent")))
                                .child(div().text_size(px(11.0)).text_color(t.text_muted).child(i18n::tr("Auto-stop idle CLI processes in Mode Chat to save RAM."))),
                        )
                        .child(idle_row),
                )
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .child(
                            v_flex()
                                .gap(px(2.0))
                                .child(div().text_size(px(12.0)).text_color(t.text_primary).child(i18n::tr("Connectors & MCP in Chat")))
                                .child(div().text_size(px(11.0)).text_color(t.text_muted).child(i18n::tr("Allow configured MCP servers inside standalone Mode Chat."))),
                        )
                        .child(
                            div()
                                .h(px(26.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .bg(if ws.settings.chat_connectors_enabled {
                                    palette.subtle_bg
                                } else {
                                    t.bg_elevated
                                })
                                .border_1()
                                .border_color(if ws.settings.chat_connectors_enabled {
                                    palette.primary
                                } else {
                                    t.border_subtle
                                })
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .text_size(px(11.0))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.settings.chat_connectors_enabled =
                                            !this.settings.chat_connectors_enabled;
                                        let _ = this.settings.save_to(&paths::settings_file());
                                        cx.notify();
                                    }),
                                )
                                .child(if ws.settings.chat_connectors_enabled { "ON" } else { "OFF" }),
                        ),
                )
                .child(
                    v_flex()
                        .w_full()
                        .gap(px(5.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(t.text_primary)
                                .child(i18n::tr("Custom Chat Instructions")),
                        )
                        .child(
                            div()
                                .w_full()
                                .min_h(px(34.0))
                                .px(px(10.0))
                                .py(px(7.0))
                                .rounded(px(6.0))
                                .bg(t.bg_editor)
                                .border_1()
                                .border_color(if instr_focused {
                                    palette.primary
                                } else {
                                    t.border_subtle
                                })
                                .cursor_text()
                                .text_size(px(11.5))
                                .text_color(if ws.settings.chat_instructions.is_empty() {
                                    t.text_muted
                                } else {
                                    t.text_primary
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.input_target = InputTarget::ChatInstructions;
                                        this.input_all_selected = false;
                                        cx.notify();
                                    }),
                                )
                                .child(instr_display),
                        ),
                ),
        )
        .child(
            v_flex()
                .w_full()
                .p(px(14.0))
                .rounded(px(8.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_subtle)
                .gap(px(10.0))
                .child(div().text_size(px(12.5)).text_color(t.text_primary).child(i18n::tr("Notifications, Performance & Audio")))
                .child(
                    h_flex()
                        .gap(px(10.0))
                        .flex_wrap()
                        .child(
                            div()
                                .h(px(28.0))
                                .px(px(12.0))
                                .rounded(px(5.0))
                                .bg(if ws.settings.notifications_enabled {
                                    palette.subtle_bg
                                } else {
                                    t.bg_elevated
                                })
                                .border_1()
                                .border_color(if ws.settings.notifications_enabled {
                                    palette.primary
                                } else {
                                    t.border_subtle
                                })
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .text_size(px(11.5))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.settings.notifications_enabled =
                                            !this.settings.notifications_enabled;
                                        this.inbox.do_not_disturb = !this.settings.notifications_enabled;
                                        let _ = this.settings.save_to(&paths::settings_file());
                                        cx.notify();
                                    }),
                                )
                                .child(if ws.settings.notifications_enabled {
                                    "Notifications: ON"
                                } else {
                                    "Notifications: OFF (DND)"
                                }),
                        )
                        .child(
                            div()
                                .h(px(28.0))
                                .px(px(12.0))
                                .rounded(px(5.0))
                                .bg(if ws.settings.memtrim_enabled {
                                    palette.subtle_bg
                                } else {
                                    t.bg_elevated
                                })
                                .border_1()
                                .border_color(if ws.settings.memtrim_enabled {
                                    palette.primary
                                } else {
                                    t.border_subtle
                                })
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .text_size(px(11.5))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.settings.memtrim_enabled = !this.settings.memtrim_enabled;
                                        let _ = this.settings.save_to(&paths::settings_file());
                                        if this.settings.memtrim_enabled {
                                            this.trim_process_working_set();
                                            this.settings_status_toast = format!(
                                                "Windows MemTrim enabled — {}",
                                                this.status.ram_label
                                            );
                                        }
                                        cx.notify();
                                    }),
                                )
                                .child(if ws.settings.memtrim_enabled {
                                    "Windows MemTrim: ON"
                                } else {
                                    "Windows MemTrim: OFF"
                                }),
                        )
                        .child(
                            div()
                                .h(px(28.0))
                                .px(px(12.0))
                                .rounded(px(5.0))
                                .bg(if ws.settings.sound_chimes_enabled {
                                    palette.subtle_bg
                                } else {
                                    t.bg_elevated
                                })
                                .border_1()
                                .border_color(if ws.settings.sound_chimes_enabled {
                                    palette.primary
                                } else {
                                    t.border_subtle
                                })
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .text_size(px(11.5))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.settings.sound_chimes_enabled =
                                            !this.settings.sound_chimes_enabled;
                                        let _ = this.settings.save_to(&paths::settings_file());
                                        cx.notify();
                                    }),
                                )
                                .child(if ws.settings.sound_chimes_enabled {
                                    "Nakroth Voice Chimes: ON"
                                } else {
                                    "Nakroth Voice Chimes: OFF"
                                }),
                        ),
                ),
        )
        .child(
            // Native Discord Rich Presence Card (Default App ID: 1575381849461497919)
            v_flex()
                .w_full()
                .p(px(14.0))
                .rounded(px(8.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_subtle)
                .gap(px(10.0))
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .child(
                            v_flex()
                                .gap(px(2.0))
                                .child(section_title("Discord Rich Presence (Playing Nakroth)", ws))
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(t.text_muted)
                                        .child(format!(
                                            "Auto-displays your active file/workspace/mode on Discord Desktop · App ID: {} · {}",
                                            ws.settings.discord_client_id,
                                            if ws.discord_rpc.is_connected() {
                                                "Connected"
                                            } else if ws.settings.discord_rpc_enabled {
                                                "Ready (waiting for Discord Desktop)"
                                            } else {
                                                "Disabled"
                                            }
                                        )),
                                ),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(8.0))
                        .flex_wrap()
                        .items_center()
                        .child(
                            div()
                                .h(px(28.0))
                                .px(px(12.0))
                                .rounded(px(5.0))
                                .bg(if ws.settings.discord_rpc_enabled {
                                    rgba(0x11241dff)
                                } else {
                                    t.bg_elevated
                                })
                                .border_1()
                                .border_color(if ws.settings.discord_rpc_enabled {
                                    t.accent_emerald
                                } else {
                                    t.border_subtle
                                })
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .text_size(px(11.5))
                                .text_color(if ws.settings.discord_rpc_enabled {
                                    t.accent_emerald
                                } else {
                                    t.text_secondary
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.settings.discord_rpc_enabled = !this.settings.discord_rpc_enabled;
                                        let _ = this.settings.save_to(&paths::settings_file());
                                        this.sync_discord_presence();
                                        cx.notify();
                                    }),
                                )
                                .child(if ws.settings.discord_rpc_enabled {
                                    "Discord Rich Presence: ON"
                                } else {
                                    "Discord Rich Presence: OFF"
                                }),
                        )
                        .child(
                            div()
                                .h(px(28.0))
                                .px(px(12.0))
                                .rounded(px(5.0))
                                .bg(if ws.settings.discord_rpc_privacy {
                                    rgba(0x23232cff)
                                } else {
                                    t.bg_elevated
                                })
                                .border_1()
                                .border_color(if ws.settings.discord_rpc_privacy {
                                    t.accent_secondary
                                } else {
                                    t.border_subtle
                                })
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .text_size(px(11.5))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.settings.discord_rpc_privacy = !this.settings.discord_rpc_privacy;
                                        let _ = this.settings.save_to(&paths::settings_file());
                                        this.sync_discord_presence();
                                        cx.notify();
                                    }),
                                )
                                .child(if ws.settings.discord_rpc_privacy {
                                    "Privacy Mode: ON (Hide project name)"
                                } else {
                                    "Privacy Mode: OFF (Show file & workspace)"
                                }),
                        ),
                ),
        )
        .child({
            let st = ws.shell_integration_status;
            v_flex()
                .w_full()
                .p(px(14.0))
                .gap(px(10.0))
                .rounded(px(8.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_subtle)
                .child(section_title("Windows Explorer Integration ('Open with Nakroth' & Code Files)", ws))
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child("Register Nakroth in Windows right-click menu & 'Open With' list for 45+ code extensions (works for both Installer and Portable/Debug builds — no admin required)."),
                )
                .child(
                    h_flex()
                        .gap(px(8.0))
                        .flex_wrap()
                        .child(
                            div()
                                .h(px(28.0))
                                .px(px(11.0))
                                .rounded(px(5.0))
                                .bg(if st.context_menu_registered { rgba(0x11241dff) } else { t.bg_elevated })
                                .border_1()
                                .border_color(if st.context_menu_registered { t.accent_emerald } else { t.border_subtle })
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .text_size(px(11.0))
                                .text_color(if st.context_menu_registered { t.accent_emerald } else { t.text_primary })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.toggle_win_context_menu();
                                        cx.notify();
                                    }),
                                )
                                .child(if st.context_menu_registered {
                                    "✓ 'Open with Nakroth' Menu: ON (Click to Remove)"
                                } else {
                                    "+ Register 'Open with Nakroth' Menu"
                                }),
                        )
                        .child(
                            div()
                                .h(px(28.0))
                                .px(px(11.0))
                                .rounded(px(5.0))
                                .bg(if st.open_with_registered { rgba(0x11241dff) } else { t.bg_elevated })
                                .border_1()
                                .border_color(if st.open_with_registered { t.accent_emerald } else { t.border_subtle })
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .text_size(px(11.0))
                                .text_color(if st.open_with_registered { t.accent_emerald } else { t.text_primary })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.apply_win_code_associations(false);
                                        cx.notify();
                                    }),
                                )
                                .child(if st.open_with_registered {
                                    "✓ Safe 'Open With' (45+ Code Exts): Active"
                                } else {
                                    "+ Add to Safe 'Open With' (45+ Code Exts)"
                                }),
                        )
                        .child(
                            div()
                                .h(px(28.0))
                                .px(px(11.0))
                                .rounded(px(5.0))
                                .bg(if st.default_handler_registered { rgba(0x2b1518ff) } else { t.bg_elevated })
                                .border_1()
                                .border_color(if st.default_handler_registered { t.accent_secondary } else { t.border_subtle })
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .text_size(px(11.0))
                                .text_color(if st.default_handler_registered { t.accent_secondary } else { t.text_primary })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.apply_win_code_associations(true);
                                        cx.notify();
                                    }),
                                )
                                .child(if st.default_handler_registered {
                                    "✓ Default Code File Icon & Handler: Active"
                                } else {
                                    "Set Default Code File Icon & Handler"
                                }),
                        )
                        .when(st.open_with_registered || st.default_handler_registered, |row| {
                            row.child(
                                div()
                                    .h(px(28.0))
                                    .px(px(10.0))
                                    .rounded(px(5.0))
                                    .bg(t.bg_elevated)
                                    .border_1()
                                    .border_color(t.border_subtle)
                                    .cursor_pointer()
                                    .hover(|s| s.border_color(t.accent_danger))
                                    .flex()
                                    .items_center()
                                    .text_size(px(10.5))
                                    .text_color(t.text_muted)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _ev, _win, cx| {
                                            this.remove_win_code_associations();
                                            cx.notify();
                                        }),
                                    )
                                    .child(i18n::tr("Restore / Remove Associations")),
                            )
                        }),
                )
        })
        .child({
            let dev_on = ws.settings.dev_mode;
            let live_watch = ws.settings.dev_live_runtime_reload;
            let auto_swap = ws.settings.dev_auto_hot_swap;
            let src_detected = crate::dev_mode::detect_dev_source_dir(
                &ws.settings.dev_source_dir,
                &ws.project_path,
            )
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "Auto-detect on open (D:\\Nakroth\\App)".to_string());
            v_flex()
                .w_full()
                .p(px(12.0))
                .gap(px(8.0))
                .rounded(px(7.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(if dev_on { t.accent_emerald } else { t.border_hairline })
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .child(
                            v_flex()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child("Developer Mode (Live Reload & Hot-Swap)"),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(t.text_muted)
                                        .child("Hot-reload settings/themes/rules/extensions with zero restart, and auto hot-swap new Rust builds while keeping tabs & AI chats."),
                                ),
                        )
                        .child(
                            div()
                                .px(px(10.0))
                                .py(px(4.0))
                                .rounded(px(5.0))
                                .bg(if dev_on {
                                    Rgba { a: 0.20, ..t.accent_emerald }
                                } else {
                                    t.bg_elevated
                                })
                                .border_1()
                                .border_color(if dev_on { t.accent_emerald } else { t.border_subtle })
                                .cursor_pointer()
                                .text_size(px(11.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(if dev_on { t.accent_emerald } else { t.text_primary })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.settings.dev_mode = !this.settings.dev_mode;
                                        if !this.settings.dev_mode {
                                            this.dev_runtime.popover_open = false;
                                        }
                                        let _ = this.settings.save_to(&paths::settings_file());
                                        cx.notify();
                                    }),
                                )
                                .child(if dev_on { "DEV MODE: ON" } else { "Enable Dev Mode" }),
                        ),
                )
                .when(dev_on, |card| {
                    card.child(
                        h_flex()
                            .w_full()
                            .flex_wrap()
                            .gap(px(8.0))
                            .items_center()
                            .child(
                                div()
                                    .px(px(9.0))
                                    .py(px(4.0))
                                    .rounded(px(5.0))
                                    .bg(if live_watch { Rgba { a: 0.16, ..t.accent_emerald } } else { t.bg_elevated })
                                    .border_1()
                                    .border_color(if live_watch { t.accent_emerald } else { t.border_hairline })
                                    .cursor_pointer()
                                    .text_size(px(10.5))
                                    .text_color(t.text_primary)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _ev, _win, cx| {
                                            this.settings.dev_live_runtime_reload = !this.settings.dev_live_runtime_reload;
                                            let _ = this.settings.save_to(&paths::settings_file());
                                            cx.notify();
                                        }),
                                    )
                                    .child(if live_watch {
                                        "✓ Live Runtime Watch: ON"
                                    } else {
                                        "Live Runtime Watch: OFF"
                                    }),
                            )
                            .child(
                                div()
                                    .px(px(9.0))
                                    .py(px(4.0))
                                    .rounded(px(5.0))
                                    .bg(if auto_swap { Rgba { a: 0.16, ..t.accent_emerald } } else { t.bg_elevated })
                                    .border_1()
                                    .border_color(if auto_swap { t.accent_emerald } else { t.border_hairline })
                                    .cursor_pointer()
                                    .text_size(px(10.5))
                                    .text_color(t.text_primary)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _ev, _win, cx| {
                                            this.settings.dev_auto_hot_swap = !this.settings.dev_auto_hot_swap;
                                            let _ = this.settings.save_to(&paths::settings_file());
                                            cx.notify();
                                        }),
                                    )
                                    .child(if auto_swap {
                                        "✓ Auto Hot-Swap Builds: ON"
                                    } else {
                                        "Auto Hot-Swap Builds: OFF"
                                    }),
                            )
                            .child(
                                div()
                                    .px(px(9.0))
                                    .py(px(4.0))
                                    .rounded(px(5.0))
                                    .bg(t.bg_elevated)
                                    .border_1()
                                    .border_color(t.border_hairline)
                                    .cursor_pointer()
                                    .hover(|s| s.border_color(palette.primary))
                                    .text_size(px(10.5))
                                    .text_color(t.text_primary)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _ev, _win, cx| {
                                            this.dev_reload_runtime_now();
                                            cx.notify();
                                        }),
                                    )
                                    .child("↻ Reload Runtime Now (Ctrl+Shift+F5)"),
                            )
                            .child(
                                div()
                                    .px(px(9.0))
                                    .py(px(4.0))
                                    .rounded(px(5.0))
                                    .bg(Rgba { a: 0.16, ..palette.primary })
                                    .border_1()
                                    .border_color(palette.primary)
                                    .cursor_pointer()
                                    .text_size(px(10.5))
                                    .text_color(t.text_primary)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _ev, _win, cx| {
                                            this.start_dev_rebuild(false);
                                            cx.notify();
                                        }),
                                    )
                                    .child("⚡ Fast Build & Hot-Swap"),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(t.text_muted)
                            .child(format!("Source repo: {src_detected}  ·  CLI auto-watch: .\\scripts\\dev-watch.ps1")),
                    )
                })
        })
}

fn render_settings_icons(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();

    // 1. Installed VS Code Icon Themes (Material Icon Theme, vscode-icons, .vsix packs, etc.)
    let mut ext_row = h_flex().gap(px(8.0)).flex_wrap();
    for ith in &ws.installed_icon_themes {
        let active = ws.settings.icon_pack == ith.id;
        let id_c = ith.id.clone();
        let label = ith.label.clone();
        let meta = format!("{} · {} icons", ith.extension_id, ith.icon_paths.len());

        let mut mini_samples = h_flex().gap(px(5.0)).items_center();
        for (sample, is_dir) in [
            ("src", true),
            ("main.rs", false),
            ("app.tsx", false),
            ("package.json", false),
        ] {
            let resolved = if is_dir {
                ith.resolve_folder_icon(sample, false)
            } else {
                ith.resolve_file_icon(std::path::Path::new(sample))
            };
            if let Some(p) = resolved {
                mini_samples = mini_samples.child(
                    img(p.clone())
                        .size(px(15.0))
                        .object_fit(gpui::ObjectFit::Contain)
                        .flex_shrink_0(),
                );
            }
        }

        ext_row = ext_row.child(
            v_flex()
                .w(px(236.0))
                .p(px(12.0))
                .gap(px(6.0))
                .rounded(px(8.0))
                .bg(if active { palette.subtle_bg } else { t.bg_panel })
                .border_1()
                .border_color(if active { palette.primary } else { t.border_subtle })
                .cursor_pointer()
                .hover(|s| s.border_color(palette.primary))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.activate_icon_pack(&id_c);
                        cx.notify();
                    }),
                )
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(t.text_primary)
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .child(label),
                        )
                        .when(active, |el| {
                            el.child(
                                div()
                                    .px(px(6.0))
                                    .py(px(1.5))
                                    .rounded(px(4.0))
                                    .bg(t.accent_emerald)
                                    .text_size(px(9.5))
                                    .text_color(t.bg_void)
                                    .flex_shrink_0()
                                    .child(i18n::tr("Active")),
                            )
                        }),
                )
                .child(mini_samples)
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(t.text_muted)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .child(meta),
                ),
        );
    }

    // 2. Built-in Icon Packs
    let mut pack_row = h_flex().gap(px(8.0)).flex_wrap();
    for (id, label, desc) in [
        ("fluxicon-monochrome", "Fluxicon Monochrome", "Crisp clean outline SVG icons (default)"),
        ("fluxicon-vivid", "Fluxicon Vivid", "Accent-tinted language & folder icons"),
        ("nakroth-minimal", "Nakroth Minimal", "Ultra-clean steel & crimson glyphs"),
    ] {
        let active = ws.settings.icon_pack == id;
        pack_row = pack_row.child(
            v_flex()
                .w(px(236.0))
                .p(px(12.0))
                .gap(px(4.0))
                .rounded(px(8.0))
                .bg(if active { palette.subtle_bg } else { t.bg_panel })
                .border_1()
                .border_color(if active { palette.primary } else { t.border_subtle })
                .cursor_pointer()
                .hover(|s| s.border_color(palette.primary))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.activate_icon_pack(id);
                        cx.notify();
                    }),
                )
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .child(div().text_size(px(12.5)).text_color(t.text_primary).child(label))
                        .when(active, |el| {
                            el.child(
                                div()
                                    .px(px(6.0))
                                    .py(px(1.5))
                                    .rounded(px(4.0))
                                    .bg(t.accent_emerald)
                                    .text_size(px(9.5))
                                    .text_color(t.bg_void)
                                    .child(i18n::tr("Active")),
                            )
                        }),
                )
                .child(div().text_size(px(11.0)).text_color(t.text_muted).child(desc)),
        );
    }

    // 3. Live Preview using the active icon renderer (VS Code Icon Theme OR built-in Fluxicon)
    let preview_samples: [(&str, &str, bool); 12] = [
        ("main.rs", "main.rs", false),
        ("app.tsx", "app.tsx", false),
        ("main.py", "main.py", false),
        ("package.json", "package.json", false),
        ("Cargo.toml", "Cargo.toml", false),
        ("README.md", "README.md", false),
        (".gitignore", ".gitignore", false),
        ("Dockerfile", "Dockerfile", false),
        ("src/", "src", true),
        ("assets/", "assets", true),
        ("index.html", "index.html", false),
        ("styles.css", "styles.css", false),
    ];
    let mut grid = h_flex().gap(px(8.0)).flex_wrap();
    for (name, sample_path, is_dir) in preview_samples {
        let icon_el = ws.render_file_or_folder_icon(
            std::path::Path::new(sample_path),
            is_dir,
            false,
            16.0,
        );
        grid = grid.child(
            h_flex()
                .w(px(126.0))
                .h(px(34.0))
                .px(px(10.0))
                .gap(px(8.0))
                .rounded(px(6.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_hairline)
                .items_center()
                .child(icon_el)
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(t.text_primary)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .child(name),
                ),
        );
    }

    let ext_section_title = format!(
        "Installed VS Code Icon Themes ({})",
        ws.installed_icon_themes.len()
    );

    v_flex()
        .w_full()
        .min_w_0()
        .gap(px(16.0))
        .child(div().text_size(px(18.0)).text_color(t.text_primary).child(i18n::t("settings.icons_title")))
        .child(
            div()
                .text_size(px(13.0))
                .text_color(t.text_primary)
                .child(ext_section_title),
        )
        .child(if ws.installed_icon_themes.is_empty() {
            div()
                .p(px(12.0))
                .rounded(px(8.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_hairline)
                .text_size(px(11.5))
                .text_color(t.text_muted)
                .child("No VS Code icon theme extensions installed yet. Install Material Icon Theme, vscode-icons, or import a .vsix in Extensions to use them here.")
                .into_any_element()
        } else {
            ext_row.into_any_element()
        })
        .child(section_title("Built-in Icon Packs", ws))
        .child(pack_row)
        .child(crate::creative_ai::render_icon_pack_mixer_card(ws, cx))
        .child(
            h_flex()
                .w_full()
                .p(px(12.0))
                .rounded(px(8.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_subtle)
                .justify_between()
                .items_center()
                .child(
                    v_flex()
                        .gap(px(2.0))
                        .child(div().text_size(px(12.5)).text_color(t.text_primary).child(i18n::tr("Want to generate custom SVG icons or full icon packs with AI?")))
                        .child(div().text_size(px(11.0)).text_color(t.text_muted).child(i18n::tr("All AI Icon, Theme, Brand & Code generation lives in the top-level Creator Mode (Ctrl+5)."))),
                )
                .child(
                    div()
                        .h(px(28.0))
                        .px(px(11.0))
                        .rounded(px(6.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(palette.primary)
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .text_size(px(11.0))
                        .text_color(t.text_primary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.switch_creator_tool(2, 0);
                                this.settings_open = false;
                                this.mode = theme_core::WorkspaceMode::Creator;
                                cx.notify();
                            }),
                        )
                        .child(i18n::tr("Open Creator Mode →")),
                ),
        )
        .child(section_title("Live Preview (Explorer & Editor Tabs)", ws))
        .child(grid)
}

fn section_title(label: &'static str, ws: &NakrothRootWindow) -> Div {
    div()
        .text_size(px(13.0))
        .text_color(ws.theme.text_primary)
        .child(i18n::tr(label))
}

fn render_settings_computer_use(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let cu = &ws.settings.computer_use;
    let cu_on = ws.computer_use.ensure_allowed().is_ok();
    let total_acts = computer_use::total_actions_count();
    let screen_info = computer_use::get_cursor_and_screen_info_raw();
    let audit_entries = computer_use::get_audit_log();

    // 1. Clean Control & Safety Card (single dynamic master button + compact segmented safety mode)
    let mut safety_seg = h_flex()
        .p(px(2.0))
        .gap(px(2.0))
        .rounded(px(6.0))
        .bg(t.bg_editor)
        .border_1()
        .border_color(t.border_hairline);
    let mut active_safety_desc = "";
    for (mode_id, lbl, desc) in [
        ("full_auto", "Full Auto", "All permitted Win32 tools run smoothly when enabled."),
        ("confirm_destructive", "Guarded", "Blocks protected apps and records full action audit trail."),
        ("read_only", "Read-Only", "Screen & window inspection only — zero mouse/keyboard writes."),
    ] {
        let active = cu.safety_mode.eq_ignore_ascii_case(mode_id);
        if active {
            active_safety_desc = desc;
        }
        let mid = mode_id.to_string();
        safety_seg = safety_seg.child(
            div()
                .h(px(26.0))
                .px(px(11.0))
                .rounded(px(4.5))
                .bg(if active { palette.subtle_bg } else { Rgba { a: 0.0, ..t.bg_editor } })
                .border_1()
                .border_color(if active { palette.primary } else { Rgba { a: 0.0, ..t.bg_editor } })
                .cursor_pointer()
                .flex()
                .items_center()
                .text_size(px(11.0))
                .text_color(if active { t.text_primary } else { t.text_muted })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.settings.computer_use.safety_mode = mid.clone();
                        this.sync_computer_use_policy();
                        let _ = this.settings.save_to(&paths::settings_file());
                        cx.notify();
                    }),
                )
                .child(i18n::tr(lbl)),
        );
    }

    let ep = computer_use::active_bridge_endpoint()
        .map(|(u, _)| format!("{u}/tool"))
        .unwrap_or_else(|| "Initializing bridge...".to_string());

    let master_card = v_flex()
        .w_full()
        .p(px(14.0))
        .gap(px(12.0))
        .rounded(px(8.0))
        .bg(t.bg_panel)
        .border_1()
        .border_color(if cu_on { t.accent_emerald } else { t.border_subtle })
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .flex_wrap()
                .gap(px(10.0))
                .child(
                    v_flex()
                        .gap(px(3.0))
                        .child(
                            h_flex()
                                .gap(px(8.0))
                                .items_center()
                                .child(
                                    div()
                                        .size(px(8.0))
                                        .rounded(px(4.0))
                                        .bg(if cu_on { t.accent_emerald } else { t.text_muted }),
                                )
                                .child(
                                    div()
                                        .text_size(px(13.5))
                                        .text_color(t.text_primary)
                                        .child(if cu_on {
                                            "Computer Use: ACTIVE"
                                        } else {
                                            "Computer Use: PAUSED (OFF)"
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(t.text_muted)
                                .child(format!(
                                    "Screen {}×{} · Cursor ({}, {}) · {} actions · {}",
                                    screen_info.screen_width,
                                    screen_info.screen_height,
                                    screen_info.cursor_x,
                                    screen_info.cursor_y,
                                    total_acts,
                                    ep
                                )),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(8.0))
                        .items_center()
                        .child(
                            div()
                                .h(px(30.0))
                                .px(px(14.0))
                                .rounded(px(6.0))
                                .bg(if cu_on { rgba(0x11241dff) } else { palette.subtle_bg })
                                .border_1()
                                .border_color(if cu_on { t.accent_emerald } else { palette.primary })
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .text_size(px(11.5))
                                .text_color(if cu_on { t.accent_emerald } else { t.text_primary })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        if this.computer_use.ensure_allowed().is_ok() {
                                            this.computer_use.revoke_consent();
                                            this.settings.computer_use.enabled = false;
                                            let _ = this.settings.save_to(&paths::settings_file());
                                            this.settings_status_toast = "Computer Use paused (OFF)".into();
                                        } else {
                                            this.sync_computer_use_policy();
                                            this.computer_use.grant_consent();
                                            this.settings.computer_use.enabled = true;
                                            let _ = this.settings.save_to(&paths::settings_file());
                                            this.settings_status_toast =
                                                "Computer Use ON — press Esc anytime for Emergency Stop".into();
                                        }
                                        cx.notify();
                                    }),
                                )
                                .child(if cu_on { i18n::tr("Pause") } else { i18n::tr("Enable") }),
                        )
                        .when(cu_on, |el| {
                            el.child(
                                div()
                                    .h(px(30.0))
                                    .px(px(10.0))
                                    .rounded(px(6.0))
                                    .bg(rgba(0x2b1518ff))
                                    .border_1()
                                    .border_color(t.accent_danger)
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .text_size(px(11.0))
                                    .text_color(t.accent_danger)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _ev, _win, cx| {
                                            this.computer_use.on_human_override_or_esc();
                                            this.settings.computer_use.enabled = false;
                                            let _ = this.settings.save_to(&paths::settings_file());
                                            this.settings_status_toast = "EMERGENCY STOP — Computer Use halted".into();
                                            cx.notify();
                                        }),
                                    )
                                    .child(i18n::tr("Kill Switch (Esc)")),
                            )
                        }),
                ),
        )
        .child(
            h_flex()
                .w_full()
                .pt(px(8.0))
                .border_t_1()
                .border_color(t.border_hairline)
                .justify_between()
                .items_center()
                .flex_wrap()
                .gap(px(10.0))
                .child(
                    v_flex()
                        .gap(px(2.0))
                        .child(div().text_size(px(12.0)).text_color(t.text_primary).child(i18n::tr("Safety Mode")))
                        .child(div().text_size(px(10.5)).text_color(t.text_muted).child(active_safety_desc)),
                )
                .child(safety_seg),
        );

    // 2. Clean 7-Permission List Card (zero boxy 7-card clutter / zero orphan bottom row!)
    let perms: [(&str, &str, &str, bool); 7] = [
        ("screen", "Screen Capture", "Full desktop & single-window BMP capture", cu.perm_screen_capture),
        ("mouse", "Mouse Control", "Smooth glide, click, drag & drop, wheel scroll", cu.perm_mouse),
        ("keyboard", "Keyboard & Hotkeys", "Unicode text typing & Ctrl/Alt/Win shortcut combos", cu.perm_keyboard),
        ("windows", "Window Management", "Focus, minimize, maximize, restore, resize/move", cu.perm_windows),
        ("launcher", "App & URL Launcher", "Launch desktop apps, files, and URLs", cu.perm_launcher),
        ("clipboard", "Windows Clipboard", "Native Win32 clipboard read & write", cu.perm_clipboard),
        ("processes", "Process Inspection", "Inspect running desktop processes via tasklist", cu.perm_processes),
    ];
    let mut perm_list = v_flex().w_full();
    for (pidx, (key, title, desc, enabled)) in perms.into_iter().enumerate() {
        let k = key.to_string();
        let mut row = h_flex()
            .w_full()
            .py(px(8.0))
            .px(px(6.0))
            .gap(px(12.0))
            .items_center()
            .justify_between()
            .rounded(px(5.0))
            .cursor_pointer()
            .hover(|s| s.bg(t.bg_editor))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    let c = &mut this.settings.computer_use;
                    match k.as_str() {
                        "screen" => c.perm_screen_capture = !c.perm_screen_capture,
                        "mouse" => c.perm_mouse = !c.perm_mouse,
                        "keyboard" => c.perm_keyboard = !c.perm_keyboard,
                        "windows" => c.perm_windows = !c.perm_windows,
                        "launcher" => c.perm_launcher = !c.perm_launcher,
                        "clipboard" => c.perm_clipboard = !c.perm_clipboard,
                        "processes" => c.perm_processes = !c.perm_processes,
                        _ => {}
                    }
                    this.sync_computer_use_policy();
                    let _ = this.settings.save_to(&paths::settings_file());
                    cx.notify();
                }),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(1.5))
                    .child(div().text_size(px(12.0)).text_color(t.text_primary).child(i18n::tr(title)))
                    .child(div().text_size(px(10.5)).text_color(t.text_muted).child(desc)),
            )
            .child(
                div()
                    .w(px(46.0))
                    .h(px(24.0))
                    .rounded(px(5.0))
                    .bg(if enabled { rgba(0x11241dff) } else { t.bg_editor })
                    .border_1()
                    .border_color(if enabled { t.accent_emerald } else { t.border_hairline })
                    .flex()
                    .justify_center()
                    .items_center()
                    .text_size(px(10.0))
                    .text_color(if enabled { t.accent_emerald } else { t.text_muted })
                    .child(if enabled { "ON" } else { "OFF" }),
            );
        if pidx > 0 {
            row = row.border_t_1().border_color(t.border_hairline);
        }
        perm_list = perm_list.child(row);
    }

    let perm_card = v_flex()
        .w_full()
        .p(px(14.0))
        .gap(px(6.0))
        .rounded(px(8.0))
        .bg(t.bg_panel)
        .border_1()
        .border_color(t.border_subtle)
        .child(div().text_size(px(12.5)).text_color(t.text_primary).child(i18n::tr("Permissions")))
        .child(perm_list);

    // 3. Speed, Capture Quality & Blocked Apps Guardrails
    let mut res_row = h_flex().gap(px(6.0)).flex_wrap();
    for (w, h, lbl) in [
        (1024u32, 640u32, "1024×640 (Fast)"),
        (1280, 800, "1280×800 (Balanced)"),
        (1920, 1080, "1920×1080 (Sharp HD)"),
    ] {
        let active = cu.capture_max_width == w;
        res_row = res_row.child(
            div()
                .h(px(26.0))
                .px(px(9.0))
                .rounded(px(5.0))
                .bg(if active { palette.subtle_bg } else { t.bg_editor })
                .border_1()
                .border_color(if active { palette.primary } else { t.border_hairline })
                .cursor_pointer()
                .flex()
                .items_center()
                .text_size(px(10.5))
                .text_color(if active { t.text_primary } else { t.text_secondary })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.settings.computer_use.capture_max_width = w;
                        this.settings.computer_use.capture_max_height = h;
                        this.sync_computer_use_policy();
                        let _ = this.settings.save_to(&paths::settings_file());
                        cx.notify();
                    }),
                )
                .child(lbl),
        );
    }

    let mut speed_row = h_flex().gap(px(6.0)).flex_wrap();
    for (ms, lbl) in [(0u32, "Instant (0ms)"), (140, "Natural Smooth (140ms)"), (320, "Demo Slow (320ms)")] {
        let active = cu.mouse_speed_ms == ms;
        speed_row = speed_row.child(
            div()
                .h(px(26.0))
                .px(px(9.0))
                .rounded(px(5.0))
                .bg(if active { palette.subtle_bg } else { t.bg_editor })
                .border_1()
                .border_color(if active { palette.primary } else { t.border_hairline })
                .cursor_pointer()
                .flex()
                .items_center()
                .text_size(px(10.5))
                .text_color(if active { t.text_primary } else { t.text_secondary })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.settings.computer_use.mouse_speed_ms = ms;
                        this.sync_computer_use_policy();
                        let _ = this.settings.save_to(&paths::settings_file());
                        cx.notify();
                    }),
                )
                .child(lbl),
        );
    }

    let mut cool_row = h_flex().gap(px(6.0)).flex_wrap();
    for ms in [0u32, 100, 250, 500] {
        let active = cu.action_cooldown_ms == ms;
        cool_row = cool_row.child(
            div()
                .h(px(26.0))
                .px(px(9.0))
                .rounded(px(5.0))
                .bg(if active { palette.subtle_bg } else { t.bg_editor })
                .border_1()
                .border_color(if active { palette.primary } else { t.border_hairline })
                .cursor_pointer()
                .flex()
                .items_center()
                .text_size(px(10.5))
                .text_color(if active { t.text_primary } else { t.text_secondary })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.settings.computer_use.action_cooldown_ms = ms;
                        this.sync_computer_use_policy();
                        let _ = this.settings.save_to(&paths::settings_file());
                        cx.notify();
                    }),
                )
                .child(format!("{ms}ms")),
        );
    }

    let mut blocked_chips = h_flex().gap(px(6.0)).flex_wrap().items_center();
    for (bidx, app) in cu.blocked_apps.iter().enumerate() {
        blocked_chips = blocked_chips.child(
            h_flex()
                .h(px(24.0))
                .px(px(8.0))
                .gap(px(6.0))
                .rounded(px(5.0))
                .bg(rgba(0x2b1518ff))
                .border_1()
                .border_color(t.border_subtle)
                .items_center()
                .child(div().text_size(px(10.0)).text_color(t.text_primary).child(app.clone()))
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(t.text_muted)
                        .cursor_pointer()
                        .hover(|s| s.text_color(t.accent_danger))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                if bidx < this.settings.computer_use.blocked_apps.len() {
                                    this.settings.computer_use.blocked_apps.remove(bidx);
                                    this.sync_computer_use_policy();
                                    let _ = this.settings.save_to(&paths::settings_file());
                                }
                                cx.notify();
                            }),
                        )
                        .child("×"),
                ),
        );
    }
    for preset_app in ["Banking", "Registry Editor", "PowerShell", "Credential Manager"] {
        if !cu.blocked_apps.iter().any(|x| x.eq_ignore_ascii_case(preset_app)) {
            let p_str = preset_app.to_string();
            blocked_chips = blocked_chips.child(
                div()
                    .h(px(24.0))
                    .px(px(8.0))
                    .rounded(px(5.0))
                    .bg(t.bg_editor)
                    .border_1()
                    .border_color(t.border_hairline)
                    .cursor_pointer()
                    .hover(|s| s.border_color(palette.primary))
                    .flex()
                    .items_center()
                    .text_size(px(9.5))
                    .text_color(t.text_muted)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            this.settings.computer_use.blocked_apps.push(p_str.clone());
                            this.sync_computer_use_policy();
                            let _ = this.settings.save_to(&paths::settings_file());
                            cx.notify();
                        }),
                    )
                    .child(format!("+ {preset_app}")),
            );
        }
    }

    let tuning_card = v_flex()
        .w_full()
        .p(px(14.0))
        .gap(px(10.0))
        .rounded(px(8.0))
        .bg(t.bg_panel)
        .border_1()
        .border_color(t.border_subtle)
        .child(div().text_size(px(12.5)).text_color(t.text_primary).child(i18n::tr("Tuning & Protected Apps")))
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .flex_wrap()
                .gap(px(8.0))
                .child(div().text_size(px(11.5)).text_color(t.text_secondary).child(i18n::tr("Screenshot Resolution")))
                .child(res_row),
        )
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .flex_wrap()
                .gap(px(8.0))
                .child(div().text_size(px(11.5)).text_color(t.text_secondary).child(i18n::tr("Mouse Motion Speed")))
                .child(speed_row),
        )
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .flex_wrap()
                .gap(px(8.0))
                .child(div().text_size(px(11.5)).text_color(t.text_secondary).child(i18n::tr("Action Cooldown")))
                .child(cool_row),
        )
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .pt(px(6.0))
                .border_t_1()
                .border_color(t.border_hairline)
                .child(div().text_size(px(11.5)).text_color(t.text_secondary).child(i18n::tr("Human Override Guard (Esc immediately revokes consent)")))
                .child(
                    div()
                        .h(px(24.0))
                        .px(px(9.0))
                        .rounded(px(4.0))
                        .bg(if cu.human_override_guard { rgba(0x11241dff) } else { t.bg_editor })
                        .border_1()
                        .border_color(if cu.human_override_guard { t.accent_emerald } else { t.border_hairline })
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .text_size(px(10.0))
                        .text_color(if cu.human_override_guard { t.accent_emerald } else { t.text_muted })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.settings.computer_use.human_override_guard = !this.settings.computer_use.human_override_guard;
                                this.sync_computer_use_policy();
                                let _ = this.settings.save_to(&paths::settings_file());
                                cx.notify();
                            }),
                        )
                        .child(if cu.human_override_guard { "ON" } else { "OFF" }),
                ),
        )
        .child(
            v_flex()
                .gap(px(6.0))
                .pt(px(4.0))
                .child(div().text_size(px(10.5)).text_color(t.text_muted).child(i18n::tr("Blocked / Protected Apps (AI cannot focus, manage, or launch matching titles):")))
                .child(blocked_chips),
        );

    // 4. Interactive Live Test Bench (Real Win32 Capture + Open Windows Scanner + Clipboard)
    let mut bench_card = v_flex()
        .w_full()
        .p(px(14.0))
        .gap(px(10.0))
        .rounded(px(8.0))
        .bg(t.bg_panel)
        .border_1()
        .border_color(t.border_subtle)
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .flex_wrap()
                .gap(px(8.0))
                .child(section_title("Live Interactive Test Bench (Real Win32 Hardware Test)", ws))
                .child(
                    h_flex()
                        .gap(px(6.0))
                        .flex_wrap()
                        .child(
                            div()
                                .h(px(28.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .bg(t.bg_elevated)
                                .border_1()
                                .border_color(palette.primary)
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .text_size(px(11.0))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.cu_test_capture_screen();
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("Test Capture Screen")),
                        )
                        .child(
                            div()
                                .h(px(28.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .bg(t.bg_elevated)
                                .border_1()
                                .border_color(t.border_subtle)
                                .cursor_pointer()
                                .hover(|s| s.border_color(palette.primary))
                                .flex()
                                .items_center()
                                .text_size(px(11.0))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.cu_test_scan_windows();
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("Scan Open Windows")),
                        )
                        .child(
                            div()
                                .h(px(28.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .bg(t.bg_elevated)
                                .border_1()
                                .border_color(t.border_subtle)
                                .cursor_pointer()
                                .hover(|s| s.border_color(palette.primary))
                                .flex()
                                .items_center()
                                .text_size(px(11.0))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.cu_test_clipboard_read();
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("Test Clipboard Read")),
                        ),
                ),
        );

    if let Some((cap_path, cap_w, cap_h)) = &ws.cu_last_capture_preview {
        let p_click = cap_path.clone();
        bench_card = bench_card.child(
            h_flex()
                .w_full()
                .p(px(8.0))
                .gap(px(12.0))
                .rounded(px(6.0))
                .bg(t.bg_editor)
                .border_1()
                .border_color(t.border_hairline)
                .items_center()
                .child(
                    gpui::img(cap_path.clone())
                        .w(px(240.0))
                        .h(px(136.0))
                        .rounded(px(5.0))
                        .object_fit(gpui::ObjectFit::Contain),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .gap(px(4.0))
                        .child(div().text_size(px(11.5)).text_color(t.text_primary).child(format!("Live Capture Preview ({cap_w}×{cap_h})")))
                        .child(div().text_size(px(10.0)).text_color(t.text_muted).child(cap_path.display().to_string()))
                        .child(
                            div()
                                .mt(px(4.0))
                                .h(px(24.0))
                                .w(px(140.0))
                                .rounded(px(4.0))
                                .bg(t.bg_elevated)
                                .border_1()
                                .border_color(t.border_subtle)
                                .cursor_pointer()
                                .flex()
                                .justify_center()
                                .items_center()
                                .text_size(px(10.0))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        this.open_media_lightbox(p_click.clone(), String::new(), 0);
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("Zoom Fullscreen ↗")),
                        ),
                ),
        );
    }

    if !ws.cu_test_clipboard_preview.is_empty() {
        bench_card = bench_card.child(
            div()
                .w_full()
                .p(px(8.0))
                .rounded(px(5.0))
                .bg(t.bg_editor)
                .border_1()
                .border_color(t.border_hairline)
                .font_family(crate::resolved_mono_font("JetBrains Mono"))
                .text_size(px(10.5))
                .text_color(t.text_secondary)
                .child(format!("Clipboard: {}", ws.cu_test_clipboard_preview)),
        );
    }

    if !ws.cu_scanned_windows.is_empty() {
        let mut win_list = v_flex().w_full().gap(px(4.0));
        for winfo in ws.cu_scanned_windows.iter().take(12) {
            let wt_focus = winfo.title.clone();
            let wt_min = winfo.title.clone();
            let wt_max = winfo.title.clone();
            let wt_snap = winfo.title.clone();
            win_list = win_list.child(
                h_flex()
                    .w_full()
                    .px(px(8.0))
                    .py(px(4.0))
                    .rounded(px(5.0))
                    .bg(t.bg_editor)
                    .border_1()
                    .border_color(t.border_hairline)
                    .justify_between()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(px(10.5))
                            .text_color(t.text_primary)
                            .child(winfo.title.clone()),
                    )
                    .child(
                        h_flex()
                            .gap(px(4.0))
                            .flex_shrink_0()
                            .child(
                                div()
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .bg(t.bg_elevated)
                                    .cursor_pointer()
                                    .text_size(px(9.5))
                                    .text_color(t.text_secondary)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, _win, cx| {
                                            this.cu_test_window_action(&wt_focus, "focus");
                                            cx.notify();
                                        }),
                                    )
                                    .child(i18n::tr("Focus")),
                            )
                            .child(
                                div()
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .bg(t.bg_elevated)
                                    .cursor_pointer()
                                    .text_size(px(9.5))
                                    .text_color(t.text_secondary)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, _win, cx| {
                                            this.cu_test_window_action(&wt_min, "minimize");
                                            cx.notify();
                                        }),
                                    )
                                    .child(i18n::tr("Min")),
                            )
                            .child(
                                div()
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .bg(t.bg_elevated)
                                    .cursor_pointer()
                                    .text_size(px(9.5))
                                    .text_color(t.text_secondary)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, _win, cx| {
                                            this.cu_test_window_action(&wt_max, "maximize");
                                            cx.notify();
                                        }),
                                    )
                                    .child(i18n::tr("Max")),
                            )
                            .child(
                                div()
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .bg(t.bg_elevated)
                                    .cursor_pointer()
                                    .text_size(px(9.5))
                                    .text_color(t.accent_emerald)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, _win, cx| {
                                            this.cu_test_window_action(&wt_snap, "snap");
                                            cx.notify();
                                        }),
                                    )
                                    .child(i18n::tr("Snap")),
                            ),
                    ),
            );
        }
        bench_card = bench_card.child(
            div()
                .id("cu-windows-scan-scroll")
                .w_full()
                .max_h(px(190.0))
                .overflow_y_scroll()
                .child(win_list),
        );
    }

    let tools_expanded = ws.v114.cu_tools_expanded;
    bench_card = bench_card.child(
        h_flex()
            .pt(px(4.0))
            .gap(px(6.0))
            .items_center()
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _ev, _win, cx| {
                    this.v114.cu_tools_expanded = !this.v114.cu_tools_expanded;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(t.text_muted)
                    .hover(|s| s.text_color(t.text_primary))
                    .child(if tools_expanded {
                        format!("▾ {}", i18n::tr("14 Active BYOK/Agent Tools:"))
                    } else {
                        format!("▸ {} (click to inspect)", i18n::tr("14 Active BYOK/Agent Tools:"))
                    }),
            ),
    );
    if tools_expanded {
        let mut tools_chips = h_flex().w_full().gap(px(5.0)).flex_wrap();
        for tname in [
            "computer_screenshot",
            "computer_window_screenshot",
            "computer_click",
            "computer_drag",
            "computer_type",
            "computer_key",
            "computer_scroll",
            "computer_windows",
            "computer_focus",
            "computer_manage_window",
            "computer_launch",
            "computer_clipboard_read",
            "computer_clipboard_write",
            "computer_processes",
        ] {
            tools_chips = tools_chips.child(
                div()
                    .px(px(7.0))
                    .py(px(2.5))
                    .rounded(px(4.0))
                    .bg(t.bg_editor)
                    .border_1()
                    .border_color(t.border_hairline)
                    .font_family(crate::resolved_mono_font("JetBrains Mono"))
                    .text_size(px(9.5))
                    .text_color(t.text_muted)
                    .child(tname),
            );
        }
        bench_card = bench_card.child(tools_chips);
    }

    // 5. Live Action Audit Log Card
    let mut audit_list = v_flex().w_full().gap(px(4.0));
    if audit_entries.is_empty() {
        audit_list = audit_list.child(
            div()
                .text_size(px(11.0))
                .text_color(t.text_muted)
                .child(i18n::tr("No Computer Use actions logged yet. Run a test above or enable CU for your AI Agent.")),
        );
    } else {
        for ent in audit_entries.iter().rev().take(20) {
            audit_list = audit_list.child(
                h_flex()
                    .w_full()
                    .px(px(8.0))
                    .py(px(3.5))
                    .rounded(px(4.0))
                    .bg(t.bg_editor)
                    .justify_between()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(8.0))
                            .items_center()
                            .child(div().text_size(px(9.5)).text_color(t.text_muted).child(format!("#{}", ent.seq)))
                            .child(div().font_family(crate::resolved_mono_font("JetBrains Mono")).text_size(px(10.0)).text_color(t.text_primary).child(ent.tool.clone()))
                            .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_size(px(10.0)).text_color(t.text_secondary).child(ent.detail.clone())),
                    )
                    .child(
                        div()
                            .px(px(6.0))
                            .py(px(1.5))
                            .rounded(px(3.0))
                            .text_size(px(9.0))
                            .text_color(if ent.ok { t.accent_emerald } else { t.accent_danger })
                            .child(if ent.ok { "OK" } else { "BLOCKED" }),
                    ),
            );
        }
    }

    let audit_card = v_flex()
        .w_full()
        .p(px(14.0))
        .gap(px(8.0))
        .rounded(px(8.0))
        .bg(t.bg_panel)
        .border_1()
        .border_color(t.border_subtle)
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .child(section_title("Live Action Audit Log", ws))
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(t.border_hairline)
                        .cursor_pointer()
                        .text_size(px(10.0))
                        .text_color(t.text_secondary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|_this, _ev, _win, cx| {
                                computer_use::clear_audit_log();
                                cx.notify();
                            }),
                        )
                        .child(i18n::tr("Clear Log")),
                ),
        )
        .child(
            div()
                .id("cu-audit-log-scroll")
                .w_full()
                .max_h(px(200.0))
                .overflow_y_scroll()
                .child(audit_list),
        );

    v_flex()
        .w_full()
        .min_w_0()
        .gap(px(14.0))
        .child(div().text_size(px(18.0)).text_color(t.text_primary).child(i18n::tr("Computer Use (Native Win32 Desktop Control)")))
        .child(master_card)
        .child(perm_card)
        .child(tuning_card)
        .child(bench_card)
        .child(audit_card)
}

fn render_settings_appearance(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();

    let all_entries = ws.themes.list_entries();
    let total_themes = all_entries.len();
    let q_theme = ws.theme_search_query.trim().to_ascii_lowercase();

    let is_light_theme = |th: &theme_core::NakrothTheme| -> bool {
        (th.bg_editor.r * 0.299 + th.bg_editor.g * 0.587 + th.bg_editor.b * 0.114) > 0.52
    };

    let render_theme_card = |id: String, name: String, ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>| -> Div {
        let active = ws.theme.id == id;
        let hovered = ws.hovered_theme_card.as_deref() == Some(id.as_str());
        let th = ws.themes.get(&id).cloned().unwrap_or_else(|| ws.theme.clone());
        let id_click = id.clone();
        let id_hover = id.clone();

        let preview_box = if hovered {
            // Live syntax-highlighted code + diff preview colored in THIS theme's real colors!
            let del_bg = Rgba { a: 0.18, ..th.accent_danger };
            let add_bg = Rgba { a: 0.18, ..th.accent_emerald };
            v_flex()
                .w_full()
                .h(px(116.0))
                .p(px(9.0))
                .gap(px(3.0))
                .rounded(px(6.0))
                .bg(th.bg_editor)
                .border_1()
                .border_color(th.border_hairline)
                .overflow_hidden()
                .font_family(crate::resolved_mono_font("JetBrains Mono"))
                .child(
                    h_flex()
                        .gap(px(4.0))
                        .text_size(px(10.0))
                        .child(div().text_color(th.syntax.keyword).child("function"))
                        .child(div().text_color(th.syntax.function).child("greet"))
                        .child(div().text_color(th.text_primary).child("(name) {")),
                )
                .child(
                    h_flex()
                        .w_full()
                        .px(px(4.0))
                        .py(px(1.5))
                        .rounded(px(3.0))
                        .bg(del_bg)
                        .gap(px(4.0))
                        .text_size(px(9.8))
                        .child(div().text_color(th.accent_danger).child("-"))
                        .child(div().text_color(th.syntax.keyword).child("return"))
                        .child(div().text_color(th.syntax.string).child("\"Hi, \""))
                        .child(div().text_color(th.text_primary).child("+ name;")),
                )
                .child(
                    h_flex()
                        .w_full()
                        .px(px(4.0))
                        .py(px(1.5))
                        .rounded(px(3.0))
                        .bg(add_bg)
                        .gap(px(4.0))
                        .text_size(px(9.8))
                        .child(div().text_color(th.accent_emerald).child("+"))
                        .child(div().text_color(th.syntax.keyword).child("const"))
                        .child(div().text_color(th.syntax.variable).child("msg"))
                        .child(div().text_color(th.text_primary).child("="))
                        .child(div().text_color(th.syntax.string).child("`Hello, ${name}!`;")),
                )
                .child(
                    h_flex()
                        .w_full()
                        .px(px(4.0))
                        .py(px(1.5))
                        .rounded(px(3.0))
                        .bg(add_bg)
                        .gap(px(4.0))
                        .text_size(px(9.8))
                        .child(div().text_color(th.accent_emerald).child("+"))
                        .child(div().text_color(th.syntax.keyword).child("return"))
                        .child(div().text_color(th.syntax.variable).child("msg;"))
                        .child(div().text_color(th.syntax.comment).child("// welcome")),
                )
                .child(
                    div()
                        .text_size(px(10.0))
                        .text_color(th.text_primary)
                        .child("}"),
                )
        } else {
            // Miniature wireframe IDE rendered in THIS theme's actual palette + 6-color syntax strip
            v_flex()
                .w_full()
                .h(px(116.0))
                .rounded(px(6.0))
                .bg(th.bg_void)
                .border_1()
                .border_color(th.border_hairline)
                .overflow_hidden()
                .child(
                    h_flex()
                        .flex_1()
                        .w_full()
                        .overflow_hidden()
                        .child(
                            // Mini sidebar
                            v_flex()
                                .w(px(64.0))
                                .h_full()
                                .p(px(7.0))
                                .gap(px(5.0))
                                .bg(th.bg_panel)
                                .border_r_1()
                                .border_color(th.border_hairline)
                                .child(
                                    h_flex()
                                        .gap(px(3.0))
                                        .child(div().size(px(4.5)).rounded(px(2.5)).bg(th.text_muted))
                                        .child(div().size(px(4.5)).rounded(px(2.5)).bg(th.text_muted))
                                        .child(div().size(px(4.5)).rounded(px(2.5)).bg(th.text_muted)),
                                )
                                .child(div().w(px(36.0)).h(px(4.0)).rounded(px(2.0)).bg(th.border_subtle))
                                .child(div().w(px(28.0)).h(px(4.0)).rounded(px(2.0)).bg(th.border_hairline))
                                .child(div().w(px(40.0)).h(px(4.0)).rounded(px(2.0)).bg(th.border_hairline))
                                .child(div().mt(px(14.0)).w(px(42.0)).h(px(5.0)).rounded(px(2.0)).bg(th.bg_elevated)),
                        )
                        .child(
                            // Mini editor pane
                            v_flex()
                                .flex_1()
                                .h_full()
                                .p(px(8.0))
                                .gap(px(6.0))
                                .bg(th.bg_editor)
                                .child(
                                    h_flex()
                                        .w_full()
                                        .justify_between()
                                        .child(
                                            h_flex()
                                                .gap(px(4.0))
                                                .child(div().w(px(18.0)).h(px(5.0)).rounded(px(2.0)).bg(th.syntax.keyword))
                                                .child(div().w(px(32.0)).h(px(5.0)).rounded(px(2.0)).bg(th.border_subtle)),
                                        )
                                        .child(div().w(px(18.0)).h(px(5.0)).rounded(px(2.0)).bg(th.accent_emerald)),
                                )
                                .child(div().w(px(72.0)).h(px(4.0)).rounded(px(2.0)).bg(th.border_subtle))
                                .child(
                                    h_flex()
                                        .gap(px(5.0))
                                        .child(div().w(px(20.0)).h(px(4.0)).rounded(px(2.0)).bg(th.accent_danger))
                                        .child(div().w(px(34.0)).h(px(4.0)).rounded(px(2.0)).bg(th.syntax.string)),
                                )
                                .child(
                                    h_flex()
                                        .gap(px(5.0))
                                        .child(div().w(px(16.0)).h(px(4.0)).rounded(px(2.0)).bg(th.accent_emerald))
                                        .child(div().w(px(44.0)).h(px(4.0)).rounded(px(2.0)).bg(th.syntax.function)),
                                )
                                .child(div().w(px(54.0)).h(px(4.0)).rounded(px(2.0)).bg(th.border_hairline)),
                        ),
                )
                .child(
                    // 6-color syntax spectrum bar
                    h_flex()
                        .w_full()
                        .h(px(3.5))
                        .child(div().flex_1().h_full().bg(th.accent_primary))
                        .child(div().flex_1().h_full().bg(th.accent_secondary))
                        .child(div().flex_1().h_full().bg(th.accent_emerald))
                        .child(div().flex_1().h_full().bg(th.syntax.function))
                        .child(div().flex_1().h_full().bg(th.syntax.keyword))
                        .child(div().flex_1().h_full().bg(th.syntax.string)),
                )
        };

        v_flex()
            .w(px(238.0))
            .p(px(8.0))
            .gap(px(7.0))
            .rounded(px(9.0))
            .bg(if active { palette.subtle_bg } else { t.bg_elevated })
            .border_1()
            .border_color(if active {
                palette.primary
            } else if hovered {
                t.text_muted
            } else {
                t.border_subtle
            })
            .cursor_pointer()
            .on_mouse_move(cx.listener(move |this, _ev: &MouseMoveEvent, _win, cx| {
                if this.hovered_theme_card.as_deref() != Some(id_hover.as_str()) {
                    this.hovered_theme_card = Some(id_hover.clone());
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    cx.stop_propagation();
                    this.switch_theme(&id_click);
                    cx.notify();
                }),
            )
            .child(preview_box)
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(px(12.0))
                            .text_color(t.text_primary)
                            .child(name),
                    )
                    .when(id.starts_with("custom-"), |row| {
                        let del_id = id.clone();
                        row.child(
                            div()
                                .px(px(5.0))
                                .py(px(1.0))
                                .rounded(px(4.0))
                                .bg(t.bg_panel)
                                .border_1()
                                .border_color(t.border_hairline)
                                .cursor_pointer()
                                .hover(|s| s.border_color(t.accent_danger).text_color(t.accent_danger))
                                .text_size(px(10.0))
                                .text_color(t.text_muted)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        this.delete_custom_ai_theme(&del_id);
                                        cx.notify();
                                    }),
                                )
                                .child("×"),
                        )
                    })
                    .when(active, |row| {
                        row.child(
                            div()
                                .px(px(6.0))
                                .py(px(1.5))
                                .rounded(px(4.0))
                                .bg(rgba(0x11241dff))
                                .border_1()
                                .border_color(t.accent_emerald)
                                .text_size(px(10.0))
                                .text_color(t.accent_emerald)
                                .child(i18n::tr("Active")),
                        )
                    }),
            )
    };

    // Recent themes row
    let mut recent_grid = h_flex().w_full().gap(px(10.0)).flex_wrap();
    let mut recent_count = 0usize;
    for rid in &ws.settings.recent_themes {
        if let Some((id, name)) = all_entries.iter().find(|(id, _)| id == rid) {
            if !q_theme.is_empty() && !name.to_ascii_lowercase().contains(&q_theme) {
                continue;
            }
            recent_grid = recent_grid.child(render_theme_card(id.clone(), name.clone(), ws, cx));
            recent_count += 1;
            if recent_count >= 3 {
                break;
            }
        }
    }

    // All filtered themes 3-column gallery
    let mut gallery_grid = h_flex().w_full().gap(px(10.0)).flex_wrap();
    for (id, name) in &all_entries {
        if !q_theme.is_empty()
            && !name.to_ascii_lowercase().contains(&q_theme)
            && !id.to_ascii_lowercase().contains(&q_theme)
        {
            continue;
        }
        if ws.theme_filter_mode != 0 {
            if let Some(th) = ws.themes.get(id) {
                let light = is_light_theme(th);
                if (ws.theme_filter_mode == 1 && light) || (ws.theme_filter_mode == 2 && !light) {
                    continue;
                }
            }
        }
        gallery_grid = gallery_grid.child(render_theme_card(id.clone(), name.clone(), ws, cx));
    }

    // Window Blur / Glass Mode (Windows 11 DWM Mica / Acrylic / Transparent)
    let mut blur_modes_row = h_flex().gap(px(6.0)).flex_wrap().items_center();
    for (id, lbl) in [
        ("off", "Off (Opaque)"),
        ("mica", "Mica (Win11)"),
        ("acrylic", "Acrylic (Glass Blur)"),
        ("transparent", "Transparent"),
    ] {
        let active = ws.settings.window_blur_mode == id;
        blur_modes_row = blur_modes_row.child(
            div()
                .h(px(28.0))
                .px(px(11.0))
                .rounded(px(6.0))
                .bg(if active { palette.subtle_bg } else { t.bg_elevated })
                .border_1()
                .border_color(if active { palette.primary } else { t.border_subtle })
                .cursor_pointer()
                .flex()
                .items_center()
                .text_size(px(11.5))
                .text_color(if active { palette.primary } else { t.text_primary })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        cx.stop_propagation();
                        this.apply_window_blur_mode(id);
                        cx.notify();
                    }),
                )
                .child(lbl),
        );
    }

    // Stepped glass opacity selector + Per-Surface Glass Tuner (Sidebar / Content / Composer)
    let mut global_op_row = h_flex().gap(px(4.0)).items_center();
    for pct in [20u32, 35, 50, 62, 75, 85, 94] {
        let frac = pct as f32 / 100.0;
        let active = (ws.settings.glass_opacity - frac).abs() < 0.06;
        global_op_row = global_op_row.child(
            div()
                .h(px(24.0))
                .px(px(7.0))
                .rounded(px(4.0))
                .bg(if active { palette.primary } else { t.bg_elevated })
                .cursor_pointer()
                .flex()
                .items_center()
                .text_size(px(10.5))
                .text_color(if active { t.text_on_accent } else { t.text_secondary })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        cx.stop_propagation();
                        this.set_glass_opacity(frac);
                        cx.notify();
                    }),
                )
                .child(format!("{pct}%")),
        );
    }
    let mk_surface_row = |label: &'static str, cur_val: f32, target_slot: u8, cx: &mut Context<NakrothRootWindow>| {
        let mut r = h_flex()
            .gap(px(4.0))
            .items_center()
            .child(div().w(px(74.0)).text_size(px(10.5)).text_color(t.text_muted).child(label));
        for pct in [45u32, 65, 80, 92] {
            let frac = pct as f32 / 100.0;
            let active = (cur_val - frac).abs() < 0.07;
            r = r.child(
                div()
                    .h(px(20.0))
                    .px(px(6.0))
                    .rounded(px(4.0))
                    .bg(if active { palette.primary } else { t.bg_elevated })
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .text_size(px(10.0))
                    .text_color(if active { t.text_on_accent } else { t.text_secondary })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            cx.stop_propagation();
                            match target_slot {
                                0 => this.settings.glass_sidebar_opacity = frac,
                                1 => this.settings.glass_content_opacity = frac,
                                _ => this.settings.glass_composer_opacity = frac,
                            }
                            let _ = this.settings.save_to(&paths::settings_file());
                            cx.notify();
                        }),
                    )
                    .child(format!("{pct}%")),
            );
        }
        r
    };
    let glass_op_steps = v_flex()
        .gap(px(6.0))
        .child(global_op_row)
        .child(mk_surface_row("Sidebar", ws.settings.glass_sidebar_opacity, 0, cx))
        .child(mk_surface_row("Content", ws.settings.glass_content_opacity, 1, cx))
        .child(mk_surface_row("Composer", ws.settings.glass_composer_opacity, 2, cx));

    // Custom Background Image / GIF / Video Card (with Opacity & Blur sliders!)
    let has_bg = !ws.settings.custom_bg_path.trim().is_empty();
    let bg_op_pct = (ws.settings.custom_bg_opacity * 100.0).round() as u32;
    let bg_blur_px = ws.settings.custom_bg_blur.round() as u32;

    let mut op_bar = h_flex().w_full().gap(px(3.0)).items_center();
    for step in 0..=10u32 {
        let val = step as f32 * 0.10;
        let filled = ws.settings.custom_bg_opacity + 0.02 >= val;
        op_bar = op_bar.child(
            div()
                .flex_1()
                .h(px(8.0))
                .rounded(px(4.0))
                .bg(if filled { palette.primary } else { t.bg_elevated })
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        cx.stop_propagation();
                        this.settings.custom_bg_opacity = val.clamp(0.0, 1.0);
                        this.sync_theme_translucency();
                        let _ = this.settings.save_to(&paths::settings_file());
                        cx.notify();
                    }),
                ),
        );
    }

    let mut blur_bar = h_flex().w_full().gap(px(3.0)).items_center();
    for step in 0..=8u32 {
        let px_val = (step * 3) as f32; // 0, 3, 6, 9, 12, 15, 18, 21, 24px
        let filled = ws.settings.custom_bg_blur + 0.5 >= px_val && px_val > 0.0;
        blur_bar = blur_bar.child(
            div()
                .flex_1()
                .h(px(8.0))
                .rounded(px(4.0))
                .bg(if filled { palette.primary } else { t.bg_elevated })
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        cx.stop_propagation();
                        this.settings.custom_bg_blur = px_val;
                        let _ = this.settings.save_to(&paths::settings_file());
                        this.reload_custom_bg_media();
                        cx.notify();
                    }),
                ),
        );
    }

    let mut bg_card = v_flex()
        .w_full()
        .p(px(14.0))
        .rounded(px(8.0))
        .bg(t.bg_panel)
        .border_1()
        .border_color(t.border_subtle)
        .gap(px(10.0))
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .child(
                    v_flex()
                        .gap(px(2.0))
                        .child(section_title("Background (Image / GIF / Video)", ws))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(t.text_muted)
                                .child(if !ws.custom_bg_status.is_empty() {
                                    ws.custom_bg_status.clone()
                                } else {
                                    "Pick PNG, JPG, WEBP, animated GIF, or MP4/WEBM video. Stored locally.".to_string()
                                }),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(8.0))
                        .items_center()
                        .when(has_bg, |row| {
                            row.child(
                                div()
                                    .h(px(28.0))
                                    .px(px(10.0))
                                    .rounded(px(6.0))
                                    .bg(t.bg_elevated)
                                    .border_1()
                                    .border_color(t.border_subtle)
                                    .cursor_pointer()
                                    .hover(|s| s.border_color(t.accent_danger))
                                    .flex()
                                    .items_center()
                                    .text_size(px(11.5))
                                    .text_color(t.text_secondary)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _ev, _win, cx| {
                                            cx.stop_propagation();
                                            this.clear_custom_bg();
                                            cx.notify();
                                        }),
                                    )
                                    .child(i18n::tr("Remove")),
                            )
                        })
                        .child(
                            div()
                                .h(px(28.0))
                                .px(px(12.0))
                                .rounded(px(6.0))
                                .bg(t.bg_elevated)
                                .border_1()
                                .border_color(palette.primary)
                                .cursor_pointer()
                                .hover(|s| s.bg(palette.subtle_bg))
                                .flex()
                                .items_center()
                                .text_size(px(11.5))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        this.choose_custom_bg_dialog(cx);
                                        cx.notify();
                                    }),
                                )
                                .child(if has_bg {
                                    "Replace image / video"
                                } else {
                                    "Choose image / video"
                                }),
                        ),
                ),
        );
    if has_bg {
        bg_card = bg_card
            .child(
                v_flex()
                    .w_full()
                    .gap(px(5.0))
                    .child(
                        h_flex()
                            .w_full()
                            .justify_between()
                            .child(div().text_size(px(11.5)).text_color(t.text_secondary).child(i18n::tr("Opacity")))
                            .child(div().text_size(px(11.5)).text_color(t.text_muted).child(format!("{bg_op_pct}%"))),
                    )
                    .child(op_bar),
            )
            .child(
                v_flex()
                    .w_full()
                    .gap(px(5.0))
                    .child(
                        h_flex()
                            .w_full()
                            .justify_between()
                            .child(div().text_size(px(11.5)).text_color(t.text_secondary).child(i18n::tr("Blur")))
                            .child(div().text_size(px(11.5)).text_color(t.text_muted).child(format!("{bg_blur_px}px"))),
                    )
                    .child(blur_bar),
            );
    }

    // Searchable Font Dropdown for UI Font
    let all_ui_fonts = [
        "Segoe UI",
        "Inter",
        "IBM Plex Sans",
        "System UI",
        "JetBrains Mono",
        "Cascadia Code",
        "Fira Code",
        "Consolas",
        "Arial",
        "Calibri",
    ];
    let font_dd_open = ws.font_dropdown_open == Some(0);
    let fq = ws.font_dropdown_search.trim().to_ascii_lowercase();
    let mut font_selector = v_flex().gap(px(6.0)).child(
        h_flex()
            .h(px(30.0))
            .w(px(220.0))
            .px(px(10.0))
            .rounded(px(6.0))
            .bg(t.bg_elevated)
            .border_1()
            .border_color(if font_dd_open { palette.primary } else { t.border_subtle })
            .justify_between()
            .items_center()
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _ev, _win, cx| {
                    cx.stop_propagation();
                    if this.font_dropdown_open == Some(0) {
                        this.font_dropdown_open = None;
                    } else {
                        this.font_dropdown_open = Some(0);
                        this.font_dropdown_search.clear();
                        this.input_target = InputTarget::FontDropdownSearch;
                    }
                    cx.notify();
                }),
            )
            .child(div().text_size(px(12.0)).text_color(t.text_primary).child(ws.settings.ui_font_family.clone()))
            .child(div().text_size(px(11.0)).text_color(t.text_muted).child("▾")),
    );
    if font_dd_open {
        let mut dd = v_flex()
            .w(px(240.0))
            .p(px(6.0))
            .gap(px(3.0))
            .rounded(px(8.0))
            .bg(t.bg_popover)
            .border_1()
            .border_color(palette.primary)
            .occlude()
            .on_mouse_down(MouseButton::Left, |_ev, _win, cx| cx.stop_propagation())
            .child(
                div()
                    .h(px(28.0))
                    .w_full()
                    .px(px(8.0))
                    .rounded(px(5.0))
                    .bg(t.bg_editor)
                    .border_1()
                    .border_color(t.border_hairline)
                    .flex()
                    .items_center()
                    .text_size(px(11.5))
                    .text_color(if ws.font_dropdown_search.is_empty() { t.text_muted } else { t.text_primary })
                    .child(if ws.font_dropdown_search.is_empty() {
                        "Search fonts…".to_string()
                    } else {
                        format!("{}│", ws.font_dropdown_search)
                    }),
            );
        for ff in all_ui_fonts {
            if !fq.is_empty() && !ff.to_ascii_lowercase().contains(&fq) {
                continue;
            }
            let active = ws.settings.ui_font_family == ff;
            dd = dd.child(
                h_flex()
                    .h(px(26.0))
                    .w_full()
                    .px(px(8.0))
                    .rounded(px(4.0))
                    .bg(if active { palette.subtle_bg } else { Rgba { a: 0.0, ..t.bg_popover } })
                    .cursor_pointer()
                    .hover(|s| s.bg(t.bg_elevated))
                    .justify_between()
                    .items_center()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            cx.stop_propagation();
                            this.settings.ui_font_family = ff.to_string();
                            this.font_dropdown_open = None;
                            this.input_target = InputTarget::None;
                            let _ = this.settings.save_to(&paths::settings_file());
                            cx.notify();
                        }),
                    )
                    .child(div().text_size(px(11.5)).text_color(t.text_primary).child(ff))
                    .when(active, |r| r.child(div().text_size(px(11.0)).text_color(palette.primary).child("✓"))),
            );
        }
        font_selector = font_selector.child(dd);
    }

    let mut colors_row = h_flex().gap(px(8.0)).items_center();
    for &c in ProjectIdentityColor::all() {
        let p = ProjectColorPalette::from_kind(c);
        let active = ws.project_color == c;
        colors_row = colors_row.child(
            div()
                .w(px(28.0))
                .h(px(28.0))
                .rounded(px(7.0))
                .bg(p.primary)
                .border_2()
                .border_color(if active { t.text_primary } else { t.bg_editor })
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.project_color = c;
                        this.project_color_custom = true;
                        cx.notify();
                    }),
                ),
        );
    }

    let mut scenes_row = h_flex().gap(px(6.0)).flex_wrap();
    for &sc in &[
        AnimatedSceneKind::StaticNone,
        AnimatedSceneKind::NakrothAbyssalHellfire,
    ] {
        let active = ws.backdrop.kind == sc;
        scenes_row = scenes_row.child(
            div()
                .h(px(28.0))
                .px(px(10.0))
                .rounded(px(5.0))
                .bg(if active { palette.subtle_bg } else { t.bg_elevated })
                .border_1()
                .border_color(if active { palette.primary } else { t.border_subtle })
                .cursor_pointer()
                .flex()
                .items_center()
                .text_size(px(11.5))
                .text_color(t.text_primary)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.set_animated_scene(sc);
                        cx.notify();
                    }),
                )
                .child(sc.label()),
        );
    }

    let mut skins_row = h_flex().gap(px(8.0)).flex_wrap().items_center();
    for (skin, lbl) in [
        (MascotSkin::NakrothDefaultExecutioner, "Nakroth Executioner (15-frame)"),
        (MascotSkin::NakrothDimensionBreaker, "Dimension Breaker (15-frame)"),
        (MascotSkin::NakrothAbyssalEmblem, "Abyssal Emblem (8-frame)"),
    ] {
        let active = ws.mascot_animator.skin == skin;
        skins_row = skins_row.child(
            div()
                .h(px(30.0))
                .px(px(11.0))
                .rounded(px(6.0))
                .bg(if active { palette.subtle_bg } else { t.bg_elevated })
                .border_1()
                .border_color(if active { palette.primary } else { t.border_subtle })
                .cursor_pointer()
                .flex()
                .items_center()
                .text_size(px(12.0))
                .text_color(t.text_primary)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.set_mascot_skin(skin);
                        cx.notify();
                    }),
                )
                .child(lbl),
        );
    }

    let mut voice_row = h_flex().gap(px(8.0)).flex_wrap().items_center();
    for (vp, lbl) in [
        (VoicePack::NakrothExecutioner, "Executioner Voice (21 AoV EN)"),
        (VoicePack::NakrothDimensionBreakerJp, "Dimension Breaker (27 Yuki Kaji JP)"),
        (VoicePack::Muted, "Muted"),
    ] {
        let active = ws.voice_pack == vp;
        voice_row = voice_row.child(
            div()
                .h(px(30.0))
                .px(px(11.0))
                .rounded(px(6.0))
                .bg(if active { palette.subtle_bg } else { t.bg_elevated })
                .border_1()
                .border_color(if active { palette.primary } else { t.border_subtle })
                .cursor_pointer()
                .flex()
                .items_center()
                .text_size(px(12.0))
                .text_color(t.text_primary)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.set_voice_pack(vp);
                        cx.notify();
                    }),
                )
                .child(lbl),
        );
    }
    voice_row = voice_row
        .child(
            div()
                .h(px(30.0))
                .px(px(10.0))
                .rounded(px(6.0))
                .bg(t.bg_elevated)
                .border_1()
                .border_color(t.border_subtle)
                .cursor_pointer()
                .hover(|s| s.border_color(palette.primary))
                .flex()
                .items_center()
                .text_size(px(11.5))
                .text_color(palette.primary)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        cx.stop_propagation();
                        this.preview_active_voice(cx);
                        cx.notify();
                    }),
                )
                .child(i18n::tr("Preview Voice")),
        )
        .child(
            div()
                .h(px(30.0))
                .px(px(10.0))
                .rounded(px(6.0))
                .bg(t.bg_elevated)
                .border_1()
                .border_color(t.border_subtle)
                .cursor_pointer()
                .hover(|s| s.border_color(t.accent_danger))
                .flex()
                .items_center()
                .text_size(px(11.5))
                .text_color(t.text_muted)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        cx.stop_propagation();
                        this.stop_voice_preview();
                        cx.notify();
                    }),
                )
                .child(i18n::tr("Stop")),
        );

    let mut filter_pills = h_flex().gap(px(4.0)).items_center();
    for (m, lbl) in [(0u8, "All"), (1, "Dark"), (2, "Light")] {
        let active = ws.theme_filter_mode == m;
        filter_pills = filter_pills.child(
            div()
                .h(px(26.0))
                .px(px(9.0))
                .rounded(px(5.0))
                .bg(if active { palette.subtle_bg } else { t.bg_elevated })
                .border_1()
                .border_color(if active { palette.primary } else { t.border_subtle })
                .cursor_pointer()
                .flex()
                .items_center()
                .text_size(px(11.0))
                .text_color(if active { palette.primary } else { t.text_secondary })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        cx.stop_propagation();
                        this.theme_filter_mode = m;
                        cx.notify();
                    }),
                )
                .child(lbl),
        );
    }

    let mut gallery_card = v_flex()
        .w_full()
        .p(px(14.0))
        .rounded(px(8.0))
        .bg(t.bg_panel)
        .border_1()
        .border_color(t.border_subtle)
        .gap(px(12.0))
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .flex_wrap()
                .gap(px(8.0))
                .child(
                    v_flex()
                        .gap(px(2.0))
                        .child(section_title("Theme Gallery (Hover card for live code preview)", ws))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .child(i18n::tr("Hover any theme to preview real syntax & diff colors before applying.")),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(8.0))
                        .items_center()
                        .child(
                            h_flex()
                                .h(px(28.0))
                                .w(px(200.0))
                                .px(px(9.0))
                                .gap(px(6.0))
                                .rounded(px(6.0))
                                .bg(t.bg_editor)
                                .border_1()
                                .border_color(if ws.input_target == InputTarget::ThemeSearch {
                                    palette.primary
                                } else {
                                    t.border_subtle
                                })
                                .items_center()
                                .cursor_text()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        this.input_target = InputTarget::ThemeSearch;
                                        cx.notify();
                                    }),
                                )
                                .child(svg().path("fluxicon/search.svg").size(px(12.5)).text_color(t.text_muted))
                                .child(
                                    div()
                                        .flex_1()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_size(px(11.5))
                                        .text_color(if ws.theme_search_query.is_empty() {
                                            t.text_muted
                                        } else {
                                            t.text_primary
                                        })
                                        .child(if ws.theme_search_query.is_empty() {
                                            format!("Search {total_themes} themes…")
                                        } else {
                                            format!("{}│", ws.theme_search_query)
                                        }),
                                ),
                        )
                        .child(filter_pills),
                ),
        );
    if recent_count > 0 {
        gallery_card = gallery_card
            .child(div().text_size(px(11.0)).text_color(t.text_muted).child(i18n::tr("Recent")))
            .child(recent_grid);
    }
    gallery_card = gallery_card
        .child(
            div()
                .text_size(px(11.0))
                .text_color(t.text_muted)
                .child(i18n::tr("Built-in & Installed VS Code Themes")),
        )
        .child(gallery_grid);

    v_flex()
        .w_full()
        .min_w_0()
        .gap(px(16.0))
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .child(div().text_size(px(18.0)).text_color(t.text_primary).child(i18n::t("settings.theme_title")))
                .child(
                    div()
                        .h(px(28.0))
                        .px(px(11.0))
                        .rounded(px(5.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(t.border_subtle)
                        .cursor_pointer()
                        .hover(|s| s.border_color(palette.primary))
                        .flex()
                        .items_center()
                        .text_size(px(11.5))
                        .text_color(t.text_primary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.import_vscode_theme_dialog(cx);
                                cx.notify();
                            }),
                        )
                        .child(i18n::tr("Import VS Code Theme (.json)…")),
                ),
        )
        .child(
            h_flex()
                .w_full()
                .p(px(12.0))
                .rounded(px(8.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_subtle)
                .justify_between()
                .items_center()
                .child(
                    v_flex()
                        .gap(px(2.0))
                        .child(div().text_size(px(12.5)).text_color(t.text_primary).child(i18n::tr("Want to design your own custom theme with AI?")))
                        .child(div().text_size(px(11.0)).text_color(t.text_muted).child(i18n::tr("Open top-level Creator Mode (Ctrl+5) to forge Themes, Icons, Logos, Palettes, Diagrams & Workspace Looks."))),
                )
                .child(
                    div()
                        .h(px(28.0))
                        .px(px(11.0))
                        .rounded(px(6.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(palette.primary)
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .text_size(px(11.0))
                        .text_color(t.text_primary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.switch_creator_tool(1, 0);
                                this.settings_open = false;
                                this.mode = theme_core::WorkspaceMode::Creator;
                                cx.notify();
                            }),
                        )
                        .child(i18n::tr("Open Creator Mode →")),
                ),
        )
        .child(gallery_card)
        .child(
            v_flex()
                .w_full()
                .p(px(14.0))
                .rounded(px(8.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_subtle)
                .gap(px(10.0))
                .child(section_title("Window Blur / Glass Mode (Windows 11 DWM)", ws))
                .child(blur_modes_row)
                .when(ws.settings.window_blur_mode != "off", |col| {
                    col.child(
                        h_flex()
                            .w_full()
                            .gap(px(10.0))
                            .items_center()
                            .child(div().text_size(px(11.5)).text_color(t.text_secondary).child(i18n::tr("Surface Opacity:")))
                            .child(glass_op_steps),
                    )
                }),
        )
        .child(bg_card)
        .child(
            v_flex()
                .w_full()
                .p(px(14.0))
                .rounded(px(8.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_subtle)
                .gap(px(10.0))
                .child(section_title("Interface Typography", ws))
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_start()
                        .flex_wrap()
                        .gap(px(10.0))
                        .child(font_selector)
                        .child(
                            h_flex()
                                .gap(px(8.0))
                                .items_center()
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(t.text_secondary)
                                        .child(format!("UI Font: {:.1}px", ws.settings.ui_font_size)),
                                )
                                .child(
                                    div()
                                        .h(px(26.0))
                                        .px(px(9.0))
                                        .rounded(px(5.0))
                                        .bg(t.bg_elevated)
                                        .border_1()
                                        .border_color(t.border_subtle)
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .text_size(px(11.5))
                                        .text_color(t.text_primary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                this.settings.ui_font_size =
                                                    (this.settings.ui_font_size - 0.5).max(10.0);
                                                let _ = this.settings.save_to(&paths::settings_file());
                                                cx.notify();
                                            }),
                                        )
                                        .child("A-"),
                                )
                                .child(
                                    div()
                                        .h(px(26.0))
                                        .px(px(9.0))
                                        .rounded(px(5.0))
                                        .bg(t.bg_elevated)
                                        .border_1()
                                        .border_color(t.border_subtle)
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .text_size(px(11.5))
                                        .text_color(t.text_primary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                this.settings.ui_font_size =
                                                    (this.settings.ui_font_size + 0.5).min(18.0);
                                                let _ = this.settings.save_to(&paths::settings_file());
                                                cx.notify();
                                            }),
                                        )
                                        .child("A+"),
                                ),
                        ),
                )
                .child(
                    h_flex()
                        .w_full()
                        .pt(px(8.0))
                        .border_t_1()
                        .border_color(t.border_hairline)
                        .justify_between()
                        .items_center()
                        .child(
                            v_flex()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(t.text_primary)
                                        .child(i18n::tr("Conversation Font Sizes & Close Guard")),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(t.text_muted)
                                        .child(i18n::tr("Independent message/AI response sizes (8–32px) and active-agent close confirmation")),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap(px(6.0))
                                .items_center()
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(t.text_secondary)
                                        .child(format!("You: {:.0}px", ws.settings.chat_user_font_size)),
                                )
                                .child(
                                    div()
                                        .h(px(24.0))
                                        .px(px(7.0))
                                        .rounded(px(4.0))
                                        .bg(t.bg_elevated)
                                        .border_1()
                                        .border_color(t.border_subtle)
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .text_size(px(11.0))
                                        .text_color(t.text_primary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                this.settings.chat_user_font_size =
                                                    (this.settings.chat_user_font_size - 1.0).max(8.0);
                                                let _ = this.settings.save_to(&paths::settings_file());
                                                cx.notify();
                                            }),
                                        )
                                        .child("-"),
                                )
                                .child(
                                    div()
                                        .h(px(24.0))
                                        .px(px(7.0))
                                        .rounded(px(4.0))
                                        .bg(t.bg_elevated)
                                        .border_1()
                                        .border_color(t.border_subtle)
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .text_size(px(11.0))
                                        .text_color(t.text_primary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                this.settings.chat_user_font_size =
                                                    (this.settings.chat_user_font_size + 1.0).min(32.0);
                                                let _ = this.settings.save_to(&paths::settings_file());
                                                cx.notify();
                                            }),
                                        )
                                        .child("+"),
                                )
                                .child(
                                    div()
                                        .pl(px(6.0))
                                        .text_size(px(11.0))
                                        .text_color(t.text_secondary)
                                        .child(format!("AI: {:.0}px", ws.settings.chat_ai_font_size)),
                                )
                                .child(
                                    div()
                                        .h(px(24.0))
                                        .px(px(7.0))
                                        .rounded(px(4.0))
                                        .bg(t.bg_elevated)
                                        .border_1()
                                        .border_color(t.border_subtle)
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .text_size(px(11.0))
                                        .text_color(t.text_primary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                this.settings.chat_ai_font_size =
                                                    (this.settings.chat_ai_font_size - 1.0).max(8.0);
                                                let _ = this.settings.save_to(&paths::settings_file());
                                                cx.notify();
                                            }),
                                        )
                                        .child("-"),
                                )
                                .child(
                                    div()
                                        .h(px(24.0))
                                        .px(px(7.0))
                                        .rounded(px(4.0))
                                        .bg(t.bg_elevated)
                                        .border_1()
                                        .border_color(t.border_subtle)
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .text_size(px(11.0))
                                        .text_color(t.text_primary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                this.settings.chat_ai_font_size =
                                                    (this.settings.chat_ai_font_size + 1.0).min(32.0);
                                                let _ = this.settings.save_to(&paths::settings_file());
                                                cx.notify();
                                            }),
                                        )
                                        .child("+"),
                                )
                                .child(
                                    div()
                                        .ml(px(6.0))
                                        .h(px(24.0))
                                        .px(px(8.0))
                                        .rounded(px(4.0))
                                        .bg(if ws.settings.confirm_close_active_agent {
                                            palette.subtle_bg
                                        } else {
                                            t.bg_elevated
                                        })
                                        .border_1()
                                        .border_color(if ws.settings.confirm_close_active_agent {
                                            palette.primary
                                        } else {
                                            t.border_subtle
                                        })
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .text_size(px(10.5))
                                        .text_color(t.text_primary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                this.settings.confirm_close_active_agent =
                                                    !this.settings.confirm_close_active_agent;
                                                let _ = this.settings.save_to(&paths::settings_file());
                                                cx.notify();
                                            }),
                                        )
                                        .child(if ws.settings.confirm_close_active_agent {
                                            "Close Guard: ON"
                                        } else {
                                            "Close Guard: OFF"
                                        }),
                                )
                                .child(
                                    div()
                                        .ml(px(6.0))
                                        .h(px(24.0))
                                        .px(px(8.0))
                                        .rounded(px(4.0))
                                        .bg(if ws.settings.pin_prompt_enabled {
                                            palette.subtle_bg
                                        } else {
                                            t.bg_elevated
                                        })
                                        .border_1()
                                        .border_color(if ws.settings.pin_prompt_enabled {
                                            palette.primary
                                        } else {
                                            t.border_subtle
                                        })
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .text_size(px(10.5))
                                        .text_color(t.text_primary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                this.settings.pin_prompt_enabled =
                                                    !this.settings.pin_prompt_enabled;
                                                let _ = this.settings.save_to(&paths::settings_file());
                                                cx.notify();
                                            }),
                                        )
                                        .child(if ws.settings.pin_prompt_enabled {
                                            "Pin Prompt: ON"
                                        } else {
                                            "Pin Prompt: OFF"
                                        }),
                                ),
                        ),
                ),
        )
        .child(
            v_flex()
                .w_full()
                .p(px(14.0))
                .rounded(px(8.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_subtle)
                .gap(px(10.0))
                .child(section_title("Project Identity Accent & Animated Backdrop", ws))
                .child(colors_row)
                .child(scenes_row),
        )
        .child(
            v_flex()
                .w_full()
                .p(px(14.0))
                .rounded(px(8.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_subtle)
                .gap(px(10.0))
                .child(section_title("Nakroth Mascot Skin & Voice Pack", ws))
                .child(skins_row)
                .child(voice_row),
        )
}

fn render_settings_editor_lsp(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let toggle = |label: &'static str, desc: &'static str, on: bool, which: u8, cx: &mut Context<NakrothRootWindow>| {
        h_flex()
            .min_h(px(40.0))
            .w_full()
            .px(px(12.0))
            .py(px(6.0))
            .rounded(px(6.0))
            .bg(t.bg_elevated)
            .border_1()
            .border_color(t.border_hairline)
            .justify_between()
            .items_center()
            .cursor_pointer()
            .hover(|s| s.border_color(t.border_subtle))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    match which {
                        0 => this.settings.minimap_enabled = !this.settings.minimap_enabled,
                        1 => {
                            this.settings.sticky_scroll_enabled =
                                !this.settings.sticky_scroll_enabled
                        }
                        2 => this.settings.format_on_save = !this.settings.format_on_save,
                        4 => this.settings.word_wrap = !this.settings.word_wrap,
                        5 => this.settings.line_numbers = !this.settings.line_numbers,
                        6 => this.settings.insert_spaces = !this.settings.insert_spaces,
                        7 => this.settings.auto_close_brackets = !this.settings.auto_close_brackets,
                        8 => {
                            this.settings.trim_trailing_whitespace =
                                !this.settings.trim_trailing_whitespace
                        }
                        9 => this.settings.scroll_beyond_last_line = !this.settings.scroll_beyond_last_line,
                        _ => {}
                    }
                    let _ = this.settings.save_to(&paths::settings_file());
                    cx.notify();
                }),
            )
            .child(
                v_flex()
                    .gap(px(1.0))
                    .child(div().text_size(px(12.5)).text_color(t.text_primary).child(label))
                    .child(div().text_size(px(10.5)).text_color(t.text_muted).child(desc)),
            )
            .child(
                div()
                    .px(px(9.0))
                    .py(px(3.0))
                    .rounded(px(4.0))
                    .bg(if on { palette.subtle_bg } else { t.bg_panel })
                    .border_1()
                    .border_color(if on { palette.primary } else { t.border_hairline })
                    .text_size(px(11.0))
                    .text_color(if on { palette.primary } else { t.text_muted })
                    .child(if on { "ON" } else { "OFF" }),
            )
    };

    let mut font_family_row = h_flex().gap(px(6.0)).flex_wrap().items_center();
    for ff in ["JetBrains Mono", "Cascadia Code", "Fira Code", "Consolas", "Source Code Pro"] {
        let active = ws.settings.editor_font_family == ff;
        font_family_row = font_family_row.child(
            div()
                .h(px(28.0))
                .px(px(10.0))
                .rounded(px(5.0))
                .bg(if active { palette.subtle_bg } else { t.bg_elevated })
                .border_1()
                .border_color(if active { palette.primary } else { t.border_subtle })
                .cursor_pointer()
                .flex()
                .items_center()
                .text_size(px(11.5))
                .text_color(t.text_primary)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.settings.editor_font_family = ff.to_string();
                        let _ = this.settings.save_to(&paths::settings_file());
                        cx.notify();
                    }),
                )
                .child(ff),
        );
    }

    let mut line_height_row = h_flex().gap(px(6.0)).items_center();
    for (lh, lbl) in [(1.3f32, "1.3×"), (1.5f32, "1.5×"), (1.7f32, "1.7×")] {
        let active = (ws.settings.editor_line_height - lh).abs() < 0.05;
        line_height_row = line_height_row.child(
            div()
                .h(px(26.0))
                .px(px(9.0))
                .rounded(px(5.0))
                .bg(if active { palette.subtle_bg } else { t.bg_elevated })
                .border_1()
                .border_color(if active { palette.primary } else { t.border_subtle })
                .cursor_pointer()
                .flex()
                .items_center()
                .text_size(px(11.5))
                .text_color(t.text_primary)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.settings.editor_line_height = lh;
                        let _ = this.settings.save_to(&paths::settings_file());
                        cx.notify();
                    }),
                )
                .child(lbl),
        );
    }

    let mut cursor_row = h_flex().gap(px(6.0)).items_center();
    for (st, lbl) in [("line", "Line"), ("block", "Block"), ("underline", "Underline")] {
        let active = ws.settings.editor_cursor_style == st;
        cursor_row = cursor_row.child(
            div()
                .h(px(26.0))
                .px(px(9.0))
                .rounded(px(5.0))
                .bg(if active { palette.subtle_bg } else { t.bg_elevated })
                .border_1()
                .border_color(if active { palette.primary } else { t.border_subtle })
                .cursor_pointer()
                .flex()
                .items_center()
                .text_size(px(11.5))
                .text_color(t.text_primary)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.settings.editor_cursor_style = st.to_string();
                        let _ = this.settings.save_to(&paths::settings_file());
                        cx.notify();
                    }),
                )
                .child(lbl),
        );
    }

    let ready_lsp_count = ws
        .discovered_lsp_servers
        .iter()
        .filter(|s| s.resolved_path.is_some())
        .count();
    let total_lsp_count = ws.discovered_lsp_servers.len();

    let mut lsp_list = v_flex().w_full().gap(px(8.0));
    for srv in &ws.discovered_lsp_servers {
        let ready = srv.resolved_path.is_some();
        let enabled = !ws
            .settings
            .disabled_lsp_servers
            .iter()
            .any(|d| d == &srv.binary_name);
        let bin_toggle = srv.binary_name.clone();
        let lbl_act = srv.label.clone();
        let install_cmd = srv.install_cmd.clone();
        let update_cmd = srv.update_cmd.clone();
        let path_sub = match &srv.resolved_path {
            Some(p) => format!("Ready ({}) — {}", srv.source, p.display()),
            None => format!("Not installed — {}", srv.install_cmd),
        };

        lsp_list = lsp_list.child(
            h_flex()
                .w_full()
                .min_w_0()
                .px(px(12.0))
                .py(px(9.0))
                .gap(px(10.0))
                .rounded(px(6.0))
                .bg(t.bg_elevated)
                .border_1()
                .border_color(if ready && enabled {
                    t.border_subtle
                } else {
                    t.border_hairline
                })
                .justify_between()
                .items_center()
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .gap(px(2.0))
                        .child(
                            h_flex()
                                .gap(px(8.0))
                                .items_center()
                                .child(
                                    div()
                                        .w(px(7.0))
                                        .h(px(7.0))
                                        .rounded(px(4.0))
                                        .flex_shrink_0()
                                        .bg(if !enabled {
                                            t.text_muted
                                        } else if ready {
                                            t.accent_emerald
                                        } else {
                                            t.accent_secondary
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .text_color(t.text_primary)
                                        .child(srv.label.clone()),
                                )
                                .child(
                                    div()
                                        .px(px(6.0))
                                        .py(px(1.0))
                                        .rounded(px(4.0))
                                        .bg(t.bg_panel)
                                        .text_size(px(10.5))
                                        .text_color(t.text_muted)
                                        .child(srv.binary_name.clone()),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(if ready { t.accent_emerald } else { t.text_muted })
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .child(path_sub),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(6.0))
                        .flex_shrink_0()
                        .items_center()
                        .child(
                            div()
                                .h(px(26.0))
                                .px(px(9.0))
                                .rounded(px(5.0))
                                .bg(if enabled { palette.subtle_bg } else { t.bg_panel })
                                .border_1()
                                .border_color(if enabled { palette.primary } else { t.border_subtle })
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .text_size(px(11.0))
                                .text_color(if enabled { t.text_primary } else { t.text_muted })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        this.toggle_lsp_server(&bin_toggle);
                                        cx.notify();
                                    }),
                                )
                                .child(if enabled { "ON" } else { "OFF" }),
                        )
                        .child(if ready {
                            let lbl_u = lbl_act.clone();
                            div()
                                .h(px(26.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .bg(t.bg_panel)
                                .border_1()
                                .border_color(t.border_subtle)
                                .cursor_pointer()
                                .hover(|s| s.border_color(palette.primary))
                                .flex()
                                .items_center()
                                .text_size(px(11.0))
                                .text_color(t.accent_secondary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        this.install_or_update_lsp_server(&lbl_u, &update_cmd, true);
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("Update"))
                        } else {
                            let lbl_i = lbl_act.clone();
                            div()
                                .h(px(26.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .bg(t.accent_secondary)
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .text_size(px(11.0))
                                .text_color(t.bg_void)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        this.install_or_update_lsp_server(&lbl_i, &install_cmd, false);
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("Install"))
                        }),
                ),
        );
    }

    v_flex()
        .w_full()
        .min_w_0()
        .gap(px(16.0))
        .child(div().text_size(px(18.0)).text_color(t.text_primary).child(i18n::t("settings.editor_title")))
        .child(
            v_flex()
                .w_full()
                .p(px(14.0))
                .rounded(px(8.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_subtle)
                .gap(px(12.0))
                .child(section_title("Typography & Cursor", ws))
                .child(font_family_row)
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .flex_wrap()
                        .gap(px(12.0))
                        .child(
                            h_flex()
                                .gap(px(8.0))
                                .items_center()
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(t.text_secondary)
                                        .child(format!("Font Size: {:.1}px", ws.settings.editor_font_size)),
                                )
                                .child(
                                    div()
                                        .h(px(26.0))
                                        .px(px(9.0))
                                        .rounded(px(5.0))
                                        .bg(t.bg_elevated)
                                        .border_1()
                                        .border_color(t.border_subtle)
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .text_size(px(11.5))
                                        .text_color(t.text_primary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                this.settings.editor_font_size =
                                                    (this.settings.editor_font_size - 1.0).max(10.0);
                                                let _ = this.settings.save_to(&paths::settings_file());
                                                cx.notify();
                                            }),
                                        )
                                        .child("A-"),
                                )
                                .child(
                                    div()
                                        .h(px(26.0))
                                        .px(px(9.0))
                                        .rounded(px(5.0))
                                        .bg(t.bg_elevated)
                                        .border_1()
                                        .border_color(t.border_subtle)
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .text_size(px(11.5))
                                        .text_color(t.text_primary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                this.settings.editor_font_size =
                                                    (this.settings.editor_font_size + 1.0).min(24.0);
                                                let _ = this.settings.save_to(&paths::settings_file());
                                                cx.notify();
                                            }),
                                        )
                                        .child("A+"),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap(px(8.0))
                                .items_center()
                                .child(div().text_size(px(12.0)).text_color(t.text_secondary).child(i18n::tr("Line Height:")))
                                .child(line_height_row),
                        )
                        .child(
                            h_flex()
                                .gap(px(8.0))
                                .items_center()
                                .child(div().text_size(px(12.0)).text_color(t.text_secondary).child(i18n::tr("Cursor:")))
                                .child(cursor_row),
                        ),
                ),
        )
        .child(
            v_flex()
                .w_full()
                .p(px(14.0))
                .rounded(px(8.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_subtle)
                .gap(px(8.0))
                .child(section_title("Indentation & Editing Behavior", ws))
                .child(
                    h_flex()
                        .h(px(38.0))
                        .w_full()
                        .px(px(12.0))
                        .rounded(px(6.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(t.border_hairline)
                        .items_center()
                        .justify_between()
                        .cursor_pointer()
                        .hover(|s| s.border_color(t.border_subtle))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.settings.tab_size = match this.settings.tab_size {
                                    2 => 4,
                                    4 => 8,
                                    _ => 2,
                                };
                                let _ = this.settings.save_to(&paths::settings_file());
                                cx.notify();
                            }),
                        )
                        .child(div().text_size(px(12.5)).text_color(t.text_primary).child(i18n::tr("Tab Size")))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(t.accent_secondary)
                                .child(format!("{} spaces", ws.settings.tab_size)),
                        ),
                )
                .child(toggle("Insert Spaces", "Use spaces instead of hard Tab characters", ws.settings.insert_spaces, 6, cx))
                .child(toggle("Code Minimap", "Show compact overview bar on right edge of editor", ws.settings.minimap_enabled, 0, cx))
                .child(toggle("Word Wrap", "Wrap long lines inside editor viewport", ws.settings.word_wrap, 4, cx))
                .child(toggle("Show Line Numbers", "Display line gutter numbers", ws.settings.line_numbers, 5, cx))
                .child(toggle("Scroll Beyond Last Line", "Allow scrolling past the final line (VS Code default)", ws.settings.scroll_beyond_last_line, 9, cx))
                .child(toggle("Sticky Scroll Scope Header", "Pin enclosing function/struct header at top", ws.settings.sticky_scroll_enabled, 1, cx))
                .child(toggle("Format on Save", "Auto-format buffer on Ctrl+S", ws.settings.format_on_save, 2, cx))
                .child(toggle("Auto-Close Brackets & Quotes", "Automatically insert matching pairs while typing", ws.settings.auto_close_brackets, 7, cx))
                .child(toggle("Trim Trailing Whitespace", "Strip trailing spaces on save", ws.settings.trim_trailing_whitespace, 8, cx)),
        )
        .child(
            v_flex()
                .w_full()
                .p(px(14.0))
                .rounded(px(8.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_subtle)
                .gap(px(10.0))
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .child(
                            v_flex()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(13.5))
                                        .text_color(t.text_primary)
                                        .child(format!(
                                            "Language Servers (LSP) — {ready_lsp_count}/{total_lsp_count} Ready"
                                        )),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(t.text_muted)
                                        .child(i18n::tr("Auto-detected from PATH, workspace (.venv / node_modules), and installed VS Code .vsix extensions.")),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .h(px(28.0))
                                        .px(px(10.0))
                                        .rounded(px(5.0))
                                        .bg(t.bg_elevated)
                                        .border_1()
                                        .border_color(t.border_subtle)
                                        .cursor_pointer()
                                        .hover(|s| s.border_color(palette.primary))
                                        .flex()
                                        .items_center()
                                        .text_size(px(11.5))
                                        .text_color(t.accent_secondary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                this.update_all_installed_lsp_servers();
                                                cx.notify();
                                            }),
                                        )
                                        .child(i18n::tr("Update All")),
                                )
                                .child(
                                    div()
                                        .h(px(28.0))
                                        .px(px(10.0))
                                        .rounded(px(5.0))
                                        .bg(t.bg_elevated)
                                        .border_1()
                                        .border_color(t.border_subtle)
                                        .cursor_pointer()
                                        .hover(|s| s.border_color(palette.primary))
                                        .flex()
                                        .items_center()
                                        .text_size(px(11.5))
                                        .text_color(t.text_primary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                this.refresh_lsp_servers();
                                                cx.notify();
                                            }),
                                        )
                                        .child(i18n::tr("Re-scan")),
                                ),
                        ),
                )
                .child(lsp_list),
        )
}

fn render_settings_ssh_wsl(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();

    let has_pwsh7 = crate::pty_terminal::resolve_pwsh_path().is_some();
    let mut shell_row = h_flex().gap(px(5.0)).flex_wrap().items_center();
    for (id, lbl) in [
        ("pwsh", if has_pwsh7 { "PowerShell 7" } else { "PowerShell 7 (auto)" }),
        ("powershell", "PowerShell 5"),
        ("git-bash", "Git Bash"),
        ("cmd", "CMD"),
        ("wsl", "WSL"),
    ] {
        let active = ws.settings.terminal_default_shell == id;
        shell_row = shell_row.child(
            div()
                .h(px(26.0))
                .px(px(10.0))
                .rounded(px(5.0))
                .bg(if active { palette.subtle_bg } else { t.bg_elevated })
                .border_1()
                .border_color(if active { palette.primary } else { t.border_hairline })
                .cursor_pointer()
                .flex()
                .items_center()
                .text_size(px(11.0))
                .text_color(if active { t.text_primary } else { t.text_secondary })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.settings.terminal_default_shell = id.to_string();
                        this.terminal_shell_profile = id.to_string();
                        let _ = this.settings.save_to(&paths::settings_file());
                        this.settings_status_toast = format!("Default terminal shell: {lbl}");
                        cx.notify();
                    }),
                )
                .child(lbl),
        );
    }

    let mut term_bg_dots = h_flex().gap(px(6.0)).items_center();
    for (id, lbl, swatch) in [
        ("", "Theme", t.bg_void),
        ("obsidian", "Obsidian", rgba(0x09090cff)),
        ("midnight", "Midnight", rgba(0x0a0d14ff)),
        ("matrix", "Matrix", rgba(0x06100aff)),
        ("crimson", "Crimson", rgba(0x14090cff)),
    ] {
        let active = ws.settings.terminal_bg_color.eq_ignore_ascii_case(id);
        term_bg_dots = term_bg_dots.child(
            h_flex()
                .h(px(24.0))
                .px(px(7.0))
                .gap(px(5.0))
                .rounded(px(99.0))
                .bg(if active { palette.subtle_bg } else { t.bg_panel })
                .border_1()
                .border_color(if active { palette.primary } else { t.border_hairline })
                .cursor_pointer()
                .items_center()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.settings.terminal_bg_color = id.to_string();
                        let _ = this.settings.save_to(&paths::settings_file());
                        this.settings_status_toast = format!("Terminal background: {lbl}");
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .size(px(10.0))
                        .rounded(px(99.0))
                        .bg(swatch)
                        .border_1()
                        .border_color(t.border_subtle),
                )
                .child(div().text_size(px(10.5)).text_color(if active { t.text_primary } else { t.text_muted }).child(lbl)),
        );
    }

    let mut cursor_row = h_flex()
        .p(px(2.0))
        .gap(px(2.0))
        .rounded(px(6.0))
        .bg(t.bg_editor)
        .border_1()
        .border_color(t.border_hairline)
        .items_center();
    for (st, lbl) in [("block", "Block"), ("line", "Line"), ("underline", "Underline")] {
        let active = ws.settings.terminal_cursor_style == st;
        cursor_row = cursor_row.child(
            div()
                .h(px(22.0))
                .px(px(8.0))
                .rounded(px(4.0))
                .bg(if active { palette.subtle_bg } else { Rgba { a: 0.0, ..t.bg_editor } })
                .cursor_pointer()
                .flex()
                .items_center()
                .text_size(px(10.5))
                .text_color(if active { t.text_primary } else { t.text_muted })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.settings.terminal_cursor_style = st.to_string();
                        let _ = this.settings.save_to(&paths::settings_file());
                        cx.notify();
                    }),
                )
                .child(lbl),
        );
    }

    let mut position_row = h_flex()
        .p(px(2.0))
        .gap(px(2.0))
        .rounded(px(6.0))
        .bg(t.bg_editor)
        .border_1()
        .border_color(t.border_hairline)
        .items_center();
    for (pos, lbl) in [("bottom", "Bottom"), ("right", "Right")] {
        let active = ws.settings.terminal_position.eq_ignore_ascii_case(pos);
        position_row = position_row.child(
            div()
                .h(px(22.0))
                .px(px(8.0))
                .rounded(px(4.0))
                .bg(if active { palette.subtle_bg } else { Rgba { a: 0.0, ..t.bg_editor } })
                .cursor_pointer()
                .flex()
                .items_center()
                .text_size(px(10.5))
                .text_color(if active { t.text_primary } else { t.text_muted })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.settings.terminal_position = pos.to_string();
                        let _ = this.settings.save_to(&paths::settings_file());
                        cx.notify();
                    }),
                )
                .child(lbl),
        );
    }

    let mut ssh_card = v_flex()
        .w_full()
        .p(px(14.0))
        .rounded(px(8.0))
        .bg(t.bg_panel)
        .border_1()
        .border_color(t.border_subtle)
        .gap(px(8.0))
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .child(section_title("Remote SSH & VPS Hosts (~/.ssh/config)", ws))
                .child(
                    h_flex()
                        .gap(px(6.0))
                        .child(
                            div()
                                .h(px(26.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .bg(palette.subtle_bg)
                                .border_1()
                                .border_color(palette.primary)
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .text_size(px(11.5))
                                .text_color(palette.primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        this.open_ssh_picker();
                                        this.ssh_add_form_open = true;
                                        this.input_target = InputTarget::SshFormName;
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("+ Add Remote Host")),
                        ),
                ),
        );

    if !ws.ssh_status_msg.is_empty() {
        ssh_card = ssh_card.child(
            div()
                .text_size(px(11.0))
                .text_color(t.accent_emerald)
                .child(ws.ssh_status_msg.clone()),
        );
    }

    if ws.ssh_hosts.is_empty() {
        ssh_card = ssh_card.child(
            div()
                .text_size(px(12.0))
                .text_color(t.text_muted)
                .child(i18n::tr("No hosts found in ~/.ssh/config. Click '+ Add Remote Host' to add your VPS.")),
        );
    } else {
        for h in ws.ssh_hosts.iter().take(16) {
            let alias = h.alias.clone();
            let alias_conn = h.alias.clone();
            let alias_browse = h.alias.clone();
            let alias_del = h.alias.clone();
            let user_s = h.user.as_deref().unwrap_or("root");
            ssh_card = ssh_card.child(
                h_flex()
                    .w_full()
                    .h(px(38.0))
                    .px(px(12.0))
                    .rounded(px(6.0))
                    .bg(t.bg_elevated)
                    .border_1()
                    .border_color(t.border_hairline)
                    .justify_between()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(t.text_primary)
                            .child(format!(
                                "{} ({}@{}:{})",
                                h.alias,
                                user_s,
                                h.hostname.as_deref().unwrap_or("localhost"),
                                h.port.unwrap_or(22)
                            )),
                    )
                    .child(
                        h_flex()
                            .gap(px(6.0))
                            .items_center()
                            .child(
                                div()
                                    .h(px(24.0))
                                    .px(px(8.0))
                                    .rounded(px(5.0))
                                    .bg(t.bg_panel)
                                    .border_1()
                                    .border_color(t.border_subtle)
                                    .cursor_pointer()
                                    .hover(|s| s.border_color(palette.primary))
                                    .flex()
                                    .items_center()
                                    .text_size(px(11.0))
                                    .text_color(palette.primary)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, _win, cx| {
                                            cx.stop_propagation();
                                            this.settings_open = false;
                                            this.connect_ssh_target(&alias_conn, cx);
                                            cx.notify();
                                        }),
                                    )
                                    .child(i18n::tr("SSH Terminal")),
                            )
                            .child(
                                div()
                                    .h(px(24.0))
                                    .px(px(8.0))
                                    .rounded(px(5.0))
                                    .bg(t.bg_panel)
                                    .border_1()
                                    .border_color(t.border_subtle)
                                    .cursor_pointer()
                                    .hover(|s| s.border_color(t.accent_emerald))
                                    .flex()
                                    .items_center()
                                    .text_size(px(11.0))
                                    .text_color(t.accent_emerald)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, _win, cx| {
                                            cx.stop_propagation();
                                            this.browse_ssh_remote_dir(alias_browse.clone(), "~".into(), cx);
                                            cx.notify();
                                        }),
                                    )
                                    .child(i18n::tr("Browse VPS")),
                            )
                            .child(
                                div()
                                    .h(px(24.0))
                                    .px(px(8.0))
                                    .rounded(px(5.0))
                                    .bg(t.bg_panel)
                                    .border_1()
                                    .border_color(t.border_subtle)
                                    .cursor_pointer()
                                    .hover(|s| s.border_color(t.accent_secondary))
                                    .flex()
                                    .items_center()
                                    .text_size(px(11.0))
                                    .text_color(t.accent_secondary)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, _win, cx| {
                                            cx.stop_propagation();
                                            this.run_terminal_command_async(
                                                format!("ssh -o BatchMode=yes -o ConnectTimeout=6 {alias} \"hostname && uname -sr\""),
                                                cx,
                                            );
                                            cx.notify();
                                        }),
                                    )
                                    .child(i18n::tr("Test")),
                            )
                            .child(
                                div()
                                    .h(px(24.0))
                                    .px(px(7.0))
                                    .rounded(px(5.0))
                                    .bg(t.bg_panel)
                                    .border_1()
                                    .border_color(t.border_subtle)
                                    .cursor_pointer()
                                    .hover(|s| s.border_color(t.accent_danger))
                                    .flex()
                                    .items_center()
                                    .text_size(px(11.0))
                                    .text_color(t.accent_danger)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, _win, cx| {
                                            cx.stop_propagation();
                                            this.delete_ssh_host(&alias_del);
                                            cx.notify();
                                        }),
                                    )
                                    .child("×"),
                            ),
                    ),
            );
        }
    }

    // Remote VPS File Browser inside Terminal & SSH Settings when browsing a host!
    if let Some(active_h) = ws.ssh_active_host.clone() {
        let mut browser = v_flex()
            .w_full()
            .mt(px(6.0))
            .p(px(10.0))
            .rounded(px(6.0))
            .bg(t.bg_editor)
            .border_1()
            .border_color(t.border_hairline)
            .gap(px(4.0))
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(palette.primary)
                            .child(format!("VPS Files · {}:{}", active_h, ws.ssh_remote_path)),
                    )
                    .child(
                        div()
                            .px(px(7.0))
                            .py(px(2.0))
                            .rounded(px(4.0))
                            .bg(t.bg_elevated)
                            .cursor_pointer()
                            .text_size(px(10.5))
                            .text_color(t.text_secondary)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener({
                                    let h_up = active_h.clone();
                                    let cur_p = ws.ssh_remote_path.clone();
                                    move |this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        let parent = host::parent_remote_posix_path(&cur_p);
                                        this.browse_ssh_remote_dir(h_up.clone(), parent, cx);
                                        cx.notify();
                                    }
                                }),
                            )
                            .child(".. Up"),
                    ),
            );
        for (entry_name, is_dir) in ws.ssh_remote_entries.iter().take(24) {
            let h_c = active_h.clone();
            let full_remote = host::join_remote_posix_path(&ws.ssh_remote_path, entry_name);
            let is_d = *is_dir;
            browser = browser.child(
                h_flex()
                    .h(px(26.0))
                    .w_full()
                    .px(px(8.0))
                    .gap(px(7.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(t.bg_elevated))
                    .items_center()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            cx.stop_propagation();
                            if is_d {
                                this.browse_ssh_remote_dir(h_c.clone(), full_remote.clone(), cx);
                            } else {
                                this.open_ssh_remote_file(h_c.clone(), full_remote.clone(), cx);
                            }
                            cx.notify();
                        }),
                    )
                    .child(
                        svg()
                            .path(if is_d { "fluxicon/folder.svg" } else { "fluxicon/file-text.svg" })
                            .size(px(13.0))
                            .text_color(if is_d { palette.primary } else { t.text_muted }),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(t.text_primary)
                            .child(if is_d { format!("{entry_name}/") } else { entry_name.clone() }),
                    ),
            );
        }
        ssh_card = ssh_card.child(browser);
    }

    let mut wsl_card = v_flex()
        .w_full()
        .p(px(14.0))
        .rounded(px(8.0))
        .bg(t.bg_panel)
        .border_1()
        .border_color(t.border_subtle)
        .gap(px(8.0))
        .child(section_title("WSL2 Distributions", ws));
    if ws.wsl_distros.is_empty() {
        wsl_card = wsl_card.child(
            div()
                .text_size(px(12.0))
                .text_color(t.text_muted)
                .child(i18n::tr("No WSL2 distributions detected.")),
        );
    } else {
        for d in ws.wsl_distros.iter().take(8) {
            let dc = d.clone();
            wsl_card = wsl_card.child(
                h_flex()
                    .w_full()
                    .h(px(36.0))
                    .px(px(12.0))
                    .rounded(px(6.0))
                    .bg(t.bg_elevated)
                    .border_1()
                    .border_color(t.border_hairline)
                    .justify_between()
                    .items_center()
                    .child(div().text_size(px(12.0)).text_color(t.text_primary).child(d.clone()))
                    .child(
                        div()
                            .h(px(26.0))
                            .px(px(10.0))
                            .rounded(px(5.0))
                            .bg(t.bg_panel)
                            .border_1()
                            .border_color(t.border_subtle)
                            .cursor_pointer()
                            .hover(|s| s.border_color(t.accent_emerald))
                            .flex()
                            .items_center()
                            .text_size(px(11.5))
                            .text_color(t.accent_emerald)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    this.terminal_shell_profile = format!("wsl -d {dc}");
                                    this.start_interactive_pty_shell(&format!("wsl -d {dc}"), None);
                                    this.settings_open = false;
                                    cx.notify();
                                }),
                            )
                            .child(i18n::tr("Open WSL Shell")),
                    ),
            );
        }
    }

    v_flex()
        .w_full()
        .min_w_0()
        .gap(px(16.0))
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .child(div().text_size(px(18.0)).text_color(t.text_primary).child(i18n::t("settings.terminal_title")))
                .child(
                    div()
                        .h(px(28.0))
                        .px(px(11.0))
                        .rounded(px(5.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(t.border_subtle)
                        .cursor_pointer()
                        .hover(|s| s.border_color(palette.primary))
                        .flex()
                        .items_center()
                        .text_size(px(11.5))
                        .text_color(t.text_primary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.import_ghostty_config_dialog(cx);
                                cx.notify();
                            }),
                        )
                        .child(i18n::tr("Import Ghostty Config")),
                ),
        )
        .child(
            v_flex()
                .w_full()
                .p(px(14.0))
                .rounded(px(8.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_subtle)
                .gap(px(12.0))
                .child(section_title("Integrated Terminal", ws))
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .flex_wrap()
                        .gap(px(8.0))
                        .child(div().text_size(px(12.0)).text_color(t.text_primary).child(i18n::tr("Default shell profile")))
                        .child(shell_row),
                )
                .child({
                    // Clean, minimal Font & Typography row (1 editable box + 3 quick picks + Size/Line steppers — zero button clutter!)
                    let font_focused = ws.input_target == InputTarget::TerminalCustomFont;
                    let draft_lbl = if ws.v114.terminal_custom_font_draft.is_empty() {
                        ws.settings.terminal_font_family.clone()
                    } else {
                        ws.v114.terminal_custom_font_draft.clone()
                    };
                    let resolved_now = crate::resolved_mono_font(&ws.settings.terminal_font_family);
                    v_flex()
                        .w_full()
                        .gap(px(8.0))
                        .child(
                            h_flex()
                                .w_full()
                                .justify_between()
                                .items_center()
                                .flex_wrap()
                                .gap(px(8.0))
                                .child(
                                    v_flex()
                                        .gap(px(1.0))
                                        .child(div().text_size(px(12.0)).text_color(t.text_primary).child(i18n::tr("Terminal Font & Typography")))
                                        .child(
                                            div()
                                                .text_size(px(10.5))
                                                .text_color(t.text_muted)
                                                .child(format!("Active monospace: {resolved_now} (type any Nerd Font & press Enter)")),
                                        ),
                                )
                                .child(
                                    h_flex()
                                        .gap(px(6.0))
                                        .items_center()
                                        .child(
                                            div()
                                                .w(px(210.0))
                                                .h(px(26.0))
                                                .px(px(8.0))
                                                .rounded(px(5.0))
                                                .bg(t.bg_editor)
                                                .border_1()
                                                .border_color(if font_focused { palette.primary } else { t.border_subtle })
                                                .flex()
                                                .items_center()
                                                .cursor_text()
                                                .overflow_hidden()
                                                .whitespace_nowrap()
                                                .text_size(px(11.0))
                                                .text_color(if draft_lbl.is_empty() { t.text_muted } else { t.text_primary })
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(|this, _ev, _win, cx| {
                                                        if this.v114.terminal_custom_font_draft.is_empty() {
                                                            this.v114.terminal_custom_font_draft =
                                                                this.settings.terminal_font_family.clone();
                                                        }
                                                        this.input_target = InputTarget::TerminalCustomFont;
                                                        cx.notify();
                                                    }),
                                                )
                                                .child(if draft_lbl.is_empty() {
                                                    "CaskaydiaCove Nerd Font".to_string()
                                                } else {
                                                    draft_lbl
                                                }),
                                        )
                                        .child(
                                            div()
                                                .h(px(26.0))
                                                .px(px(9.0))
                                                .rounded(px(5.0))
                                                .bg(palette.subtle_bg)
                                                .border_1()
                                                .border_color(palette.primary)
                                                .cursor_pointer()
                                                .flex()
                                                .items_center()
                                                .text_size(px(10.5))
                                                .text_color(t.text_primary)
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(|this, _ev, _win, cx| {
                                                        let chosen = this.v114.terminal_custom_font_draft.trim().to_string();
                                                        if !chosen.is_empty() {
                                                            this.settings.terminal_font_family = chosen.clone();
                                                            let _ = this.settings.save_to(&paths::settings_file());
                                                            this.sync_terminal_pty_sizes();
                                                            this.settings_status_toast = format!("Terminal font applied: {chosen}");
                                                        }
                                                        this.input_target = InputTarget::None;
                                                        cx.notify();
                                                    }),
                                                )
                                                .child(i18n::tr("Apply")),
                                        ),
                                ),
                        )
                        .child(
                            h_flex()
                                .w_full()
                                .justify_between()
                                .items_center()
                                .flex_wrap()
                                .gap(px(10.0))
                                .child({
                                    let mut quick_fonts = h_flex().gap(px(5.0)).flex_wrap().items_center();
                                    for ff in crate::v112_features::installed_mono_font_choices() {
                                        let active = ws.settings.terminal_font_family.eq_ignore_ascii_case(&ff)
                                            || resolved_now.eq_ignore_ascii_case(&ff);
                                        let ff_click = ff.clone();
                                        quick_fonts = quick_fonts.child(
                                            div()
                                                .h(px(22.0))
                                                .px(px(7.5))
                                                .rounded(px(4.0))
                                                .bg(if active { palette.subtle_bg } else { t.bg_editor })
                                                .border_1()
                                                .border_color(if active { palette.primary } else { t.border_hairline })
                                                .cursor_pointer()
                                                .flex()
                                                .items_center()
                                                .text_size(px(10.0))
                                                .text_color(if active { t.text_primary } else { t.text_muted })
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |this, _ev, _win, cx| {
                                                        this.settings.terminal_font_family = ff_click.clone();
                                                        this.v114.terminal_custom_font_draft = ff_click.clone();
                                                        let _ = this.settings.save_to(&paths::settings_file());
                                                        this.sync_terminal_pty_sizes();
                                                        this.settings_status_toast = format!("Terminal font: {ff_click}");
                                                        cx.notify();
                                                    }),
                                                )
                                                .child(ff),
                                        );
                                    }
                                    quick_fonts
                                })
                                .child(
                                    h_flex()
                                        .gap(px(10.0))
                                        .items_center()
                                        .child(
                                            h_flex()
                                                .gap(px(4.0))
                                                .items_center()
                                                .child(div().text_size(px(11.0)).text_color(t.text_muted).child(format!("Size {:.1}px", ws.settings.terminal_font_size)))
                                                .child(
                                                    div()
                                                        .size(px(22.0))
                                                        .rounded(px(4.0))
                                                        .bg(t.bg_elevated)
                                                        .border_1()
                                                        .border_color(t.border_hairline)
                                                        .cursor_pointer()
                                                        .flex()
                                                        .justify_center()
                                                        .items_center()
                                                        .text_size(px(11.0))
                                                        .text_color(t.text_primary)
                                                        .on_mouse_down(
                                                            MouseButton::Left,
                                                            cx.listener(|this, _ev, _win, cx| {
                                                                this.settings.terminal_font_size =
                                                                    (this.settings.terminal_font_size - 0.5).max(9.0);
                                                                let _ = this.settings.save_to(&paths::settings_file());
                                                                this.sync_terminal_pty_sizes();
                                                                cx.notify();
                                                            }),
                                                        )
                                                        .child("−"),
                                                )
                                                .child(
                                                    div()
                                                        .size(px(22.0))
                                                        .rounded(px(4.0))
                                                        .bg(t.bg_elevated)
                                                        .border_1()
                                                        .border_color(t.border_hairline)
                                                        .cursor_pointer()
                                                        .flex()
                                                        .justify_center()
                                                        .items_center()
                                                        .text_size(px(11.0))
                                                        .text_color(t.text_primary)
                                                        .on_mouse_down(
                                                            MouseButton::Left,
                                                            cx.listener(|this, _ev, _win, cx| {
                                                                this.settings.terminal_font_size =
                                                                    (this.settings.terminal_font_size + 0.5).min(24.0);
                                                                let _ = this.settings.save_to(&paths::settings_file());
                                                                this.sync_terminal_pty_sizes();
                                                                cx.notify();
                                                            }),
                                                        )
                                                        .child("+"),
                                                ),
                                        )
                                        .child(
                                            h_flex()
                                                .gap(px(4.0))
                                                .items_center()
                                                .child(div().text_size(px(11.0)).text_color(t.text_muted).child(format!("Line {:.2}", ws.settings.terminal_line_height)))
                                                .child(
                                                    div()
                                                        .size(px(22.0))
                                                        .rounded(px(4.0))
                                                        .bg(t.bg_elevated)
                                                        .border_1()
                                                        .border_color(t.border_hairline)
                                                        .cursor_pointer()
                                                        .flex()
                                                        .justify_center()
                                                        .items_center()
                                                        .text_size(px(11.0))
                                                        .text_color(t.text_primary)
                                                        .on_mouse_down(
                                                            MouseButton::Left,
                                                            cx.listener(|this, _ev, _win, cx| {
                                                                this.settings.terminal_line_height =
                                                                    (this.settings.terminal_line_height - 0.1).max(1.05);
                                                                let _ = this.settings.save_to(&paths::settings_file());
                                                                this.sync_terminal_pty_sizes();
                                                                cx.notify();
                                                            }),
                                                        )
                                                        .child("−"),
                                                )
                                                .child(
                                                    div()
                                                        .size(px(22.0))
                                                        .rounded(px(4.0))
                                                        .bg(t.bg_elevated)
                                                        .border_1()
                                                        .border_color(t.border_hairline)
                                                        .cursor_pointer()
                                                        .flex()
                                                        .justify_center()
                                                        .items_center()
                                                        .text_size(px(11.0))
                                                        .text_color(t.text_primary)
                                                        .on_mouse_down(
                                                            MouseButton::Left,
                                                            cx.listener(|this, _ev, _win, cx| {
                                                                this.settings.terminal_line_height =
                                                                    (this.settings.terminal_line_height + 0.1).min(1.80);
                                                                let _ = this.settings.save_to(&paths::settings_file());
                                                                this.sync_terminal_pty_sizes();
                                                                cx.notify();
                                                            }),
                                                        )
                                                        .child("+"),
                                                ),
                                        ),
                                ),
                        )
                })
                .child({
                    // Compact Windows Terminal / PowerShell 7 Appearance & Wallpaper Card + Live Mini Preview
                    let has_wp = !ws.settings.terminal_bg_image.trim().is_empty();
                    let wp_name = std::path::Path::new(&ws.settings.terminal_bg_image)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("None")
                        .to_string();
                    let wp_pct = (ws.settings.terminal_bg_opacity.clamp(0.08, 0.85) * 100.0).round() as u32;
                    let is_contain = ws.settings.terminal_bg_fit.eq_ignore_ascii_case("contain");
                    let preview_tint = match ws.settings.terminal_bg_color.trim().to_ascii_lowercase().as_str() {
                        "obsidian" => rgba(0x09090cff),
                        "midnight" => rgba(0x0a0d14ff),
                        "matrix" => rgba(0x06100aff),
                        "crimson" => rgba(0x14090cff),
                        _ => t.bg_void,
                    };
                    let scrim_alpha = (1.0 - ws.settings.terminal_bg_opacity.clamp(0.08, 0.85)).clamp(0.18, 0.92);
                    let preview_font = crate::resolved_mono_font(&ws.settings.terminal_font_family);
                    let mut mini_preview = div()
                        .relative()
                        .w(px(230.0))
                        .h(px(74.0))
                        .flex_shrink_0()
                        .rounded(px(7.0))
                        .bg(preview_tint)
                        .border_1()
                        .border_color(t.border_subtle)
                        .overflow_hidden();
                    if let Some(ref wp) = ws.terminal_bg_image_cache {
                        mini_preview = mini_preview
                            .child(
                                gpui::img(wp.clone())
                                    .absolute()
                                    .top_0()
                                    .left_0()
                                    .size_full()
                                    .object_fit(if is_contain {
                                        gpui::ObjectFit::Contain
                                    } else {
                                        gpui::ObjectFit::Cover
                                    }),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .left_0()
                                    .size_full()
                                    .bg(Rgba { a: scrim_alpha, ..preview_tint }),
                            );
                    }
                    mini_preview = mini_preview.child(
                        v_flex()
                            .relative()
                            .size_full()
                            .p(px(8.0))
                            .gap(px(2.0))
                            .font_family(preview_font)
                            .text_size(px(10.0))
                            .child(div().text_color(t.accent_emerald).child("PowerShell 7.5 · Nakroth"))
                            .child(div().text_color(t.text_primary).child("PS D:\\App> git status"))
                            .child(div().text_color(t.text_muted).child("On branch main · clean")),
                    );

                    h_flex()
                        .w_full()
                        .p(px(11.0))
                        .gap(px(12.0))
                        .rounded(px(7.0))
                        .bg(t.bg_editor)
                        .border_1()
                        .border_color(t.border_hairline)
                        .items_center()
                        .justify_between()
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap(px(8.0))
                                .child(
                                    h_flex()
                                        .w_full()
                                        .justify_between()
                                        .items_center()
                                        .flex_wrap()
                                        .gap(px(6.0))
                                        .child(div().text_size(px(11.5)).text_color(t.text_primary).child(i18n::tr("Background & Wallpaper")))
                                        .child(term_bg_dots),
                                )
                                .child(
                                    h_flex()
                                        .w_full()
                                        .gap(px(6.0))
                                        .flex_wrap()
                                        .items_center()
                                        .child(
                                            div()
                                                .h(px(24.0))
                                                .px(px(9.0))
                                                .rounded(px(5.0))
                                                .bg(palette.subtle_bg)
                                                .border_1()
                                                .border_color(palette.primary)
                                                .cursor_pointer()
                                                .flex()
                                                .items_center()
                                                .text_size(px(10.5))
                                                .text_color(t.text_primary)
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(|this, _ev, _win, cx| {
                                                        this.choose_terminal_bg_dialog(cx);
                                                    }),
                                                )
                                                .child(if has_wp { format!("Photo: {wp_name}") } else { i18n::tr("Choose Photo…") }),
                                        )
                                        .when(has_wp, |el| {
                                            el.child(
                                                div()
                                                    .h(px(24.0))
                                                    .px(px(7.0))
                                                    .rounded(px(5.0))
                                                    .bg(t.bg_panel)
                                                    .border_1()
                                                    .border_color(t.border_hairline)
                                                    .cursor_pointer()
                                                    .flex()
                                                    .items_center()
                                                    .text_size(px(10.0))
                                                    .text_color(t.text_muted)
                                                    .hover(|s| s.text_color(t.accent_danger))
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        cx.listener(|this, _ev, _win, cx| {
                                                            this.clear_terminal_bg();
                                                            this.settings_status_toast = "Cleared terminal wallpaper".into();
                                                            cx.notify();
                                                        }),
                                                    )
                                                    .child("×"),
                                            )
                                            .child(
                                                h_flex()
                                                    .gap(px(4.0))
                                                    .items_center()
                                                    .child(div().text_size(px(10.5)).text_color(t.text_muted).child(format!("{wp_pct}%")))
                                                    .child(
                                                        div()
                                                            .size(px(22.0))
                                                            .rounded(px(4.0))
                                                            .bg(t.bg_panel)
                                                            .border_1()
                                                            .border_color(t.border_hairline)
                                                            .cursor_pointer()
                                                            .flex()
                                                            .justify_center()
                                                            .items_center()
                                                            .text_size(px(11.0))
                                                            .text_color(t.text_primary)
                                                            .on_mouse_down(
                                                                MouseButton::Left,
                                                                cx.listener(|this, _ev, _win, cx| {
                                                                    this.settings.terminal_bg_opacity =
                                                                        (this.settings.terminal_bg_opacity - 0.10).max(0.10);
                                                                    let _ = this.settings.save_to(&paths::settings_file());
                                                                    cx.notify();
                                                                }),
                                                            )
                                                            .child("−"),
                                                    )
                                                    .child(
                                                        div()
                                                            .size(px(22.0))
                                                            .rounded(px(4.0))
                                                            .bg(t.bg_panel)
                                                            .border_1()
                                                            .border_color(t.border_hairline)
                                                            .cursor_pointer()
                                                            .flex()
                                                            .justify_center()
                                                            .items_center()
                                                            .text_size(px(11.0))
                                                            .text_color(t.text_primary)
                                                            .on_mouse_down(
                                                                MouseButton::Left,
                                                                cx.listener(|this, _ev, _win, cx| {
                                                                    this.settings.terminal_bg_opacity =
                                                                        (this.settings.terminal_bg_opacity + 0.10).min(0.85);
                                                                    let _ = this.settings.save_to(&paths::settings_file());
                                                                    cx.notify();
                                                                }),
                                                            )
                                                            .child("+"),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .h(px(22.0))
                                                    .px(px(7.0))
                                                    .rounded(px(4.0))
                                                    .bg(t.bg_panel)
                                                    .border_1()
                                                    .border_color(t.border_hairline)
                                                    .cursor_pointer()
                                                    .flex()
                                                    .items_center()
                                                    .text_size(px(10.0))
                                                    .text_color(t.text_secondary)
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        cx.listener(move |this, _ev, _win, cx| {
                                                            this.settings.terminal_bg_fit = if is_contain {
                                                                "cover".into()
                                                            } else {
                                                                "contain".into()
                                                            };
                                                            let _ = this.settings.save_to(&paths::settings_file());
                                                            cx.notify();
                                                        }),
                                                    )
                                                    .child(if is_contain { "Contain ↻" } else { "Cover ↻" }),
                                            )
                                        }),
                                ),
                        )
                        .child(mini_preview)
                })
                .child(
                    // Clean single compact behavior row: Cursor | Scrollback cycle | Copy on Select
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .flex_wrap()
                        .gap(px(10.0))
                        .child(
                            h_flex()
                                .gap(px(8.0))
                                .items_center()
                                .child(div().text_size(px(11.5)).text_color(t.text_secondary).child(i18n::tr("Cursor")))
                                .child(cursor_row),
                        )
                        .child(
                            h_flex()
                                .gap(px(8.0))
                                .items_center()
                                .child(div().text_size(px(11.5)).text_color(t.text_secondary).child(i18n::tr("Position")))
                                .child(position_row),
                        )
                        .child({
                            let sb_now = ws.settings.terminal_scrollback;
                            let sb_lbl = if sb_now >= 1000 {
                                format!("{}k lines ↻", sb_now / 1000)
                            } else {
                                format!("{sb_now} lines ↻")
                            };
                            h_flex()
                                .gap(px(8.0))
                                .items_center()
                                .child(div().text_size(px(11.5)).text_color(t.text_secondary).child(i18n::tr("Scrollback")))
                                .child(
                                    div()
                                        .h(px(26.0))
                                        .px(px(10.0))
                                        .rounded(px(5.0))
                                        .bg(t.bg_elevated)
                                        .border_1()
                                        .border_color(t.border_hairline)
                                        .cursor_pointer()
                                        .hover(|s| s.border_color(palette.primary))
                                        .flex()
                                        .items_center()
                                        .text_size(px(11.0))
                                        .text_color(t.text_primary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, _win, cx| {
                                                this.settings.terminal_scrollback = match this.settings.terminal_scrollback {
                                                    0..=1500 => 5000,
                                                    1501..=5000 => 10000,
                                                    5001..=10000 => 50000,
                                                    _ => 1000,
                                                };
                                                let _ = this.settings.save_to(&paths::settings_file());
                                                cx.notify();
                                            }),
                                        )
                                        .child(sb_lbl),
                                )
                        })
                        .child(
                            h_flex()
                                .gap(px(8.0))
                                .items_center()
                                .child(div().text_size(px(11.5)).text_color(t.text_secondary).child(i18n::tr("Copy on Select")))
                                .child(
                                    div()
                                        .h(px(26.0))
                                        .px(px(10.0))
                                        .rounded(px(5.0))
                                        .bg(if ws.settings.terminal_copy_on_select {
                                            palette.subtle_bg
                                        } else {
                                            t.bg_elevated
                                        })
                                        .border_1()
                                        .border_color(if ws.settings.terminal_copy_on_select {
                                            palette.primary
                                        } else {
                                            t.border_hairline
                                        })
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .text_size(px(11.0))
                                        .text_color(t.text_primary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                this.settings.terminal_copy_on_select =
                                                    !this.settings.terminal_copy_on_select;
                                                let _ = this.settings.save_to(&paths::settings_file());
                                                cx.notify();
                                            }),
                                        )
                                        .child(if ws.settings.terminal_copy_on_select { "ON" } else { "OFF" }),
                                ),
                        ),
                ),
        )
        .child(ssh_card)
        .child(wsl_card)
}

fn render_settings_keymaps(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let q = ws.shortcut_search_query.trim().to_ascii_lowercase();
    let search_focused = ws.input_target == InputTarget::ShortcutSearch;
    let conflicts = ws.keymap.detect_conflicts();

    let mut rows = v_flex().w_full().gap(px(5.0));
    for b in ws.keymap.all() {
        if !q.is_empty()
            && !b.description.to_ascii_lowercase().contains(&q)
            && !b.action.to_ascii_lowercase().contains(&q)
            && !b.keystroke.to_ascii_lowercase().contains(&q)
        {
            continue;
        }
        let is_rebinding = ws
            .shortcut_rebinding_action
            .as_deref()
            .is_some_and(|a| a == b.action);
        let action_c = b.action.clone();
        rows = rows.child(
            h_flex()
                .w_full()
                .min_h(px(34.0))
                .px(px(12.0))
                .py(px(4.0))
                .rounded(px(6.0))
                .bg(if is_rebinding { palette.subtle_bg } else { t.bg_elevated })
                .border_1()
                .border_color(if is_rebinding {
                    palette.primary
                } else {
                    t.border_hairline
                })
                .cursor_pointer()
                .hover(|s| s.border_color(palette.primary))
                .justify_between()
                .items_center()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.shortcut_rebinding_action = Some(action_c.clone());
                        this.input_target = InputTarget::ShortcutRebind;
                        cx.notify();
                    }),
                )
                .child(
                    v_flex()
                        .gap(px(1.0))
                        .child(div().text_size(px(12.0)).text_color(t.text_primary).child(b.description.clone()))
                        .child(div().text_size(px(10.0)).text_color(t.text_muted).child(b.action.clone())),
                )
                .child(if is_rebinding {
                    div()
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .bg(palette.primary)
                        .text_size(px(11.0))
                        .text_color(t.text_on_accent)
                        .child(i18n::tr("Press new keys… (Esc to cancel)"))
                } else {
                    kbd_badge(&b.keystroke, t)
                }),
        );
    }

    v_flex()
        .w_full()
        .min_w_0()
        .gap(px(12.0))
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .child(div().text_size(px(18.0)).text_color(t.text_primary).child(i18n::t("settings.shortcuts_title")))
                .child(
                    h_flex()
                        .gap(px(8.0))
                        .items_center()
                        .when(!conflicts.is_empty(), |el| {
                            el.child(
                                div()
                                    .px(px(8.0))
                                    .py(px(3.0))
                                    .rounded(px(4.0))
                                    .bg(t.bg_panel)
                                    .border_1()
                                    .border_color(t.accent_secondary)
                                    .text_size(px(11.0))
                                    .text_color(t.accent_secondary)
                                    .child(format!("{} conflict(s)", conflicts.len())),
                            )
                        })
                        .child(
                            div()
                                .h(px(28.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .bg(t.bg_elevated)
                                .border_1()
                                .border_color(t.border_subtle)
                                .cursor_pointer()
                                .hover(|s| s.border_color(palette.primary))
                                .flex()
                                .items_center()
                                .text_size(px(11.5))
                                .text_color(t.text_secondary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.keymap.reset_to_defaults();
                                        let _ = this.keymap.save_to(&paths::keymap_file());
                                        this.shortcut_rebinding_action = None;
                                        this.settings_status_toast =
                                            "Keyboard shortcuts reset to defaults.".to_string();
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("Reset All to Defaults")),
                        ),
                ),
        )
        .child(
            h_flex()
                .w_full()
                .h(px(32.0))
                .px(px(10.0))
                .gap(px(8.0))
                .rounded(px(6.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(if search_focused { palette.primary } else { t.border_subtle })
                .items_center()
                .cursor_text()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.input_target = InputTarget::ShortcutSearch;
                        this.input_all_selected = false;
                        cx.notify();
                    }),
                )
                .child(svg().path("fluxicon/search.svg").size(px(13.0)).text_color(t.text_muted))
                .child(
                    div()
                        .flex_1()
                        .text_size(px(12.0))
                        .text_color(if ws.shortcut_search_query.is_empty() {
                            t.text_muted
                        } else {
                            t.text_primary
                        })
                        .child(if ws.shortcut_search_query.is_empty() {
                            if search_focused {
                                "│ Filter shortcuts by name, action, or keystroke... (click any row to rebind)".to_string()
                            } else {
                                "Filter shortcuts by name, action, or keystroke... (click any row to rebind)".to_string()
                            }
                        } else if search_focused {
                            format!("{}│", ws.shortcut_search_query)
                        } else {
                            ws.shortcut_search_query.clone()
                        }),
                ),
        )
        .child(rows)
}

fn render_settings_about(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let crate_count = ws.workspace_crate_count;
    let ver = env!("CARGO_PKG_VERSION");
    let sys_info = format!(
        "Nakroth v{ver} | OS: {} ({}) | Crates: {crate_count} | {} | Theme: {} | Icons: {} | Config: {}",
        std::env::consts::OS,
        std::env::consts::ARCH,
        ws.status.ram_label,
        ws.theme.name,
        ws.settings.icon_pack,
        paths::app_data_dir().display()
    );
    let sys_info_copy = sys_info.clone();

    let action_btn = |label: String, primary: bool, cx: &mut Context<NakrothRootWindow>, on_click: Box<dyn Fn(&mut NakrothRootWindow, &mut Context<NakrothRootWindow>)>| {
        div()
            .h(px(30.0))
            .px(px(12.0))
            .rounded(px(6.0))
            .bg(if primary { rgba(0x162922ff) } else { t.bg_elevated })
            .border_1()
            .border_color(if primary { t.accent_emerald } else { t.border_subtle })
            .cursor_pointer()
            .hover(|s| s.border_color(palette.primary))
            .flex()
            .items_center()
            .text_size(px(12.0))
            .text_color(if primary { t.accent_emerald } else { t.text_primary })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    on_click(this, cx);
                    cx.notify();
                }),
            )
            .child(label)
    };

    v_flex()
        .w_full()
        .min_w_0()
        .gap(px(16.0))
        .child(div().text_size(px(18.0)).text_color(t.text_primary).child(i18n::t("settings.about_title")))
        .child(
            v_flex()
                .w_full()
                .p(px(16.0))
                .rounded(px(8.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_subtle)
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(14.0))
                        .text_color(t.text_primary)
                        .child(format!(
                            "Nakroth v{ver} — Native Rust GPUI AI-First IDE & Fleet Cockpit"
                        )),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(t.text_secondary)
                        .child(format!(
                            "Workspace Crates: {crate_count}  ·  {}  ·  Platform: {} ({})",
                            ws.status.ram_label,
                            std::env::consts::OS,
                            std::env::consts::ARCH
                        )),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(t.text_muted)
                        .child(format!("Config Dir: {}", paths::app_data_dir().display())),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(t.text_muted)
                        .child(format!("Logs Dir: {}", paths::logs_dir().display())),
                )
                .child(
                    div()
                        .mt(px(4.0))
                        .text_size(px(12.0))
                        .text_color(if ws.available_update.is_some() {
                            t.accent_primary
                        } else {
                            t.accent_emerald
                        })
                        .child(ws.about_update_status.clone()),
                ),
        )
        .child(
            h_flex()
                .w_full()
                .gap(px(8.0))
                .flex_wrap()
                .child(action_btn(
                    "Check for Updates".to_string(),
                    ws.available_update.is_none(),
                    cx,
                    Box::new(|this, cx| {
                        this.check_for_updates_status(cx);
                    }),
                ))
                .child(action_btn(
                    "Release Ledger".to_string(),
                    false,
                    cx,
                    Box::new(|this, _cx| {
                        this.open_update_center();
                        this.settings_open = false;
                    }),
                ))
                .when_some(ws.available_update.clone(), |el, upd| {
                    let lbl = if ws.update_downloading {
                        "Downloading & Verifying...".to_string()
                    } else {
                        format!("Download & Install {}", upd.tag)
                    };
                    el.child(action_btn(
                        lbl,
                        true,
                        cx,
                        Box::new(|this, cx| {
                            this.download_and_install_update(cx);
                        }),
                    ))
                })
                .child(action_btn(
                    "Website & Docs".to_string(),
                    false,
                    cx,
                    Box::new(|this, _cx| {
                        this.open_external_url("https://shinryu04.github.io/Nakroth/");
                    }),
                ))
                .child(action_btn(
                    "GitHub Releases".to_string(),
                    false,
                    cx,
                    Box::new(|this, _cx| {
                        this.open_external_url("https://github.com/ShinRyu04/Nakroth/releases");
                    }),
                ))
                .child(action_btn(
                    "Open Config Folder".to_string(),
                    false,
                    cx,
                    Box::new(|this, _cx| {
                        this.open_path_in_os_explorer(&paths::app_data_dir());
                    }),
                ))
                .child(action_btn(
                    "Open Logs Folder".to_string(),
                    false,
                    cx,
                    Box::new(|this, _cx| {
                        this.open_path_in_os_explorer(&paths::logs_dir());
                    }),
                ))
                .child(action_btn(
                    "Open settings.json".to_string(),
                    false,
                    cx,
                    Box::new(|this, _cx| {
                        this.open_settings_json_file();
                    }),
                ))
                .child(action_btn(
                    "Copy System Info".to_string(),
                    false,
                    cx,
                    Box::new(move |this, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(sys_info_copy.clone()));
                        this.settings_status_toast = "Copied system info to clipboard.".to_string();
                    }),
                ))
                .child(action_btn(
                    "Check Toolchain Info".to_string(),
                    false,
                    cx,
                    Box::new(|this, _cx| {
                        this.settings_open = false;
                        this.mode = theme_core::WorkspaceMode::Editor;
                        this.docks.bottom_visible = true;
                        this.run_terminal_command("cargo --version; rustc --version".to_string());
                    }),
                )),
        )
}

/// Renders `.flux` and `.md` documents with rich headings, alerts, GFM tables, columns, and mermaid blocks.
pub fn render_fluxdoc_viewer(ws: &NakrothRootWindow, doc: &FluxDocument) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let mut col = v_flex()
        .id("fluxdoc-viewer-scroll")
        .flex_1()
        .min_h_0()
        .w_full()
        .bg(t.bg_editor)
        .p(px(22.0))
        .gap(px(10.0))
        .overflow_y_scroll();

    for block in doc.blocks.iter().take(200) {
        match block {
            FluxBlock::Heading { level, text, .. } => {
                let sz = match level {
                    1 => 22.0,
                    2 => 18.0,
                    3 => 15.0,
                    _ => 13.5,
                };
                col = col.child(
                    div()
                        .text_size(px(sz))
                        .text_color(if *level == 1 {
                            palette.primary
                        } else {
                            t.text_primary
                        })
                        .child(text.clone()),
                );
            }
            FluxBlock::Paragraph { text, .. } => {
                col = col.child(
                    div()
                        .text_size(px(13.0))
                        .text_color(t.text_secondary)
                        .child(text.clone()),
                );
            }
            FluxBlock::Alert { kind, body, .. } => {
                let col_b = match kind {
                    AlertKind::Warning | AlertKind::Caution => t.accent_secondary,
                    AlertKind::Important => palette.primary,
                    AlertKind::Tip => t.accent_emerald,
                    AlertKind::Note => t.text_secondary,
                };
                col = col.child(
                    v_flex()
                        .p(px(10.0))
                        .rounded(px(6.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(col_b)
                        .child(div().text_size(px(11.5)).text_color(col_b).child(format!("{kind:?}")))
                        .child(div().text_size(px(12.5)).text_color(t.text_primary).child(body.clone())),
                );
            }
            FluxBlock::CodeFence { language, code, .. } => {
                col = col.child(
                    v_flex()
                        .p(px(10.0))
                        .rounded(px(6.0))
                        .bg(t.bg_panel)
                        .border_1()
                        .border_color(t.border_hairline)
                        .child(div().text_size(px(10.5)).text_color(t.text_muted).child(language.clone()))
                        .child(div().text_size(px(12.0)).text_color(t.text_primary).child(code.clone())),
                );
            }
            FluxBlock::EmbeddedFlowchart { mermaid_source, .. } => {
                col = col.child(
                    v_flex()
                        .p(px(10.0))
                        .rounded(px(6.0))
                        .bg(t.bg_panel)
                        .border_1()
                        .border_color(palette.primary)
                        .child(div().text_size(px(11.0)).text_color(palette.primary).child(i18n::tr("Embedded Mermaid Diagram")))
                        .child(div().text_size(px(11.5)).text_color(t.text_secondary).child(mermaid_source.clone())),
                );
            }
            FluxBlock::TaskItem { checked, text, .. } => {
                col = col.child(
                    div()
                        .text_size(px(12.5))
                        .text_color(if *checked { t.accent_emerald } else { t.text_primary })
                        .child(format!("{} {}", if *checked { "✓" } else { "○" }, text)),
                );
            }
            FluxBlock::MultiColumn { columns, .. } => {
                let mut row = h_flex().gap(px(10.0)).w_full();
                for c in columns {
                    row = row.child(
                        div()
                            .flex_1()
                            .p(px(10.0))
                            .rounded(px(6.0))
                            .bg(t.bg_elevated)
                            .text_size(px(12.0))
                            .text_color(t.text_primary)
                            .child(c.clone()),
                    );
                }
                col = col.child(row);
            }
            FluxBlock::Table { headers, rows, .. } => {
                let mut tbl = v_flex()
                    .w_full()
                    .rounded(px(6.0))
                    .bg(t.bg_panel)
                    .border_1()
                    .border_color(t.border_hairline);
                tbl = tbl.child(
                    div()
                        .px(px(10.0))
                        .py(px(6.0))
                        .bg(t.bg_elevated)
                        .text_size(px(12.0))
                        .text_color(palette.primary)
                        .child(headers.join("  |  ")),
                );
                for r in rows.iter().take(10) {
                    tbl = tbl.child(
                        div()
                            .px(px(10.0))
                            .py(px(5.0))
                            .text_size(px(11.5))
                            .text_color(t.text_secondary)
                            .child(r.join("  |  ")),
                    );
                }
                col = col.child(tbl);
            }
            FluxBlock::LanguageSection { lang_code, body, .. } => {
                col = col.child(
                    div()
                        .p(px(8.0))
                        .rounded(px(5.0))
                        .bg(t.bg_elevated)
                        .text_size(px(12.0))
                        .text_color(t.text_primary)
                        .child(format!("[{lang_code}] {body}")),
                );
            }
        }
    }
    v_flex().flex_1().size_full().min_h_0().overflow_hidden().child(col)
}

/// Interactive Jupyter Notebook `.ipynb` viewer with live Python cell execution.
pub fn render_notebook_viewer(
    ws: &NakrothRootWindow,
    nb: &NotebookDocument,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let mut col = v_flex()
        .id("notebook-viewer-scroll")
        .flex_1()
        .min_h_0()
        .w_full()
        .bg(t.bg_editor)
        .p(px(16.0))
        .gap(px(10.0))
        .overflow_y_scroll()
        .child(
            h_flex()
                .justify_between()
                .items_center()
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(t.text_secondary)
                        .child(format!("Jupyter Notebook ({} cells)", nb.cells.len())),
                )
                .child(
                    h_flex()
                        .gap(px(6.0))
                        .child(
                            div()
                                .h(px(28.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .bg(palette.subtle_bg)
                                .border_1()
                                .border_color(palette.primary)
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .text_size(px(11.5))
                                .text_color(palette.primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.save_active_tab();
                                        cx.notify();
                                    }),
                                )
                                .child("Save .ipynb (Ctrl+S)"),
                        )
                        .child(
                            div()
                                .h(px(28.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .bg(t.bg_elevated)
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .text_size(px(11.5))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.clear_active_notebook_outputs();
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("Clear Outputs")),
                        ),
                ),
        );

    for (idx, cell) in nb.cells.iter().enumerate().take(12) {
        let src = cell.source.join("");
        let is_code = cell.cell_type == "code";
        let exec_lbl = cell
            .execution_count
            .map(|n| format!("In [{n}]:"))
            .unwrap_or_else(|| "In [ ]:".to_string());
        let mut card = v_flex()
            .w_full()
            .p(px(10.0))
            .rounded(px(7.0))
            .bg(t.bg_panel)
            .border_1()
            .border_color(if is_code {
                t.border_subtle
            } else {
                t.border_hairline
            })
            .gap(px(6.0))
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(if is_code {
                                palette.primary
                            } else {
                                t.text_muted
                            })
                            .child(if is_code { exec_lbl } else { "Markdown".to_string() }),
                    )
                    .when(is_code, |row| {
                        row.child(
                            div()
                                .h(px(24.0))
                                .px(px(9.0))
                                .rounded(px(4.0))
                                .bg(palette.primary)
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .text_size(px(11.0))
                                .text_color(t.text_on_accent)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        this.run_active_notebook_cell(idx);
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("▶ Run")),
                        )
                    }),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(t.text_primary)
                    .child(src),
            );

        if !cell.outputs.is_empty() {
            let out_preview = cell
                .outputs
                .iter()
                .filter_map(|v| v.get("text").and_then(|t| t.as_array()))
                .flatten()
                .filter_map(|v| v.as_str())
                .collect::<Vec<_>>()
                .join("");
            if !out_preview.is_empty() {
                card = card.child(
                    div()
                        .p(px(8.0))
                        .rounded(px(5.0))
                        .bg(t.bg_elevated)
                        .text_size(px(11.5))
                        .text_color(t.accent_emerald)
                        .child(out_preview),
                );
            }
        }
        col = col.child(card);
    }
    v_flex().flex_1().size_full().min_h_0().overflow_hidden().child(col)
}

/// Interactive Git Diff Review View (`review_view::FileReviewSession`) with per-hunk Accept/Reject.
pub fn render_diff_review_viewer(
    ws: &NakrothRootWindow,
    session: &FileReviewSession,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();

    if session.read_only {
        let rows = git_ui::compute_diff_display_rows(&session.original_text, &session.proposed_text);
        let split = ws.diff_side_by_side;
        let (old_label, new_label) = if session.diff_staged {
            ("HEAD", "Index (staged)")
        } else {
            ("Index", "Working tree")
        };
        let header = h_flex().h(px(42.0)).px(px(14.0)).items_center().justify_between()
            .bg(t.bg_panel).border_b_1().border_color(t.border_hairline)
            .child(div().text_size(px(12.0)).text_color(t.text_primary)
                .child(format!("{}  ·  {} changes", session.path.display(), rows.iter().filter(|r| r.changed).count())))
            .child(h_flex().gap(px(8.0))
                .child(div().text_size(px(11.0)).text_color(t.text_muted)
                    .child(format!("{old_label} → {new_label}")))
                .child(div().px(px(8.0)).py(px(4.0)).rounded(px(4.0))
                    .bg(t.bg_elevated).cursor_pointer().text_size(px(11.0)).text_color(t.text_primary)
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                        this.diff_side_by_side = !this.diff_side_by_side;
                        cx.notify();
                    }))
                    .child(i18n::tr(if split { "Inline" } else { "Side by Side" }))));
        let mut visual_indices = Vec::with_capacity(rows.len() * if split { 1 } else { 2 });
        for (index, row) in rows.iter().enumerate() {
            if split {
                visual_indices.push((index, false));
            } else if row.changed {
                if row.old_text.is_some() { visual_indices.push((index, true)); }
                if row.new_text.is_some() { visual_indices.push((index, false)); }
            } else {
                visual_indices.push((index, false));
            }
        }
        let has_line_ending_change = session.original_text != session.proposed_text
            && !rows.iter().any(|row| row.changed);
        let is_empty = rows.is_empty();
        let rows = std::sync::Arc::new(rows);
        let text_primary = t.text_primary;
        let text_muted = t.text_muted;
        let accent_danger = t.accent_danger;
        let accent_emerald = t.accent_emerald;
        let bg_editor = t.bg_editor;
        let border_hairline = t.border_hairline;
        let list = gpui::uniform_list("source-control-diff-rows", visual_indices.len(), move |range, _, _| {
            let side = |number: Option<usize>, text: Option<&str>, changed: bool, original: bool| {
                let color = if changed {
                    if original { accent_danger } else { accent_emerald }
                } else { text_primary };
                h_flex().min_w_0().flex_1().h(px(22.0)).items_center()
                    .bg(if changed && text.is_some() {
                        if original { rgba(0xef44441b) } else { rgba(0x10b9811b) }
                    } else { bg_editor })
                    .child(div().w(px(48.0)).flex_shrink_0().pr(px(10.0))
                        .text_size(px(11.0)).text_color(text_muted)
                        .child(number.map(|n| n.to_string()).unwrap_or_default()))
                    .child(div().min_w_0().flex_1().overflow_hidden()
                        .font_family(crate::resolved_mono_font("JetBrains Mono")).text_size(px(11.5))
                        .text_color(color).whitespace_nowrap()
                        .child(text.unwrap_or(" ").to_owned()))
            };
            range.map(|visual_index| {
                let (index, original) = visual_indices[visual_index];
                let row = &rows[index];
                if split {
                    h_flex().w_full().h(px(22.0))
                        .child(side(row.old_line, row.old_text.as_deref(), row.changed, true)
                            .border_r_1().border_color(border_hairline))
                        .child(side(row.new_line, row.new_text.as_deref(), row.changed, false))
                } else if original {
                    side(row.old_line, row.old_text.as_deref(), row.changed, true)
                } else {
                    side(row.new_line, row.new_text.as_deref(), row.changed, false)
                }
            }).collect::<Vec<_>>()
        });
        let mut view = v_flex().size_full().min_h_0().child(header);
        if split {
            view = view.child(h_flex().h(px(26.0)).items_center().bg(t.bg_elevated)
                .child(div().flex_1().pl(px(12.0)).text_size(px(11.0)).text_color(t.text_secondary).child(old_label))
                .child(div().flex_1().pl(px(12.0)).text_size(px(11.0)).text_color(t.text_secondary).child(new_label)));
        }
        if has_line_ending_change {
            view = view.child(div().p(px(10.0)).text_size(px(11.0)).text_color(t.text_muted)
                .child(i18n::tr("Only line endings or the final newline changed.")));
        } else if is_empty {
            view = view.child(div().p(px(10.0)).text_size(px(11.0)).text_color(t.text_muted)
                .child(i18n::tr("Both snapshots are empty.")));
        }
        return view.child(list.flex_1().min_h_0().w_full());
    }

    let mut col = v_flex()
        .id("diff-review-viewer-scroll")
        .flex_1()
        .min_h_0()
        .w_full()
        .bg(t.bg_editor)
        .p(px(14.0))
        .gap(px(10.0))
        .overflow_y_scroll()
        .child(
            h_flex()
                .justify_between()
                .items_center()
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(t.text_primary)
                        .child(format!(
                            "Diff Review: {} ({} hunk(s))",
                            session.path.display(),
                            session.hunks.len()
                        )),
                )
                .child(
                    h_flex()
                        .gap(px(8.0))
                        .child(
                            div()
                                .h(px(28.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .bg(if ws.diff_side_by_side {
                                    palette.subtle_bg
                                } else {
                                    t.bg_elevated
                                })
                                .border_1()
                                .border_color(if ws.diff_side_by_side {
                                    palette.primary
                                } else {
                                    t.border_subtle
                                })
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .text_size(px(11.5))
                                .text_color(if ws.diff_side_by_side {
                                    palette.primary
                                } else {
                                    t.text_secondary
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.diff_side_by_side = !this.diff_side_by_side;
                                        cx.notify();
                                    }),
                                )
                                .child(if ws.diff_side_by_side {
                                    "Split Side-by-Side"
                                } else {
                                    "Unified Diff"
                                }),
                        )
                        .child(
                            div().h(px(28.0)).px(px(10.0)).rounded(px(5.0))
                                .bg(t.bg_elevated).cursor_pointer().flex().items_center()
                                .text_size(px(11.5)).text_color(t.text_primary)
                                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                                    this.send_review_notes_to_agent(cx);
                                }))
                                .child(format!("{} ({})", i18n::tr("Send review notes to AI"), ws.review_notes.pending_count())),
                        )
                        .child(
                            div()
                                .h(px(28.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .bg(t.accent_emerald)
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .text_size(px(11.5))
                                .text_color(t.bg_void)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.decide_all_review_hunks(true);
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("Accept All")),
                        )
                        .child(
                            div()
                                .h(px(28.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .bg(palette.primary)
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .text_size(px(11.5))
                                .text_color(t.text_on_accent)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.apply_active_diff_review_to_disk();
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("Apply to Disk")),
                        ),
                ),
        );

    for note in ws.review_notes.notes.iter().filter(|note| note.file == session.path) {
        let id = note.id.clone();
        let status = if note.resolved { i18n::tr("Resolved") } else { i18n::tr("Mark resolved") };
        col = col.child(h_flex().w_full().justify_between().p(px(8.0)).bg(t.bg_panel)
            .child(div().text_size(px(11.0)).text_color(t.text_secondary)
                .child(format!("L{} · {}", note.start_line, note.comment)))
            .child(div().cursor_pointer().text_size(px(10.0)).text_color(palette.primary)
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                    this.review_notes.mark_resolved(&id);
                    this.persist_review_notes();
                    cx.notify();
                })).child(status)));
    }

    if session.hunks.is_empty() {
        col = col.child(
            div()
                .text_size(px(12.5))
                .text_color(t.text_muted)
                .child(i18n::tr("No diff hunks — working file matches HEAD.")),
        );
    } else {
        for rh in &session.hunks {
            let hid = rh.id;
            let status_lbl = match rh.decision {
                HunkDecision::Pending => "Pending",
                HunkDecision::Accepted => "Accepted ✓",
                HunkDecision::Rejected => "Rejected ✕",
            };
            let mut hunk_card = v_flex()
                .w_full()
                .rounded(px(6.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_subtle)
                .overflow_hidden()
                .child(
                    h_flex()
                        .h(px(30.0))
                        .px(px(10.0))
                        .bg(t.bg_elevated)
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(t.accent_secondary)
                                .child(format!(
                                    "@@ -{},{} +{},{} @@  [{}]",
                                    rh.hunk.old_start,
                                    rh.hunk.old_count,
                                    rh.hunk.new_start,
                                    rh.hunk.new_count,
                                    status_lbl
                                )),
                        )
                        .child(
                            h_flex()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .h(px(22.0))
                                        .px(px(8.0))
                                        .rounded(px(4.0))
                                        .bg(t.accent_emerald)
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .text_size(px(10.5))
                                        .text_color(t.bg_void)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, _win, cx| {
                                                this.decide_review_hunk(hid, HunkDecision::Accepted);
                                                cx.notify();
                                            }),
                                        )
                                        .child(i18n::tr("Accept")),
                                )
                                .child(
                                    div()
                                        .h(px(22.0))
                                        .px(px(8.0))
                                        .rounded(px(4.0))
                                        .bg(t.accent_danger)
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .text_size(px(10.5))
                                        .text_color(t.text_on_accent)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, _win, cx| {
                                                this.decide_review_hunk(hid, HunkDecision::Rejected);
                                                cx.notify();
                                            }),
                                        )
                                        .child(i18n::tr("Reject")),
                                ),
                        ),
                );
            if ws.diff_side_by_side {
                let mut left_col = v_flex().flex_1().min_w_0().border_r_1().border_color(t.border_hairline);
                let mut right_col = v_flex().flex_1().min_w_0();
                let mut old_line = rh.hunk.old_start;
                let mut new_line = rh.hunk.new_start;
                for line in &rh.hunk.lines {
                    let line_number = match line {
                        git_ui::DiffLine::Removed(_) => { let n = old_line; old_line += 1; n },
                        git_ui::DiffLine::Added(_) => { let n = new_line; new_line += 1; n },
                        git_ui::DiffLine::Context(_) => { let n = new_line; old_line += 1; new_line += 1; n },
                    };
                    let file = session.path.clone();
                    let excerpt = match line {
                        git_ui::DiffLine::Added(s) | git_ui::DiffLine::Removed(s) | git_ui::DiffLine::Context(s) => s.clone(),
                    };
                    match line {
                        git_ui::DiffLine::Removed(s) => {
                            left_col = left_col.child(
                                div()
                                    .px(px(8.0))
                                    .py(px(2.0))
                                    .bg(rgba(0xef444424))
                                    .cursor_pointer()
                                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                                        this.review_note_target = Some((file.clone(), line_number, excerpt.clone()));
                                        this.review_note_draft.clear();
                                        cx.notify();
                                    }))
                                    .font_family(crate::resolved_mono_font("JetBrains Mono"))
                                    .text_size(px(11.5))
                                    .text_color(t.accent_danger)
                                    .child(format!("- {s}")),
                            );
                            right_col = right_col.child(
                                div().px(px(8.0)).py(px(2.0)).bg(t.bg_panel).text_size(px(11.5)).child(" "),
                            );
                        }
                        git_ui::DiffLine::Added(s) => {
                            left_col = left_col.child(
                                div().px(px(8.0)).py(px(2.0)).bg(t.bg_panel).text_size(px(11.5)).child(" "),
                            );
                            right_col = right_col.child(
                                div()
                                    .px(px(8.0))
                                    .py(px(2.0))
                                    .bg(rgba(0x10b98122))
                                    .cursor_pointer()
                                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                                        this.review_note_target = Some((file.clone(), line_number, excerpt.clone()));
                                        this.review_note_draft.clear();
                                        cx.notify();
                                    }))
                                    .font_family(crate::resolved_mono_font("JetBrains Mono"))
                                    .text_size(px(11.5))
                                    .text_color(t.accent_emerald)
                                    .child(format!("+ {s}")),
                            );
                        }
                        git_ui::DiffLine::Context(s) => {
                            left_col = left_col.child(
                                div()
                                    .px(px(8.0))
                                    .py(px(2.0))
                                    .bg(t.bg_panel)
                                    .font_family(crate::resolved_mono_font("JetBrains Mono"))
                                    .text_size(px(11.5))
                                    .text_color(t.text_muted)
                                    .child(format!("  {s}")),
                            );
                            right_col = right_col.child(
                                div()
                                    .px(px(8.0))
                                    .py(px(2.0))
                                    .bg(t.bg_panel)
                                    .cursor_pointer()
                                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                                        this.review_note_target = Some((file.clone(), line_number, excerpt.clone()));
                                        this.review_note_draft.clear();
                                        cx.notify();
                                    }))
                                    .font_family(crate::resolved_mono_font("JetBrains Mono"))
                                    .text_size(px(11.5))
                                    .text_color(t.text_muted)
                                    .child(format!("  {s}")),
                            );
                        }
                    }
                }
                hunk_card = hunk_card.child(h_flex().w_full().min_w_0().child(left_col).child(right_col));
            } else {
                let mut new_line = rh.hunk.new_start;
                let mut old_line = rh.hunk.old_start;
                for line in &rh.hunk.lines {
                    let (prefix, bg, col_txt, body, line_number) = match line {
                        git_ui::DiffLine::Added(s) => { let n = new_line; new_line += 1; ("+", rgba(0x10b98122), t.accent_emerald, s, n) },
                        git_ui::DiffLine::Removed(s) => { let n = old_line; old_line += 1; ("-", rgba(0xef444424), t.accent_danger, s, n) },
                        git_ui::DiffLine::Context(s) => { let n = new_line; new_line += 1; old_line += 1; (" ", t.bg_panel, t.text_muted, s, n) },
                    };
                    let file = session.path.clone();
                    let excerpt = body.clone();
                    hunk_card = hunk_card.child(
                        div()
                            .px(px(10.0))
                            .py(px(2.0))
                            .bg(bg)
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                                this.review_note_target = Some((file.clone(), line_number, excerpt.clone()));
                                this.review_note_draft.clear();
                                cx.notify();
                            }))
                            .font_family(crate::resolved_mono_font("JetBrains Mono"))
                            .text_size(px(11.5))
                            .text_color(col_txt)
                            .child(format!("{line_number:>4} {prefix} {body}")),
                    );
                }
            }
            col = col.child(hunk_card);
        }
    }
    v_flex().flex_1().size_full().min_h_0().overflow_hidden().child(col)
}
