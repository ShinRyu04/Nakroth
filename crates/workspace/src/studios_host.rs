use crate::NakrothRootWindow;
use gpui::{div, prelude::*, px, Context, Div, MouseButton};
use power_studios::{
    binary_re::{inspect_binary_file, BinaryReReport},
    codelens::{analyze_codelens_and_complexity, CodeLensEntry},
    cyberchef,
    db_studio::{analyze_explain_plan, explain_sqlite_query, parse_connection_uri, DbConnectionProfile, QueryPlanAdvice},
    dep_auditor::{audit_workspace_dependencies, generate_third_party_notices, DependencyAuditReport},
    docker_cockpit::{container_action, fetch_container_logs, inspect_docker_environment, DockerCockpitSnapshot},
    env_vault::{diff_env_against_example, mask_secret_value, parse_env_text, scan_workspace_secret_leaks, EnvEntry, SecretLeakFinding},
    http_studio::{execute_http_request, import_curl_command, HttpRequestSpec, HttpResponseResult},
    port_tunnel::{build_tunnel_command, detect_tunnel_tools, TunnelKind},
    sast_auditor::{calculate_cvss_31, scan_workspace_sast, Cvss31Input, SastFinding, SastSeverity},
    PowerStudioKind,
};
use std::path::Path;
use ui::{h_flex, v_flex};

