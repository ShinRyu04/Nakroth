//! Nakroth-parity Settings pages for:
//! 1. `AI Agents` (colored official agent brand logos, emerald pill toggle switches, Recheck,
//!    Show other AI agents, Default permissions, real scanned SKILL.md list).
//! 2. `Connections` + `Add connection` modal (colored AI provider logos, templates: GLM Z.ai,
//!    Kimi Code, Kimi API, MiniMax, Qwen, Xiaomi MiMo, DeepSeek, OpenRouter, Anthropic, OpenAI,
//!    Ollama, Paste from clipboard -> encrypted SecretBox, Connection per agent).
//! 3. `Connectors` (`Use connectors in Chat`, `Use connectors in editor threads`, Services,
//!    real scanned MCP servers from Claude Code / Codex CLI / Workspace with live pill toggles).
//! 4. `Phone connection` (`Control from your phone` + `Generate pairing QR` with native GPUI QR matrix).

use acp_client::sync::{agent_key_for_provider, DiscoveredMcpServer};
use acp_client::AgentProviderKind;
use gpui::{div, img, prelude::*, px, rgba, svg, AnyElement, Context, Div, MouseButton, ObjectFit, Rgba};
use ui::{h_flex, v_flex};

use crate::{InputTarget, NakrothRootWindow};

/// Real emerald pill toggle switch matching Nakroth Settings switches.
pub fn render_pill_toggle(on: bool, track_off: Rgba) -> Div {
    let track_bg = if on { rgba(0x10b981ff) } else { track_off };
    h_flex()
        .w(px(36.0))
        .h(px(20.0))
        .px(px(2.0))
        .rounded(px(10.0))
        .bg(track_bg)
        .items_center()
        .justify_start()
        .child(if on {
            div().w(px(16.0))
        } else {
            div().w(px(0.0))
        })
        .child(
            div()
                .size(px(16.0))
                .rounded(px(8.0))
                .bg(rgba(0xffffffff)),
        )
}

fn render_brand_png_badge(asset: &'static str, size: f32, bg: Rgba, border: Rgba) -> AnyElement {
    let icon_sz = (size * 0.76).max(11.0);
    let radius = (size * 0.25).clamp(4.0, 7.0);
    h_flex()
        .size(px(size))
        .flex_shrink_0()
        .rounded(px(radius))
        .bg(bg)
        .border_1()
        .border_color(border)
        .justify_center()
        .items_center()
        .overflow_hidden()
        .child(
            img(asset)
                .w(px(icon_sz))
                .h(px(icon_sz))
                .object_fit(ObjectFit::Contain),
        )
        .into_any_element()
}

