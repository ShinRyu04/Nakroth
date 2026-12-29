# Nakroth — Handoff ke Sesi Berikutnya

## Prompt Asli (dari user, lengkap)

TUGAS UTAMA — SELESAIKAN NAKROTH DENGAN KOMPATIBILITAS RSCODE SECARA MENYELURUH

Kamu melanjutkan pekerjaan pengembangan aplikasi Nakroth yang sudah berlangsung di sesi sebelumnya. Kerjakan langsung sampai seluruh target benar-benar selesai dan terverifikasi.

Jangan berhenti setelah audit, analisis, penyusunan rencana, atau implementasi sebagian.

### 1. IDENTITAS PROJECT
- Nama aplikasi: Nakroth
- Versi saat ini: 1.1.15
- Workspace: D:\Nakroth
- Cargo workspace: D:\Nakroth\App
- Platform utama: Windows x64
- Bahasa utama: Rust
- GUI: GPUI
- Shell: Windows PowerShell 5.1

REPOSITORY REFERENSI UTAMA: https://github.com/rokartur/rscode
- Commit RSCode terakhir yang diperiksa sesi sebelumnya: 01d0bc7c37148f344f2b9993c92e3807ee362325
- Versi RSCode referensi: 1.151.0.6
- Baseline lama: ca46d3a
- Periksa kembali HEAD GitHub RSCode karena kemungkinan terdapat perubahan terbaru.
- Gunakan source code asli RSCode sebagai referensi implementasi, termasuk arsitektur native Rust, Extension Host, RPC, editor, workbench, WebView, extension management, language services, debugger, terminal dan built-in extensions.
- Jangan hanya membaca README. Jangan hanya membandingkan nama fungsi. Jangan hanya menghitung jumlah RPC. Periksa implementasi dan perilaku aktual sampai ke seluruh jalur eksekusinya.

### 2. TUJUAN AKHIR
Nakroth memiliki kompatibilitas fitur dan extension seperti RSCode dan VS Code, khususnya extension yang membutuhkan JavaScript/Node.js Extension Host dan WebView2. Integrasikan seluruh kemampuan tersebut langsung ke dalam Nakroth.

Pertahankan identitas Nakroth dan semua fitur yang sudah ada: GPUI native Rust, tampilan dan branding Nakroth, Editor, Fleet, AI Agent, Chat, Session management, Model dan provider AI, MCP, Terminal, Git, Settings, Project management, fitur khusus Nakroth lainnya.

- Jangan mengganti Nakroth menjadi aplikasi Electron.
- Jangan menjadikan RSCode aplikasi terpisah.
- Jangan mengganti keseluruhan source Nakroth secara membabi buta.
- Jangan menghapus fitur yang sudah berjalan.
- Jangan menghasilkan regresi pada fitur existing.
- Ambil dan adaptasikan implementasi RSCode yang relevan ke arsitektur Nakroth dengan mempertahankan lisensi, copyright, NOTICE dan atribusi yang diperlukan.

