# NAKROTH — Workspace Rules for AI Coding Agents

Target workspace: `D:\Nakroth\App` — **100% Pure Rust GPUI (`0.2.2`)** AI-First IDE & Multi-Agent Cockpit (5 Modes: `Editor · Fleet · Chat · Studio · Creator`, Abyssal Crimson & Dark Steel, Zero-Blue).

## 1. Architecture & Brand Constraints
- **100% Pure Rust**: Never add Electron, JS/TS UI runtimes, or external web frameworks to the desktop app. All scratch patchers/scripts belong strictly outside `D:\Nakroth\App`.
- **Zero-Blue Policy**: Stick strictly to Abyssal Crimson, Obsidian, and Dark Steel palette tokens in `theme_core` for defaults; in theme-adaptive views (Creator Mode, Studio Mode), ALWAYS read `ws.theme.accent_primary` / `ws.project_palette().primary` with luminance-based auto-contrast (never hardcode crimson or dark smudges that break Light/Emerald/Violet/VS Code themes).
- **Clean Public Branding**: Never mention third-party reference repo names in public release notes, user-facing copy, or changelogs.
- **Zero Mojibake & Verified Assets**: Always save Rust & locale files as clean UTF-8 without double-encoding (`â€”`, `Â·`, etc.). Every `svg().path("fluxicon/...")` or `img("brands/...")` MUST point to an existing file in `D:\Nakroth\App\assets\`.

## 2. Build, Test & Disk Hygiene
- **Always use `--release -j 2`**: Run `cargo test --release -j 2 ...` and `cargo build --release -j 2 -p nakroth`.
- **Never leave `target\debug` bloated**: Prefer `--release -j 2` for builds and tests; verify `target\debug` is cleaned up for release hygiene.
- **Smoke-boot gate**: After building `nakroth.exe`, verify with `.\target\release\nakroth.exe --smoke-boot` (expected exit `0`, `NAKROTH_SMOKE_BOOT_OK RAM: ~2.5 MB`).
- **0 warnings in workspace crates**: Fix any Rust compiler warning introduced in Nakroth crates before finishing.
- **GPUI `#[test]` Macro Pitfall**: In files importing `use gpui::*;`, NEVER use `use super::*;` inside `mod tests` (GPUI's `#[test]` shadows `core::prelude::v1::test`). Always use explicit imports + `#[::core::prelude::v1::test]`.

## 3. Large-File Editing Rule (`crates/workspace/src/lib.rs`)
- `crates/workspace/src/lib.rs` exceeds 700 KB (>17,000 lines). Never risk truncated diff previews or partial rewrites.
- Apply targeted edits via a UTF-8 Python raw-string scratch script that normalizes `\r\n -> \n`, asserts exact `count == 1` per replacement, and asserts `"[truncated for diff preview]" not in src` before writing back.

