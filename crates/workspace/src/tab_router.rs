use power_studios::PowerStudioKind;
use std::path::Path;

/// Universal Tab Router (Fase 114): maps any workspace file path to its dedicated native viewer or studio.
pub fn route_path_to_viewer_hint(path: &Path) -> &'static str {
    let fname = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if fname.starts_with(".env") {
        return "studio.env_vault";
    }
    if fname == "openapi.json" || fname == "openapi.yaml" || fname == "swagger.json" {
        return "studio.openapi_er";
    }
    if fname.ends_with("-strip.png") {
        return "studio.media_inspectors";
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "db" | "sqlite" | "sqlite3" | "db3" => "viewer.sqlite",
        "csv" | "tsv" => "viewer.csv_table",
        "exe" | "dll" | "so" | "dylib" | "elf" | "wasm" | "bin" => "viewer.hex_binary_re",
        "apk" => "studio.cloud_k8s_adb",
        "zip" | "vsix" | "jar" => "viewer.zip_archive",
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "ico" | "bmp" => "viewer.image",
        "flux" => "viewer.fluxdoc",
        "ipynb" => "viewer.notebook",
        "http" | "rest" => "studio.http_api",
        "har" | "pcap" | "pcapng" => "studio.diag_ops",
        "folded" | "cpuprofile" | "lcov" | "info" => "studio.perf_cov_bench",
        "hlsl" | "wgsl" | "glsl" | "wav" | "ogg" | "ttf" | "otf" | "svg" => {
            "studio.media_inspectors"
        }
        "prisma" | "sql" => "studio.openapi_er",
        "md" | "markdown" => "viewer.markdown_preview",
        _ => "viewer.code_editor",
    }
}