### 3. ATURAN KERJA MUTLAK
1. Kerjakan sendiri. Jangan gunakan subagent, swarm, atau agent tambahan.
2. Langsung bekerja setelah membaca konteks. Jangan menghabiskan waktu menjelaskan rencana berkali-kali.
3. Tampilkan live TODO menggunakan update_steps sejak awal pekerjaan.
4. Pertahankan 12 TODO yang diberikan di bawah. Jangan mengganti judul, mengurangi, menghilangkan atau mengubahnya menjadi daftar pekerjaan kecil.
5. Ada 13 target asli. Activity Bar dan sidebar digabung menjadi satu baris karena panel live TODO hanya mendukung 12 baris.
6. Update status berdasarkan pekerjaan aktual. Jangan menggunakan status selesai untuk fitur yang baru diperiksa source-nya.
7. Jangan mengulang audit yang sudah dilakukan kecuali diperlukan untuk memperbaiki masalah tertentu.
8. Jangan menggunakan simulasi JavaScript atau pemeriksaan string source sebagai satu-satunya bukti fitur berfungsi.
9. Jangan menyatakan fitur selesai hanya karena cargo check berhasil.
10. Jangan membuat implementasi palsu, placeholder, dummy, empty handler, unconditional success, hardcoded response atau fallback yang berpura-pura berhasil.
11. Bila implementasi belum lengkap, lanjutkan sampai fungsi tersebut benar-benar tersambung ke runtime dan UI.
12. Jangan berhenti setiap kali menyelesaikan satu fitur. Langsung lanjutkan ke target berikutnya.
13. Jangan meminta konfirmasi untuk pekerjaan coding biasa yang sudah diperintahkan.
14. Jangan melakukan refactor besar yang tidak berkaitan dengan target.
15. Jangan menghapus perubahan existing, melakukan git reset, checkout paksa, git clean atau menghapus data pengguna.
16. Jangan menyentuh credential pribadi, akun pengguna atau instalasi extension pribadi untuk pengujian. Gunakan fixture dan profil pengujian terisolasi.
17. Gunakan Bahasa Indonesia informal untuk komunikasi. Source code dan dokumentasi teknis menggunakan Bahasa Inggris.
18. Berikan progress singkat dan konkret. Saya tidak membutuhkan ceramah, motivasi, alasan panjang atau janji berulang.
19. Jika menemui error, diagnosa akar masalah, perbaiki, verifikasi, lalu lanjutkan pekerjaan.
20. Jangan mengklaim zero bug tanpa bukti. Targetnya seluruh pengujian relevan lulus dan tidak ada regresi yang diketahui.

### 4. LIVE TODO WAJIB — JANGAN DIUBAH
Gunakan persis 12 baris berikut dalam update_steps:
1. Lengkapi VS Code Extension Host
2. Lengkapi Extension RPC
3. Verifikasi WebView2
4. Verifikasi Activity Bar dan sidebar
5. Verifikasi status bar interaktif
6. Verifikasi update dan auto-update
7. Lengkapi dekorasi editor dan Explorer
8. Lengkapi animasi dan efek kompleks
9. Lengkapi Tree View API
10. Lengkapi Authentication API
11. Integrasikan seluruh bawaan RSCode
12. Cocokkan perubahan terbaru RSCode

Status terakhir sesi sebelumnya: 1–6 in_progress, 7–8 pending, 9–10 in_progress, 11–12 pending.
Jangan reset semua menjadi pending. Jangan mengubah pekerjaan yang belum selesai menjadi done.

Tracker permanen sesi sebelumnya:
C:\Users\Zyrex\.gemini\antigravity\brain\e95e8e0a-9f9a-435b-ad8c-ba46c4eb47b1\nakroth-13-targets.md
Status saat handoff lama: 0 dari 13 target sudah terverifikasi penuh secara end-to-end pada source terbaru.

### 5. KONDISI RELEASE DAN BATASAN BUILD
Release untuk testing: D:\Nakroth\App\target\release\nakroth.exe, versi 1.1.15, x64, 71.494.144 bytes, 26 Des 2026 15:10:46 WIB, SHA256 349F05B82A8035121AC67B1A1DCCA6660E077D2861A28B63C5F7AF2609AA9952.
Banyak perubahan source dilakukan setelah EXE tersebut. JANGAN menggunakan EXE lama sebagai bukti source terbaru berfungsi.

ATURAN BUILD:
- Jangan pernah membuat build debug.
- Jangan menjalankan cargo build tanpa --release.
- Jangan membuat Release aplikasi baru sampai saya meminta.
- Jangan menimpa nakroth.exe yang sedang saya gunakan untuk testing.
- Jangan membuat folder release tambahan, EXE distribusi tambahan, ZIP, installer, atau dist.
- Jangan menjalankan aplikasi utama tanpa permintaan saya.
- Jangan melakukan git commit, git push, atau membuat GitHub Release.
- Jangan mengubah versi aplikasi tanpa perintah saya.