/// Real official colored brand PNG logos for EVERY AI agent CLI & native provider.
/// Zero generic letter boxes (`GA`, `>_`, etc.) — uses embedded authentic icons!
pub fn render_colored_agent_logo(provider: &AgentProviderKind, size: f32) -> AnyElement {
    let icon_sz = size * 0.64;
    match provider {
        AgentProviderKind::ClaudeCodeCli | AgentProviderKind::NativeAnthropic => {
            render_brand_png_badge(
                "brands/claude.png",
                size,
                rgba(0xd9775722),
                rgba(0xd9775755),
            )
        }
        AgentProviderKind::AntigravityCli => render_brand_png_badge(
            "brands/antigravity.png",
            size,
            rgba(0x18181bff),
            rgba(0x3f3f46aa),
        ),
        AgentProviderKind::CodexCli | AgentProviderKind::NativeOpenAi => render_brand_png_badge(
            "brands/openai.png",
            size,
            rgba(0x10a37f24),
            rgba(0x10a37f66),
        ),
        AgentProviderKind::OpenCodeCli => h_flex()
            .size(px(size))
            .rounded(px(7.0))
            .bg(rgba(0x18181bff))
            .border_1()
            .border_color(rgba(0x3f3f46cc))
            .justify_center()
            .items_center()
            .child(
                svg()
                    .path("fluxicon/brand-opencode.svg")
                    .size(px(icon_sz))
                    .text_color(rgba(0xf1f0ecff)),
            )
            .into_any_element(),
        AgentProviderKind::GitHubCopilotCli => render_brand_png_badge(
            "brands/copilot.png",
            size,
            rgba(0x27272aff),
            rgba(0x52525baa),
        ),
        AgentProviderKind::HermesCli => render_brand_png_badge(
            "brands/hermes.png",
            size,
            rgba(0x6366f124),
            rgba(0x818cf866),
        ),
        AgentProviderKind::OmpCli => render_brand_png_badge(
            "brands/omp.png",
            size,
            rgba(0x18181bff),
            rgba(0x52525baa),
        ),
        AgentProviderKind::PiCli => render_brand_png_badge(
            "brands/pi.png",
            size,
            rgba(0x16161aff),
            rgba(0x52525baa),
        ),
        AgentProviderKind::GeminiCli | AgentProviderKind::NativeGemini => render_brand_png_badge(
            "brands/gemini.png",
            size,
            rgba(0x7c3aed22),
            rgba(0xa78bfa55),
        ),
        AgentProviderKind::QwenCodeCli => render_brand_png_badge(
            "brands/qwen.png",
            size,
            rgba(0x7c3aed24),
            rgba(0x8b5cf666),
        ),
        AgentProviderKind::KimiCli => render_brand_png_badge(
            "brands/kimi.png",
            size,
            rgba(0x14b8a622),
            rgba(0x2dd4bf66),
        ),
        AgentProviderKind::GrokCli => render_brand_png_badge(
            "brands/grok.png",
            size,
            rgba(0x27272aff),
            rgba(0x52525baa),
        ),
        AgentProviderKind::GooseCli => render_brand_png_badge(
            "brands/goose.png",
            size,
            rgba(0x27272aff),
            rgba(0x52525baa),
        ),
        AgentProviderKind::CursorAgentCli => render_brand_png_badge(
            "brands/cursor.png",
            size,
            rgba(0x27272aff),
            rgba(0x52525baa),
        ),
        AgentProviderKind::DshTuiCli => render_brand_png_badge(
            "brands/deepseek.png",
            size,
            rgba(0x10b98124),
            rgba(0x34d39966),
        ),
        AgentProviderKind::NativeDeepSeek => render_brand_png_badge(
            "brands/deepseek.png",
            size,
            rgba(0x10b98124),
            rgba(0x34d39966),
        ),
        AgentProviderKind::NativeOllamaLocal => render_brand_png_badge(
            "brands/ollama.png",
            size,
            rgba(0x27272aff),
            rgba(0x52525baa),
        ),
        _ => h_flex()
            .size(px(size))
            .rounded(px(7.0))
            .bg(rgba(0x27272aff))
            .border_1()
            .border_color(rgba(0x52525b88))
            .justify_center()
            .items_center()
            .child(
                svg()
                    .path("fluxicon/square-terminal.svg")
                    .size(px(icon_sz))
                    .text_color(rgba(0xe4e4e7ff)),
            )
            .into_any_element(),
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ConnectionTemplate {
    pub id: &'static str,
    pub label: &'static str,
    pub slug: &'static str,
    pub format: &'static str, // "OpenAI Chat Completions" | "OpenAI Responses API" | "Anthropic Messages" | "Google Gemini"
    pub base_url: &'static str,
    pub guide_url: &'static str,
    pub logo_png: Option<&'static str>,
}

pub fn connection_templates() -> &'static [ConnectionTemplate] {
    &[
        ConnectionTemplate {
            id: "custom",
            label: "Custom Model",
            slug: "custom",
            format: "OpenAI Chat Completions",
            base_url: "https://api.openai.com/v1",
            guide_url: "",
            logo_png: None,
        },
        ConnectionTemplate {
            id: "google",
            label: "Google",
            slug: "google",
            format: "Google Gemini",
            base_url: "https://generativelanguage.googleapis.com/v1beta",
            guide_url: "https://ai.google.dev/gemini-api/docs",
            logo_png: Some("brands/google.png"),
        },
        ConnectionTemplate {
            id: "openai",
            label: "OpenAI",
            slug: "openai",
            format: "OpenAI Chat Completions",
            base_url: "https://api.openai.com/v1",
            guide_url: "https://platform.openai.com/docs",
            logo_png: Some("brands/openai.png"),
        },
        ConnectionTemplate {
            id: "anthropic",
            label: "Anthropic",
            slug: "anthropic",
            format: "Anthropic Messages",
            base_url: "https://api.anthropic.com",
            guide_url: "https://docs.anthropic.com",
            logo_png: Some("brands/anthropic.png"),
        },
        ConnectionTemplate {
            id: "deepseek",
            label: "DeepSeek",
            slug: "deepseek",
            format: "OpenAI Chat Completions",
            base_url: "https://api.deepseek.com/v1",
            guide_url: "https://api-docs.deepseek.com",
            logo_png: Some("brands/deepseek.png"),
        },
        ConnectionTemplate {
            id: "xai",
            label: "xAI",
            slug: "xai",
            format: "OpenAI Chat Completions",
            base_url: "https://api.x.ai/v1",
            guide_url: "https://docs.x.ai",
            logo_png: Some("brands/xai.png"),
        },
        ConnectionTemplate {
            id: "zai",
            label: "Z.ai",
            slug: "zai",
            format: "OpenAI Chat Completions",
            base_url: "https://api.z.ai/api/paas/v4",
            guide_url: "https://docs.z.ai",
            logo_png: Some("brands/zai_white.png"),
        },
        ConnectionTemplate {
            id: "minimax-global",
            label: "MiniMax Global",
            slug: "minimax-global",
            format: "OpenAI Chat Completions",
            base_url: "https://api.minimax.io/v1",
            guide_url: "https://platform.minimax.io/docs",
            logo_png: Some("brands/minimax.png"),
        },
        ConnectionTemplate {
            id: "kimi-global",
            label: "Kimi Global",
            slug: "kimi-global",
            format: "OpenAI Chat Completions",
            base_url: "https://api.moonshot.ai/v1",
            guide_url: "https://platform.moonshot.ai/docs",
            logo_png: Some("brands/kimi.png"),
        },
        ConnectionTemplate {
            id: "byteplus",
            label: "BytePlus",
            slug: "byteplus",
            format: "OpenAI Chat Completions",
            base_url: "https://ark.ap-southeast.bytepluses.com/api/v3",
            guide_url: "https://docs.byteplus.com",
            logo_png: Some("brands/byteplus.png"),
        },
        ConnectionTemplate {
            id: "openrouter",
            label: "OpenRouter",
            slug: "openrouter",
            format: "OpenAI Chat Completions",
            base_url: "https://openrouter.ai/api/v1",
            guide_url: "https://openrouter.ai/docs",
            logo_png: Some("brands/openrouter.png"),
        },
        ConnectionTemplate {
            id: "novita",
            label: "Novita",
            slug: "novita",
            format: "OpenAI Chat Completions",
            base_url: "https://api.novita.ai/v3/openai",
            guide_url: "https://novita.ai/docs",
            logo_png: Some("brands/novita.png"),
        },
        ConnectionTemplate {
            id: "aws",
            label: "AWS",
            slug: "aws-bedrock",
            format: "Anthropic Messages",
            base_url: "https://bedrock-runtime.us-east-1.amazonaws.com",
            guide_url: "https://docs.aws.amazon.com/bedrock",
            logo_png: Some("brands/aws.png"),
        },
        ConnectionTemplate {
            id: "azure-openai",
            label: "Azure OpenAI",
            slug: "azure-openai",
            format: "OpenAI Chat Completions",
            base_url: "https://<resource>.openai.azure.com/openai/v1",
            guide_url: "https://learn.microsoft.com/azure/ai-services/openai",
            logo_png: Some("brands/azure.png"),
        },
        ConnectionTemplate {
            id: "vercel-ai",
            label: "Vercel AI Gateway",
            slug: "vercel-ai-gateway",
            format: "OpenAI Chat Completions",
            base_url: "https://ai-gateway.vercel.sh/v1",
            guide_url: "https://vercel.com/docs/ai-gateway",
            logo_png: Some("brands/vercel.png"),
        },
        ConnectionTemplate {
            id: "ollama-cloud",
            label: "Ollama Cloud",
            slug: "ollama",
            format: "OpenAI Chat Completions",
            base_url: "http://127.0.0.1:11434/v1",
            guide_url: "https://ollama.com/library",
            logo_png: Some("brands/ollama.png"),
        },
        ConnectionTemplate {
            id: "bigmodel",
            label: "Bigmodel",
            slug: "bigmodel",
            format: "OpenAI Chat Completions",
            base_url: "https://open.bigmodel.cn/api/paas/v4",
            guide_url: "https://open.bigmodel.cn/dev/api",
            logo_png: Some("brands/zai.png"),
        },
        ConnectionTemplate {
            id: "minimax-cn",
            label: "MiniMax CN",
            slug: "minimax-cn",
            format: "OpenAI Chat Completions",
            base_url: "https://api.minimaxi.com/v1",
            guide_url: "https://platform.minimaxi.com/document",
            logo_png: Some("brands/minimax.png"),
        },
        ConnectionTemplate {
            id: "kimi-cn",
            label: "Kimi CN",
            slug: "kimi-cn",
            format: "OpenAI Chat Completions",
            base_url: "https://api.moonshot.cn/v1",
            guide_url: "https://platform.moonshot.cn/docs",
            logo_png: Some("brands/kimi.png"),
        },
        ConnectionTemplate {
            id: "volcano-engine",
            label: "Volcano Engine",
            slug: "volcengine",
            format: "OpenAI Chat Completions",
            base_url: "https://ark.cn-beijing.volces.com/api/v3",
            guide_url: "https://www.volcengine.com/docs",
            logo_png: Some("brands/volcengine.png"),
        },
        ConnectionTemplate {
            id: "alibaba-cloud",
            label: "Alibaba Cloud",
            slug: "alibaba-cloud",
            format: "OpenAI Chat Completions",
            base_url: "https://dashscope-intl.aliyuncs.com/compatible-mode/v1",
            guide_url: "https://www.alibabacloud.com/help/en/model-studio",
            logo_png: Some("brands/alibaba.png"),
        },
        ConnectionTemplate {
            id: "tencent-cloud",
            label: "Tencent Cloud",
            slug: "tencent-cloud",
            format: "OpenAI Chat Completions",
            base_url: "https://api.hunyuan.cloud.tencent.com/v1",
            guide_url: "https://cloud.tencent.com/document/product/1729",
            logo_png: Some("brands/tencent.png"),
        },
        ConnectionTemplate {
            id: "gmi-cloud",
            label: "GMI Cloud",
            slug: "gmi-cloud",
            format: "OpenAI Chat Completions",
            base_url: "https://api.gmi-serving.com/v1",
            guide_url: "https://docs.gmicloud.ai",
            logo_png: Some("brands/gmi.png"),
        },
        ConnectionTemplate {
            id: "xiaomi-mimo",
            label: "Xiaomi MIMO",
            slug: "xiaomi-mimo",
            format: "OpenAI Chat Completions",
            base_url: "https://api.xiaomimimo.com/v1",
            guide_url: "https://platform.xiaomimimo.com",
            logo_png: Some("brands/xiaomi.png"),
        },
        ConnectionTemplate {
            id: "siliconflow-cn",
            label: "SiliconFlow CN",
            slug: "siliconflow",
            format: "OpenAI Chat Completions",
            base_url: "https://api.siliconflow.cn/v1",
            guide_url: "https://docs.siliconflow.cn",
            logo_png: Some("brands/siliconflow.png"),
        },
    ]
}

pub fn render_connection_template_logo(template_id: &str, size: f32) -> AnyElement {
    let tpl = connection_templates()
        .iter()
        .find(|t| t.id == template_id)
        .unwrap_or(&connection_templates()[0]);
    render_template_logo(tpl, size)
}

fn render_template_logo(tpl: &ConnectionTemplate, size: f32) -> AnyElement {
    if let Some(png_path) = tpl.logo_png {
        h_flex()
            .size(px(size))
            .justify_center()
            .items_center()
            .overflow_hidden()
            .child(
                img(png_path)
                    .w(px(size))
                    .h(px(size))
                    .object_fit(ObjectFit::Contain),
            )
            .into_any_element()
    } else {
        h_flex()
            .size(px(size))
            .justify_center()
            .items_center()
            .child(
                svg()
                    .path("fluxicon/code-xml.svg")
                    .size(px(size * 0.85))
                    .text_color(rgba(0xe4e4e7ff)),
            )
            .into_any_element()
    }
}

/// 1. Exact Screenshot 1: `Settings -> AI Agents`
pub fn render_settings_ai_agents_v2(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();

    let installed_cli: Vec<_> = ws
        .synced_providers
        .iter()
        .filter(|p| {
            p.installed
                && !matches!(
                    p.kind,
                    AgentProviderKind::NativeOllamaLocal
                        | AgentProviderKind::NativeAnthropic
                        | AgentProviderKind::NativeOpenAi
                        | AgentProviderKind::NativeDeepSeek
                )
        })
        .collect();
    let other_cli: Vec<_> = ws.synced_providers.iter().filter(|p| !p.installed).collect();

    let mut ready_card = v_flex()
        .w_full()
        .rounded(px(8.0))
        .bg(t.bg_panel)
        .border_1()
        .border_color(t.border_subtle)
        .overflow_hidden();

    for (idx, entry) in installed_cli.iter().enumerate() {
        let key = agent_key_for_provider(&entry.kind);
        let enabled = !ws.settings.disabled_agents.iter().any(|k| k == key);
        let is_default = ws.settings.default_agent_key == key;
        let is_added_bin = matches!(entry.kind, AgentProviderKind::AntigravityCli);
        let key_toggle = key.to_string();
        let key_def = key.to_string();

        let mut row = h_flex()
            .w_full()
            .min_h(px(52.0))
            .px(px(14.0))
            .py(px(8.0))
            .gap(px(12.0))
            .items_center()
            .hover(|s| s.bg(t.bg_elevated));
        if idx > 0 {
            row = row.border_t_1().border_color(t.border_hairline);
        }

        let oauth_spec = acp_client::sync::cli_oauth_login_spec(&entry.kind);
        let auth_state = acp_client::sync::detect_cli_auth_status(&entry.kind);

        let mut title_line = h_flex().gap(px(8.0)).items_center().child(
            div()
                .text_size(px(13.0))
                .text_color(t.text_primary)
                .child(entry.display_name.clone()),
        );
        if is_default {
            title_line = title_line.child(
                div()
                    .px(px(7.0))
                    .py(px(1.5))
                    .rounded(px(4.0))
                    .bg(rgba(0x10b98126))
                    .text_size(px(10.5))
                    .text_color(rgba(0x34d399ff))
                    .child(i18n::tr("★ Default (auto)")),
            );
        } else if is_added_bin {
            title_line = title_line.child(
                div()
                    .text_size(px(10.5))
                    .text_color(t.text_muted)
                    .child(i18n::tr("Added (binary)")),
            );
        }
        if oauth_spec.is_some() {
            let signed_in = matches!(auth_state, acp_client::sync::CliAuthState::SignedIn(_));
            title_line = title_line.child(
                div()
                    .px(px(6.0))
                    .py(px(1.5))
                    .rounded(px(4.0))
                    .bg(if signed_in { rgba(0x10b98120) } else { rgba(0xf59e0b22) })
                    .text_size(px(10.0))
                    .text_color(if signed_in { rgba(0x34d399ff) } else { rgba(0xfbbf24ff) })
                    .child(i18n::tr(auth_state.badge_label())),
            );
        }

        row = row
            .child(render_colored_agent_logo(&entry.kind, 28.0))
            .child(
                v_flex()
                    .flex_1()
                    .gap(px(2.0))
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            this.settings.default_agent_key = key_def.clone();
                            let _ = this.settings.save_to(&paths::settings_file());
                            cx.notify();
                        }),
                    )
                    .child(title_line)
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(if enabled { t.text_secondary } else { t.text_muted })
                            .child(if enabled { "Available" } else { "Ready · off" }),
                    ),
            )
            .child(
                if let Some((login_lbl, login_cmd)) = oauth_spec {
                    let cmd_s = login_cmd.to_string();
                    let aname_l = entry.display_name.clone();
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
                        .text_size(px(10.5))
                        .text_color(t.text_primary)
                        .hover(|s| s.border_color(palette.primary))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                cx.stop_propagation();
                                this.settings_open = false;
                                this.settings_status_toast = match this.launch_cli_in_terminal(&cmd_s) {
                                    Ok(()) => format!("Opened `{cmd_s}` for {aname_l} in interactive terminal"),
                                    Err(error) => format!("Could not open {aname_l} login: {error}"),
                                };
                                cx.notify();
                            }),
                        )
                        .child(i18n::tr(login_lbl))
                        .into_any_element()
                } else {
                    div()
                        .text_size(px(12.0))
                        .text_color(t.text_muted)
                        .child("›")
                        .into_any_element()
                },
            )
            .child(
                div()
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            this.toggle_agent_enabled(&key_toggle);
                            cx.notify();
                        }),
                    )
                    .child(render_pill_toggle(enabled, t.bg_editor)),
            );

        ready_card = ready_card.child(row);
    }

    let mut other_list = v_flex().w_full().gap(px(4.0));
    if ws.settings_show_other_agents {
        for entry in &other_cli {
            let install_cmd = acp_client::builtin_cli_connectors()
                .into_iter()
                .find(|s| s.kind == entry.kind)
                .map(|s| s.install_command)
                .unwrap_or_else(|| format!("npm install -g {}", entry.display_name.to_lowercase()));
            other_list = other_list.child(
                h_flex()
                    .w_full()
                    .h(px(44.0))
                    .px(px(12.0))
                    .gap(px(10.0))
                    .rounded(px(6.0))
                    .bg(t.bg_panel)
                    .border_1()
                    .border_color(t.border_hairline)
                    .items_center()
                    .child(render_colored_agent_logo(&entry.kind, 24.0))
                    .child(
                        v_flex()
                            .flex_1()
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(t.text_primary)
                                    .child(entry.display_name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(t.text_muted)
                                    .child(i18n::tr("Not installed")),
                            ),
                    )
                    .child(
                        div()
                            .px(px(10.0))
                            .py(px(4.0))
                            .rounded(px(5.0))
                            .bg(t.bg_elevated)
                            .border_1()
                            .border_color(t.border_subtle)
                            .cursor_pointer()
                            .hover(|s| s.border_color(palette.primary))
                            .text_size(px(11.0))
                            .text_color(t.text_primary)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    this.docks.bottom_visible = true;
                                    this.docks.active_bottom_tab = crate::panels::BottomPanelTab::Terminal;
                                    this.run_terminal_command_async(install_cmd.clone(), cx);
                                    cx.notify();
                                }),
                            )
                            .child(i18n::tr("Install")),
                    ),
            );
        }
    }

    let mut doctor_rows = v_flex().w_full().gap(px(6.0));
    if let Some(ref rep) = ws.v114.doctor_report {
        doctor_rows = doctor_rows.child(
            div()
                .p(px(10.0))
                .rounded(px(6.0))
                .bg(t.bg_editor)
                .border_1()
                .border_color(t.border_hairline)
                .text_size(px(11.0))
                .text_color(t.text_secondary)
                .child(format!(
                    "Ollama: {} ({} models) · MCP: {} servers ({}) · Skills: {}",
                    if rep.ollama_online { "Online" } else { "Offline" },
                    rep.ollama_model_count,
                    rep.mcp_server_count,
                    if rep.mcp_sources.is_empty() {
                        "none".to_string()
                    } else {
                        rep.mcp_sources.join(", ")
                    },
                    rep.skills_total
                )),
        );
        for row in rep.agents.iter().filter(|a| a.installed).take(12) {
            let login_opt = row.login_cmd.clone();
            let aname = row.name.clone();
            let mut r = h_flex()
                .w_full()
                .px(px(10.0))
                .py(px(7.0))
                .rounded(px(6.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_hairline)
                .justify_between()
                .items_center()
                .child(
                    v_flex()
                        .gap(px(1.5))
                        .child(div().text_size(px(12.0)).text_color(t.text_primary).child(row.name.clone()))
                        .child(div().text_size(px(10.5)).text_color(t.text_muted).child(row.notes.clone())),
                );
            if matches!(row.auth_state, acp_client::sync::CliAuthState::NotSignedIn) {
                if let Some(cmd) = login_opt {
                    r = r.child(
                        div()
                            .px(px(8.0))
                            .py(px(3.5))
                            .rounded(px(5.0))
                            .bg(palette.subtle_bg)
                            .border_1()
                            .border_color(palette.primary)
                            .cursor_pointer()
                            .text_size(px(10.5))
                            .text_color(t.text_primary)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    this.settings_open = false;
                                    this.settings_status_toast = match this.launch_cli_in_terminal(&cmd) {
                                        Ok(()) => format!("Opened `{cmd}` for {aname}"),
                                        Err(error) => format!("Could not open {aname} login: {error}"),
                                    };
                                    cx.notify();
                                }),
                            )
                            .child(i18n::tr("Sign in")),
                    );
                }
            } else {
                r = r.child(
                    div()
                        .text_size(px(10.5))
                        .text_color(t.accent_emerald)
                        .child(i18n::tr(row.auth_state.badge_label())),
                );
            }
            doctor_rows = doctor_rows.child(r);
        }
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
                .child(div().text_size(px(16.0)).text_color(t.text_primary).child(i18n::tr("AI Agents")))
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(5.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .text_size(px(11.5))
                        .text_color(t.text_secondary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.refresh_agents_mcp_and_skills();
                                cx.notify();
                            }),
                        )
                        .child(i18n::tr("Recheck")),
                ),
        )
        .child(div().text_size(px(11.5)).text_color(t.text_secondary).child(i18n::tr("Ready to use")))
        .child(ready_card)
        .child({
            // R7: OMP Windows NTFS Junction Auto-Repair (`EUNKNOWN -4094`)
            let banner_msg = ws
                .omp_repair_status
                .clone()
                .or_else(|| ws.omp_junction_banner.clone())
                .unwrap_or_else(|| {
                    "Fixes upstream OMP/Bun Windows `EUNKNOWN (-4094)` errors caused by NTFS junctions in `~/.omp/plugins/node_modules/*` without touching `pi-provider-factory`.".to_string()
                });
            let needs_repair = ws.omp_junction_banner.is_some();
            h_flex()
                .w_full()
                .p(px(12.0))
                .rounded(px(8.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(if needs_repair {
                    t.accent_secondary
                } else {
                    t.border_hairline
                })
                .justify_between()
                .items_center()
                .gap(px(10.0))
                .child(
                    v_flex()
                        .flex_1()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(if needs_repair {
                                    t.accent_secondary
                                } else {
                                    t.text_primary
                                })
                                .child(i18n::tr("OMP Windows Plugin Junction Repair (EUNKNOWN -4094)")),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(t.text_muted)
                                .child(banner_msg),
                        ),
                )
                .child(
                    div()
                        .px(px(10.0))
                        .py(px(5.0))
                        .rounded(px(6.0))
                        .bg(if needs_repair { palette.primary } else { t.bg_elevated })
                        .border_1()
                        .border_color(if needs_repair { palette.primary } else { t.border_subtle })
                        .cursor_pointer()
                        .hover(|s| s.border_color(palette.primary))
                        .text_size(px(11.0))
                        .text_color(if needs_repair { t.text_on_accent } else { t.text_primary })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                match crate::v113_features::repair_omp_ntfs_junctions() {
                                    Ok(msg) => {
                                        this.omp_junction_banner = None;
                                        this.omp_repair_status = Some(msg.clone());
                                        this.settings_status_toast = msg;
                                    }
                                    Err(err) => {
                                        this.omp_repair_status = Some(err.clone());
                                        this.settings_status_toast = err;
                                    }
                                }
                                cx.notify();
                            }),
                        )
                        .child(i18n::tr("1-Click Repair OMP")),
                )
        })
        .child(
            v_flex()
                .pt(px(4.0))
                .gap(px(4.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(t.text_primary)
                        .child(i18n::tr("Set up an AI agent")),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child(i18n::tr("Press Install and Nakroth installs the agent in the background and takes you through sign-in.")),
                )
                .child(
                    div()
                        .pt(px(4.0))
                        .cursor_pointer()
                        .text_size(px(11.5))
                        .text_color(t.text_secondary)
                        .hover(|s| s.text_color(t.text_primary))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.settings_show_other_agents = !this.settings_show_other_agents;
                                cx.notify();
                            }),
                        )
                        .child(format!(
                            "Show other AI agents ({}) {}",
                            other_cli.len(),
                            if ws.settings_show_other_agents { "▾" } else { "›" }
                        )),
                ),
        )
        .child(other_list)
        .child(
            // Default permissions card (overflow-safe flex layout)
            h_flex()
                .w_full()
                .p(px(14.0))
                .gap(px(14.0))
                .rounded(px(8.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_subtle)
                .justify_between()
                .items_center()
                .overflow_hidden()
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(3.0))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(t.text_primary)
                                .child(i18n::tr("Default permissions")),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .child("Changing this resets each agent's permission mode. \"Run without asking\" applies only to supported agents. Chat is not affected"),
                        ),
                )
                .child(
                    h_flex()
                        .flex_shrink_0()
                        .gap(px(4.0))
                        .p(px(3.0))
                        .rounded(px(6.0))
                        .bg(t.bg_editor)
                        .child(
                            div()
                                .px(px(9.0))
                                .py(px(4.0))
                                .rounded(px(4.0))
                                .whitespace_nowrap()
                                .bg(if !ws.settings.default_run_without_asking {
                                    t.bg_elevated
                                } else {
                                    Rgba { a: 0.0, ..t.bg_editor }
                                })
                                .cursor_pointer()
                                .text_size(px(11.0))
                                .text_color(if !ws.settings.default_run_without_asking {
                                    t.text_primary
                                } else {
                                    t.text_muted
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.settings.default_run_without_asking = false;
                                        let _ = this.settings.save_to(&paths::settings_file());
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("Agent default")),
                        )
                        .child(
                            div()
                                .px(px(9.0))
                                .py(px(4.0))
                                .rounded(px(4.0))
                                .whitespace_nowrap()
                                .bg(if ws.settings.default_run_without_asking {
                                    t.bg_elevated
                                } else {
                                    Rgba { a: 0.0, ..t.bg_editor }
                                })
                                .cursor_pointer()
                                .text_size(px(11.0))
                                .text_color(if ws.settings.default_run_without_asking {
                                    t.text_primary
                                } else {
                                    t.text_muted
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.settings.default_run_without_asking = true;
                                        let _ = this.settings.save_to(&paths::settings_file());
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("Run without asking")),
                        ),
                ),
        )
        .child(
            v_flex()
                .pt(px(6.0))
                .gap(px(8.0))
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
                                        .text_size(px(13.0))
                                        .text_color(t.text_primary)
                                        .child(i18n::tr("Agent & Environment Diagnostics (Doctor)")),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(t.text_muted)
                                        .child(i18n::tr("Check installed CLIs, OAuth sign-in state, Ollama, multi-source MCPs & skills. Manage MCP Servers and Skills in their dedicated Settings tabs.")),
                                ),
                        )
                        .child(
                            div()
                                .px(px(11.0))
                                .py(px(5.0))
                                .rounded(px(5.0))
                                .bg(palette.subtle_bg)
                                .border_1()
                                .border_color(palette.primary)
                                .cursor_pointer()
                                .text_size(px(11.5))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.refresh_agents_mcp_and_skills();
                                        let rep = acp_client::sync::run_agent_environment_diagnostics(&std::path::PathBuf::from(&this.project_path));
                                        this.settings_status_toast = format!(
                                            "Doctor OK: {} MCPs · {} skills",
                                            rep.mcp_server_count, rep.skills_total
                                        );
                                        this.v114.doctor_report = Some(rep);
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("Run Diagnostics")),
                        ),
                )
                .child(doctor_rows),
        )
}