/// Lazily-allocated Power Studios state (lives behind `Option<Box<PowerStudiosState>>` on `NakrothRootWindow` -> 0 MB idle RAM!).
#[derive(Debug, Default)]
pub struct PowerStudiosState {
    pub http_spec: Option<HttpRequestSpec>,
    pub http_response: Option<HttpResponseResult>,
    pub db_profiles: Vec<DbConnectionProfile>,
    pub db_advice: Option<QueryPlanAdvice>,
    pub docker: Option<DockerCockpitSnapshot>,
    pub env_entries: Vec<EnvEntry>,
    pub env_unmasked: bool,
    pub secret_leaks: Vec<SecretLeakFinding>,
    pub tunnel_tools: Vec<(&'static str, bool)>,
    pub cyberchef_input: String,
    pub cyberchef_output: String,
    pub codelens_entries: Vec<CodeLensEntry>,
    pub binary_report: Option<BinaryReReport>,
    pub sast_findings: Vec<SastFinding>,
    pub dep_report: Option<DependencyAuditReport>,
    pub status_banner: String,
    pub extra_report_lines: Vec<String>,
    pub docker_logs: String,
    pub env_diff_summary: String,
    pub sast_cvss_preset: u8,
}

impl PowerStudiosState {
    pub fn new_for_project(project_root: &str) -> Self {
        let mut st = Self {
            http_spec: Some(HttpRequestSpec {
                name: "Health Check".into(),
                method: "GET".into(),
                url: "https://httpbin.org/get".into(),
                headers: vec![("Accept".into(), "application/json".into())],
                body: String::new(),
            }),
            db_profiles: vec![
                parse_connection_uri("Workspace SQLite", "sqlite://./nakroth.db"),
                parse_connection_uri("Local Postgres", "postgres://postgres:dev@127.0.0.1:5432/app"),
            ],
            cyberchef_input: r#"{"hero":"Nakroth","skin":"Dimension Breaker","dps":9800,"active":true}"#.into(),
            status_banner: format!("Lazy Studio initialized for {project_root}"),
            ..Default::default()
        };
        let env_path = Path::new(project_root).join(".env");
        if let Ok(raw) = std::fs::read_to_string(&env_path) {
            st.env_entries = parse_env_text(&raw);
        }
        st
    }
}

pub fn render_power_studio_tab(
    ws: &NakrothRootWindow,
    kind: PowerStudioKind,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let st = ws.power_studios.as_deref();

    let header = h_flex()
        .w_full()
        .h(px(40.0))
        .px(px(14.0))
        .bg(t.bg_panel)
        .border_b_1()
        .border_color(t.border_hairline)
        .justify_between()
        .items_center()
        .child(
            h_flex()
                .gap(px(8.0))
                .items_center()
                .child(
                    div()
                        .px(px(7.0))
                        .py(px(2.0))
                        .rounded(px(4.0))
                        .bg(palette.subtle_bg)
                        .border_1()
                        .border_color(palette.primary)
                        .text_size(px(10.0))
                        .text_color(palette.primary)
                        .child("POWER STUDIO"),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(t.text_primary)
                        .child(kind.title()),
                ),
        )
        .child(
            div()
                .text_size(px(11.0))
                .text_color(t.text_muted)
                .child(
                    st.map(|s| s.status_banner.clone())
                        .unwrap_or_else(|| "0 MB lazy state — click any action to run".into()),
                ),
        );

    let mut body = v_flex()
        .flex_1()
        .w_full()
        .p(px(14.0))
        .gap(px(10.0))
        .overflow_hidden();

    // Universal interactive input bar for custom URL, SQL, CyberChef input, RAG query, binary path, or scratchpad math (Item #19)
    let input_focused = ws.input_target == crate::InputTarget::PowerStudioInput;
    let placeholder = match kind {
        PowerStudioKind::HttpApiStudio => "Type URL (https://...) or paste cURL command...",
        PowerStudioKind::DatabaseExplainStudio => "Type SQL query (SELECT ... WHERE ... ORDER BY ...)...",
        PowerStudioKind::CyberChefLab => "Type or paste JSON, JWT token, text, or Base64...",
        PowerStudioKind::BinaryReSuite => "Type file path (.exe/.dll/.elf/.wasm) or leave empty for current binary...",
        PowerStudioKind::RagFts5Index => "Type hybrid FTS5 + Trigram search query...",
        PowerStudioKind::DataFrameChartAdrSlides => "Type scratchpad expression (e.g. (128 * 4) + 64)...",
        _ => "Optional custom parameter / filter (click & type)...",
    };
    body = body.child(
        h_flex()
            .w_full()
            .gap(px(8.0))
            .items_center()
            .child(
                div()
                    .flex_1()
                    .h(px(30.0))
                    .px(px(10.0))
                    .rounded(px(5.0))
                    .bg(t.bg_panel)
                    .border_1()
                    .border_color(if input_focused { palette.primary } else { t.border_subtle })
                    .flex()
                    .items_center()
                    .cursor_text()
                    .font_family(crate::resolved_mono_font("JetBrains Mono"))
                    .text_size(px(11.5))
                    .text_color(if ws.power_studio_input_draft.is_empty() {
                        t.text_muted
                    } else {
                        t.text_primary
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _ev, _win, cx| {
                            this.input_target = crate::InputTarget::PowerStudioInput;
                            cx.notify();
                        }),
                    )
                    .child(if input_focused {
                        format!("{}│", ws.power_studio_input_draft)
                    } else if ws.power_studio_input_draft.is_empty() {
                        placeholder.to_string()
                    } else {
                        ws.power_studio_input_draft.clone()
                    }),
            )
            .when(!ws.power_studio_input_draft.is_empty(), |row| {
                row.child(action_btn(
                    t,
                    t.bg_elevated,
                    "Clear",
                    cx.listener(|this, _ev, _win, cx| {
                        this.power_studio_input_draft.clear();
                        cx.notify();
                    }),
                ))
            }),
    );

    match kind {
        PowerStudioKind::HttpApiStudio => {
            let spec = st.and_then(|s| s.http_spec.clone()).unwrap_or_else(|| HttpRequestSpec {
                name: "GET".into(),
                method: "GET".into(),
                url: "https://httpbin.org/get".into(),
                headers: vec![],
                body: String::new(),
            });
            body = body
                .child(
                    h_flex()
                        .gap(px(8.0))
                        .items_center()
                        .child(badge(t, palette.primary, &spec.method))
                        .child(
                            div()
                                .flex_1()
                                .px(px(10.0))
                                .py(px(6.0))
                                .rounded(px(5.0))
                                .bg(t.bg_panel)
                                .border_1()
                                .border_color(t.border_subtle)
                                .font_family(crate::resolved_mono_font("JetBrains Mono"))
                                .text_size(px(11.5))
                                .text_color(t.text_primary)
                                .child(spec.url.clone()),
                        )
                        .child(action_btn(t, palette.primary, "▶ Send Request", cx.listener(|this, _ev, _win, cx| {
                            let custom = this.power_studio_input_draft.trim().to_string();
                            let st = this.ensure_power_studios();
                            let sp = if custom.starts_with("curl ") {
                                let imported = import_curl_command(&custom);
                                st.http_spec = Some(imported.clone());
                                imported
                            } else if custom.starts_with("http://") || custom.starts_with("https://") {
                                let mut s = st.http_spec.clone().unwrap_or(HttpRequestSpec {
                                    name: "Custom".into(),
                                    method: "GET".into(),
                                    url: custom.clone(),
                                    headers: vec![("Accept".into(), "application/json".into())],
                                    body: String::new(),
                                });
                                s.url = custom;
                                st.http_spec = Some(s.clone());
                                s
                            } else {
                                st.http_spec.clone().unwrap_or(HttpRequestSpec {
                                    name: "Health Check".into(),
                                    method: "GET".into(),
                                    url: "https://httpbin.org/get".into(),
                                    headers: vec![],
                                    body: String::new(),
                                })
                            };
                            let res = execute_http_request(&sp);
                            st.status_banner = format!("HTTP {} {} · {}ms · {} B", res.status_code, res.status_text, res.latency_ms, res.size_bytes);
                            st.http_response = Some(res);
                            cx.notify();
                        })))
                        .child(action_btn(t, t.bg_elevated, "Import Sample cURL", cx.listener(|this, _ev, _win, cx| {
                            let st = this.ensure_power_studios();
                            let sp = import_curl_command("curl -X POST -H 'Content-Type: application/json' -d '{\"ide\":\"Nakroth\"}' https://httpbin.org/post");
                            st.status_banner = format!("Imported {} {}", sp.method, sp.url);
                            st.http_spec = Some(sp);
                            cx.notify();
                        }))),
                );
            if let Some(res) = st.and_then(|s| s.http_response.as_ref()) {
                body = body.child(code_card(
                    t,
                    &format!("Response {} {} ({}ms, {} bytes)", res.status_code, res.status_text, res.latency_ms, res.size_bytes),
                    res.body.lines().take(24).collect::<Vec<_>>().join("\n"),
                ));
            }
        }
        PowerStudioKind::DatabaseExplainStudio => {
            body = body.child(
                h_flex().gap(px(8.0)).child(action_btn(
                    t,
                    palette.primary,
                    "Run Live SQLite EXPLAIN QUERY PLAN",
                    cx.listener(|this, _ev, _win, cx| {
                        let sql = if this.power_studio_input_draft.trim().is_empty() {
                            "SELECT * FROM sqlite_master WHERE type = 'table' ORDER BY name".to_string()
                        } else {
                            this.power_studio_input_draft.trim().to_string()
                        };
                        let db_path = this
                            .open_tabs
                            .iter()
                            .find_map(|tab| match tab.kind {
                                crate::OpenDocumentKind::Sqlite { .. } => Some(tab.path.clone()),
                                _ => None,
                            })
                            .unwrap_or_else(paths::state_db_file);
                        let st = this.ensure_power_studios();
                        match explain_sqlite_query(&db_path, &sql) {
                            Ok(advice) => {
                                st.status_banner = format!(
                                    "Live EXPLAIN on `{}` · Health Score: {}/100",
                                    db_path.file_name().and_then(|n| n.to_str()).unwrap_or("state.sqlite"),
                                    advice.score
                                );
                                st.db_advice = Some(advice);
                            }
                            Err(e) => {
                                let advice = analyze_explain_plan(
                                    &sql,
                                    &[format!("SQLite EXPLAIN note: {e}")],
                                );
                                st.status_banner = format!("Static Plan Score: {}/100 ({e})", advice.score);
                                st.db_advice = Some(advice);
                            }
                        }
                        cx.notify();
                    }),
                )),
            );
            if let Some(s) = st {
                for p in &s.db_profiles {
                    body = body.child(info_row(t, &p.name, &p.uri_masked));
                }
                if let Some(adv) = &s.db_advice {
                    let mut lines = vec![format!("Score: {}/100", adv.score)];
                    lines.extend(adv.findings.clone());
                    lines.extend(adv.suggested_indexes.clone());
                    body = body.child(code_card(t, "EXPLAIN Query Plan & Index Suggestions", lines.join("\n")));
                }
            }
        }
        PowerStudioKind::DockerCockpit => {
            body = body.child(
                h_flex().gap(px(8.0)).child(action_btn(
                    t,
                    palette.primary,
                    "Refresh Docker Engine",
                    cx.listener(|this, _ev, _win, cx| {
                        let st = this.ensure_power_studios();
                        let snap = inspect_docker_environment();
                        st.status_banner = snap.status_message.clone();
                        st.docker = Some(snap);
                        cx.notify();
                    }),
                )),
            );
            if let Some(d) = st.and_then(|s| s.docker.as_ref()) {
                body = body.child(info_row(t, "Engine Status", &d.status_message));
                for c in d.containers.iter().take(12) {
                    let cid_start = c.id.clone();
                    let cid_stop = c.id.clone();
                    let cid_restart = c.id.clone();
                    let cid_logs = c.id.clone();
                    let cname = c.name.clone();
                    body = body.child(
                        h_flex()
                            .w_full()
                            .px(px(10.0))
                            .py(px(6.0))
                            .gap(px(6.0))
                            .rounded(px(5.0))
                            .bg(t.bg_panel)
                            .border_1()
                            .border_color(t.border_hairline)
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(11.0))
                                    .text_color(t.text_primary)
                                    .child(format!("{} ({}) · {}", c.name, c.image, c.status)),
                            )
                            .child(
                                h_flex()
                                    .gap(px(4.0))
                                    .child(action_btn(t, t.bg_elevated, "▶", cx.listener(move |this, _ev, _win, cx| {
                                        let msg = container_action(&cid_start, "start");
                                        let snap = inspect_docker_environment();
                                        let st = this.ensure_power_studios();
                                        st.status_banner = msg;
                                        st.docker = Some(snap);
                                        cx.notify();
                                    })))
                                    .child(action_btn(t, t.bg_elevated, "■", cx.listener(move |this, _ev, _win, cx| {
                                        let msg = container_action(&cid_stop, "stop");
                                        let snap = inspect_docker_environment();
                                        let st = this.ensure_power_studios();
                                        st.status_banner = msg;
                                        st.docker = Some(snap);
                                        cx.notify();
                                    })))
                                    .child(action_btn(t, t.bg_elevated, "↻", cx.listener(move |this, _ev, _win, cx| {
                                        let msg = container_action(&cid_restart, "restart");
                                        let snap = inspect_docker_environment();
                                        let st = this.ensure_power_studios();
                                        st.status_banner = msg;
                                        st.docker = Some(snap);
                                        cx.notify();
                                    })))
                                    .child(action_btn(t, t.bg_elevated, "Logs", cx.listener(move |this, _ev, _win, cx| {
                                        let logs = fetch_container_logs(&cid_logs, 60);
                                        let st = this.ensure_power_studios();
                                        st.status_banner = format!("Fetched {} log line(s) for `{cname}`", logs.len());
                                        st.docker_logs = logs.join("\n");
                                        cx.notify();
                                    }))),
                            ),
                    );
                }
                if let Some(logs) = st.map(|s| &s.docker_logs).filter(|l| !l.is_empty()) {
                    body = body.child(code_card(t, "Container Logs", logs.clone()));
                }
                for im in d.images.iter().take(8) {
                    body = body.child(info_row(t, &format!("{}:{}", im.repository, im.tag), &im.size));
                }
            }
        }
        PowerStudioKind::EnvVaultGuard => {
            let unmasked = st.map(|s| s.env_unmasked).unwrap_or(false);
            body = body.child(
                h_flex()
                    .gap(px(8.0))
                    .flex_wrap()
                    .child(action_btn(t, palette.primary, "Scan Workspace Secret Leaks", cx.listener(|this, _ev, _win, cx| {
                        let root = std::path::PathBuf::from(&this.project_path);
                        let st = this.ensure_power_studios();
                        let leaks = scan_workspace_secret_leaks(&root, 250);
                        st.status_banner = format!("Pre-commit secret scan: {} finding(s)", leaks.len());
                        st.secret_leaks = leaks;
                        cx.notify();
                    })))
                    .child(action_btn(t, t.bg_elevated, "Diff vs .env.example", cx.listener(|this, _ev, _win, cx| {
                        let root = std::path::PathBuf::from(&this.project_path);
                        let env_raw = std::fs::read_to_string(root.join(".env")).unwrap_or_default();
                        let ex_raw = std::fs::read_to_string(root.join(".env.example")).unwrap_or_default();
                        let env_entries = parse_env_text(&env_raw);
                        let ex_entries = parse_env_text(&ex_raw);
                        let diff = diff_env_against_example(&env_entries, &ex_entries);
                        let st = this.ensure_power_studios();
                        st.env_entries = env_entries;
                        st.status_banner = format!(
                            "Env Diff: {} missing, {} extra, {} empty",
                            diff.missing_in_env.len(),
                            diff.extra_in_env.len(),
                            diff.empty_values.len()
                        );
                        st.env_diff_summary = format!(
                            "Missing in .env: {:?}\nExtra in .env: {:?}\nEmpty values: {:?}",
                            diff.missing_in_env, diff.extra_in_env, diff.empty_values
                        );
                        cx.notify();
                    })))
                    .child(action_btn(t, t.bg_elevated, if unmasked { "Mask Secrets" } else { "Reveal .env" }, cx.listener(|this, _ev, _win, cx| {
                        let st = this.ensure_power_studios();
                        st.env_unmasked = !st.env_unmasked;
                        cx.notify();
                    }))),
            );
            if let Some(s) = st {
                if !s.env_diff_summary.is_empty() {
                    body = body.child(code_card(t, ".env vs .env.example Diff", s.env_diff_summary.clone()));
                }
                for e in s.env_entries.iter().take(12) {
                    let display = if e.is_sensitive && !s.env_unmasked {
                        mask_secret_value(&e.value)
                    } else {
                        e.value.clone()
                    };
                    body = body.child(info_row(t, &e.key, &display));
                }
                if !s.secret_leaks.is_empty() {
                    let text = s
                        .secret_leaks
                        .iter()
                        .take(15)
                        .map(|f| format!("{}:{} [{}] {}", f.file, f.line_no, f.rule, f.masked_snippet))
                        .collect::<Vec<_>>()
                        .join("\n");
                    body = body.child(code_card(t, "Detected Secret Leaks", text));
                }
            }
        }
        PowerStudioKind::PortTunnelManager => {
            body = body.child(
                h_flex().gap(px(8.0)).child(action_btn(
                    t,
                    palette.primary,
                    "Probe SSH / Cloudflared / Ngrok",
                    cx.listener(|this, _ev, _win, cx| {
                        let st = this.ensure_power_studios();
                        st.tunnel_tools = detect_tunnel_tools();
                        st.status_banner = "Tunnel CLI tools probed".into();
                        cx.notify();
                    }),
                )),
            );
            body = body.child(code_card(
                t,
                "Ready Tunnel Commands",
                [
                    build_tunnel_command(TunnelKind::SshLocalForward, 8080, "user@vps.example.com", 8080),
                    build_tunnel_command(TunnelKind::SshRemoteForward, 3000, "user@vps.example.com", 9000),
                    build_tunnel_command(TunnelKind::CloudflaredQuick, 3000, "", 0),
                    build_tunnel_command(TunnelKind::NgrokHttp, 3000, "", 0),
                ]
                .join("\n"),
            ));
            if let Some(s) = st {
                for (bin, ok) in &s.tunnel_tools {
                    body = body.child(info_row(t, bin, if *ok { "Installed ✓" } else { "Not found" }));
                }
            }
        }
        PowerStudioKind::CyberChefLab => {
            body = body.child(
                h_flex()
                    .gap(px(6.0))
                    .flex_wrap()
                    .child(action_btn(t, palette.primary, "JSON → Rust Struct", cx.listener(|this, _ev, _win, cx| {
                        let custom = this.power_studio_input_draft.trim().to_string();
                        let st = this.ensure_power_studios();
                        if !custom.is_empty() {
                            st.cyberchef_input = custom;
                        }
                        st.cyberchef_output = cyberchef::json_to_rust_struct("NakrothPayload", &st.cyberchef_input)
                            .unwrap_or_else(|e| format!("Error: {e}"));
                        st.status_banner = "Generated Rust struct from JSON".into();
                        cx.notify();
                    })))
                    .child(action_btn(t, t.bg_elevated, "Decode JWT", cx.listener(|this, _ev, _win, cx| {
                        let custom = this.power_studio_input_draft.trim().to_string();
                        let st = this.ensure_power_studios();
                        let tok = if custom.is_empty() { st.cyberchef_input.clone() } else { custom };
                        st.cyberchef_output = match cyberchef::decode_jwt(&tok) {
                            Ok(j) => format!("Status: {}\n\nHeader:\n{}\n\nPayload:\n{}", j.exp_status, j.header_json, j.payload_json),
                            Err(e) => format!("JWT decode error: {e}"),
                        };
                        st.status_banner = "JWT inspected".into();
                        cx.notify();
                    })))
                    .child(action_btn(t, t.bg_elevated, "Base64 Encode", cx.listener(|this, _ev, _win, cx| {
                        let custom = this.power_studio_input_draft.trim().to_string();
                        let st = this.ensure_power_studios();
                        if !custom.is_empty() {
                            st.cyberchef_input = custom;
                        }
                        st.cyberchef_output = cyberchef::base64_encode(st.cyberchef_input.as_bytes());
                        st.status_banner = "Encoded Base64".into();
                        cx.notify();
                    })))
                    .child(action_btn(t, t.bg_elevated, "Base64 Decode", cx.listener(|this, _ev, _win, cx| {
                        let custom = this.power_studio_input_draft.trim().to_string();
                        let st = this.ensure_power_studios();
                        let src = if custom.is_empty() { st.cyberchef_input.clone() } else { custom };
                        st.cyberchef_output = match cyberchef::base64_decode(&src) {
                            Ok(b) => String::from_utf8_lossy(&b).into_owned(),
                            Err(e) => format!("Decode error: {e}"),
                        };
                        st.status_banner = "Decoded Base64".into();
                        cx.notify();
                    })))
                    .child(action_btn(t, t.bg_elevated, "SHA-256", cx.listener(|this, _ev, _win, cx| {
                        let custom = this.power_studio_input_draft.trim().to_string();
                        let st = this.ensure_power_studios();
                        if !custom.is_empty() {
                            st.cyberchef_input = custom;
                        }
                        st.cyberchef_output = cyberchef::sha256_hex(st.cyberchef_input.as_bytes());
                        st.status_banner = "Computed SHA-256 digest".into();
                        cx.notify();
                    })))
                    .child(action_btn(t, t.bg_elevated, "URL Encode", cx.listener(|this, _ev, _win, cx| {
                        let custom = this.power_studio_input_draft.trim().to_string();
                        let st = this.ensure_power_studios();
                        if !custom.is_empty() {
                            st.cyberchef_input = custom;
                        }
                        st.cyberchef_output = cyberchef::url_encode(&st.cyberchef_input);
                        st.status_banner = "URL-encoded input".into();
                        cx.notify();
                    })))
                    .child(action_btn(t, t.bg_elevated, "URL Decode", cx.listener(|this, _ev, _win, cx| {
                        let custom = this.power_studio_input_draft.trim().to_string();
                        let st = this.ensure_power_studios();
                        let src = if custom.is_empty() { st.cyberchef_input.clone() } else { custom };
                        st.cyberchef_output = cyberchef::url_decode(&src);
                        st.status_banner = "URL-decoded input".into();
                        cx.notify();
                    })))
                    .child(action_btn(t, t.bg_elevated, "Regex Test", cx.listener(|this, _ev, _win, cx| {
                        let pat = this.power_studio_input_draft.trim().to_string();
                        let st = this.ensure_power_studios();
                        let effective_pat = if pat.is_empty() { "[A-Za-z0-9_]+".to_string() } else { pat };
                        st.cyberchef_output = match cyberchef::test_regex_matches(&effective_pat, &st.cyberchef_input) {
                            Ok(hits) => format!("{} match(es) for /{effective_pat}/:\n{}", hits.len(), hits.join("\n")),
                            Err(e) => format!("Regex error: {e}"),
                        };
                        st.status_banner = "Evaluated live regex".into();
                        cx.notify();
                    }))),
            );
            if let Some(s) = st {
                body = body
                    .child(code_card(t, "Input Sample", s.cyberchef_input.clone()))
                    .child(code_card(t, "CyberChef Output", s.cyberchef_output.clone()));
            }
        }
        PowerStudioKind::CodeLensComplexity => {
            body = body.child(action_btn(
                t,
                palette.primary,
                "Analyze Active Editor Complexity",
                cx.listener(|this, _ev, _win, cx| {
                    let src: String = this
                        .open_tabs
                        .iter()
                        .find_map(|tab| match &tab.kind {
                            crate::OpenDocumentKind::Code(ed) => {
                                Some(ed.buffer.slice_bytes(0..ed.buffer.len_bytes()))
                            }
                            _ => None,
                        })
                        .unwrap_or_else(|| {
                            "pub fn sample(x: i32) -> i32 { if x > 0 { x } else { 0 } }".to_string()
                        });
                    let entries = analyze_codelens_and_complexity(&src);
                    let st = this.ensure_power_studios();
                    st.status_banner = format!("Analyzed {} function(s) — click any row to jump to line", entries.len());
                    st.codelens_entries = entries;
                    cx.notify();
                }),
            ));
            if let Some(s) = st {
                let first_code_idx = ws
                    .open_tabs
                    .iter()
                    .position(|tab| matches!(tab.kind, crate::OpenDocumentKind::Code(_)));
                for e in s.codelens_entries.iter().take(24) {
                    let line_jump = e.line_no.saturating_sub(1);
                    body = body.child(
                        h_flex()
                            .w_full()
                            .px(px(10.0))
                            .py(px(5.0))
                            .rounded(px(5.0))
                            .bg(t.bg_panel)
                            .border_1()
                            .border_color(t.border_hairline)
                            .justify_between()
                            .items_center()
                            .cursor_pointer()
                            .hover(|s| s.border_color(palette.primary))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    if let Some(idx) = first_code_idx {
                                        this.active_tab_idx = Some(idx);
                                        this.move_editor_cursor_to_row(line_jump);
                                        cx.notify();
                                    }
                                }),
                            )
                            .child(
                                div()
                                    .font_family(crate::resolved_mono_font("JetBrains Mono"))
                                    .text_size(px(11.0))
                                    .text_color(t.text_primary)
                                    .child(format!("L{:>4}  fn {}  (CC={} [{}])", e.line_no, e.symbol_name, e.cyclomatic_complexity, e.rating)),
                            )
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(palette.primary)
                                    .child("Jump →"),
                            ),
                    );
                }
            }
        }
        PowerStudioKind::BinaryReSuite => {
            body = body.child(action_btn(
                t,
                palette.primary,
                "Inspect Binary (Input Path or Current Exe)",
                cx.listener(|this, _ev, _win, cx| {
                    let custom = this.power_studio_input_draft.trim();
                    let target = if !custom.is_empty() {
                        let p = std::path::PathBuf::from(custom);
                        if p.is_absolute() { p } else { std::path::PathBuf::from(&this.project_path).join(p) }
                    } else {
                        std::env::current_exe().unwrap_or_default()
                    };
                    let rep = inspect_binary_file(&target);
                    let st = this.ensure_power_studios();
                    match rep {
                        Ok(r) => {
                            st.status_banner = format!("{} · {} · H={:.2} · {} strings", r.format, r.arch, r.overall_entropy, r.strings_sample.len());
                            st.binary_report = Some(r);
                        }
                        Err(e) => {
                            st.status_banner = format!("Binary inspect failed: {e}");
                        }
                    }
                    cx.notify();
                }),
            ));
            if let Some(rep) = st.and_then(|s| s.binary_report.as_ref()) {
                let mut lines = vec![
                    format!("File: {} ({} bytes)", rep.file_path, rep.file_size),
                    format!("Format: {} · Arch: {}", rep.format, rep.arch),
                    format!("Shannon Entropy: {:.3} — {}", rep.overall_entropy, rep.packer_verdict),
                    "--- Sections ---".into(),
                ];
                for sec in rep.sections.iter().take(12) {
                    lines.push(format!(
                        "{:<10} VA=0x{:08X} Size={:<10} Entropy={:.2} {}",
                        sec.name,
                        sec.virtual_address,
                        sec.raw_size,
                        sec.entropy,
                        if sec.suspicious_packed { "[PACKED?]" } else { "" }
                    ));
                }
                lines.push("--- Entry Disassembly Preview ---".into());
                lines.extend(rep.entry_disasm_preview.iter().take(8).cloned());
                if !rep.strings_sample.is_empty() {
                    lines.push(format!("--- Printable Strings Sample ({}) ---", rep.strings_sample.len()));
                    lines.extend(rep.strings_sample.iter().take(18).cloned());
                }
                body = body.child(code_card(t, "Native Binary RE Report", lines.join("\n")));
            }
        }
        PowerStudioKind::SastSecurityAuditor => {
            let preset = st.map(|s| s.sast_cvss_preset).unwrap_or(0);
            let cvss_in = match preset {
                1 => Cvss31Input { av: 0.55, ac: 0.44, pr: 0.62, ui: 0.62, scope_changed: false, c: 0.22, i: 0.22, a: 0.0 },
                2 => Cvss31Input { av: 0.85, ac: 0.77, pr: 0.85, ui: 0.85, scope_changed: true, c: 0.56, i: 0.56, a: 0.56 },
                _ => Cvss31Input { av: 0.85, ac: 0.77, pr: 0.85, ui: 0.85, scope_changed: false, c: 0.56, i: 0.56, a: 0.56 },
            };
            let cvss = calculate_cvss_31(cvss_in);
            body = body.child(
                h_flex()
                    .gap(px(6.0))
                    .flex_wrap()
                    .items_center()
                    .child(action_btn(t, palette.primary, "Run Workspace SAST Scan", cx.listener(|this, _ev, _win, cx| {
                        let root = std::path::PathBuf::from(&this.project_path);
                        let findings = scan_workspace_sast(&root, 250);
                        let st = this.ensure_power_studios();
                        st.status_banner = format!("SAST scan complete: {} finding(s)", findings.len());
                        st.sast_findings = findings;
                        cx.notify();
                    })))
                    .child(action_btn(t, t.bg_elevated, "CVSS: Net/High", cx.listener(|this, _ev, _win, cx| {
                        this.ensure_power_studios().sast_cvss_preset = 0;
                        cx.notify();
                    })))
                    .child(action_btn(t, t.bg_elevated, "CVSS: Local/Low", cx.listener(|this, _ev, _win, cx| {
                        this.ensure_power_studios().sast_cvss_preset = 1;
                        cx.notify();
                    })))
                    .child(action_btn(t, t.bg_elevated, "CVSS: Crit Scope", cx.listener(|this, _ev, _win, cx| {
                        this.ensure_power_studios().sast_cvss_preset = 2;
                        cx.notify();
                    })))
                    .child(badge(t, t.accent_danger, &format!("CVSS 3.1: {:.1} ({})", cvss.base_score, cvss.rating))),
            );
            if let Some(s) = st {
                let text = s
                    .sast_findings
                    .iter()
                    .take(22)
                    .map(|f| {
                        let sev = match f.severity {
                            SastSeverity::Critical => "CRIT",
                            SastSeverity::High => "HIGH",
                            SastSeverity::Medium => "MED ",
                            SastSeverity::Low => "LOW ",
                        };
                        format!("[{sev}] {} ({}) {}:{} — {}", f.rule_id, f.cwe, f.file, f.line_no, f.title)
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                body = body.child(code_card(t, "SAST Security Findings", text));
            }
        }
        PowerStudioKind::DependencyLicenseAuditor => {
            body = body.child(action_btn(
                t,
                palette.primary,
                "Audit Cargo.lock & package.json",
                cx.listener(|this, _ev, _win, cx| {
                    let root = std::path::PathBuf::from(&this.project_path);
                    let rep = audit_workspace_dependencies(&root);
                    let st = this.ensure_power_studios();
                    st.status_banner = format!(
                        "{} packages · {} duplicate crate(s) · {} copyleft alert(s)",
                        rep.total_packages,
                        rep.duplicate_versions.len(),
                        rep.copyleft_warnings.len()
                    );
                    st.dep_report = Some(rep);
                    cx.notify();
                }),
            ));
            if let Some(rep) = st.and_then(|s| s.dep_report.as_ref()) {
                let notices = generate_third_party_notices(rep);
                body = body.child(code_card(
                    t,
                    &format!("Dependencies ({}) & THIRD_PARTY_NOTICES Preview", rep.total_packages),
                    notices.lines().take(26).collect::<Vec<_>>().join("\n"),
                ));
            }
        }
        other => {
            let lines = st
                .map(|s| s.extra_report_lines.join("\n"))
                .unwrap_or_default();
            body = body
                .child(action_btn(
                    t,
                    palette.primary,
                    &format!("Run {}", other.title()),
                    cx.listener(move |this, _ev, _win, cx| {
                        this.run_extended_power_studio_action(other);
                        cx.notify();
                    }),
                ))
                .child(code_card(
                    t,
                    other.title(),
                    if lines.is_empty() {
                        format!("Click 'Run {}' to execute against workspace `{}`.", other.title(), ws.project_path)
                    } else {
                        lines
                    },
                ));
        }
    }

    v_flex()
        .flex_1()
        .size_full()
        .bg(t.bg_editor)
        .overflow_hidden()
        .child(header)
        .child(body)
}