Gunakan cargo check profil release dan pengujian Rust terarah profil release. Binary test Cargo di folder dependensi hanya untuk pengujian terisolasi. Target directory existing: D:\Nakroth\App\target (jangan buat duplikat). Hindari pemeriksaan/kompilasi berulang tanpa perubahan relevan.

Contoh:
cd D:\Nakroth\App
cargo check --locked --offline --release --target-dir target -p nakroth -p vsix_ext -p lang -p workspace --bins --tests --message-format short

Saat saya meminta Release terbaru nanti, satu-satunya output: D:\Nakroth\App\target\release\nakroth.exe

### 6. LANGKAH PERTAMA
Sesi sebelumnya sudah berhasil menjalankan cargo check --release setelah perubahan besar Extension RPC, Tree View dan Task API. Dua kelompok pengujian native kemudian dimulai; periksa hasil akhirnya terlebih dahulu, jangan langsung mengulang apabila masih berjalan atau hasil sudah tersedia.

Log penting (di folder scratch sesi lama): type-check-01.log, type-check-02.log, type-check-tree.log, type-check-tasks.log, host-native-tests.log, native-updates-decorations.log.

Pengujian pertama: Tree View pada kedua host, status bar dan command arguments, Authentication consent, encrypted secret persistence, workspace file search, host restart, extension deactivation, command activation, file watchers, completion dan hover, WebView messages, panel visibility.

Pengujian kedua: update dan rollback VSIX, semantic version compatibility, source marker, transaction directory, WebView origin dan resource isolation, message listener timing, sidebar manifests, disabled extensions, built-in extension precedence, animated icon decoding, UTF-16 decorations, badge dan dock layout, sidebar conditions, theme inheritance, built-in translation actions.

Jika ada kegagalan, perbaiki penyebabnya. Jangan melemahkan assertion hanya agar tes lulus. Jangan melaporkan hasil sebelum membaca exit code dan jumlah tes aktual. Angka 391 tests passed dari sesi lama sudah kedaluwarsa.

### 7. BUG TERAKHIR YANG SUDAH DITEMUKAN
A. SHIFT+TAB MERUSAK VISUAL TAB WIDTH — crates/workspace/src/lib.rs (ev_state.tab_size = ev_state.indent_width(self.settings.tab_size)). Perbaiki agar tabSize mengatur lebar tampilan, indentSize mengatur spasi indentasi, outdent menghapus sesuai indentSize, visual tab width tidak berubah, undo/redo/selection/wrapping/hit testing tetap benar. Periksa crates/editor_view/src/lib.rs: indent_selection, tab_width, indent_width.

B. EDITOR OPTIONS TERTINGGAL SETELAH HOST RESTART — crates/workspace/src/extension_ui.rs: reset_side_views. Reset extension_tab_size, extension_indent_size, extension_insert_spaces, extension_line_numbers, extension_cursor_style dan kembalikan pengaturan global. Periksa crates/vsix_ext/src/node_host.rs & crates/vsix_ext/src/upstream_host/editor.rs.

C. ACTIVITY BAR DUPLICATE TITLE — grouping berdasarkan container ID (sudah diganti). Pastikan fallback saat view tersembunyi oleh when-expression tidak mencuri fokus editor, memindahkan mode aplikasi, atau membuka sidebar yang sengaja ditutup pengguna.

D. TASK EXECUTION BARU — periksa lifecycle Task API: $getTaskExecution, $executeTask, $terminateTask, $onWillStartTask, $onDidStartTask, $onDidStartTaskProcess, $onDidEndTaskProcess, $OnDidEndTask (kapitalisasi sesuai bundled host). Perhatikan race condition cancel sebelum spawn, workspace switch, host crash, proses selesai sebelum event, stale task ID, cache, approval expiry, terminal sibuk. Bundled host memakai customExecution === "customExecution" (bukan is_boolean). CustomExecution dan pseudoterminal belum lengkap. Jangan jalankan task workspace pengguna otomatis saat pengujian; pakai fixture terisolasi.