## 4. Release Staging & GitHub Policy (STRICT — NEVER VIOLATE!)
- **Mandatory 11-File 3-OS Local Staging FIRST (`D:\Nakroth\App\dist\release-v<ver>\`)**:
  - NEVER publish or upload a partial (Windows-only) release to the public repo `ShinRyu04/Nakroth`!
  - ALWAYS wait until **ALL 11 files** for all 3 operating systems are assembled and verified locally inside `D:\Nakroth\App\dist\release-v<ver>\`:
    1. `Nakroth-Setup-<ver>-x64.exe` (Windows Inno Setup installer)
    2. `Nakroth-Windows-x64-Portable.zip` (Windows portable bundle)
    3. `nakroth_<ver>_amd64.deb` (Linux Debian/Ubuntu from CI builder)
    4. `nakroth-<ver>-1.x86_64.rpm` (Linux Fedora/RHEL from CI builder)
    5. `Nakroth-<ver>-x86_64.AppImage` (Linux universal AppImage from CI builder)
    6. `Nakroth-<ver>-arm64.dmg` (macOS Apple Silicon disk image from CI builder)
    7. `Nakroth-<ver>-arm64.pkg` (macOS Apple Silicon installer from CI builder)
    8. `install.ps1` (Windows one-liner installer)
    9. `install.sh` (Linux/macOS one-liner installer)
    10. `SHA256SUMS.txt` (merged SHA-256 checksums for all 7 platform packages)
    11. `latest.json` (merged 3-OS manifest with exact `filename`, `url`, `sha256`, `size_mb` for all 7 platforms)
- **Explicit User Review Before Public Publish**: Do NOT run `gh release create`, `gh release upload`, or overwrite live `latest.json` on `ShinRyu04/Nakroth` until all 11 files are staged in `dist\release-v<ver>\` and explicitly approved by the user.
- **Repository & CI Workflow**:
  - Open-source repository (GNU AGPL-3.0): `ShinRyu04/Nakroth` (`main` branch + `.github/workflows/release.yml` for Windows, Linux, and macOS builds + `gh-pages` branch for docs/website).
- **Keep repo clean**: Never stage scratch/telemetry files (`.opencode-context.md`, `.opencode-jce/`, `.nakroth/`, `dist/`, `target/`).

## 5. Multi-Agent CLI, Connection & Driver Rules
- **Canonical Agent Keys (`acp_client::sync::agent_key_for_provider`)**: ALWAYS use `agent_key_for_provider(&kind)` (e.g. `"claude"`, `"agy"`, `"codex"`, `"opencode"`, `"gh"`, `"omp"`, `"pi"`, `"gemini"`, `"cursor-agent"`) across Settings, Editor, Fleet, Chat, Studio, and Creator. Never hardcode duplicate string mappings — disabled agents in `settings.disabled_agents` must NEVER appear anywhere.
- **Separate `OpenCode` vs `BYOK API`**: Never mix `saved_connections` BYOK models into `OpenCode` or any other CLI provider. `BYOK API` is its own isolated engine/provider with direct HTTP execution.
- **Connection per Agent & Interactive CLI Login**: `Settings › Connections › Connection per agent` dynamically lists every installed & enabled CLI agent with its official brand logo, 1-click terminal login (`launch_cli_in_terminal`, e.g. `agy acp --login`, `claude auth login`, `opencode auth login`, `codex login`, `omp login`, `gemini`, `pi`, `gh auth login`), and per-agent API connection binding (`settings.agent_connections` + `claude_connection_id` / `opencode_connection_id`).
- **Windows CLI Spawning**: Always resolve CLI executables via `persistent_agent::resolve_cli_path_cached(bin)` and build commands via `persistent_agent::build_cli_command(&bin_path)` (handles `.cmd`/`.ps1` wrappers + injects Computer Use env vars). Never spawn bare `Command::new("gemini")` / `Command::new("codex")` directly on Windows.
- **Antigravity (`agy`)**: Primary transport is persistent `agy acp --stdio` JSON-RPC 2.0 (live `session/set_model`, graceful `session/cancel`) with `stream-json` fallback. Never pass `--effort` when the model ID already encodes an effort suffix (`-low`, `-medium`, `-high`, `-xhigh`, `-max`).
- **Oh My Pi (`omp`) & Pi (`pi`)**: Primary transport is persistent `--mode rpc`. Never pass `--no-extensions` to `omp`. Valid `omp --approval-mode` values are `always-ask|always-ask-cached|write|yolo` (never `default`).
- **Cross-Provider Session Isolation & Cleanup**: Always store `external_session_provider` alongside `external_session_id`. Attach `ProcessTreeGuard` (Win32 Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`) to every persistent CLI child process and explicitly call `self.session_lanes.stop_all_lanes()` in `Drop for NakrothRootWindow`.
- **Thinking/Reasoning & BYOK Streaming Tools**: Never spawn a duplicate empty `TranscriptBlock::Thinking` card on trailing close frames. Always accumulate complete streamed BYOK assistant text before running `parse_and_execute_byok_tool_calls()`.

## 6. Universal Computer Use Bridge & Windows Shell Integration
- **Universal AI ↔ Computer Use Bridge (`crates/computer_use`)**: Starts automatically on loopback (`127.0.0.1:<port>/tool`) with exact `X-Nakroth-Token` auth, full `Content-Length` TCP read loop, `Connection: close`, 14 Win32 tools, 7 granular permissions, blocked-apps guard, and persisted `ComputerUseSettings.enabled`. Env vars (`NAKROTH_COMPUTER_USE_URL`, `NAKROTH_COMPUTER_USE_TOKEN`) and prompt prefixes are injected into every CLI agent, Multi-Agent Fleet lane, and BYOK session.
- **Native Win32 Registry Shell Integration (`win_shell_integration.rs`)**: Pure-Rust `advapi32.dll` FFI (`<2ms`, zero UAC, zero `reg.exe` spawns). `unregister_code_file_associations()` MUST check that HKCU `(Default)` equals `"Nakroth.CodeFile"` before deleting so other editors' default icons/associations are never touched.

## 7. Localization (`EN / ID / ZH`), UI Modes & Extensions
- **Full 3-Language i18n (`crates/i18n`)**: Supported locales are **English (`en`)**, **Bahasa Indonesia (`id`)**, and **Mandarin Simplified (`zh` / `中文`)**. Every new UI label across Editor, Fleet, Chat, Studio, Creator, Settings, Sidebar, and Panels MUST use `i18n::t("...")` (`locales/{en,id,zh}.yml`) or `i18n::tr("...")` (`locales/phrases_{id,zh}.json`) so switching language translates 100% of the IDE with zero mixed English.
- **Fleet Classic Default**: `session_lanes.lanes_view_active` defaults to `false`; clicking `Fleet` opens Fleet Classic, clicking `Multi-Agent (N)` opens Session Lanes.
- **Fast Non-Blocking Extensions**: `open_extension_detail_tab` uses 2-stage loading (instant text README first, background media/GIFs second) + 20-entry RAM cache (`ext_detail_cache`).