/// 2. `Settings -> Connections` + 2-Step BYOK `Add Model` Provider Picker & Config Form with Live `Fetch Models`!
pub fn render_settings_connections_v2(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();

    if ws.conn_modal_open {
        return if ws.conn_modal_step == 0 {
            render_add_model_provider_picker(ws, cx)
        } else {
            render_add_connection_form(ws, cx)
        };
    }

    let mut saved_box = v_flex().w_full().gap(px(8.0));
    if ws.settings.saved_connections.is_empty() {
        saved_box = saved_box.child(
            div()
                .w_full()
                .p(px(14.0))
                .rounded(px(8.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_subtle)
                .text_size(px(12.0))
                .text_color(t.text_muted)
                .child("No BYOK connections yet. Click \"+ Add Model / Provider\" to pick a provider or enter a custom API URL & key."),
        );
    } else {
        for conn in &ws.settings.saved_connections {
            let cid_fetch = conn.id.clone();
            let cid_edit = conn.id.clone();
            let cid_remove = conn.id.clone();
            let tpl = connection_templates()
                .iter()
                .find(|x| x.id == conn.template_id)
                .unwrap_or(&connection_templates()[0]);

            let mut model_chips = h_flex().w_full().flex_wrap().gap(px(5.0));
            for m in conn.fetched_models.iter().take(12) {
                model_chips = model_chips.child(
                    div()
                        .px(px(7.0))
                        .py(px(2.0))
                        .rounded(px(4.0))
                        .bg(t.bg_editor)
                        .border_1()
                        .border_color(t.border_hairline)
                        .text_size(px(10.0))
                        .text_color(t.text_secondary)
                        .child(m.clone()),
                );
            }
            if conn.fetched_models.len() > 12 {
                model_chips = model_chips.child(
                    div()
                        .px(px(7.0))
                        .py(px(2.0))
                        .text_size(px(10.0))
                        .text_color(t.text_muted)
                        .child(format!("+{} more", conn.fetched_models.len() - 12)),
                );
            }

            let mut card = v_flex()
                .w_full()
                .p(px(12.0))
                .gap(px(8.0))
                .rounded(px(8.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_subtle)
                .child(
                    h_flex()
                        .w_full()
                        .gap(px(10.0))
                        .items_center()
                        .child(render_template_logo(tpl, 24.0))
                        .child(
                            v_flex()
                                .flex_1()
                                .gap(px(2.0))
                                .child(
                                    h_flex()
                                        .gap(px(8.0))
                                        .items_center()
                                        .child(
                                            div()
                                                .text_size(px(12.5))
                                                .text_color(t.text_primary)
                                                .child(conn.name.clone()),
                                        )
                                        .child(
                                            div()
                                                .px(px(6.0))
                                                .py(px(1.0))
                                                .rounded(px(4.0))
                                                .bg(t.bg_elevated)
                                                .text_size(px(10.0))
                                                .text_color(t.text_muted)
                                                .child(conn.api_format.clone()),
                                        )
                                        .child(
                                            div()
                                                .px(px(6.0))
                                                .py(px(1.0))
                                                .rounded(px(4.0))
                                                .bg(rgba(0x10b98122))
                                                .text_size(px(10.0))
                                                .text_color(rgba(0x34d399ff))
                                                .child(format!("{} models", conn.fetched_models.len())),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(t.text_muted)
                                        .child(format!("{} · key ••••{}", conn.base_url, conn.key_last4)),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap(px(6.0))
                                .when(!conn.setup_guide_url.trim().is_empty(), |row| {
                                    let guide_url = conn.setup_guide_url.clone();
                                    row.child(
                                        div()
                                            .px(px(8.0))
                                            .py(px(4.0))
                                            .rounded(px(5.0))
                                            .bg(t.bg_elevated)
                                            .border_1()
                                            .border_color(t.border_hairline)
                                            .cursor_pointer()
                                            .hover(|s| s.border_color(palette.primary))
                                            .text_size(px(11.0))
                                            .text_color(t.text_secondary)
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _ev, _win, _cx| {
                                                    this.open_external_url(&guide_url);
                                                }),
                                            )
                                            .child(i18n::tr("Guide ↗")),
                                    )
                                })
                                .child(
                                    div()
                                        .px(px(8.0))
                                        .py(px(4.0))
                                        .rounded(px(5.0))
                                        .bg(t.bg_elevated)
                                        .border_1()
                                        .border_color(t.border_subtle)
                                        .cursor_pointer()
                                        .hover(|s| s.border_color(palette.primary))
                                        .text_size(px(11.0))
                                        .text_color(t.text_primary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, _win, cx| {
                                                this.fetch_saved_connection_models(
                                                    cid_fetch.clone(),
                                                    cx,
                                                );
                                            }),
                                        )
                                        .child(i18n::tr("Fetch Models")),
                                )
                                .child(
                                    div()
                                        .px(px(8.0))
                                        .py(px(4.0))
                                        .rounded(px(5.0))
                                        .bg(t.bg_elevated)
                                        .cursor_pointer()
                                        .hover(|s| s.text_color(t.text_primary))
                                        .text_size(px(11.0))
                                        .text_color(t.text_secondary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, _win, cx| {
                                                this.edit_saved_connection(&cid_edit);
                                                cx.notify();
                                            }),
                                        )
                                        .child(i18n::tr("Edit")),
                                )
                                .child(
                                    div()
                                        .px(px(8.0))
                                        .py(px(4.0))
                                        .rounded(px(5.0))
                                        .bg(t.bg_elevated)
                                        .cursor_pointer()
                                        .hover(|s| s.text_color(t.accent_danger))
                                        .text_size(px(11.0))
                                        .text_color(t.text_secondary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, _win, cx| {
                                                this.remove_saved_connection(&cid_remove);
                                                cx.notify();
                                            }),
                                        )
                                        .child(i18n::tr("Remove")),
                                ),
                        ),
                );
            if !conn.fetched_models.is_empty() {
                card = card.child(model_chips);
            }
            saved_box = saved_box.child(card);
        }
    }

    let claude_conn_lbl = if ws.settings.claude_connection_id.is_empty() {
        "Own login".to_string()
    } else {
        ws.settings
            .saved_connections
            .iter()
            .find(|c| c.id == ws.settings.claude_connection_id)
            .map(|c| c.name.clone())
            .unwrap_or_else(|| "Own login".to_string())
    };
    let opencode_conn_lbl = if ws.settings.opencode_connection_id.is_empty() {
        "Own login".to_string()
    } else {
        ws.settings
            .saved_connections
            .iter()
            .find(|c| c.id == ws.settings.opencode_connection_id)
            .map(|c| c.name.clone())
            .unwrap_or_else(|| "Own login".to_string())
    };

    let mut root = v_flex()
        .w_full()
        .min_w_0()
        .gap(px(12.0))
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .child(div().text_size(px(16.0)).text_color(t.text_primary).child(i18n::tr("Connections & BYOK Models")))
                .child(
                    div()
                        .h(px(30.0))
                        .px(px(12.0))
                        .rounded(px(6.0))
                        .bg(palette.subtle_bg)
                        .border_1()
                        .border_color(palette.primary)
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .flex()
                        .items_center()
                        .text_size(px(12.0))
                        .text_color(t.text_primary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.open_add_connection_modal();
                                cx.notify();
                            }),
                        )
                        .child(i18n::tr("+ Add Model / Provider")),
                ),
        )
        .child(
            div()
                .text_size(px(11.5))
                .text_color(t.text_muted)
                .child("Bring your own API key & custom endpoint (OpenAI, Anthropic, Gemini, DeepSeek, Z.ai, OpenRouter, Ollama, or custom). Fetch models directly from your provider."),
        );

    if !ws.conn_fetch_status.is_empty() {
        root = root.child(
            div()
                .w_full()
                .px(px(12.0))
                .py(px(7.0))
                .rounded(px(6.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_subtle)
                .text_size(px(11.5))
                .text_color(if ws.conn_fetch_status.starts_with("Detected") {
                    rgba(0x34d399ff)
                } else if ws.conn_fetch_status.contains("failed") {
                    t.accent_danger
                } else {
                    t.text_secondary
                })
                .child(ws.conn_fetch_status.clone()),
        );
    }

    let _ = (claude_conn_lbl, opencode_conn_lbl);

    let active_cli_agents: Vec<_> = ws
        .synced_providers
        .iter()
        .filter(|p| {
            p.installed
                && !matches!(
                    p.kind,
                    AgentProviderKind::NativeOllamaLocal
                        | AgentProviderKind::NativeAnthropic
                        | AgentProviderKind::NativeOpenAi
                        | AgentProviderKind::NativeDeepSeek
                        | AgentProviderKind::NativeCustomOpenAiCompatible { .. }
                )
                && !ws
                    .settings
                    .disabled_agents
                    .iter()
                    .any(|d| d.eq_ignore_ascii_case(agent_key_for_provider(&p.kind)))
        })
        .cloned()
        .collect();

    let mut per_agent_sec = v_flex()
        .pt(px(8.0))
        .gap(px(8.0))
        .child(
            div()
                .text_size(px(13.0))
                .text_color(t.text_primary)
                .child(i18n::tr("Connection per agent")),
        )
        .child(
            div()
                .text_size(px(11.0))
                .text_color(t.text_muted)
                .child(i18n::tr("Sign in to OAuth agents (Antigravity, Claude Code, Codex) or bind a saved BYOK API connection per agent.")),
        );

    for agent_entry in active_cli_agents {
        let akey = agent_key_for_provider(&agent_entry.kind).to_string();
        let aname = agent_entry.display_name.clone();
        let active_id = match agent_entry.kind {
            AgentProviderKind::ClaudeCodeCli => ws.settings.claude_connection_id.clone(),
            AgentProviderKind::OpenCodeCli => ws.settings.opencode_connection_id.clone(),
            _ => ws.settings.agent_connections.get(&akey).cloned().unwrap_or_default(),
        };
        let oauth_spec = acp_client::sync::cli_oauth_login_spec(&agent_entry.kind);

        let mut pill_row = h_flex().w_full().gap(px(6.0)).flex_wrap().items_center();
        let own_act = active_id.is_empty();
        let akey_own = akey.clone();
        let aname_own = aname.clone();
        pill_row = pill_row.child(
            div()
                .h(px(28.0))
                .px(px(10.0))
                .rounded(px(5.0))
                .bg(if own_act { rgba(0x11241dff) } else { t.bg_elevated })
                .border_1()
                .border_color(if own_act { t.accent_emerald } else { t.border_subtle })
                .cursor_pointer()
                .hover(|s| s.border_color(palette.primary))
                .flex()
                .items_center()
                .text_size(px(11.0))
                .text_color(if own_act { t.accent_emerald } else { t.text_primary })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        if akey_own == "claude" {
                            this.settings.claude_connection_id.clear();
                        } else if akey_own == "opencode" {
                            this.settings.opencode_connection_id.clear();
                        }
                        this.settings.agent_connections.remove(&akey_own);
                        this.settings_status_toast = format!("{aname_own} switched to Own login");
                        let _ = this.settings.save_to(&paths::settings_file());
                        cx.notify();
                    }),
                )
                .child(if own_act {
                    format!("✓ {}", i18n::tr("Own login"))
                } else {
                    i18n::tr("Own login")
                }),
        );

        if let Some((login_lbl, login_cmd)) = oauth_spec {
            let cmd_s = login_cmd.to_string();
            let aname_l = aname.clone();
            pill_row = pill_row.child(
                div()
                    .h(px(28.0))
                    .px(px(10.0))
                    .rounded(px(5.0))
                    .bg(palette.subtle_bg)
                    .border_1()
                    .border_color(palette.primary)
                    .cursor_pointer()
                    .hover(|s| s.bg(t.bg_elevated))
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .text_size(px(11.0))
                    .text_color(t.text_primary)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            this.settings_open = false;
                            this.settings_status_toast = match this.launch_cli_in_terminal(&cmd_s) {
                                Ok(()) => format!("Opened `{cmd_s}` for {aname_l} in interactive terminal"),
                                Err(error) => format!("Could not open {aname_l} login: {error}"),
                            };
                            cx.notify();
                        }),
                    )
                    .child(svg().path("fluxicon/square-terminal.svg").size(px(11.5)).text_color(palette.primary))
                    .child(i18n::tr(login_lbl)),
            );
        }

        let _ = active_id;
        let _ = akey;
        let _ = aname;

        per_agent_sec = per_agent_sec.child(
            v_flex()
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
                        .child(
                            h_flex()
                                .gap(px(8.0))
                                .items_center()
                                .child(render_colored_agent_logo(&agent_entry.kind, 22.0))
                                .child(div().text_size(px(12.5)).text_color(t.text_primary).child(aname))
                                .child(
                                    div()
                                        .px(px(6.0))
                                        .py(px(1.5))
                                        .rounded(px(4.0))
                                        .bg(t.bg_editor)
                                        .text_size(px(9.5))
                                        .text_color(t.text_muted)
                                        .child(format!("CLI: {akey}")),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(10.0))
                                .text_color(t.accent_emerald)
                                .child(if own_act { i18n::tr("Active · Own login") } else { i18n::tr("Active · Custom API") }),
                        ),
                )
                .child(pill_row),
        );
    }

    root.child(saved_box).child(per_agent_sec)
}

/// Step 0: Exact 1:1 `Add Model` 2-column Provider Picker with official colored logos!
fn render_add_model_provider_picker(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let all = connection_templates();
    let custom_tpl = &all[0];
    let providers = &all[1..];

    let mut grid = v_flex().w_full().gap(px(8.0));
    for pair in providers.chunks(2) {
        let mut row = h_flex().w_full().gap(px(10.0));
        for tpl in pair {
            let tid = tpl.id;
            row = row.child(
                h_flex()
                    .flex_1()
                    .h(px(46.0))
                    .px(px(14.0))
                    .gap(px(12.0))
                    .rounded(px(8.0))
                    .bg(t.bg_editor)
                    .border_1()
                    .border_color(t.border_subtle)
                    .cursor_pointer()
                    .hover(|s| s.bg(t.bg_elevated).border_color(palette.primary))
                    .items_center()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            this.select_connection_provider(tid);
                            cx.notify();
                        }),
                    )
                    .child(render_template_logo(tpl, 22.0))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(13.0))
                            .text_color(t.text_primary)
                            .child(tpl.label),
                    )
                    .child(
                        div()
                            .text_size(px(14.0))
                            .text_color(t.text_muted)
                            .child("›"),
                    ),
            );
        }
        if pair.len() == 1 {
            row = row.child(div().flex_1());
        }
        grid = grid.child(row);
    }

    v_flex()
        .w_full()
        .min_w_0()
        .p(px(20.0))
        .gap(px(14.0))
        .rounded(px(12.0))
        .bg(t.bg_panel)
        .border_1()
        .border_color(t.border_subtle)
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_start()
                .child(
                    v_flex()
                        .gap(px(3.0))
                        .child(
                            div()
                                .text_size(px(16.0))
                                .text_color(t.text_primary)
                                .child(i18n::tr("Add Model")),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(t.text_muted)
                                .child(i18n::tr("Pick a provider. The endpoint is filled in for you.")),
                        ),
                )
                .child(
                    div()
                        .size(px(26.0))
                        .rounded(px(6.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .flex()
                        .justify_center()
                        .items_center()
                        .text_size(px(15.0))
                        .text_color(t.text_muted)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.conn_modal_open = false;
                                this.input_target = InputTarget::None;
                                cx.notify();
                            }),
                        )
                        .child("×"),
                ),
        )
        .child(
            // Full-width top Custom Model card
            h_flex()
                .w_full()
                .h(px(46.0))
                .px(px(14.0))
                .gap(px(12.0))
                .rounded(px(8.0))
                .bg(t.bg_editor)
                .border_1()
                .border_color(t.border_subtle)
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_elevated).border_color(palette.primary))
                .items_center()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.select_connection_provider("custom");
                        cx.notify();
                    }),
                )
                .child(render_template_logo(custom_tpl, 20.0))
                .child(
                    div()
                        .flex_1()
                        .text_size(px(13.0))
                        .text_color(t.text_primary)
                        .child(i18n::tr("Custom Model")),
                )
                .child(
                    div()
                        .text_size(px(14.0))
                        .text_color(t.text_muted)
                        .child("›"),
                ),
        )
        .child(grid)
}

