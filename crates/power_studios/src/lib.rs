pub mod authoring_tools;
pub mod binary_re;
pub mod cloud_mobile;
pub mod codelens;
pub mod coverage_profiler;
pub mod cyberchef;
pub mod data_and_slides;
pub mod db_studio;
pub mod dep_auditor;
pub mod diagnostics_and_ops;
pub mod docker_cockpit;
pub mod env_vault;
pub mod http_studio;
pub mod media_inspectors;
pub mod memory_bank;
pub mod model_arena;
pub mod openapi_er;
pub mod port_tunnel;
pub mod rag_fts5;
pub mod sast_auditor;
pub mod vim_modal;
pub mod workspace_ux;
pub mod zoom_hud_healing;

use serde::{Deserialize, Serialize};

/// Unified catalog of all lazy-loaded Power Studios (Fase 66–112).
/// Allocated on-demand when opened in a center tab -> 0 MB idle RAM footprint!
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PowerStudioKind {
    // Batch 2 (Fase 66–75)
    HttpApiStudio,
    DatabaseExplainStudio,
    DockerCockpit,
    EnvVaultGuard,
    PortTunnelManager,
    CyberChefLab,
    CodeLensComplexity,
    BinaryReSuite,
    SastSecurityAuditor,
    DependencyLicenseAuditor,
    // Batch 3 (Fase 76–87)
    RagFts5Index,
    AgentMemoryBank,
    MultiModelArena,
    CoverageFlamegraphBench,
    OpenApiMockAndEr,
    CloudK8sAdbCockpit,
    // Batch 4 (Fase 88–99)
    ShaderAudioFontMedia,
    PromptThemeI18nStudio,
    ZenProfileOnboarding,
    // Batch 5 (Fase 100–112)
    DataFrameChartAdrSlides,
    BisectSsrHarCronHygiene,
    PerfHudAndSelfHealing,
}