/// Maps any Omni-Command Palette `studio.*` action ID to its `PowerStudioKind` (Fase 113–114).
pub fn route_studio_command(action_id: &str) -> Option<PowerStudioKind> {
    match action_id {
        "studio.http_api" | "studio.http.import_curl" | "studio.graphql" => {
            Some(PowerStudioKind::HttpApiStudio)
        }
        "studio.db_explain" | "studio.db.connections" | "studio.db.index_advisor" => {
            Some(PowerStudioKind::DatabaseExplainStudio)
        }
        "studio.docker" | "studio.docker.containers" | "studio.docker.images" => {
            Some(PowerStudioKind::DockerCockpit)
        }
        "studio.env_vault" | "studio.env.diff" | "studio.env.secret_scan" => {
            Some(PowerStudioKind::EnvVaultGuard)
        }
        "studio.port_tunnels" | "studio.ssh.tunnel" | "studio.dev_tunnel" => {
            Some(PowerStudioKind::PortTunnelManager)
        }
        "studio.cyberchef"
        | "studio.cyberchef.jwt"
        | "studio.cyberchef.regex"
        | "studio.cyberchef.json_rust" => Some(PowerStudioKind::CyberChefLab),
        "studio.codelens" | "studio.complexity" => Some(PowerStudioKind::CodeLensComplexity),
        "studio.binary_re" | "studio.binary.entropy" | "studio.binary.strings" => {
            Some(PowerStudioKind::BinaryReSuite)
        }
        "studio.sast_cvss" | "studio.sast.scan" | "studio.cvss_calc" => {
            Some(PowerStudioKind::SastSecurityAuditor)
        }
        "studio.dep_audit" | "studio.dep.notices" => {
            Some(PowerStudioKind::DependencyLicenseAuditor)
        }
        "studio.rag_fts5" | "studio.rag.reindex" => Some(PowerStudioKind::RagFts5Index),
        "studio.memory_bank" | "studio.memory.learn" => Some(PowerStudioKind::AgentMemoryBank),
        "studio.model_arena" | "studio.arena.race" => Some(PowerStudioKind::MultiModelArena),
        "studio.perf_cov_bench"
        | "studio.coverage.lcov"
        | "studio.flamegraph"
        | "studio.benchmarks" => Some(PowerStudioKind::CoverageFlamegraphBench),
        "studio.openapi_er" | "studio.openapi.mock" | "studio.er_diagram" => {
            Some(PowerStudioKind::OpenApiMockAndEr)
        }
        "studio.cloud_k8s_adb"
        | "studio.github.prs"
        | "studio.k8s.pods"
        | "studio.adb.devices"
        | "studio.apk.inspect" => Some(PowerStudioKind::CloudK8sAdbCockpit),
        "studio.media_inspectors"
        | "studio.shader"
        | "studio.audio_waveform"
        | "studio.font_svg" => Some(PowerStudioKind::ShaderAudioFontMedia),
        "studio.authoring_tools"
        | "studio.prompt_library"
        | "studio.redline"
        | "studio.theme_builder"
        | "studio.i18n_matrix" => Some(PowerStudioKind::PromptThemeI18nStudio),
        "studio.zen_profile"
        | "studio.profile_export"
        | "studio.onboarding"
        | "studio.pomodoro" => Some(PowerStudioKind::ZenProfileOnboarding),
        "studio.data_adr_slides"
        | "studio.dataframe_charts"
        | "studio.adr_ledger"
        | "studio.slide_presenter"
        | "studio.scratchpad" => Some(PowerStudioKind::DataFrameChartAdrSlides),
        "studio.diag_ops"
        | "studio.git_bisect"
        | "studio.ast_ssr"
        | "studio.har_pcap"
        | "studio.cron_runner"
        | "studio.disk_hygiene"
        | "studio.code_migration" => Some(PowerStudioKind::BisectSsrHarCronHygiene),
        "studio.hud_healing" | "studio.self_healing" | "studio.circuit_breaker" => {
            Some(PowerStudioKind::PerfHudAndSelfHealing)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::path::PathBuf;

    fn workspace_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf()
    }

    #[test]
    fn omni_command_palette_has_120_plus_unique_actions() {
        let cmds = search_ui::builtin_palette_commands();
        assert!(
            cmds.len() >= 120,
            "Expected >= 120 Omni-Command Palette commands, got {}",
            cmds.len()
        );
        let mut seen = HashSet::new();
        for (title, id, _) in &cmds {
            assert!(!title.is_empty());
            assert!(seen.insert(*id), "Duplicate command ID in palette: {id}");
        }
    }

    #[test]
    fn universal_tab_router_covers_all_22_studios_and_all_file_types() {
        for &kind in PowerStudioKind::all() {
            assert_eq!(route_studio_command(kind.command_id()), Some(kind));
        }
        let samples = [
            ("app.sqlite", "viewer.sqlite"),
            ("metrics.csv", "viewer.csv_table"),
            ("nakroth.exe", "viewer.hex_binary_re"),
            ("release.apk", "studio.cloud_k8s_adb"),
            ("ext.vsix", "viewer.zip_archive"),
            ("api.http", "studio.http_api"),
            (".env.local", "studio.env_vault"),
            ("openapi.json", "studio.openapi_er"),
            ("capture.har", "studio.diag_ops"),
            ("trace.folded", "studio.perf_cov_bench"),
            ("shader.wgsl", "studio.media_inspectors"),
            ("db-doze-strip.png", "studio.media_inspectors"),
            ("README.md", "viewer.markdown_preview"),
            ("main.rs", "viewer.code_editor"),
        ];
        for (file, expected) in samples {
            assert_eq!(route_path_to_viewer_hint(Path::new(file)), expected);
        }
    }

    #[test]
    fn zero_stub_and_zero_forbidden_blue_audit_gate() {
        let root = workspace_root();
        let forbidden_blues = ["#007ACC", "#007acc", "#3b82f6", "#2563eb"];
        let scan_dirs = [
            root.join("crates/power_studios/src"),
            root.join("crates/ui/src"),
            root.join("crates/theme_core/src"),
        ];
        for dir in scan_dirs {
            let rd = std::fs::read_dir(&dir).unwrap();
            for entry in rd.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) != Some("rs") {
                    continue;
                }
                let src = std::fs::read_to_string(&p).unwrap();
                let prod_part = src.split("#[cfg(test)]").next().unwrap_or(&src);
                assert!(
                    !prod_part.contains("todo!(") && !prod_part.contains("unimplemented!("),
                    "Stub macro found in {}",
                    p.display()
                );
                for hex in forbidden_blues {
                    assert!(
                        !prod_part.contains(hex),
                        "Forbidden blue brand color {hex} found in {}",
                        p.display()
                    );
                }
            }
        }
    }

    #[test]
    fn mascot_and_voice_asset_integrity_and_no_vfx_regression_gate() {
        let root = workspace_root();
        // Verify all 6 rebuilt Dimension Breaker sprite strips exist
        for strip in [
            "db-doze-strip.png",
            "db-typing-strip.png",
            "db-think-strip.png",
            "db-celebrate-strip.png",
            "db-plead-strip.png",
            "db-worry-strip.png",
        ] {
            let p = root.join("assets/mascot").join(strip);
            assert!(p.is_file(), "Missing mascot strip: {}", p.display());
        }
        // Verify all 27 Yuki Kaji JP + 21 Default Nakroth AoV voice WAVs exist
        for (_, rel) in agent_panel::sound::YUKI_KAJI_27_LINES {
            let p = root.join("assets").join(rel);
            assert!(p.is_file(), "Missing Yuki Kaji voice WAV: {}", p.display());
        }
        for (_, rel) in agent_panel::sound::NAKROTH_AOV_21_LINES {
            let p = root.join("assets").join(rel);
            assert!(p.is_file(), "Missing AoV voice WAV: {}", p.display());
        }
        // User preference non-regression: NO foreground skill VFX / cut-in overlay!
        assert!(!root.join("crates/workspace/src/dimension_vfx.rs").exists());
        assert!(!root.join("assets/vfx").exists());
    }
}