/// Step 1: Exact 1:1 BYOK Provider Config Form (`Provider Name`, `API Format *`, `Custom Request URL *`,
/// `Full URL` toggle, `API key *` with `Show`/`Paste`/`Delete`, + live `Fetch Models` & detected model chips!).
fn render_add_connection_form(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let templates = connection_templates();
    let active_tpl = templates
        .iter()
        .find(|x| x.id == ws.conn_draft_template)
        .unwrap_or(&templates[0]);

    let name_focused = ws.input_target == InputTarget::ConnName;
    let url_focused = ws.input_target == InputTarget::ConnBaseUrl;
    let key_focused = ws.input_target == InputTarget::ConnApiKey;

    let slug_preview: String = {
        let s: String = ws
            .conn_draft_name
            .trim()
            .to_ascii_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let trimmed = s.trim_matches('-').to_string();
        if trimmed.is_empty() {
            active_tpl.slug.to_string()
        } else {
            trimmed
        }
    };

    let format_options = [
        "OpenAI Chat Completions",
        "OpenAI Responses API",
        "Anthropic Messages",
        "Google Gemini",
    ];

    let url_hint = if ws.conn_draft_full_url {
        "Full URL mode enabled. Nakroth sends requests directly to this exact endpoint URL."
    } else if ws.conn_draft_format.contains("Anthropic") {
        "Enter the Anthropic-compatible API endpoint. Do not end with a slash. /v1/messages will be appended."
    } else if ws.conn_draft_format.contains("Gemini") {
        "Enter the Google Gemini API endpoint. Do not end with a slash. /models/<id>:generateContent will be appended."
    } else if ws.conn_draft_format.contains("Responses") {
        "Enter the OpenAI Responses API endpoint. Do not end with a slash. /responses will be appended."
    } else {
        "Enter the OpenAI-compatible API endpoint. Do not end with a slash. /chat/completions will be appended to the URL you provide."
    };

    let key_display = if ws.conn_draft_key.is_empty() {
        if key_focused {
            "│".to_string()
        } else if ws.conn_editing_id.is_some() {
            "(saved — type to replace)".to_string()
        } else {
            "sk-... (type or paste API key)".to_string()
        }
    } else if ws.conn_draft_key_visible {
        if key_focused {
            format!("{}│", ws.conn_draft_key)
        } else {
            ws.conn_draft_key.clone()
        }
    } else {
        let len = ws.conn_draft_key.chars().count();
        let last4: String = ws
            .conn_draft_key
            .chars()
            .rev()
            .take(4)
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        let dots = "•".repeat(len.saturating_sub(4).clamp(6, 20));
        if key_focused {
            format!("{dots}{last4}│")
        } else {
            format!("{dots}{last4}")
        }
    };

    let mut format_dropdown = v_flex().w_full();
    if ws.conn_draft_format_open {
        let mut menu = v_flex()
            .w_full()
            .mt(px(4.0))
            .p(px(4.0))
            .gap(px(2.0))
            .rounded(px(6.0))
            .bg(t.bg_editor)
            .border_1()
            .border_color(t.border_subtle);
        for opt in format_options {
            let selected = ws.conn_draft_format == opt;
            menu = menu.child(
                div()
                    .h(px(30.0))
                    .w_full()
                    .px(px(10.0))
                    .rounded(px(4.0))
                    .bg(if selected { t.bg_elevated } else { Rgba { a: 0.0, ..t.bg_editor } })
                    .cursor_pointer()
                    .hover(|s| s.bg(t.bg_elevated))
                    .flex()
                    .items_center()
                    .text_size(px(12.0))
                    .text_color(if selected { t.text_primary } else { t.text_secondary })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            this.conn_draft_format = opt.to_string();
                            this.conn_draft_format_open = false;
                            cx.notify();
                        }),
                    )
                    .child(opt),
            );
        }
        format_dropdown = format_dropdown.child(menu);
    }

    let mut fetched_box = v_flex().w_full().min_w_0().gap(px(8.0));
    if !ws.conn_fetch_status.is_empty() {
        fetched_box = fetched_box.child(
            div()
                .text_size(px(11.5))
                .text_color(if ws.conn_fetch_status.starts_with("Detected") {
                    rgba(0x34d399ff)
                } else if ws.conn_fetch_status.starts_with("Fetch failed") {
                    t.accent_danger
                } else {
                    t.text_secondary
                })
                .child(ws.conn_fetch_status.clone()),
        );
    }
    if !ws.conn_draft_fetched_models.is_empty() {
        let mut chips = h_flex().w_full().min_w_0().flex_wrap().gap(px(5.0));
        for m in &ws.conn_draft_fetched_models {
            chips = chips.child(
                div()
                    .px(px(7.0))
                    .py(px(3.0))
                    .rounded(px(4.0))
                    .bg(t.bg_elevated)
                    .border_1()
                    .border_color(t.border_hairline)
                    .text_size(px(10.5))
                    .text_color(t.text_secondary)
                    .child(m.clone()),
            );
        }
        fetched_box = fetched_box.child(
            v_flex()
                .id("byok-fetched-models-scroll")
                .w_full()
                .h(px(156.0))
                .min_h_0()
                .overflow_y_scroll()
                .p(px(8.0))
                .rounded(px(6.0))
                .bg(t.bg_void)
                .border_1()
                .border_color(t.border_hairline)
                .on_scroll_wheel(cx.listener(|_this, _ev, _win, cx| cx.stop_propagation()))
                .child(chips),
        );
    }

    v_flex()
        .w_full()
        .min_w_0()
        .min_w_0()
        .p(px(20.0))
        .gap(px(14.0))
        .rounded(px(12.0))
        .bg(t.bg_panel)
        .border_1()
        .border_color(t.border_subtle)
        .overflow_hidden()
        .child(
            // Header with Back to Providers + Official Provider Logo
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .child(
                    h_flex()
                        .gap(px(10.0))
                        .items_center()
                        .child(
                            div()
                                .h(px(28.0))
                                .px(px(9.0))
                                .rounded(px(6.0))
                                .bg(t.bg_editor)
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
                                        this.conn_modal_step = 0;
                                        this.conn_draft_format_open = false;
                                        this.input_target = InputTarget::None;
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("← Providers")),
                        )
                        .child(render_template_logo(active_tpl, 22.0))
                        .child(
                            div()
                                .text_size(px(15.0))
                                .text_color(t.text_primary)
                                .child(active_tpl.label),
                        ),
                )
                .child(
                    div()
                        .size(px(26.0))
                        .rounded(px(6.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .flex()
                        .justify_center()
                        .items_center()
                        .text_size(px(15.0))
                        .text_color(t.text_muted)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.conn_modal_open = false;
                                this.input_target = InputTarget::None;
                                cx.notify();
                            }),
                        )
                        .child("×"),
                ),
        )
        .child(
            // Provider Name
            v_flex()
                .w_full()
                .gap(px(6.0))
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(t.text_primary)
                                .child(i18n::tr("Provider Name")),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .child(i18n::tr("use an existing name to reuse its key and URL")),
                        ),
                )
                .child(
                    h_flex()
                        .h(px(38.0))
                        .w_full()
                        .px(px(12.0))
                        .rounded(px(7.0))
                        .bg(t.bg_editor)
                        .border_1()
                        .border_color(if name_focused { palette.primary } else { t.border_subtle })
                        .items_center()
                        .cursor_text()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.input_target = InputTarget::ConnName;
                                cx.notify();
                            }),
                        )
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(if ws.conn_draft_name.is_empty() {
                                    t.text_muted
                                } else {
                                    t.text_primary
                                })
                                .child(if ws.conn_draft_name.is_empty() {
                                    if name_focused {
                                        "│".to_string()
                                    } else {
                                        "e.g. gemini".to_string()
                                    }
                                } else if name_focused {
                                    format!("{}│", ws.conn_draft_name)
                                } else {
                                    ws.conn_draft_name.clone()
                                }),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child(format!("Saved as {slug_preview}")),
                ),
        )
        .child(
            // API Format *
            v_flex()
                .w_full()
                .gap(px(6.0))
                .child(
                    h_flex()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(t.text_primary)
                                .child(i18n::tr("API Format")),
                        )
                        .child(div().text_size(px(12.5)).text_color(t.accent_danger).child("*")),
                )
                .child(
                    h_flex()
                        .h(px(38.0))
                        .w_full()
                        .px(px(12.0))
                        .rounded(px(7.0))
                        .bg(t.bg_editor)
                        .border_1()
                        .border_color(if ws.conn_draft_format_open {
                            palette.primary
                        } else {
                            t.border_subtle
                        })
                        .justify_between()
                        .items_center()
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.conn_draft_format_open = !this.conn_draft_format_open;
                                cx.notify();
                            }),
                        )
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(t.text_primary)
                                .child(ws.conn_draft_format.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(t.text_muted)
                                .child("⌄"),
                        ),
                )
                .child(format_dropdown),
        )
        .child(
            // Custom Request URL * + Full URL toggle
            v_flex()
                .w_full()
                .gap(px(6.0))
                .child(
                    h_flex()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(t.text_primary)
                                .child(i18n::tr("Custom Request URL")),
                        )
                        .child(div().text_size(px(12.5)).text_color(t.accent_danger).child("*")),
                )
                .child(
                    h_flex()
                        .h(px(38.0))
                        .w_full()
                        .px(px(12.0))
                        .rounded(px(7.0))
                        .bg(t.bg_editor)
                        .border_1()
                        .border_color(if url_focused { palette.primary } else { t.border_subtle })
                        .items_center()
                        .cursor_text()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.input_target = InputTarget::ConnBaseUrl;
                                cx.notify();
                            }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(px(12.5))
                                .text_color(if ws.conn_draft_url.is_empty() {
                                    t.text_muted
                                } else {
                                    t.text_primary
                                })
                                .child(if ws.conn_draft_url.is_empty() {
                                    if url_focused {
                                        "│".to_string()
                                    } else {
                                        "https://api.openai.com/v1".to_string()
                                    }
                                } else if url_focused {
                                    format!("{}│", ws.conn_draft_url)
                                } else {
                                    ws.conn_draft_url.clone()
                                }),
                        ),
                )
                .child(
                    h_flex()
                        .pt(px(2.0))
                        .gap(px(8.0))
                        .items_center()
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.conn_draft_full_url = !this.conn_draft_full_url;
                                cx.notify();
                            }),
                        )
                        .child(render_pill_toggle(ws.conn_draft_full_url, t.bg_elevated))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(t.text_secondary)
                                .child(i18n::tr("Full URL")),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child(url_hint),
                ),
        )
        .child(
            // API key * (editable input + Show/Hide + Paste + Delete)
            v_flex()
                .w_full()
                .gap(px(6.0))
                .child(
                    h_flex()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(t.text_primary)
                                .child(i18n::tr("API key")),
                        )
                        .child(div().text_size(px(12.5)).text_color(t.accent_danger).child("*")),
                )
                .child(
                    h_flex()
                        .w_full()
                        .gap(px(8.0))
                        .items_center()
                        .child(
                            h_flex()
                                .flex_1()
                                .h(px(38.0))
                                .px(px(12.0))
                                .rounded(px(7.0))
                                .bg(t.bg_editor)
                                .border_1()
                                .border_color(if key_focused {
                                    palette.primary
                                } else {
                                    t.border_subtle
                                })
                                .items_center()
                                .overflow_hidden()
                                .cursor_text()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.input_target = InputTarget::ConnApiKey;
                                        cx.notify();
                                    }),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_size(px(12.5))
                                        .text_color(if ws.conn_draft_key.is_empty() {
                                            t.text_muted
                                        } else {
                                            t.text_primary
                                        })
                                        .child(key_display),
                                ),
                        )
                        .child(
                            div()
                                .h(px(36.0))
                                .px(px(11.0))
                                .rounded(px(6.0))
                                .bg(t.bg_editor)
                                .border_1()
                                .border_color(t.border_subtle)
                                .cursor_pointer()
                                .hover(|s| s.border_color(palette.primary))
                                .flex()
                                .items_center()
                                .text_size(px(12.0))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.conn_draft_key_visible = !this.conn_draft_key_visible;
                                        cx.notify();
                                    }),
                                )
                                .child(if ws.conn_draft_key_visible { "Hide" } else { "Show" }),
                        )
                        .child(
                            div()
                                .h(px(36.0))
                                .px(px(11.0))
                                .rounded(px(6.0))
                                .bg(t.bg_editor)
                                .border_1()
                                .border_color(t.border_subtle)
                                .cursor_pointer()
                                .hover(|s| s.border_color(palette.primary))
                                .flex()
                                .items_center()
                                .text_size(px(12.0))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        if let Some(txt) =
                                            cx.read_from_clipboard().and_then(|i| i.text())
                                        {
                                            let cleaned = txt.trim().to_string();
                                            if !cleaned.is_empty() {
                                                this.conn_draft_key = cleaned;
                                            }
                                        }
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("Paste")),
                        )
                        .child(
                            div()
                                .h(px(36.0))
                                .px(px(11.0))
                                .rounded(px(6.0))
                                .bg(t.bg_editor)
                                .border_1()
                                .border_color(t.border_subtle)
                                .cursor_pointer()
                                .hover(|s| s.border_color(t.accent_danger).text_color(t.accent_danger))
                                .flex()
                                .items_center()
                                .text_size(px(12.0))
                                .text_color(t.text_secondary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.conn_draft_key.clear();
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("Delete")),
                        ),
                ),
        )
        .child(
            // Fetch Models live discovery section (bounded & scrollable, never overflows card)
            v_flex()
                .w_full()
                .min_w_0()
                .p(px(12.0))
                .gap(px(8.0))
                .rounded(px(8.0))
                .bg(t.bg_editor)
                .border_1()
                .border_color(t.border_subtle)
                .overflow_hidden()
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
                                        .child(i18n::tr("Available Models")),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(t.text_muted)
                                        .child(i18n::tr("Auto-detect all models exposed by this API endpoint.")),
                                ),
                        )
                        .child(
                            div()
                                .h(px(30.0))
                                .px(px(12.0))
                                .rounded(px(6.0))
                                .bg(palette.subtle_bg)
                                .border_1()
                                .border_color(palette.primary)
                                .cursor_pointer()
                                .hover(|s| s.bg(t.bg_elevated))
                                .flex()
                                .items_center()
                                .text_size(px(11.5))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.fetch_draft_connection_models(cx);
                                    }),
                                )
                                .child(if ws.conn_fetch_in_flight {
                                    "Fetching…"
                                } else {
                                    "Fetch Models"
                                }),
                        ),
                )
                .child(fetched_box),
        )
        .child(if !active_tpl.guide_url.is_empty() {
            div()
                .text_size(px(10.5))
                .text_color(t.text_muted)
                .child(format!("Provider docs: {}", active_tpl.guide_url))
        } else {
            div()
        })
        .child(
            h_flex()
                .w_full()
                .pt(px(4.0))
                .justify_end()
                .gap(px(8.0))
                .child(
                    div()
                        .h(px(34.0))
                        .px(px(14.0))
                        .rounded(px(6.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(t.border_subtle)
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .text_size(px(12.0))
                        .text_color(t.text_secondary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.conn_modal_open = false;
                                this.input_target = InputTarget::None;
                                cx.notify();
                            }),
                        )
                        .child(i18n::tr("Cancel")),
                )
                .child(
                    div()
                        .h(px(34.0))
                        .px(px(18.0))
                        .rounded(px(6.0))
                        .bg(rgba(0x10b98126))
                        .border_1()
                        .border_color(rgba(0x10b981ff))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgba(0x10b98144)))
                        .flex()
                        .items_center()
                        .text_size(px(12.0))
                        .text_color(rgba(0x34d399ff))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.save_draft_connection();
                                cx.notify();
                            }),
                        )
                        .child(i18n::tr("Save")),
                ),
        )
}