### 8–19. TARGET 1–13 (ringkasan)
1. VS Code Extension Host — crates/vsix_ext/src/node_host.rs, upstream_host/, runtime.rs, activation_events.rs, third-party/rscode/vscode-host/bootstrap-exthost.js. Periksa discovery, manifest, activation events, dependencies, enable/disable/reload/uninstall, lifecycle, crash recovery, context/globalState/workspaceState/storage/secrets/configuration/environment, commands, ESM/CommonJS, language providers, workspace trust.
2. Extension RPC — audit method yang return Empty/true/false/Null tanpa efek, tidak kirim callback/cancellation/disposal. File upstream_host/*. Perhatikan urutan dispatch. $confirmParticipantEdits tidak boleh setuju otomatis. Document diff (vendor/rscode-diff/ + upstream_host/document_diff.rs) & syntax highlighting (crates/vsix_ext/src/syntax.rs) perlu diverifikasi UTF-16, emoji, CRLF, empty, unknown language, Markdown injections, theme, coalescing, warna aktual vs TextMate.
3. WebView2 (prioritas utama) — webview_host.rs, node_host.rs, upstream_host/views.rs, workspace/src/embedded_panel*, extension_ui*, center_views.rs. createWebviewPanel, registerWebviewViewProvider, acquireVsCodeApi, postMessage dua arah, getState/setState, queued/late listeners, ES Modules/dynamic imports/CSS/font/local assets/WASM, asWebviewUri, CSP, localResourceRoots, theme sync, focus/keyboard/mouse/scroll/resize/DPI/visibility/retainContext/reload/disposal/multiple panels/isolation. Extension AI (Claude Code, Antigravity) harus tampilkan UI asli.
4–5. Activity Bar, sidebar, editor, bottom panel — dynamic Activity Bar dari viewsContainers, icon asli, container ID unik, multiple views, badge/tooltip/context keys/when-expression/enablement, left/right/secondary sidebar, bottom panel, move panel, focus, restore layout, persistence, resize/DPI/collapse, split editor groups, dirty protection, preview/pinned tabs. File workspace/src/extension_ui*, panels.rs, rail_view.rs, sidebar_views.rs, vsix_ext/src/runtime.rs.
6. Interactive Status Bar — createStatusBarItem, alignment, priority, dynamic text, codicons, tooltip, colors, a11y, command arguments, click, show/hide/dispose, progress/cancellation, language status, document selector. File statusbar_items.rs, extension_ui.rs, upstream_host/views.rs & actors_core.rs, node_host.rs.
7. Update dan Auto-update — crates/vsix_ext/src/market.rs, lib.rs, workspace/src/extension_updates.rs. Check/individual/Update All/auto-update opt-in, persist, startup/periodic/retry, semver, platform & engine compat, stable/pre-release, identity, source marker, HTTPS, download/broken VSIX, rollback, concurrent install, stale detection, preserve data, reload host, refresh UI. Interval 12 jam & retry 1 jam. Jangan otomatis ganti extension lokal tanpa sumber/izin.
8. Editor dan Explorer Decorations — decorations.rs, upstream_host/actors_views.rs & workbench.rs, workspace/src/editor_decorations.rs, extension_ui/files.rs, sidebar_views.rs, center_views.rs. createTextEditorDecorationType, setDecorations, range/before/after/inline text/inline icons/gutter/whole line/border/bg/fg/font styles/overview ruler/light-dark overrides/hover/UTF-16/FileDecorationProvider/explorer badges/tooltip/parent propagation/refresh/cancellation/disposal/stale. BUG: inline translation terpotong mengikuti lebar key asli → perbaiki layout (wrapping, caret, hit testing, selection, horizontal scroll).
9. Animasi & Efek Kompleks — Animated GIF/WebP/APNG, frame delay/sampling, memory limits, animated decoration icons. Verifikasi dengan decoder Rust & rendering GPUI aktual (bukan simulasi 32.768 timing). Frame order, durations, looping, transparency, scaling, disposal, cache invalidation, redraw, visibility, cleanup, CPU saat hidden, memory, corrupt/oversized.
10. Tree View API — workspace/src/extension_ui/tree.rs, node_host.rs, upstream_host/workbench.rs & actors_views.rs & mod.rs. Handle stability, duplicate IDs, refresh subtree, reorder, parent chain, selection restoration, lazy loading, context menu, keyboard, a11y, collapse all, numeric reveal depth, resolve cancellation, drag/drop, DataTransferItem, typed object preservation, file drops, empty/deep/large trees, stale callbacks, provider disposal. Batas 2000 visible rows & 1000 expanded nodes tanpa kehilangan item diam-diam. Checkbox/inline action tidak memicu command row.
11. Authentication API — registerAuthenticationProvider, getSession/getSessions/getAccounts/createSession/removeSession/onDidChangeSessions, account picker, consent, silent, forceNewSession, createIfNone, clearSessionPreference, multiple providers/accounts, scope validation, cancellation, revocation, unregister, restart persistence, SecretStorage. Pakai chat_core::SecretBox + Windows DPAPI. Jangan tulis token ke log/plaintext. Jangan hapus/migrasi secrets.json lama secara destruktif.
12. Built-in RSCode — third-party/rscode/builtin/. Periksa tree commit GitHub terbaru. Cek zed-support, blood, intl-peek, language packs, apache, dotenv-intellisense, liquid-glass, rscode-theme. Sumber: native/crates/zed_extensions/, native/crates/app/src/workbench/zed_code.rs, extensions/builtin/. Dukungan Zed extension.toml, language config, LSP, grammar, snippets, compound extensions, comment syntax, bracket pairs, WASM runtime, WASI, WIT, versioning, lifecycle, resource permissions, disable/uninstall, deps (wasmtime, wasmtime-wasi, vscode-languageclient 11). Native commands _zed.*. Modul lokal crates/vsix_ext/src/zed_manifest.rs & zed.rs. Eksekusi WASM belum lengkap; blood fallback `blood lsp`, MDX fallback `mdx-language-server --stdio` — pertahankan. Verifikasi Intl Peek dengan host aktual.
13. Perubahan Terbaru RSCode — bandingkan langsung dari GitHub (32 commit sejak ca46d3a; terakhir diketahui 433d51b minimap canvas reuse, 01d0bc7 release metadata). Jangan ubah versi Nakroth karena metadata RSCode. Periksa file watcher filtering, document diff worker, move detection, debug task owning folder, configured task resolution, task provider execution, inline translations, Intl Peek, block comments, Shift+Alt+A, Quick Open, non-UTF8 paths, case handling, selection, Select All viewport, Unicode/UTF-16, minimap/slider reuse, search, gitignore, editor rendering, memory, language services, TypeScript 7 / tsrs, MDX type mappings, LSP lifecycle. crates/lang/src/lsp.rs, workspace/src/ide_runtime.rs, performance/services.rs & details.rs. LSP sudah diubah dari satu client ke map per server binary dengan document tracking & pending init; periksa multi-server, sync, workspace changes, restart, shutdown, completion/hover/definition/diagnostics, stale rejection, live unsaved buffers.

### 20. REFERENSI DAN CACHE SESI SEBELUMNYA
Conversation ID: e95e8e0a-9f9a-435b-ad8c-ba46c4eb47b1
Artifact dir: C:\Users\Zyrex\.gemini\antigravity\brain\e95e8e0a-9f9a-435b-ad8c-ba46c4eb47b1\
Referensi: nakroth-13-targets.md, nakroth-extension-release.md, nakroth-audit.md
Scratch: ...\scratch\ (rscompare\, rscode-cee4dce...tree.json, verify-editor-options-nk.cjs, verify-nk-virtual.cjs, tree-lifecycle-nk.cjs, task-bridge-nk.cjs, editor-options-nk.cjs, wire-workspace-trust.cjs, lsp-routing-v2.cjs [PATCH — jangan jalankan ulang], apply6.cjs)
CATATAN SESI INI: artifact dir & scratch TIDAK ADA di mesin ini. Lanjutkan dari source aktual & GitHub RSCode.

### 21. METODE VERIFIKASI WAJIB
Bandingkan perilaku dgn RSCode → identifikasi celah → reproduksi terarah → perbaiki akar → verifikasi jalur eksekusi → tes relevan → cek regresi → catat bukti → update TODO → lanjut.
Bedakan jelas: source diperiksa / diimplementasikan / Rust type check / JS simulation / native unit test / integration test / GPUI runtime / WebView2 runtime / extension compatibility. Jangan campur jadi klaim selesai.
Gunakan pengujian native existing. Probe GPUI terisolasi: crates/workspace/src/extension_ui/gpui_probe.rs, test `status_command_docks_and_moves_one_live_webview` (environment disposable, cek batasan dulu). Tambahkan tes regresi terarah jika perlu. Prioritaskan bukti end-to-end: Extension → Host → RPC → Native Rust Handler → GPUI/WebView2 → Feedback → Extension terima hasil benar.

### 22. KRITERIA SELESAI
Seluruh 13 target ditangani, 12 TODO punya bukti sesuai, Extension Host jalankan extension didukung, RPC penting tersambung implementasi aktual, WebView2 dua arah, extension AI tampilkan UI, Activity Bar/sidebar/panel pindah/status bar klik/marketplace update/decorations/animasi/Tree View/Auth/built-in/perubahan terbaru berfungsi, tes aktual lulus, tidak ada error kompilasi, tidak ada regresi diketahui. Catat blocker spesifik bila ada dan lanjutkan pekerjaan lain.

### 23. FORMAT KOMUNIKASI
Bahasa Indonesia informal, progress singkat konkret, tanpa ceramah/audit berulang/klaim selesai sebelum verifikasi. Akhir pekerjaan laporkan: status 13 target, fitur benar-benar berfungsi, hasil pengujian aktual (passed/failed/skipped), masalah tersisa, perbedaan vs RSCode, status source terbaru vs EXE lama. JANGAN BUAT RELEASE BARU SAMPAI DIMINTA.

### 24. PERINTAH EKSEKUSI
Tampilkan 12 live TODO, baca tracker & hasil pengujian native terakhir, periksa source aktual, perbaiki kegagalan tes, perbaiki bug Shift+Tab & editor options setelah restart, lanjutkan seluruh target Extension Host/RPC/WebView2/Activity Bar/sidebar/status bar/update/decorations/animasi/Tree View/auth/built-in/perubahan terbaru RSCode. Kerjakan mandiri berkelanjutan, jangan mulai dari nol, jangan hanya rencana, jangan kurangi cakupan, jangan berhenti setelah satu-dua perbaikan. LANGSUNG KERJAKAN SAMPAI SELURUH TARGET TERCAPAI DAN TERVERIFIKASI. (Catatan: user terakhir meminta menghentikan sesi ini dan melanjutkan di sesi lain.)

---

## Ringkasan Pekerjaan Sesi Ini (untuk kelanjutan)

**Selesai & terverifikasi**
1. `cargo check --locked --offline --release --target-dir target -p nakroth -p vsix_ext -p lang -p workspace --bins --tests --message-format short` → **PASSED** (44.63s).
2. Fix tes DAP gagal `debugger::tests::stdio_launch_waits_for_initialization_and_tracks_nondefault_thread`:
   - Akar: harness menyetel `NO_COLOR=1` + `FORCE_COLOR=3`, sehingga Node child emit warning stderr sebelum response `initialize` DAP.
   - Perbaikan: `crates/vsix_ext/src/debugger.rs:300-305` tambah `.env_remove("NO_COLOR").env_remove("FORCE_COLOR")` pada `Command::new(adapter)`.
   - Hasil `cargo test --locked --offline --release --target-dir target -p vsix_ext --lib` → **118 passed, 0 failed, 0 ignored** (sebelumnya 117 passed / 1 failed).
3. Cek HEAD GitHub RSCode: `d1ac34453257ca19e6d6c6ac5ca5ba4bd8fef309`, 6 commit di atas `01d0bc7` (`408c9e2`, `e7cd59b`, `40e69ed`, `ae794fb`, `6fdd17d`, `d1ac344`). Semua CI/docs/test/benchmark — **tak ada perubahan fungsional yang perlu diadaptasi**; satu-satunya patch kode (`task_service.rs`) hanya perbaikan determinisme test scheduler.
4. Verifikasi Bug A (Shift+Tab) & Bug B (editor options setelah host restart) → **sudah diperbaiki di source**:
   - `crates/workspace/src/lib.rs:22026` + `crates/editor_view/src/lib.rs:613` tes `outdent_respects_indent_size_without_changing_tab_width` lolos.
   - `crates/workspace/src/extension_ui.rs:592-597` reset 5 override; tes `editor_options_only_override_requested_fields_on_both_hosts` & `gpui_probe.rs:299` lolos.
5. Lengkapi built-in dari upstream `d1ac344`:
   - `third-party/rscode/builtin/blood/{Cargo.toml,Cargo.lock,src/lib.rs}`
   - `third-party/rscode/builtin/intl-peek/{extension.test.ts,lib.test.ts}`
   - Atribusi lisensi sudah lengkap di `third-party/rscode/NOTICE.txt` & `third-party/rscode/builtin/NOTICE.txt`.

6. `cargo test --locked --offline --release --target-dir target -p workspace -p editor_view --lib` → **181 passed, 0 failed, 3 ignored** (selesai setelah permintaan berhenti; 3 ignored = tes GPUI/desktop yang butuh environment khusus, termasuk `status_command_docks_and_moves_one_live_webview`).

**Belum selesai / dilanjutkan sesi next**
- (tidak ada tes yang tertinggal dari sesi ini; lanjut ke verifikasi runtime/GPUI/WebView2 end-to-end)
- **0/12 TODO done** — belum ada target yang dibuktikan end-to-end (runtime/GPUI/WebView2).
- Celah yang belum ditangani sesi ini: Task API race condition & CustomExecution/Pseudoterminal (`upstream_host/tasks.rs`), audit RPC placeholder, WebView2 runtime, Activity Bar/sidebar/status bar runtime, inline translation decoration terpotong, animasi decoder GPUI, Tree View detail, Authentication detail, Zed WASM execution, LSP multi-server, 12 TODO status.

**Catatan lingkungan penting**
- Tool todos yang tersedia: `mcp_602fae580f58` (`todo`); `todowrite` TIDAK ada. `todo` hanya mengizinkan **1 task `in_progress`** (`start` menerima satu task).
- Harness men-set `NO_COLOR=1` + `FORCE_COLOR=3`; Node child process emit `Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.` ke stderr — ganggu tes berbasis child process (sudah dimitigasi di `DapStdioClient::start`, waspadai tempat lain).
- Artifact dir lama (`C:\Users\Zyrex\.gemini\antigravity\brain\e95e8e0a...`) dan `scratch\` **tidak ada** di mesin ini.
- Git status: 85 perubahan (56 modified + 29 untracked) dari sesi sebelumnya, jangan di-reset/clean.
- `nakroth.exe` di `target/release/` tetap versi 1.1.15 tanggal 26 Des 2026 15:10 (tidak disentuh, sesuai aturan).
- Probe GPUI `status_command_docks_and_moves_one_live_webview` memakai `env_clear()` + profil disposable di `%TEMP%\nk-dock-<uuid>` → aman, tidak menyentuh data pribadi.