impl PowerStudioKind {
    pub fn title(self) -> &'static str {
        match self {
            Self::HttpApiStudio => "HTTP / GraphQL Studio",
            Self::DatabaseExplainStudio => "DB & EXPLAIN Advisor",
            Self::DockerCockpit => "Docker Cockpit",
            Self::EnvVaultGuard => ".env Vault & Secret Guard",
            Self::PortTunnelManager => "Port & Dev Tunnels",
            Self::CyberChefLab => "CyberChef / JWT / Regex Lab",
            Self::CodeLensComplexity => "AST CodeLens & Complexity",
            Self::BinaryReSuite => "Binary RE & Entropy Suite",
            Self::SastSecurityAuditor => "SAST Auditor & CVSS 3.1",
            Self::DependencyLicenseAuditor => "Dependency & License Audit",
            Self::RagFts5Index => "FTS5 Hybrid RAG Search",
            Self::AgentMemoryBank => "Agent Memory & /learn",
            Self::MultiModelArena => "Multi-Model AI Arena",
            Self::CoverageFlamegraphBench => "Coverage, Flamegraph & Bench",
            Self::OpenApiMockAndEr => "OpenAPI Mock & ER Architect",
            Self::CloudK8sAdbCockpit => "GitHub / K8s / Android ADB",
            Self::ShaderAudioFontMedia => "Shader, Audio & Font Media",
            Self::PromptThemeI18nStudio => "Prompts, Theme & i18n",
            Self::ZenProfileOnboarding => "Zen, Profiles & Onboarding",
            Self::DataFrameChartAdrSlides => "Charts, ADR & Slide Deck",
            Self::BisectSsrHarCronHygiene => "Bisect, SSR, HAR & Hygiene",
            Self::PerfHudAndSelfHealing => "120FPS HUD & Self-Healing",
        }
    }

    pub fn command_id(self) -> &'static str {
        match self {
            Self::HttpApiStudio => "studio.http_api",
            Self::DatabaseExplainStudio => "studio.db_explain",
            Self::DockerCockpit => "studio.docker",
            Self::EnvVaultGuard => "studio.env_vault",
            Self::PortTunnelManager => "studio.port_tunnels",
            Self::CyberChefLab => "studio.cyberchef",
            Self::CodeLensComplexity => "studio.codelens",
            Self::BinaryReSuite => "studio.binary_re",
            Self::SastSecurityAuditor => "studio.sast_cvss",
            Self::DependencyLicenseAuditor => "studio.dep_audit",
            Self::RagFts5Index => "studio.rag_fts5",
            Self::AgentMemoryBank => "studio.memory_bank",
            Self::MultiModelArena => "studio.model_arena",
            Self::CoverageFlamegraphBench => "studio.perf_cov_bench",
            Self::OpenApiMockAndEr => "studio.openapi_er",
            Self::CloudK8sAdbCockpit => "studio.cloud_k8s_adb",
            Self::ShaderAudioFontMedia => "studio.media_inspectors",
            Self::PromptThemeI18nStudio => "studio.authoring_tools",
            Self::ZenProfileOnboarding => "studio.zen_profile",
            Self::DataFrameChartAdrSlides => "studio.data_adr_slides",
            Self::BisectSsrHarCronHygiene => "studio.diag_ops",
            Self::PerfHudAndSelfHealing => "studio.hud_healing",
        }
    }

    pub fn all() -> &'static [Self] {
        &[
            Self::HttpApiStudio,
            Self::DatabaseExplainStudio,
            Self::DockerCockpit,
            Self::EnvVaultGuard,
            Self::PortTunnelManager,
            Self::CyberChefLab,
            Self::CodeLensComplexity,
            Self::BinaryReSuite,
            Self::SastSecurityAuditor,
            Self::DependencyLicenseAuditor,
            Self::RagFts5Index,
            Self::AgentMemoryBank,
            Self::MultiModelArena,
            Self::CoverageFlamegraphBench,
            Self::OpenApiMockAndEr,
            Self::CloudK8sAdbCockpit,
            Self::ShaderAudioFontMedia,
            Self::PromptThemeI18nStudio,
            Self::ZenProfileOnboarding,
            Self::DataFrameChartAdrSlides,
            Self::BisectSsrHarCronHygiene,
            Self::PerfHudAndSelfHealing,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn http_parser_and_curl_importer_work() {
        let src = "@host = https://api.example.com\n### Get Users\nGET {{host}}/users\nAuthorization: Bearer tok\n\n### Create\nPOST {{host}}/users\nContent-Type: application/json\n\n{\"name\":\"nakroth\"}\n";
        let reqs = http_studio::parse_http_file(src, &HashMap::new());
        assert_eq!(reqs.len(), 2);
        assert_eq!(reqs[0].url, "https://api.example.com/users");
        assert_eq!(reqs[1].method, "POST");
        assert!(reqs[1].body.contains("nakroth"));

        let imported = http_studio::import_curl_command(
            "curl -H 'Authorization: Bearer abc' -d '{\"ok\":true}' https://example.org/api",
        );
        assert_eq!(imported.method, "POST");
        assert_eq!(imported.url, "https://example.org/api");
        assert_eq!(imported.headers.len(), 1);
    }

    #[test]
    fn db_explain_and_env_vault_work() {
        let prof = db_studio::parse_connection_uri("prod", "postgres://admin:secret@db.internal:5432/app");
        assert_eq!(prof.port, 5432);
        assert!(prof.uri_masked.contains("***"));
        let adv = db_studio::analyze_explain_plan(
            "SELECT * FROM orders WHERE customer_id = 42 ORDER BY created_at",
            &[
                "SCAN orders".into(),
                "USE TEMP B-TREE FOR ORDER BY".into(),
            ],
        );
        assert!(adv.score < 60);
        assert!(!adv.suggested_indexes.is_empty());

        let env = env_vault::parse_env_text("API_KEY=sk-proj-1234567890abcdef123456\nPORT=3000\n");
        let ex = env_vault::parse_env_text("API_KEY=\nPORT=\nDB_URL=\n");
        let diff = env_vault::diff_env_against_example(&env, &ex);
        assert_eq!(diff.missing_in_env, vec!["DB_URL".to_string()]);
        assert!(env_vault::mask_secret_value(&env[0].value).contains("••••"));
    }

    #[test]
    fn cyberchef_codelens_binary_re_sast_and_deps_work() {
        let b64 = cyberchef::base64_encode(b"Nakroth");
        assert_eq!(cyberchef::base64_decode(&b64).unwrap(), b"Nakroth");
        assert_eq!(cyberchef::url_decode(&cyberchef::url_encode("a b+c")), "a b+c");
        let rust_src = cyberchef::json_to_rust_struct("Hero", r#"{"name":"Nakroth","hp":5400,"active":true}"#).unwrap();
        assert!(rust_src.contains("pub struct Hero"));
        assert!(rust_src.contains("pub hp: i64"));

        let lenses = codelens::analyze_codelens_and_complexity(
            "pub fn check(x: i32) -> bool {\n    if x > 0 && x < 10 {\n        true\n    } else {\n        false\n    }\n}\n",
        );
        assert_eq!(lenses.len(), 1);
        assert!(lenses[0].cyclomatic_complexity >= 3);

        let mut pe = vec![0u8; 128];
        pe[0] = b'M';
        pe[1] = b'Z';
        let rep = binary_re::inspect_binary_bytes("sample.exe", &pe);
        assert_eq!(rep.format, "Windows PE (COFF)");

        let cvss = sast_auditor::calculate_cvss_31(sast_auditor::Cvss31Input {
            av: 0.85,
            ac: 0.77,
            pr: 0.85,
            ui: 0.85,
            scope_changed: false,
            c: 0.56,
            i: 0.56,
            a: 0.56,
        });
        assert!(cvss.base_score >= 9.0);
        assert_eq!(cvss.rating, "Critical");

        let pkgs = dep_auditor::parse_cargo_lock(
            "[[package]]\nname = \"serde\"\nversion = \"1.0.200\"\n[[package]]\nname = \"gpui\"\nversion = \"0.2.2\"\n",
        );
        assert_eq!(pkgs.len(), 2);
    }

    #[test]
    fn batch3_rag_memory_arena_vim_coverage_openapi_er_cloud_work() {
        let rag = rag_fts5::HybridRagIndex::open_in_memory().unwrap();
        rag.index_document("src/auth.rs", "pub fn verify_jwt_token(token: &str) -> bool { true }")
            .unwrap();
        rag.index_document("src/ui.rs", "pub fn render_topbar() {}").unwrap();
        let hits = rag.search_hybrid("verify_jwt_token", 5).unwrap();
        assert!(!hits.is_empty());
        assert_eq!(hits[0].path, "src/auth.rs");

        let mem = memory_bank::AgentMemoryBank::open_in_memory().unwrap();
        let rec = mem
            .learn_from_command("global", "/learn style: always use Abyssal Crimson")
            .unwrap();
        assert_eq!(rec.category, "style");
        assert_eq!(mem.recall("Crimson", 5).unwrap().len(), 1);

        let mut arena = model_arena::MultiModelArena::default();
        let r = arena.record_round(
            "Explain GPUI",
            model_arena::ArenaContestantOutput {
                model_name: "Claude".into(),
                provider: "anthropic".into(),
                latency_ms: 420,
                token_count: 100,
                response_text: "GPU retained mode".into(),
            },
            model_arena::ArenaContestantOutput {
                model_name: "Gemini".into(),
                provider: "google".into(),
                latency_ms: 310,
                token_count: 95,
                response_text: "Fast GPU UI".into(),
            },
        );
        arena.vote_winner(r, true);
        assert!(arena.elo_ratings["Claude"] > 1500.0);

        let mut vim = vim_modal::VimModalEngine {
            enabled: true,
            ..Default::default()
        };
        assert_eq!(vim.handle_key("d"), vim_modal::VimAction::None);
        assert_eq!(vim.handle_key("d"), vim_modal::VimAction::DeleteLine);
        assert_eq!(vim.handle_key("i"), vim_modal::VimAction::EnterInsert);
        assert_eq!(vim.mode_badge(), "INSERT");

        let cov = coverage_profiler::parse_lcov_report("SF:src/lib.rs\nDA:1,2\nDA:2,0\nend_of_record\n");
        assert_eq!(cov.len(), 1);
        assert!((cov[0].coverage_pct - 50.0).abs() < 0.1);
        let fg = coverage_profiler::parse_folded_flamegraph("main;render 80\nmain;parse 20\n", 5);
        assert_eq!(fg[0].leaf_fn, "render");

        let eps = openapi_er::parse_openapi_json(
            r#"{"paths":{"/v1/health":{"get":{"summary":"Health"}}}}"#,
        )
        .unwrap();
        assert_eq!(eps.len(), 1);
        let er = openapi_er::parse_schema_to_er_diagram(
            "CREATE TABLE users (\n id INTEGER PRIMARY KEY,\n email TEXT\n);\nCREATE TABLE orders (\n id INTEGER PRIMARY KEY,\n user_id INTEGER REFERENCES users(id)\n);\n",
        );
        assert_eq!(er.tables.len(), 2);
        assert_eq!(er.relations.len(), 1);
        assert!(openapi_er::er_diagram_to_mermaid(&er).contains("erDiagram"));

        let infra = cloud_mobile::audit_cloud_manifest("privileged: true\ncidr: 0.0.0.0/0");
        assert_eq!(infra.len(), 2);
    }

    #[test]
    fn batch4_and_batch5_media_authoring_ux_data_diagnostics_healing_work() {
        let sh = media_inspectors::inspect_shader_source("glsl", "uniform float u_time;\nvoid main() { float x = pow(-1.0, 0.5); }");
        assert_eq!(sh.uniforms, vec!["u_time"]);
        assert!(!sh.warnings.is_empty());

        let wcag = authoring_tools::wcag_contrast_ratio("#FFFFFF", "#0A0A0D").unwrap();
        assert!(wcag.passes_aaa_normal);
        let mut cats = HashMap::new();
        cats.insert("en".into(), HashMap::from([("hello".into(), "Hi {name}".into())]));
        cats.insert("id".into(), HashMap::from([("hello".into(), "Halo {user}".into())]));
        assert_eq!(authoring_tools::audit_i18n_matrix("en", &cats).len(), 1);

        let tmp_zip = std::env::temp_dir().join("nakroth_test_profile_bundle.zip");
        workspace_ux::export_profile_bundle(&tmp_zip, "{\"a\":1}", "[]").unwrap();
        let (s, k) = workspace_ux::import_profile_bundle(&tmp_zip).unwrap();
        assert_eq!(s, "{\"a\":1}");
        assert_eq!(k, "[]");
        let _ = std::fs::remove_file(&tmp_zip);

        assert_eq!(data_and_slides::ChartType::all_7().len(), 7);
        assert_eq!(data_and_slides::evaluate_scratchpad_line("12 * (4 + 5)"), Some(108.0));
        let slides = data_and_slides::parse_slide_deck("# One\nHello\n---\n# Two\n<!-- notes: speak fast -->\nWorld");
        assert_eq!(slides.len(), 2);
        assert_eq!(slides[1].speaker_notes, "speak fast");

        let (ssr_out, ssr_n) =
            diagnostics_and_ops::structural_search_replace("foo(x, y)", "foo($A, $B)", "bar($B, $A)").unwrap();
        assert_eq!(ssr_n, 1);
        assert_eq!(ssr_out, "bar(y, x)");
        assert!(diagnostics_and_ops::cron_matches("*/5 * * * *", 15, 10, 1, 1, 1));

        let order = diagnostics_and_ops::topological_migration_order(
            &["app".into(), "ui".into(), "core".into()],
            &[("app".into(), "ui".into()), ("ui".into(), "core".into())],
        );
        assert_eq!(order, vec!["core", "ui", "app"]);

        let mut zoom = zoom_hud_healing::UiZoomController::default();
        assert!((zoom.zoom_in() - 1.1).abs() < 0.01);
        let mut hud = zoom_hud_healing::FrameTimeHud::default();
        hud.push_frame_ms(8.3);
        assert!(hud.avg_fps() > 100.0);

        let mut cb = zoom_hud_healing::ProcessCircuitBreaker::default();
        cb.record_failure();
        cb.record_failure();
        let backoff = cb.record_failure();
        assert_eq!(cb.state, zoom_hud_healing::BreakerState::Open);
        assert!(backoff >= 2000);
        cb.record_success();
        assert_eq!(cb.state, zoom_hud_healing::BreakerState::Closed);
    }
}