/// 3. Exact Screenshot 4: `Settings -> Connectors`
pub fn render_settings_connectors_v2(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let total_mcp = ws.discovered_mcp_servers.len();
    let enabled_mcp = ws
        .discovered_mcp_servers
        .iter()
        .filter(|s| !ws.settings.disabled_mcp_servers.iter().any(|d| d == &s.name))
        .count();

    let mut mcp_sources: Vec<String> = ws
        .discovered_mcp_servers
        .iter()
        .map(|s| s.source.clone())
        .collect();
    mcp_sources.sort();
    mcp_sources.dedup();

    let cur_mcp_filter = ws.v114.mcp_source_filter.clone();
    let mcp_pill = |key: String, label: String, cx: &mut Context<NakrothRootWindow>| {
        let active = cur_mcp_filter == key;
        let k_click = key.clone();
        div()
            .px(px(9.0))
            .py(px(3.5))
            .rounded(px(5.0))
            .bg(if active {
                rgba(0x10b98128)
            } else {
                Rgba { a: 0.0, ..t.bg_editor }
            })
            .cursor_pointer()
            .text_size(px(11.0))
            .text_color(if active {
                rgba(0x34d399ff)
            } else {
                t.text_muted
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    this.v114.mcp_source_filter = k_click.clone();
                    cx.notify();
                }),
            )
            .child(label)
    };

    let filtered_mcp: Vec<&DiscoveredMcpServer> = ws
        .discovered_mcp_servers
        .iter()
        .filter(|s| match cur_mcp_filter.as_str() {
            "All" | "" => true,
            "Enabled" => !ws.settings.disabled_mcp_servers.iter().any(|d| d == &s.name),
            src => s.source.eq_ignore_ascii_case(src),
        })
        .collect();

    let mut mcp_filter_row = h_flex()
        .gap(px(6.0))
        .flex_wrap()
        .items_center()
        .child(mcp_pill("All".into(), i18n::tr("All"), cx));
    for src in &mcp_sources {
        mcp_filter_row = mcp_filter_row.child(mcp_pill(src.clone(), format!("found in {src}"), cx));
    }
    mcp_filter_row = mcp_filter_row.child(mcp_pill("Enabled".into(), i18n::tr("Enabled only"), cx));

    let mut mcp_list = v_flex().w_full().gap(px(8.0));
    if filtered_mcp.is_empty() {
        mcp_list = mcp_list.child(
            div()
                .w_full()
                .p(px(12.0))
                .rounded(px(8.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_hairline)
                .text_size(px(11.5))
                .text_color(t.text_muted)
                .child(i18n::tr("No MCP servers matching this filter.")),
        );
    } else {
        for srv in filtered_mcp.into_iter().take(60) {
            let enabled = !ws.settings.disabled_mcp_servers.iter().any(|d| d == &srv.name);
            let name_c = srv.name.clone();
            mcp_list = mcp_list.child(
                h_flex()
                    .w_full()
                    .p(px(14.0))
                    .gap(px(12.0))
                    .rounded(px(8.0))
                    .bg(t.bg_panel)
                    .border_1()
                    .border_color(t.border_subtle)
                    .justify_between()
                    .items_center()
                    .child(
                        v_flex()
                            .flex_1()
                            .overflow_hidden()
                            .gap(px(2.0))
                            .child(div().text_size(px(12.5)).text_color(t.text_primary).child(srv.name.clone()))
                            .child(
                                div()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_size(px(11.0))
                                    .text_color(t.text_muted)
                                    .child(format!("found in {} · {}", srv.source, srv.transport_summary)),
                            ),
                    )
                    .child(
                        div()
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    this.toggle_mcp_server_enabled(&name_c);
                                    cx.notify();
                                }),
                            )
                            .child(render_pill_toggle(enabled, t.bg_editor)),
                    ),
            );
        }
    }

    // Inline "+ Add MCP Server" form (#17)
    let mut add_mcp_box = v_flex();
    if ws.v114.add_mcp_open {
        add_mcp_box = v_flex()
            .w_full()
            .p(px(12.0))
            .gap(px(8.0))
            .rounded(px(8.0))
            .bg(t.bg_panel)
            .border_1()
            .border_color(palette.primary)
            .child(
                h_flex()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .h(px(30.0))
                            .px(px(8.0))
                            .rounded(px(5.0))
                            .bg(t.bg_editor)
                            .border_1()
                            .border_color(if ws.input_target == crate::InputTarget::AddMcpName {
                                palette.primary
                            } else {
                                t.border_subtle
                            })
                            .flex()
                            .items_center()
                            .cursor_text()
                            .text_size(px(11.5))
                            .text_color(if ws.v114.add_mcp_name.is_empty() { t.text_muted } else { t.text_primary })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.input_target = crate::InputTarget::AddMcpName;
                                    cx.notify();
                                }),
                            )
                            .child(if ws.v114.add_mcp_name.is_empty() {
                                "Server name (e.g. github)".to_string()
                            } else {
                                ws.v114.add_mcp_name.clone()
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .h(px(30.0))
                            .px(px(8.0))
                            .rounded(px(5.0))
                            .bg(t.bg_editor)
                            .border_1()
                            .border_color(if ws.input_target == crate::InputTarget::AddMcpCommand {
                                palette.primary
                            } else {
                                t.border_subtle
                            })
                            .flex()
                            .items_center()
                            .cursor_text()
                            .text_size(px(11.5))
                            .text_color(if ws.v114.add_mcp_command.is_empty() { t.text_muted } else { t.text_primary })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.input_target = crate::InputTarget::AddMcpCommand;
                                    cx.notify();
                                }),
                            )
                            .child(if ws.v114.add_mcp_command.is_empty() {
                                "Command or HTTP URL (e.g. npx)".to_string()
                            } else {
                                ws.v114.add_mcp_command.clone()
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .h(px(30.0))
                            .px(px(8.0))
                            .rounded(px(5.0))
                            .bg(t.bg_editor)
                            .border_1()
                            .border_color(if ws.input_target == crate::InputTarget::AddMcpArgs {
                                palette.primary
                            } else {
                                t.border_subtle
                            })
                            .flex()
                            .items_center()
                            .cursor_text()
                            .text_size(px(11.5))
                            .text_color(if ws.v114.add_mcp_args.is_empty() { t.text_muted } else { t.text_primary })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.input_target = crate::InputTarget::AddMcpArgs;
                                    cx.notify();
                                }),
                            )
                            .child(if ws.v114.add_mcp_args.is_empty() {
                                "Args (space-separated, optional)".to_string()
                            } else {
                                ws.v114.add_mcp_args.clone()
                            }),
                    ),
            )
            .child(
                h_flex()
                    .gap(px(8.0))
                    .child(
                        div()
                            .px(px(11.0))
                            .py(px(5.0))
                            .rounded(px(5.0))
                            .bg(palette.primary)
                            .cursor_pointer()
                            .text_size(px(11.5))
                            .text_color(rgba(0xffffffff))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    let args: Vec<String> = this
                                        .v114
                                        .add_mcp_args
                                        .split_whitespace()
                                        .map(String::from)
                                        .collect();
                                    match acp_client::sync::add_workspace_mcp_server(
                                        &std::path::PathBuf::from(&this.project_path),
                                        &this.v114.add_mcp_name,
                                        &this.v114.add_mcp_command,
                                        &args,
                                    ) {
                                        Ok(p) => {
                                            this.v114.add_mcp_open = false;
                                            this.v114.add_mcp_name.clear();
                                            this.v114.add_mcp_command.clear();
                                            this.v114.add_mcp_args.clear();
                                            this.refresh_agents_mcp_and_skills();
                                            this.settings_status_toast = format!("Saved MCP server to {}", p.display());
                                        }
                                        Err(e) => {
                                            this.settings_status_toast = format!("Add MCP error: {e}");
                                        }
                                    }
                                    cx.notify();
                                }),
                            )
                            .child(i18n::tr("Save to .mcp.json")),
                    )
                    .child(
                        div()
                            .px(px(10.0))
                            .py(px(5.0))
                            .rounded(px(5.0))
                            .bg(t.bg_elevated)
                            .cursor_pointer()
                            .text_size(px(11.5))
                            .text_color(t.text_muted)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.v114.add_mcp_open = false;
                                    cx.notify();
                                }),
                            )
                            .child(i18n::tr("Cancel")),
                    ),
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
                .child(div().text_size(px(16.0)).text_color(t.text_primary).child(i18n::tr("MCP Servers")))
                .child(
                    div()
                        .px(px(9.0))
                        .py(px(4.0))
                        .rounded(px(5.0))
                        .bg(t.bg_panel)
                        .border_1()
                        .border_color(t.border_subtle)
                        .cursor_pointer()
                        .hover(|s| s.border_color(palette.primary))
                        .text_size(px(11.0))
                        .text_color(t.text_secondary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.open_settings_tab(crate::crash::SettingsTab::Skills);
                                cx.notify();
                            }),
                        )
                        .child(i18n::tr("Open Skills Tab →")),
                ),
        )
        .child(
            div()
                .text_size(px(11.5))
                .text_color(t.text_muted)
                .child(i18n::tr("Manage MCP servers detected across Codex, Claude Code, Antigravity, OpenCode, OMP, Cursor, Hermes, and your workspace.")),
        )
        .child(
            // Card 1: Use connectors in Chat
            h_flex()
                .w_full()
                .p(px(14.0))
                .rounded(px(8.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_subtle)
                .justify_between()
                .items_center()
                .child(
                    v_flex()
                        .gap(px(2.0))
                        .child(div().text_size(px(12.5)).text_color(t.text_primary).child(i18n::tr("Use connectors in Chat")))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .child(i18n::tr("Use enabled MCP servers and tools inside Chat conversations")),
                        ),
                )
                .child(
                    div()
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.settings.chat_connectors_enabled =
                                    !this.settings.chat_connectors_enabled;
                                let _ = this.settings.save_to(&paths::settings_file());
                                cx.notify();
                            }),
                        )
                        .child(render_pill_toggle(ws.settings.chat_connectors_enabled, t.bg_editor)),
                ),
        )
        .child(
            // Card 2: Use connectors in editor threads
            h_flex()
                .w_full()
                .p(px(14.0))
                .rounded(px(8.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_subtle)
                .justify_between()
                .items_center()
                .child(
                    v_flex()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(t.text_primary)
                                .child(i18n::tr("Use connectors in editor threads")),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .child(i18n::tr("Off makes the first reply faster")),
                        ),
                )
                .child(
                    div()
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.settings.editor_connectors_enabled =
                                    !this.settings.editor_connectors_enabled;
                                let _ = this.settings.save_to(&paths::settings_file());
                                cx.notify();
                            }),
                        )
                        .child(render_pill_toggle(ws.settings.editor_connectors_enabled, t.bg_editor)),
                ),
        )
        .child(
            h_flex()
                .w_full()
                .pt(px(6.0))
                .justify_between()
                .items_center()
                .child(div().text_size(px(13.0)).text_color(t.text_primary).child(i18n::tr("MCP servers")))
                .child(
                    h_flex()
                        .gap(px(8.0))
                        .items_center()
                        .child(
                            div()
                                .px(px(10.0))
                                .py(px(4.5))
                                .rounded(px(5.0))
                                .bg(palette.subtle_bg)
                                .border_1()
                                .border_color(palette.primary)
                                .cursor_pointer()
                                .text_size(px(11.0))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.v114.add_mcp_open = !this.v114.add_mcp_open;
                                        if this.v114.add_mcp_open {
                                            this.input_target = crate::InputTarget::AddMcpName;
                                        }
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("+ Add MCP Server")),
                        )
                        .child(
                            div()
                                .cursor_pointer()
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .hover(|s| s.text_color(t.text_primary))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.refresh_agents_mcp_and_skills();
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("Check again")),
                        ),
                ),
        )
        .child(add_mcp_box)
        .child(
            v_flex()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child(format!(
                            "{enabled_mcp} of {total_mcp} enabled · {} source(s)",
                            mcp_sources.len()
                        )),
                )
                .child(mcp_filter_row)
                .child(mcp_list)
                .child(
                    div()
                        .pt(px(2.0))
                        .text_size(px(10.5))
                        .text_color(t.text_muted)
                        .child(i18n::tr("Applies to threads opened from now on")),
                ),
        )
}

