# Contributing to Nakroth

Nakroth is open source under the **GNU Affero General Public License v3.0 (AGPL-3.0)**, and **contributions are warmly welcome!** Whether you want to fix a bug, improve Linux/macOS parity, add a translation, expand Creator Mode labs, or build new native viewers, we would love to build and evolve Nakroth together with you.

---

## Quick Start (Build from Source)

### Prerequisites
- **Rust** (`stable` toolchain via [rustup](https://rustup.rs/))
- **Git**
- **Platform GPU / system dependencies**:
  - **Windows 10/11 (x64)**: Visual Studio Build Tools (MSVC) + Direct3D 11 GPU
  - **Linux (x86_64)**:
    ```sh
    sudo apt install build-essential pkg-config clang cmake libssl-dev \
      libvulkan-dev libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev \
      libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
      libfontconfig1-dev libfreetype6-dev libasound2-dev
    ```
  - **macOS (Apple Silicon)**: Xcode Command Line Tools (`xcode-select --install`)

### Build, Test & Run
```sh
git clone https://github.com/ShinRyu04/Nakroth.git
cd Nakroth

# Run workspace tests
cargo test --release -j 2 --workspace

# Build release binary
cargo build --release -j 2 -p nakroth

# Verify smoke boot (~2.6 MB RAM)
./target/release/nakroth --smoke-boot

# Launch Nakroth
./target/release/nakroth
```

---

## Workspace Architecture (31 Pure-Rust Crates)

- `crates/nakroth`: desktop executable, embedded assets (`RustEmbed`), CLI entry & smoke boot
- `crates/workspace`: main GPUI workbench (4 modes: `Editor`, `Fleet`, `Chat`, `Creator`, panels, terminal, settings, viewers)
- `crates/acp_client`: persistent multi-CLI AI drivers (`claude`, `agy`, `omp`, `opencode`, `codex`, `pi`, `gemini`, `gh`, BYOK)
- `crates/agent_panel`: chat transcript reducer, mascot sprite animator, embedded audio packs
- `crates/fleet_core`: multi-agent orchestration, isolated Git worktrees, collision radar
- `crates/computer_use`: Universal AI ↔ Desktop Automation loopback bridge
- `crates/editor_core`, `crates/editor_view`, `crates/lang`: rope buffer, Tree-sitter highlighting, GPU editor
- `crates/i18n` & `locales/`: 6-language UI localization (`en`, `id`, `zh`, `vi`, `th`, `ja`)
- `crates/power_studios` & `crates/flux_viewers`: lazy-loaded native studios & binary/data viewers
- `crates/vsix_ext`, `crates/collab_relay`, `crates/host`, `crates/storage`, `crates/theme_core`

See [AGENTS.md](AGENTS.md) for architecture, Zero-Blue palette, and code quality conventions.

---

## Great Areas to Contribute

- **Cross-OS Parity**: macOS Accessibility & Linux X11/Wayland backends for the Computer Use Bridge
- **Translations (`locales/`)**: refine existing `EN / ID / 中文 / VI / TH / JA` packs or add new languages
- **AI Agent Drivers (`crates/acp_client`)**: support additional coding CLIs and structured streaming protocols
- **Creator Mode & Native Studios**: new pure-Rust creative labs, exporters, and viewers
- **LSP / DAP & Editor Ergonomics**: language server presets, Vim motions, keymap profiles
- **Bug Fixes, Performance & Tests**: faster rendering, lower memory, tighter edge-case coverage

---

## Pull Request Checklist

1. Fork `ShinRyu04/Nakroth` and create a focused feature/fix branch (`feat/...` or `fix/...`).
2. Keep the desktop app **100% Pure Rust + GPUI** (no Electron/Chromium runtimes).
3. Run tests and verify zero compiler warnings:
   ```sh
   cargo test --release -j 2 --workspace
   cargo clippy --release --no-deps -j 2 -p workspace -p nakroth -- -A clippy::all -W clippy::correctness -W clippy::suspicious
   ```
4. Open a Pull Request describing what changed, why, and how you tested it (screenshots/clips welcome!).

---

## License Agreement

By contributing to Nakroth, you agree that your contributions will be licensed under the **GNU Affero General Public License v3.0 (AGPL-3.0)** as specified in [LICENSE](LICENSE).