fn badge(t: &theme_core::NakrothTheme, accent: gpui::Rgba, label: &str) -> Div {
    div()
        .px(px(8.0))
        .py(px(3.0))
        .rounded(px(4.0))
        .bg(accent)
        .text_size(px(10.5))
        .text_color(t.text_on_accent)
        .child(label.to_string())
}

fn action_btn(
    t: &theme_core::NakrothTheme,
    bg: gpui::Rgba,
    label: &str,
    on_click: impl Fn(&gpui::MouseDownEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> Div {
    div()
        .h(px(28.0))
        .px(px(12.0))
        .rounded(px(5.0))
        .bg(bg)
        .border_1()
        .border_color(t.border_subtle)
        .cursor_pointer()
        .flex()
        .items_center()
        .text_size(px(11.5))
        .text_color(t.text_primary)
        .on_mouse_down(MouseButton::Left, on_click)
        .child(label.to_string())
}

fn info_row(t: &theme_core::NakrothTheme, key: &str, val: &str) -> Div {
    h_flex()
        .w_full()
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(5.0))
        .bg(t.bg_panel)
        .border_1()
        .border_color(t.border_hairline)
        .justify_between()
        .child(div().text_size(px(11.5)).text_color(t.text_primary).child(key.to_string()))
        .child(
            div()
                .font_family(crate::resolved_mono_font("JetBrains Mono"))
                .text_size(px(11.0))
                .text_color(t.text_secondary)
                .child(val.to_string()),
        )
}

fn code_card(t: &theme_core::NakrothTheme, title: &str, content: String) -> Div {
    v_flex()
        .w_full()
        .flex_1()
        .min_h(px(140.0))
        .rounded(px(6.0))
        .bg(t.bg_void)
        .border_1()
        .border_color(t.border_hairline)
        .overflow_hidden()
        .child(
            div()
                .px(px(10.0))
                .py(px(6.0))
                .bg(t.bg_panel)
                .border_b_1()
                .border_color(t.border_hairline)
                .text_size(px(11.0))
                .text_color(t.text_secondary)
                .child(title.to_string()),
        )
        .child(
            div()
                .p(px(10.0))
                .font_family(crate::resolved_mono_font("JetBrains Mono"))
                .text_size(px(11.0))
                .text_color(t.text_primary)
                .child(if content.is_empty() { "Ready.".into() } else { content }),
        )
}