/// 3b. Dedicated `Settings -> Skills` (2-Column Extensions-Style Skills Studio:
/// Left = Search, Source Filter Pills & Skill List; Right = SKILL.md Preview, Enable/Disable Toggle, Edit & Use in Chat).
pub fn render_settings_skills_v2(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();

    // Combine project-local skills + globally discovered skills into one unified list
    #[derive(Clone)]
    struct UnifiedSkillRow {
        key: String,
        name: String,
        source_agent: String,
        description: String,
        display_path: String,
        full_path: std::path::PathBuf,
        enabled: bool,
    }

    let is_enabled = |name: &str| -> bool {
        !ws.settings
            .disabled_skills
            .iter()
            .any(|d| d.eq_ignore_ascii_case(name))
    };

    let mut all_rows: Vec<UnifiedSkillRow> = Vec::new();
    // Put discovered_global_skills FIRST so `~/.agents/skills`, `.agents/skills`, Claude, Codex, OpenCode, Cursor, Copilot, Antigravity keep exact source badges
    for sk in &ws.discovered_global_skills {
        let key = sk.full_path.to_string_lossy().to_string();
        if all_rows.iter().any(|r| r.key == key) {
            continue;
        }
        all_rows.push(UnifiedSkillRow {
            key,
            name: sk.name.clone(),
            source_agent: sk.source_agent.clone(),
            description: sk.description.clone(),
            display_path: sk.display_path.clone(),
            full_path: sk.full_path.clone(),
            enabled: is_enabled(&sk.name),
        });
    }
    for sk in &ws.loaded_skills {
        let key = sk.path.to_string_lossy().to_string();
        if all_rows.iter().any(|r| r.key == key || r.name.eq_ignore_ascii_case(&sk.name)) {
            continue;
        }
        all_rows.push(UnifiedSkillRow {
            key,
            name: sk.name.clone(),
            source_agent: "Project".to_string(),
            description: sk.description.clone(),
            display_path: sk.path.to_string_lossy().replace('\\', "/"),
            full_path: sk.path.clone(),
            enabled: is_enabled(&sk.name),
        });
    }
    all_rows.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));

    let total_skills = all_rows.len().max(ws.discovered_global_skills_total);
    let enabled_skills = all_rows.iter().filter(|r| r.enabled).count();
    let disabled_skills_count = all_rows.len().saturating_sub(enabled_skills);

    // Count skills per source agent so users immediately see exact counts (e.g., Agents (38), Claude Code (94))
    let mut source_counts: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for row in &all_rows {
        *source_counts.entry(row.source_agent.clone()).or_insert(0) += 1;
    }

    let cur_sk_src = ws.v114.skills_source_filter.clone();
    let cur_letter = ws.v114.skills_letter_filter.clone();
    let sk_q = ws.v114.skills_search_query.trim().to_ascii_lowercase();
    let catalog_open = ws.v114.skills_catalog_open;

    let make_pill = |label: String, filter_key: String, active: bool, cx: &mut Context<NakrothRootWindow>| {
        div()
            .px(px(8.5))
            .py(px(3.5))
            .rounded(px(5.0))
            .bg(if active { palette.subtle_bg } else { t.bg_editor })
            .border_1()
            .border_color(if active { palette.primary } else { t.border_hairline })
            .cursor_pointer()
            .text_size(px(10.5))
            .text_color(if active { t.text_primary } else { t.text_muted })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    this.v114.skills_source_filter = filter_key.clone();
                    this.v114.skills_page = 0;
                    cx.notify();
                }),
            )
            .child(label)
    };

    let mut filter_row = h_flex()
        .gap(px(5.0))
        .flex_wrap()
        .items_center()
        .child(make_pill(
            format!("{} ({})", i18n::tr("All"), all_rows.len()),
            "All".into(),
            cur_sk_src.is_empty() || cur_sk_src == "All",
            cx,
        ))
        .child(make_pill(
            format!("{} ({})", i18n::tr("Enabled"), enabled_skills),
            "Enabled".into(),
            cur_sk_src == "Enabled",
            cx,
        ))
        .child(make_pill(
            format!("{} ({})", i18n::tr("Disabled"), disabled_skills_count),
            "Disabled".into(),
            cur_sk_src == "Disabled",
            cx,
        ));
    for (ssrc, cnt) in &source_counts {
        let act = cur_sk_src.eq_ignore_ascii_case(ssrc);
        filter_row = filter_row.child(make_pill(
            format!("{ssrc} ({cnt})"),
            ssrc.clone(),
            act,
            cx,
        ));
    }

    // First pass: source + search filter (used to compute available A-Z jump letters)
    let base_filtered: Vec<&UnifiedSkillRow> = all_rows
        .iter()
        .filter(|sk| {
            let src_ok = match cur_sk_src.as_str() {
                "" | "All" => true,
                "Enabled" => sk.enabled,
                "Disabled" => !sk.enabled,
                other => sk.source_agent.eq_ignore_ascii_case(other),
            };
            let q_ok = sk_q.is_empty()
                || sk.name.to_ascii_lowercase().contains(&sk_q)
                || sk.description.to_ascii_lowercase().contains(&sk_q)
                || sk.source_agent.to_ascii_lowercase().contains(&sk_q)
                || sk.display_path.to_ascii_lowercase().contains(&sk_q);
            src_ok && q_ok
        })
        .collect();

    let mut available_letters: Vec<char> = base_filtered
        .iter()
        .filter_map(|sk| sk.name.chars().next())
        .map(|c| {
            let up = c.to_ascii_uppercase();
            if up.is_ascii_alphabetic() { up } else { '#' }
        })
        .collect();
    available_letters.sort_unstable();
    available_letters.dedup();

    let filtered: Vec<&UnifiedSkillRow> = if cur_letter.is_empty() {
        base_filtered
    } else {
        let target_ch = cur_letter.chars().next().unwrap_or('A');
        base_filtered
            .into_iter()
            .filter(|sk| {
                let first = sk
                    .name
                    .chars()
                    .next()
                    .map(|c| {
                        let up = c.to_ascii_uppercase();
                        if up.is_ascii_alphabetic() { up } else { '#' }
                    })
                    .unwrap_or('#');
                first == target_ch
            })
            .collect()
    };

    // Compact A-Z Quick Jump Strip (zero scroll needed!)
    let mut az_strip = h_flex()
        .w_full()
        .gap(px(3.0))
        .flex_wrap()
        .items_center()
        .child(
            div()
                .px(px(5.5))
                .py(px(2.0))
                .rounded(px(4.0))
                .bg(if cur_letter.is_empty() { palette.subtle_bg } else { t.bg_editor })
                .border_1()
                .border_color(if cur_letter.is_empty() { palette.primary } else { t.border_hairline })
                .cursor_pointer()
                .text_size(px(9.5))
                .text_color(if cur_letter.is_empty() { t.text_primary } else { t.text_muted })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.v114.skills_letter_filter.clear();
                        this.v114.skills_page = 0;
                        cx.notify();
                    }),
                )
                .child("A-Z"),
        );
    for ch in &available_letters {
        let ch_s = ch.to_string();
        let active = cur_letter == ch_s;
        let click_s = ch_s.clone();
        az_strip = az_strip.child(
            div()
                .min_w(px(18.0))
                .px(px(4.0))
                .py(px(2.0))
                .rounded(px(4.0))
                .flex()
                .justify_center()
                .bg(if active { palette.subtle_bg } else { Rgba { a: 0.0, ..t.bg_editor } })
                .border_1()
                .border_color(if active { palette.primary } else { Rgba { a: 0.0, ..t.border_hairline } })
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_elevated))
                .text_size(px(9.5))
                .text_color(if active { t.text_primary } else { t.text_muted })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        if this.v114.skills_letter_filter == click_s {
                            this.v114.skills_letter_filter.clear();
                        } else {
                            this.v114.skills_letter_filter = click_s.clone();
                        }
                        this.v114.skills_page = 0;
                        cx.notify();
                    }),
                )
                .child(ch_s),
        );
    }

    // Constant-RAM Pagination (only 24 cards rendered per page, even with 5,000+ skills)
    let page_size: usize = 24;
    let total_pages = (filtered.len() + page_size - 1).max(1) / page_size;
    let cur_page = ws.v114.skills_page.min(total_pages.saturating_sub(1));
    let page_start = cur_page * page_size;
    let page_end = (page_start + page_size).min(filtered.len());
    let page_slice: &[&UnifiedSkillRow] = if page_start < filtered.len() {
        &filtered[page_start..page_end]
    } else {
        &[]
    };

    // Resolve currently selected skill (default to first on current page)
    let selected_row: Option<&UnifiedSkillRow> = filtered
        .iter()
        .copied()
        .find(|r| r.key == ws.v114.selected_skill_key)
        .or_else(|| page_slice.first().copied())
        .or_else(|| filtered.first().copied());

    // Optional inline "+ Create Skill" card with Project (.nakroth/skills) vs Global (~/.agents/skills) scope toggle
    let mut create_skill_card = v_flex().w_full();
    if ws.v114.create_skill_open {
        let name_focused = ws.input_target == crate::InputTarget::CreateSkillName;
        let desc_focused = ws.input_target == crate::InputTarget::CreateSkillDesc;
        let is_global = ws.v114.create_skill_global;
        create_skill_card = create_skill_card.child(
            v_flex()
                .w_full()
                .p(px(14.0))
                .gap(px(8.0))
                .rounded(px(8.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(palette.primary)
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(t.text_primary)
                                .child(if is_global {
                                    i18n::tr("Create Global Skill (~/.agents/skills/<name>/SKILL.md)")
                                } else {
                                    i18n::tr("Create Project Skill (.nakroth/skills/<name>/SKILL.md)")
                                }),
                        )
                        .child(
                            h_flex()
                                .gap(px(4.0))
                                .items_center()
                                .child(
                                    div()
                                        .px(px(8.0))
                                        .py(px(3.0))
                                        .rounded(px(4.0))
                                        .bg(if !is_global { palette.subtle_bg } else { t.bg_editor })
                                        .border_1()
                                        .border_color(if !is_global { palette.primary } else { t.border_hairline })
                                        .cursor_pointer()
                                        .text_size(px(10.5))
                                        .text_color(if !is_global { t.text_primary } else { t.text_muted })
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                this.v114.create_skill_global = false;
                                                cx.notify();
                                            }),
                                        )
                                        .child("Project (.nakroth)"),
                                )
                                .child(
                                    div()
                                        .px(px(8.0))
                                        .py(px(3.0))
                                        .rounded(px(4.0))
                                        .bg(if is_global { palette.subtle_bg } else { t.bg_editor })
                                        .border_1()
                                        .border_color(if is_global { palette.primary } else { t.border_hairline })
                                        .cursor_pointer()
                                        .text_size(px(10.5))
                                        .text_color(if is_global { t.text_primary } else { t.text_muted })
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                this.v114.create_skill_global = true;
                                                cx.notify();
                                            }),
                                        )
                                        .child("Global (~/.agents)"),
                                ),
                        ),
                )
                .child(
                    h_flex()
                        .w_full()
                        .gap(px(8.0))
                        .child(
                            div()
                                .w(px(210.0))
                                .h(px(30.0))
                                .px(px(9.0))
                                .rounded(px(6.0))
                                .bg(t.bg_editor)
                                .border_1()
                                .border_color(if name_focused { palette.primary } else { t.border_subtle })
                                .flex()
                                .items_center()
                                .cursor_text()
                                .text_size(px(11.5))
                                .text_color(if ws.v114.create_skill_name.is_empty() {
                                    t.text_muted
                                } else {
                                    t.text_primary
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.input_target = crate::InputTarget::CreateSkillName;
                                        cx.notify();
                                    }),
                                )
                                .child(if ws.v114.create_skill_name.is_empty() {
                                    i18n::tr("skill-name (e.g. api-audit)")
                                } else {
                                    ws.v114.create_skill_name.clone()
                                }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .h(px(30.0))
                                .px(px(9.0))
                                .rounded(px(6.0))
                                .bg(t.bg_editor)
                                .border_1()
                                .border_color(if desc_focused { palette.primary } else { t.border_subtle })
                                .flex()
                                .items_center()
                                .cursor_text()
                                .text_size(px(11.5))
                                .text_color(if ws.v114.create_skill_desc.is_empty() {
                                    t.text_muted
                                } else {
                                    t.text_primary
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.input_target = crate::InputTarget::CreateSkillDesc;
                                        cx.notify();
                                    }),
                                )
                                .child(if ws.v114.create_skill_desc.is_empty() {
                                    i18n::tr("Short description of when to use this skill...")
                                } else {
                                    ws.v114.create_skill_desc.clone()
                                }),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(8.0))
                        .child(
                            div()
                                .px(px(11.0))
                                .py(px(5.0))
                                .rounded(px(5.0))
                                .bg(palette.primary)
                                .cursor_pointer()
                                .text_size(px(11.5))
                                .text_color(rgba(0x09090bff))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        let root = std::path::PathBuf::from(&this.project_path);
                                        let is_global = this.v114.create_skill_global;
                                        match crate::v114_features::create_skill_with_scope(
                                            &root,
                                            &this.v114.create_skill_name,
                                            &this.v114.create_skill_desc,
                                            is_global,
                                        ) {
                                            Ok(path) => {
                                                this.v114.create_skill_open = false;
                                                this.v114.create_skill_name.clear();
                                                this.v114.create_skill_desc.clear();
                                                this.v114.selected_skill_key =
                                                    path.to_string_lossy().to_string();
                                                this.v114.load_skill_preview(&path);
                                                this.refresh_agents_mcp_and_skills();
                                                this.settings_open = false;
                                                this.open_path_in_editor(path, None);
                                                this.settings_status_toast = if is_global {
                                                    "Created global SKILL.md in ~/.agents/skills and opened in editor".into()
                                                } else {
                                                    "Created project SKILL.md in .nakroth/skills and opened in editor".into()
                                                };
                                            }
                                            Err(err) => {
                                                this.settings_status_toast = err;
                                            }
                                        }
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("Create & Open SKILL.md")),
                        )
                        .child(
                            div()
                                .px(px(10.0))
                                .py(px(5.0))
                                .rounded(px(5.0))
                                .bg(t.bg_editor)
                                .border_1()
                                .border_color(t.border_subtle)
                                .cursor_pointer()
                                .text_size(px(11.5))
                                .text_color(t.text_secondary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.v114.create_skill_open = false;
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("Cancel")),
                        ),
                ),
        );
    }

    // Reusable low-RAM pagination bar (`‹ Prev` | `1–24 of 542 · Page 1/23` | `Next ›`)
    let make_pagination_bar = |cx: &mut Context<NakrothRootWindow>| -> Div {
        let can_prev = cur_page > 0;
        let can_next = cur_page + 1 < total_pages;
        let show_from = if filtered.is_empty() { 0 } else { page_start + 1 };
        let show_to = page_end;
        h_flex()
            .w_full()
            .pt(px(6.0))
            .justify_between()
            .items_center()
            .gap(px(6.0))
            .child(
                div()
                    .px(px(8.0))
                    .py(px(3.5))
                    .rounded(px(5.0))
                    .bg(if can_prev { t.bg_elevated } else { t.bg_editor })
                    .border_1()
                    .border_color(if can_prev { t.border_subtle } else { t.border_hairline })
                    .cursor_pointer()
                    .text_size(px(10.5))
                    .text_color(if can_prev { t.text_primary } else { t.text_muted })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            if this.v114.skills_page > 0 {
                                this.v114.skills_page -= 1;
                                cx.notify();
                            }
                        }),
                    )
                    .child("‹ Prev"),
            )
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(t.text_muted)
                    .child(format!(
                        "{show_from}-{show_to} / {} · Pg {}/{}",
                        filtered.len(),
                        cur_page + 1,
                        total_pages
                    )),
            )
            .child(
                div()
                    .px(px(8.0))
                    .py(px(3.5))
                    .rounded(px(5.0))
                    .bg(if can_next { t.bg_elevated } else { t.bg_editor })
                    .border_1()
                    .border_color(if can_next { t.border_subtle } else { t.border_hairline })
                    .cursor_pointer()
                    .text_size(px(10.5))
                    .text_color(if can_next { t.text_primary } else { t.text_muted })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            if cur_page + 1 < total_pages {
                                this.v114.skills_page = cur_page + 1;
                                cx.notify();
                            }
                        }),
                    )
                    .child("Next ›"),
            )
    };

    // Left column: compact paginated skill list (max 24 cards rendered = constant ultra-low RAM!)
    let mut left_list = v_flex()
        .id("skills-studio-left-list")
        .w_full()
        .max_h(px(470.0))
        .overflow_y_scroll()
        .gap(px(5.0))
        .pr(px(4.0));

    if page_slice.is_empty() {
        left_list = left_list.child(
            div()
                .w_full()
                .p(px(14.0))
                .rounded(px(8.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_hairline)
                .text_size(px(11.5))
                .text_color(t.text_muted)
                .child(i18n::tr("No skills matching this search/filter.")),
        );
    } else {
        let selected_key = selected_row.map(|r| r.key.as_str()).unwrap_or("");
        for sk in page_slice {
            let is_sel = sk.key == selected_key;
            let click_key = sk.key.clone();
            let click_path = sk.full_path.clone();
            let short_desc: String = sk.description.chars().take(86).collect();
            left_list = left_list.child(
                v_flex()
                    .w_full()
                    .px(px(10.0))
                    .py(px(8.0))
                    .gap(px(3.0))
                    .rounded(px(7.0))
                    .bg(if is_sel { palette.subtle_bg } else { t.bg_panel })
                    .border_1()
                    .border_color(if is_sel { palette.primary } else { t.border_hairline })
                    .cursor_pointer()
                    .hover(|s| s.border_color(palette.primary))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            this.v114.selected_skill_key = click_key.clone();
                            this.v114.load_skill_preview(&click_path);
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
                                h_flex()
                                    .gap(px(6.0))
                                    .items_center()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .size(px(7.0))
                                            .rounded(px(99.0))
                                            .flex_shrink_0()
                                            .bg(if sk.enabled {
                                                t.accent_emerald
                                            } else {
                                                t.text_muted
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(if sk.enabled {
                                                t.text_primary
                                            } else {
                                                t.text_muted
                                            })
                                            .child(sk.name.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .px(px(6.0))
                                    .py(px(1.5))
                                    .rounded(px(4.0))
                                    .bg(t.bg_editor)
                                    .flex_shrink_0()
                                    .text_size(px(9.5))
                                    .text_color(t.text_secondary)
                                    .child(sk.source_agent.clone()),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(t.text_muted)
                            .child(short_desc),
                    ),
            );
        }
    }

    // 3-Column Paginated "Browse All" Full Catalog View (zero endless scroll, constant RAM!)
    let mut catalog_grid = v_flex().w_full().gap(px(8.0));
    if catalog_open {
        let mut chunk_rows = v_flex().w_full().gap(px(8.0));
        for chunk in page_slice.chunks(3) {
            let mut row_el = h_flex().w_full().gap(px(8.0)).items_start();
            for sk in chunk {
                let click_key = sk.key.clone();
                let click_path = sk.full_path.clone();
                let toggle_name = sk.name.clone();
                let short_desc: String = sk.description.chars().take(92).collect();
                row_el = row_el.child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .p(px(10.0))
                        .gap(px(6.0))
                        .rounded(px(8.0))
                        .bg(t.bg_panel)
                        .border_1()
                        .border_color(t.border_hairline)
                        .cursor_pointer()
                        .hover(|s| s.border_color(palette.primary))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                this.v114.selected_skill_key = click_key.clone();
                                this.v114.load_skill_preview(&click_path);
                                this.v114.skills_catalog_open = false;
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
                                    h_flex()
                                        .gap(px(5.0))
                                        .items_center()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .size(px(6.5))
                                                .rounded(px(99.0))
                                                .flex_shrink_0()
                                                .bg(if sk.enabled {
                                                    t.accent_emerald
                                                } else {
                                                    t.text_muted
                                                }),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(12.0))
                                                .text_color(if sk.enabled {
                                                    t.text_primary
                                                } else {
                                                    t.text_muted
                                                })
                                                .overflow_hidden()
                                                .whitespace_nowrap()
                                                .child(sk.name.clone()),
                                        ),
                                )
                                .child(
                                    div()
                                        .px(px(6.0))
                                        .py(px(1.5))
                                        .rounded(px(4.0))
                                        .bg(t.bg_editor)
                                        .flex_shrink_0()
                                        .text_size(px(9.0))
                                        .text_color(t.text_secondary)
                                        .child(sk.source_agent.clone()),
                                ),
                        )
                        .child(
                            div()
                                .flex_1()
                                .text_size(px(10.5))
                                .line_height(px(15.0))
                                .text_color(t.text_muted)
                                .child(short_desc),
                        )
                        .child(
                            h_flex()
                                .w_full()
                                .justify_between()
                                .items_center()
                                .pt(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(9.5))
                                        .text_color(t.text_muted)
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .child(sk.display_path.chars().take(28).collect::<String>()),
                                )
                                .child(
                                    div()
                                        .px(px(6.5))
                                        .py(px(2.0))
                                        .rounded(px(4.0))
                                        .bg(if sk.enabled { rgba(0x10b98122) } else { t.bg_editor })
                                        .border_1()
                                        .border_color(if sk.enabled { t.accent_emerald } else { t.border_hairline })
                                        .cursor_pointer()
                                        .text_size(px(9.5))
                                        .text_color(if sk.enabled { t.accent_emerald } else { t.text_muted })
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, _win, cx| {
                                                cx.stop_propagation();
                                                if let Some(pos) = this
                                                    .settings
                                                    .disabled_skills
                                                    .iter()
                                                    .position(|d| d.eq_ignore_ascii_case(&toggle_name))
                                                {
                                                    this.settings.disabled_skills.remove(pos);
                                                } else {
                                                    this.settings.disabled_skills.push(toggle_name.clone());
                                                }
                                                let _ = this.settings.save_to(&paths::settings_file());
                                                cx.notify();
                                            }),
                                        )
                                        .child(if sk.enabled { "On" } else { "Off" }),
                                ),
                        ),
                );
            }
            // Pad trailing empty slots so grid columns stay balanced
            for _ in chunk.len()..3 {
                row_el = row_el.child(div().flex_1().min_w_0());
            }
            chunk_rows = chunk_rows.child(row_el);
        }
        if page_slice.is_empty() {
            chunk_rows = chunk_rows.child(
                div()
                    .w_full()
                    .p(px(20.0))
                    .rounded(px(8.0))
                    .bg(t.bg_panel)
                    .border_1()
                    .border_color(t.border_hairline)
                    .text_size(px(12.0))
                    .text_color(t.text_muted)
                    .child(i18n::tr("No skills matching this search/filter.")),
            );
        }
        catalog_grid = catalog_grid
            .child(chunk_rows)
            .child(make_pagination_bar(cx));
    }

    // Right column: Inspector & SKILL.md preview
    let right_pane = if let Some(sel) = selected_row {
        let preview_text = if ws.v114.selected_skill_preview_path == sel.key
            && !ws.v114.selected_skill_preview.is_empty()
        {
            ws.v114.selected_skill_preview.clone()
        } else {
            std::fs::read_to_string(&sel.full_path)
                .map(|raw| raw.chars().take(12_000).collect())
                .unwrap_or_else(|_| sel.description.clone())
        };
        let toggle_name = sel.name.clone();
        let edit_path = sel.full_path.clone();
        let edit_name = sel.name.clone();
        let chat_skill_name = sel.name.clone();

        v_flex()
            .flex_1()
            .min_w_0()
            .p(px(16.0))
            .gap(px(12.0))
            .rounded(px(10.0))
            .bg(t.bg_panel)
            .border_1()
            .border_color(t.border_subtle)
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_start()
                    .gap(px(10.0))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(4.0))
                            .child(
                                h_flex()
                                    .gap(px(8.0))
                                    .items_center()
                                    .child(
                                        div()
                                            .text_size(px(15.5))
                                            .text_color(t.text_primary)
                                            .child(sel.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .px(px(7.0))
                                            .py(px(2.0))
                                            .rounded(px(4.0))
                                            .bg(t.bg_editor)
                                            .border_1()
                                            .border_color(t.border_hairline)
                                            .text_size(px(10.0))
                                            .text_color(t.text_secondary)
                                            .child(sel.source_agent.clone()),
                                    )
                                    .child(
                                        div()
                                            .px(px(7.0))
                                            .py(px(2.0))
                                            .rounded(px(4.0))
                                            .bg(if sel.enabled {
                                                rgba(0x10b98122)
                                            } else {
                                                t.bg_editor
                                            })
                                            .text_size(px(10.0))
                                            .text_color(if sel.enabled {
                                                t.accent_emerald
                                            } else {
                                                t.text_muted
                                            })
                                            .child(if sel.enabled {
                                                i18n::tr("Active")
                                            } else {
                                                i18n::tr("Disabled")
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(t.text_secondary)
                                    .child(sel.description.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(t.text_muted)
                                    .child(sel.display_path.clone()),
                            ),
                    )
                    .child(
                        div()
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    if let Some(pos) = this
                                        .settings
                                        .disabled_skills
                                        .iter()
                                        .position(|d| d.eq_ignore_ascii_case(&toggle_name))
                                    {
                                        this.settings.disabled_skills.remove(pos);
                                    } else {
                                        this.settings.disabled_skills.push(toggle_name.clone());
                                    }
                                    let _ = this.settings.save_to(&paths::settings_file());
                                    cx.notify();
                                }),
                            )
                            .child(render_pill_toggle(sel.enabled, t.bg_editor)),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .gap(px(8.0))
                    .items_center()
                    .child(
                        div()
                            .px(px(11.0))
                            .py(px(5.5))
                            .rounded(px(6.0))
                            .bg(palette.subtle_bg)
                            .border_1()
                            .border_color(palette.primary)
                            .cursor_pointer()
                            .text_size(px(11.5))
                            .text_color(t.text_primary)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    if edit_path.is_file() {
                                        this.settings_open = false;
                                        this.open_path_in_editor(edit_path.clone(), None);
                                        this.settings_status_toast =
                                            format!("Opened skill `{edit_name}`");
                                    } else {
                                        this.settings_status_toast = format!(
                                            "SKILL.md not found on disk: {}",
                                            edit_path.display()
                                        );
                                    }
                                    cx.notify();
                                }),
                            )
                            .child(i18n::tr("Edit SKILL.md")),
                    )
                    .child(
                        div()
                            .px(px(11.0))
                            .py(px(5.5))
                            .rounded(px(6.0))
                            .bg(t.bg_editor)
                            .border_1()
                            .border_color(t.border_subtle)
                            .cursor_pointer()
                            .hover(|s| s.border_color(palette.primary))
                            .text_size(px(11.5))
                            .text_color(t.text_primary)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    this.settings_open = false;
                                    let cmd = format!("/{chat_skill_name} ");
                                    this.v114.composer_cursor = cmd.len();
                                    this.current_thread_mut().draft_input = cmd;
                                    this.v114.touch_caret();
                                    this.input_target = crate::InputTarget::AiComposer;
                                    cx.notify();
                                }),
                            )
                            .child(format!("{} /{}", i18n::tr("Use in Chat"), sel.name)),
                    ),
            )
            .child(
                v_flex()
                    .w_full()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(t.text_muted)
                            .child("SKILL.md PREVIEW"),
                    )
                    .child(
                        div()
                            .id("skills-studio-preview-scroll")
                            .w_full()
                            .max_h(px(430.0))
                            .overflow_y_scroll()
                            .p(px(12.0))
                            .rounded(px(8.0))
                            .bg(t.bg_editor)
                            .border_1()
                            .border_color(t.border_hairline)
                            .text_size(px(11.5))
                            .line_height(px(18.0))
                            .text_color(t.text_secondary)
                            .child(preview_text),
                    ),
            )
    } else {
        v_flex()
            .flex_1()
            .min_w_0()
            .p(px(28.0))
            .rounded(px(10.0))
            .bg(t.bg_panel)
            .border_1()
            .border_color(t.border_hairline)
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .child(
                div()
                    .text_size(px(13.0))
                    .text_color(t.text_primary)
                    .child(i18n::tr("Select a skill to preview its SKILL.md")),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(t.text_muted)
                    .child(i18n::tr("Or create a new project skill using + Create Skill above.")),
            )
    };

    // Shared Search Input Box (works in both Split Inspector and 3-Column Browse All Catalog)
    let search_box = h_flex()
        .w_full()
        .h(px(32.0))
        .px(px(10.0))
        .gap(px(6.0))
        .rounded(px(6.0))
        .bg(t.bg_panel)
        .border_1()
        .border_color(if ws.input_target == crate::InputTarget::SkillsSearch {
            palette.primary
        } else {
            t.border_subtle
        })
        .items_center()
        .cursor_text()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _ev, _win, cx| {
                this.input_target = crate::InputTarget::SkillsSearch;
                cx.notify();
            }),
        )
        .child(
            svg()
                .path("fluxicon/search.svg")
                .size(px(13.0))
                .text_color(t.text_muted),
        )
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_size(px(11.5))
                .text_color(if ws.v114.skills_search_query.is_empty() {
                    t.text_muted
                } else {
                    t.text_primary
                })
                .child(if ws.v114.skills_search_query.is_empty() {
                    i18n::tr("Search skills...")
                } else {
                    ws.v114.skills_search_query.clone()
                }),
        )
        .when(!ws.v114.skills_search_query.is_empty(), |el| {
            el.child(
                div()
                    .px(px(5.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(t.bg_elevated))
                    .text_size(px(11.0))
                    .text_color(t.text_muted)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _ev, _win, cx| {
                            cx.stop_propagation();
                            this.v114.skills_search_query.clear();
                            this.v114.skills_page = 0;
                            cx.notify();
                        }),
                    )
                    .child("×"),
            )
        });

    let main_body = if catalog_open {
        v_flex()
            .w_full()
            .min_w_0()
            .gap(px(10.0))
            .child(search_box)
            .child(filter_row)
            .child(az_strip)
            .child(catalog_grid)
    } else {
        // 2-Column Split (Left = Search + Filters + A-Z Jump + Paginated List, Right = Inspector & Preview)
        h_flex()
            .w_full()
            .min_w_0()
            .gap(px(14.0))
            .items_start()
            .child(
                v_flex()
                    .w(px(340.0))
                    .flex_shrink_0()
                    .gap(px(8.0))
                    .child(search_box)
                    .child(filter_row)
                    .child(az_strip)
                    .child(left_list)
                    .child(make_pagination_bar(cx)),
            )
            .child(right_pane)
    };

    v_flex()
        .w_full()
        .min_w_0()
        .gap(px(12.0))
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .flex_wrap()
                .gap(px(8.0))
                .child(
                    h_flex()
                        .gap(px(8.0))
                        .items_center()
                        .child(div().text_size(px(16.0)).text_color(t.text_primary).child(i18n::tr("Skills")))
                        .child(
                            div()
                                .px(px(8.0))
                                .py(px(2.0))
                                .rounded(px(99.0))
                                .bg(t.bg_panel)
                                .border_1()
                                .border_color(t.border_hairline)
                                .text_size(px(10.5))
                                .text_color(t.text_muted)
                                .child(format!("{enabled_skills}/{total_skills}")),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(6.0))
                        .flex_wrap()
                        .items_center()
                        .child(
                            div()
                                .px(px(10.0))
                                .py(px(4.5))
                                .rounded(px(5.0))
                                .bg(if catalog_open { palette.subtle_bg } else { t.bg_elevated })
                                .border_1()
                                .border_color(if catalog_open { palette.primary } else { t.border_subtle })
                                .cursor_pointer()
                                .hover(|s| s.border_color(palette.primary))
                                .text_size(px(11.0))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.v114.skills_catalog_open = !this.v114.skills_catalog_open;
                                        cx.notify();
                                    }),
                                )
                                .child(if catalog_open {
                                    i18n::tr("Split Inspector")
                                } else {
                                    format!("{} ({total_skills})", i18n::tr("Browse All"))
                                }),
                        )
                        .child(
                            div()
                                .px(px(10.0))
                                .py(px(4.5))
                                .rounded(px(5.0))
                                .bg(palette.subtle_bg)
                                .border_1()
                                .border_color(palette.primary)
                                .cursor_pointer()
                                .text_size(px(11.0))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.v114.create_skill_open = !this.v114.create_skill_open;
                                        if this.v114.create_skill_open {
                                            this.input_target = crate::InputTarget::CreateSkillName;
                                        }
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("+ Create Skill")),
                        )
                        .child(
                            div()
                                .px(px(9.0))
                                .py(px(4.5))
                                .rounded(px(5.0))
                                .bg(t.bg_elevated)
                                .border_1()
                                .border_color(t.border_subtle)
                                .cursor_pointer()
                                .hover(|s| s.border_color(palette.primary))
                                .text_size(px(11.0))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        match crate::v114_features::open_global_agents_skills_folder() {
                                            Ok(dir) => {
                                                this.settings_status_toast =
                                                    format!("Opened {}", dir.display());
                                            }
                                            Err(e) => {
                                                this.settings_status_toast = e;
                                            }
                                        }
                                        cx.notify();
                                    }),
                                )
                                .child("~/.agents/skills"),
                        )
                        .child(
                            div()
                                .px(px(10.0))
                                .py(px(4.5))
                                .rounded(px(5.0))
                                .bg(t.bg_elevated)
                                .border_1()
                                .border_color(t.border_subtle)
                                .cursor_pointer()
                                .hover(|s| s.border_color(palette.primary))
                                .text_size(px(11.0))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.install_builtin_nakroth_skill();
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("Install nakroth skill")),
                        )
                        .child(
                            div()
                                .px(px(8.0))
                                .py(px(4.5))
                                .rounded(px(5.0))
                                .bg(t.bg_editor)
                                .border_1()
                                .border_color(t.border_hairline)
                                .cursor_pointer()
                                .hover(|s| s.border_color(palette.primary))
                                .text_size(px(11.0))
                                .text_color(t.text_secondary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.refresh_agents_mcp_and_skills();
                                        let n = this.discovered_global_skills_total.max(this.discovered_global_skills.len());
                                        this.settings_status_toast =
                                            format!("Rescanned {n} skills across ~/.agents, Claude, Codex, OpenCode, Cursor, Antigravity & project.");
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("Rescan")),
                        ),
                ),
        )
        .child(
            div()
                .text_size(px(11.5))
                .text_color(t.text_muted)
                .child(i18n::tr("Browse, preview, enable/disable, or create SKILL.md packs across ~/.agents/skills, Claude Code, Codex, OpenCode, Cursor, Copilot, Antigravity, OMP & your project.")),
        )
        .child(create_skill_card)
        .child(main_body)
}

/// 4. `Settings -> Phone connection` (Nakroth Mobile Companion — Zero-Red OLED PWA + LAN / 4G / VPS Relay)
pub fn render_settings_phone_connection(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let vps_active = ws.mobile_vps_tunnel.is_some();
    let cf_active = ws.mobile_tunnel.is_some();

    let mut page = v_flex()
        .w_full()
        .min_w_0()
        .gap(px(14.0))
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
                                .text_size(px(16.0))
                                .text_color(t.text_primary)
                                .child(i18n::tr("Nakroth Mobile Companion")),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(t.text_muted)
                                .child(i18n::tr("Scan QR from your phone · Uses Nakroth Desktop's active AI provider & API keys directly (zero login/key entry on phone)")),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(6.0))
                        .items_center()
                        .child(
                            div()
                                .px(px(8.0))
                                .py(px(3.0))
                                .rounded(px(999.0))
                                .bg(t.bg_elevated)
                                .border_1()
                                .border_color(if vps_active || cf_active {
                                    rgba(0x10b981ff)
                                } else {
                                    t.border_subtle
                                })
                                .text_size(px(10.5))
                                .text_color(if vps_active || cf_active {
                                    rgba(0x10b981ff)
                                } else {
                                    t.text_secondary
                                })
                                .child(if vps_active {
                                    "VPS RELAY"
                                } else if cf_active {
                                    "4G CLOUDFLARED"
                                } else if ws.mobile_relay.is_some() {
                                    "LAN DIRECT"
                                } else {
                                    "OFFLINE"
                                }),
                        ),
                ),
        )
        .child(
            h_flex()
                .w_full()
                .p(px(16.0))
                .rounded(px(10.0))
                .bg(rgba(0x0c0c0fff))
                .border_1()
                .border_color(t.border_subtle)
                .justify_between()
                .items_center()
                .child(
                    v_flex()
                        .gap(px(3.0))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .text_color(t.text_primary)
                                .child(i18n::tr("10-Screen OLED Mobile Cockpit")),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(t.text_muted)
                                .child(i18n::tr("Live Agent Chat · Voice Queue · Split Terminal · Tool & Diff Approvals · Workspace Files")),
                        ),
                )
                .child(
                    div()
                        .h(px(34.0))
                        .px(px(16.0))
                        .rounded(px(8.0))
                        .bg(rgba(0xffffffff))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgba(0xe4e4e8ff)))
                        .flex()
                        .items_center()
                        .text_size(px(12.0))
                        .text_color(rgba(0x000000ff))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.start_mobile_relay_with_server();
                                cx.notify();
                            }),
                        )
                        .child(if ws.mobile_relay.is_some() {
                            "Regenerate QR"
                        } else {
                            "Start & Generate QR"
                        }),
                ),
        );

    if let Some(sess) = &ws.mobile_relay {
        let active_url = sess.active_qr_url().to_string();
        let matrix = collab_relay::encode_qr_matrix(&active_url);
        let mod_px = if matrix.len() > 45 {
            4.0
        } else if matrix.len() > 35 {
            5.0
        } else {
            6.0
        };
        let mut qr_grid = v_flex()
            .p(px(12.0))
            .rounded(px(12.0))
            .bg(rgba(0xffffffff))
            .flex_shrink_0();
        for row_bits in &matrix {
            let mut row = h_flex().gap(px(0.0));
            for &dark in row_bits {
                row = row.child(div().size(px(mod_px)).flex_shrink_0().bg(if dark {
                    rgba(0x000000ff)
                } else {
                    rgba(0xffffffff)
                }));
            }
            qr_grid = qr_grid.child(row);
        }

        let copy_url = active_url.clone();
        let preview_url = active_url.clone();
        let hostname = collab_relay::detect_hostname();
        let fingerprint = collab_relay::session_fingerprint(&sess.pairing_token, &hostname);
        let (phone_connected, req_count) = ws
            .mobile_relay_state
            .lock()
            .map(|s| {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let recent = s.last_client_ping_secs > 0 && now.saturating_sub(s.last_client_ping_secs) <= 10;
                (recent, s.client_requests)
            })
            .unwrap_or((false, 0));

        page = page.child(
            h_flex()
                .w_full()
                .p(px(16.0))
                .gap(px(20.0))
                .rounded(px(10.0))
                .bg(rgba(0x0c0c0fff))
                .border_1()
                .border_color(if phone_connected {
                    rgba(0x10b981ff)
                } else if vps_active || cf_active {
                    rgba(0xffffffff)
                } else {
                    t.border_subtle
                })
                .items_start()
                .child(qr_grid)
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(9.0))
                        .child(
                            h_flex()
                                .gap(px(8.0))
                                .items_center()
                                .child(
                                    div()
                                        .size(px(8.0))
                                        .rounded(px(4.0))
                                        .bg(if phone_connected {
                                            rgba(0x10b981ff)
                                        } else if vps_active || cf_active {
                                            rgba(0xffffffff)
                                        } else {
                                            rgba(0xe5a93cff)
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .text_color(t.text_primary)
                                        .child(if phone_connected {
                                            format!("Phone Connected · Live sync active ({req_count} polls)")
                                        } else if vps_active {
                                            "VPS Relay Live (Cross-Network 4G/5G) — Scan QR".to_string()
                                        } else if cf_active {
                                            "4G/5G Cloudflared Tunnel Live — Scan QR".to_string()
                                        } else {
                                            "LAN Direct Ready — Scan QR (or enable 4G / VPS below)".to_string()
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .px(px(9.0))
                                .py(px(5.0))
                                .rounded(px(6.0))
                                .bg(rgba(0x131318ff))
                                .border_1()
                                .border_color(t.border_hairline)
                                .font_family("Consolas")
                                .text_size(px(10.5))
                                .text_color(t.text_secondary)
                                .child(format!("HOST {hostname} · SHA256 {fingerprint}")),
                        )
                        .child(
                            v_flex()
                                .gap(px(3.0))
                                .child(div().text_size(px(11.5)).text_color(t.text_secondary).child(i18n::tr("1. Same Wi-Fi: langsung scan QR di kiri dengan kamera HP.")))
                                .child(div().text_size(px(11.5)).text_color(t.text_secondary).child(i18n::tr("2. Beda jaringan / 4G / 5G: nyalakan 4G Tunnel atau VPS Relay di bawah — QR otomatis update!")))
                                .child(div().text_size(px(11.5)).text_color(t.text_secondary).child(i18n::tr("3. Semua prompt, approval, terminal & diff jalan langsung lewat Nakroth Desktop tanpa input API key."))),
                        )
                        .child(
                            div()
                                .p(px(8.0))
                                .rounded(px(6.0))
                                .bg(rgba(0x000000ff))
                                .border_1()
                                .border_color(t.border_hairline)
                                .font_family("Consolas")
                                .text_size(px(11.0))
                                .text_color(rgba(0x10b981ff))
                                .child(active_url),
                        )
                        .child(
                            h_flex()
                                .gap(px(8.0))
                                .flex_wrap()
                                .child(
                                    div()
                                        .h(px(28.0))
                                        .px(px(12.0))
                                        .rounded(px(6.0))
                                        .bg(rgba(0xffffffff))
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .text_size(px(11.5))
                                        .text_color(rgba(0x000000ff))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, _win, cx| {
                                                cx.write_to_clipboard(
                                                    gpui::ClipboardItem::new_string(copy_url.clone()),
                                                );
                                                this.settings_status_toast = "Pairing URL copied to clipboard".into();
                                                cx.notify();
                                            }),
                                        )
                                        .child(i18n::tr("Copy URL")),
                                )
                                .child(
                                    div()
                                        .h(px(28.0))
                                        .px(px(10.0))
                                        .rounded(px(6.0))
                                        .bg(t.bg_elevated)
                                        .border_1()
                                        .border_color(t.border_subtle)
                                        .cursor_pointer()
                                        .hover(|s| s.border_color(rgba(0xffffffff)))
                                        .flex()
                                        .items_center()
                                        .text_size(px(11.5))
                                        .text_color(t.text_primary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |_this, _ev, _win, cx| {
                                                cx.open_url(&preview_url);
                                            }),
                                        )
                                        .child(i18n::tr("Open Preview")),
                                )
                                .child(
                                    div()
                                        .h(px(28.0))
                                        .px(px(10.0))
                                        .rounded(px(6.0))
                                        .bg(t.bg_elevated)
                                        .border_1()
                                        .border_color(if cf_active { rgba(0x10b981ff) } else { t.border_subtle })
                                        .cursor_pointer()
                                        .hover(|s| s.border_color(rgba(0xffffffff)))
                                        .flex()
                                        .items_center()
                                        .text_size(px(11.5))
                                        .text_color(t.text_primary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, _win, cx| {
                                                this.toggle_mobile_cloudflared_tunnel(cx);
                                                cx.notify();
                                            }),
                                        )
                                        .child(if cf_active {
                                            "Stop 4G Tunnel"
                                        } else {
                                            "4G Quick Tunnel (cloudflared)"
                                        }),
                                )
                                .child(
                                    div()
                                        .h(px(28.0))
                                        .px(px(10.0))
                                        .rounded(px(6.0))
                                        .bg(t.bg_elevated)
                                        .border_1()
                                        .border_color(t.border_subtle)
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .text_size(px(11.5))
                                        .text_color(t.text_secondary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                this.stop_mobile_relay();
                                                cx.notify();
                                            }),
                                        )
                                        .child(i18n::tr("Stop Relay")),
                                ),
                        ),
                ),
        );
        let paired_devices = ws
            .mobile_relay_state
            .lock()
            .map(|s| s.paired_devices.clone())
            .unwrap_or_default();
        let mut paired_section = v_flex()
            .w_full()
            .p(px(12.0))
            .gap(px(6.0))
            .rounded(px(8.0))
            .bg(rgba(0x0c0c0fff))
            .border_1()
            .border_color(t.border_subtle)
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(t.text_primary)
                            .child(format!("Paired Devices ({})", paired_devices.len())),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(t.text_muted)
                            .child(i18n::tr("Devices authenticating with current pairing session")),
                    ),
            );
        if paired_devices.is_empty() {
            paired_section = paired_section.child(
                div()
                    .text_size(px(11.0))
                    .text_color(t.text_muted)
                    .child(i18n::tr("No phones paired yet. Scan the QR code above to pair.")),
            );
        } else {
            let now_secs = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            for dev in paired_devices {
                let dev_id = dev.device_id.clone();
                let confirming = ws.mobile_remove_confirm_device.as_deref() == Some(dev_id.as_str());
                let ago = now_secs.saturating_sub(dev.last_seen_secs);
                let seen_txt = if ago < 10 {
                    "active now".to_string()
                } else if ago < 60 {
                    format!("{ago}s ago")
                } else {
                    format!("{}m ago", ago / 60)
                };
                paired_section = paired_section.child(
                    h_flex()
                        .w_full()
                        .px(px(10.0))
                        .py(px(7.0))
                        .rounded(px(6.0))
                        .bg(t.bg_panel)
                        .border_1()
                        .border_color(t.border_hairline)
                        .justify_between()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            v_flex()
                                .min_w_0()
                                .flex_1()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(t.text_primary)
                                        .child(format!("{} · {}", dev.label, dev.peer_ip)),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .font_family("Consolas")
                                        .text_color(t.text_muted)
                                        .child(format!("Last seen {seen_txt} · {} reqs", dev.request_count)),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap(px(6.0))
                                .items_center()
                                .when(confirming, |row| {
                                    let id_yes = dev_id.clone();
                                    row.child(
                                        div()
                                            .h(px(24.0))
                                            .px(px(9.0))
                                            .rounded(px(5.0))
                                            .bg(t.accent_danger)
                                            .cursor_pointer()
                                            .flex()
                                            .items_center()
                                            .text_size(px(10.5))
                                            .text_color(rgba(0xffffffff))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _ev, _win, cx| {
                                                    cx.stop_propagation();
                                                    this.revoke_mobile_paired_device(&id_yes);
                                                    cx.notify();
                                                }),
                                            )
                                            .child("Confirm Remove"),
                                    )
                                    .child(
                                        div()
                                            .h(px(24.0))
                                            .px(px(8.0))
                                            .rounded(px(5.0))
                                            .bg(t.bg_elevated)
                                            .border_1()
                                            .border_color(t.border_subtle)
                                            .cursor_pointer()
                                            .flex()
                                            .items_center()
                                            .text_size(px(10.5))
                                            .text_color(t.text_secondary)
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|this, _ev, _win, cx| {
                                                    cx.stop_propagation();
                                                    this.mobile_remove_confirm_device = None;
                                                    cx.notify();
                                                }),
                                            )
                                            .child("Cancel"),
                                    )
                                })
                                .when(!confirming, |row| {
                                    let id_ask = dev_id.clone();
                                    row.child(
                                        div()
                                            .h(px(24.0))
                                            .px(px(9.0))
                                            .rounded(px(5.0))
                                            .bg(t.bg_elevated)
                                            .border_1()
                                            .border_color(t.border_subtle)
                                            .cursor_pointer()
                                            .flex()
                                            .items_center()
                                            .text_size(px(10.5))
                                            .text_color(t.accent_danger)
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _ev, _win, cx| {
                                                    cx.stop_propagation();
                                                    this.mobile_remove_confirm_device = Some(id_ask.clone());
                                                    cx.notify();
                                                }),
                                            )
                                            .child("Remove"),
                                    )
                                }),
                        ),
                );
            }
        }
        page = page.child(paired_section);
    }

    // Custom VPS / Cross-Network Relay card (SSH Reverse Tunnel &/or Custom Domain URL)
    let ssh_focused = ws.input_target == InputTarget::MobileVpsSsh;
    let port_focused = ws.input_target == InputTarget::MobileVpsPort;
    let url_focused = ws.input_target == InputTarget::MobileVpsPublicUrl;

    page = page.child(
        v_flex()
            .w_full()
            .p(px(16.0))
            .gap(px(10.0))
            .rounded(px(10.0))
            .bg(rgba(0x0c0c0fff))
            .border_1()
            .border_color(if vps_active { rgba(0x10b981ff) } else { t.border_subtle })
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
                                    .text_size(px(13.0))
                                    .text_color(t.text_primary)
                                    .child(i18n::tr("Custom VPS Relay (Cross-Network / Beda Sinyal)")),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(t.text_muted)
                                    .child(i18n::tr("Route Nakroth Mobile through your own VPS via SSH Reverse Tunnel (-R) or reverse proxy domain (Nginx/Caddy/Tailscale).")),
                            ),
                    )
                    .child(
                        div()
                            .h(px(30.0))
                            .px(px(12.0))
                            .rounded(px(6.0))
                            .bg(if vps_active { rgba(0x10b981ff) } else { rgba(0xffffffff) })
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .text_size(px(11.5))
                            .text_color(rgba(0x000000ff))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.toggle_mobile_vps_tunnel(cx);
                                    cx.notify();
                                }),
                            )
                            .child(if vps_active {
                                "Disconnect VPS"
                            } else {
                                "Connect VPS Relay"
                            }),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(10.5))
                            .text_color(t.text_muted)
                            .child(
                                ws.vps_test_status
                                    .clone()
                                    .unwrap_or_else(|| "NAT VPS tip: set SSH PORT (-p) for non-22 forwarded SSH ports, then click Test Tunnel.".into()),
                            ),
                    )
                    .child(
                        div()
                            .h(px(26.0))
                            .px(px(10.0))
                            .rounded(px(6.0))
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
                                    this.test_mobile_vps_tunnel(cx);
                                    cx.notify();
                                }),
                            )
                            .child(i18n::tr("Test Tunnel")),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .gap(px(10.0))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(t.text_muted)
                                    .child("VPS SSH TARGET (e.g. root@109.123.235.168)"),
                            )
                            .child(
                                div()
                                    .h(px(30.0))
                                    .px(px(10.0))
                                    .rounded(px(6.0))
                                    .bg(rgba(0x131318ff))
                                    .border_1()
                                    .border_color(if ssh_focused { rgba(0xffffffff) } else { t.border_subtle })
                                    .flex()
                                    .items_center()
                                    .cursor_text()
                                    .font_family("Consolas")
                                    .text_size(px(11.5))
                                    .text_color(if ws.mobile_vps_ssh_draft.is_empty() {
                                        t.text_muted
                                    } else {
                                        t.text_primary
                                    })
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _ev, _win, cx| {
                                            this.input_target = InputTarget::MobileVpsSsh;
                                            cx.notify();
                                        }),
                                    )
                                    .child(if ws.mobile_vps_ssh_draft.is_empty() {
                                        if ssh_focused {
                                            "│ root@your-vps-ip".to_string()
                                        } else {
                                            "root@your-vps-ip (blank if external proxy)".to_string()
                                        }
                                    } else if ssh_focused {
                                        format!("{}│", ws.mobile_vps_ssh_draft)
                                    } else {
                                        ws.mobile_vps_ssh_draft.clone()
                                    }),
                            ),
                    )
                    .child({
                        let ssh_port_focused = ws.input_target == InputTarget::MobileVpsSshPort;
                        v_flex()
                            .w(px(96.0))
                            .flex_shrink_0()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(t.text_muted)
                                    .child("SSH PORT (-p)"),
                            )
                            .child(
                                div()
                                    .h(px(30.0))
                                    .px(px(10.0))
                                    .rounded(px(6.0))
                                    .bg(rgba(0x131318ff))
                                    .border_1()
                                    .border_color(if ssh_port_focused { rgba(0xffffffff) } else { t.border_subtle })
                                    .flex()
                                    .items_center()
                                    .cursor_text()
                                    .font_family("Consolas")
                                    .text_size(px(11.5))
                                    .text_color(t.text_primary)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _ev, _win, cx| {
                                            this.input_target = InputTarget::MobileVpsSshPort;
                                            cx.notify();
                                        }),
                                    )
                                    .child(if ssh_port_focused {
                                        format!("{}│", ws.mobile_vps_ssh_port_draft)
                                    } else if ws.mobile_vps_ssh_port_draft.is_empty() {
                                        "22".to_string()
                                    } else {
                                        ws.mobile_vps_ssh_port_draft.clone()
                                    }),
                            )
                    })
                    .child(
                        v_flex()
                            .w(px(106.0))
                            .flex_shrink_0()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(t.text_muted)
                                    .child("REMOTE PORT"),
                            )
                            .child(
                                div()
                                    .h(px(30.0))
                                    .px(px(10.0))
                                    .rounded(px(6.0))
                                    .bg(rgba(0x131318ff))
                                    .border_1()
                                    .border_color(if port_focused { rgba(0xffffffff) } else { t.border_subtle })
                                    .flex()
                                    .items_center()
                                    .cursor_text()
                                    .font_family("Consolas")
                                    .text_size(px(11.5))
                                    .text_color(t.text_primary)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _ev, _win, cx| {
                                            this.input_target = InputTarget::MobileVpsPort;
                                            cx.notify();
                                        }),
                                    )
                                    .child(if port_focused {
                                        format!("{}│", ws.mobile_vps_port_draft)
                                    } else if ws.mobile_vps_port_draft.is_empty() {
                                        "4881".to_string()
                                    } else {
                                        ws.mobile_vps_port_draft.clone()
                                    }),
                            ),
                    ),
            )
            .child(
                v_flex()
                    .w_full()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(t.text_muted)
                            .child("CUSTOM PUBLIC URL (OPTIONAL — e.g. https://nakroth.yourdomain.com, blank = auto http://<vps-ip>:<port>)"),
                    )
                    .child(
                        div()
                            .h(px(30.0))
                            .px(px(10.0))
                            .rounded(px(6.0))
                            .bg(rgba(0x131318ff))
                            .border_1()
                            .border_color(if url_focused { rgba(0xffffffff) } else { t.border_subtle })
                            .flex()
                            .items_center()
                            .cursor_text()
                            .font_family("Consolas")
                            .text_size(px(11.5))
                            .text_color(if ws.mobile_vps_url_draft.is_empty() {
                                t.text_muted
                            } else {
                                t.text_primary
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.input_target = InputTarget::MobileVpsPublicUrl;
                                    cx.notify();
                                }),
                            )
                            .child(if ws.mobile_vps_url_draft.is_empty() {
                                if url_focused {
                                    "│ https://nakroth.yourdomain.com".to_string()
                                } else {
                                    "https://nakroth.yourdomain.com (optional HTTPS domain)".to_string()
                                }
                            } else if url_focused {
                                format!("{}│", ws.mobile_vps_url_draft)
                            } else {
                                ws.mobile_vps_url_draft.clone()
                            }),
                    ),
            ),
    );

    // Multi-User Live OT Collab Room & Antigravity ACP Login cards
    let collab_active = ws.collab_room_server.is_some();
    let collab_url = ws
        .collab_room_server
        .as_ref()
        .map(|s| s.join_url())
        .unwrap_or_else(|| "Not started · Share live Operational Transform editing over LAN".into());
    page = page.child(
        h_flex()
            .w_full()
            .p(px(14.0))
            .rounded(px(8.0))
            .bg(t.bg_panel)
            .border_1()
            .border_color(if collab_active { palette.primary } else { t.border_subtle })
            .justify_between()
            .items_center()
            .child(
                v_flex()
                    .gap(px(3.0))
                    .child(div().text_size(px(13.0)).text_color(t.text_primary).child(i18n::tr("Multi-User Live Collab Room (OT Sync)")))
                    .child(div().text_size(px(11.0)).font_family("Consolas").text_color(t.text_muted).child(collab_url)),
            )
            .child(
                div()
                    .h(px(30.0))
                    .px(px(12.0))
                    .rounded(px(6.0))
                    .bg(if collab_active { palette.primary } else { t.bg_elevated })
                    .border_1()
                    .border_color(t.border_subtle)
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .text_size(px(11.5))
                    .text_color(if collab_active { t.text_on_accent } else { t.text_primary })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _ev, _win, cx| {
                            this.toggle_live_collab_room();
                            cx.notify();
                        }),
                    )
                    .child(if collab_active { "Stop Collab Room" } else { "Start Collab Room" }),
            ),
    );

    page
}
