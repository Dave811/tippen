---
last_mapped_commit: e18fef0756c4013d40aca4f3056776377fab3bf8
last_mapped_at: 2026-12-23
---
# Technology Stack

**Analysis Date:** 2026-12-23

## Languages

**Primary:**
- Rust, edition 2024 - all application code in `src/` (`src/main.rs`, `src/app.rs`, `src/model.rs`, `src/model/*.rs`, `src/storage.rs`, `src/claude.rs`, `src/input.rs`, `src/keymap.rs`, `src/textgen.rs`, `src/corpus.rs`, `src/stream.rs`, `src/session.rs`)

**Secondary:**
- None detected. No scripts, no frontend code, no SQL files outside string literals in `src/storage.rs`.

## Runtime

**Environment:**
- Native Windows desktop executable, no interpreter or VM. Target `x86_64-pc-windows-msvc` (per `AGENTS.md`).
- Minimum Rust version: 1.95 (stated in `AGENTS.md`, driven by eframe 0.38 MSRV). Not enforced in `Cargo.toml` (no `rust-version` field).
- No async runtime. Concurrency uses `std::thread` and `std::sync::mpsc` (e.g. the Raw Input thread in `src/input.rs`, the Claude worker in `src/claude.rs`).

**Package Manager:**
- Cargo (no version pinned; no `rust-toolchain` or `rust-toolchain.toml` file present)
- Lockfile: present - `Cargo.lock` (486 `[[package]]` entries, committed)

**Build profiles (from `Cargo.toml`):**
- `[profile.dev.package."*"]` `opt-level = 2` (dependencies optimized in dev builds)
- `[profile.release]` `lto = "thin"`, `codegen-units = 1`

## Frameworks

**Core:**
- eframe `0.38.0` (locked) - native window and app loop; `src/main.rs` calls `eframe::run_native`. Uses eframe's default features, which enable the `wgpu` renderer (glow is not enabled in `Cargo.toml`).
- egui `0.38.0` (locked) - immediate-mode UI; all screens live in `src/app.rs`.
- egui_plot `0.39.0` (locked) - bar/line plotting, used in `src/app.rs` (cost plot around line 578-582).

**Testing:**
- Built-in `cargo test` harness. `#[cfg(test)]` unit tests live beside the code (e.g. `src/claude.rs`, `src/storage.rs`, `src/model.rs`). No separate test framework crate.
- Ignored tests run with `cargo test -- --ignored <name>` (see `AGENTS.md`).

**Build/Dev:**
- Cargo only. No build scripts (`build.rs`) detected, no CI configuration (`.github/` absent).

## Key Dependencies

**Critical (direct, from `Cargo.toml`):**
- `eframe = "0.38"` / `egui = "0.38"` / `egui_plot = "0.39"` - GUI stack (locked 0.38.0 / 0.38.0 / 0.39.0)
- `rusqlite = { version = "0.44", features = ["bundled"] }` (locked 0.44.0) - SQLite persistence; `bundled` compiles SQLite in via `libsqlite3-sys` 0.41.0 (locked), no system SQLite needed
- `windows = { version = "0.61", features = [...] }` (locked 0.61.3) - Win32 bindings for Raw Input, credential storage and window message handling. Features enabled: `Win32_Foundation`, `Win32_UI_Input`, `Win32_UI_Input_KeyboardAndMouse`, `Win32_UI_WindowsAndMessaging`, `Win32_System_LibraryLoader`, `Win32_System_Threading`, `Win32_Graphics_Gdi`, `Win32_Security`, `Win32_Security_Credentials`
- `ureq = { version = "3.6", default-features = false, features = ["json", "gzip", "native-tls-no-default"] }` (locked 3.6.0) - blocking HTTP client for the Claude API; TLS via native-tls (Windows SChannel) with the platform verifier, see `src/claude.rs` `agent()`
- `jiff = "1"` (locked 1.1.1) - local date handling (`src/storage.rs` `today()`, daily goal and streak logic)
- `serde_json = "1"` (locked 1.0.157) - Claude request/response bodies (`src/claude.rs`) and JSON settings payloads
- `directories = "6"` (locked 6.0.0) - resolves the per-user data directory (`ProjectDirs::from("", "", "tippen")`, `src/storage.rs` `Store::open`), i.e. `%APPDATA%\tippen` on Windows

**Infrastructure / transitive (notable locked versions):**
- `native-tls` 0.2.18 - TLS backend for ureq (SChannel on Windows)
- `libsqlite3-sys` 0.41.0 - bundled SQLite build for rusqlite
- `winit` 0.30.13 - windowing under eframe
- `wgpu` 30.0.2 - GPU backend pulled in by eframe's default `wgpu` feature
- `glow` 0.17.0 and `glutin` - present in the lock (pulled in by eframe/egui-winit), not selected as the renderer by this crate
- `windows` 0.62.2 - second Windows binding version in the lock, pulled in by transitive dependencies; the crate itself uses 0.61.3

**Explicitly not used (per `AGENTS.md` policy):**
- No async runtime (no tokio), no reqwest, no rustls (ureq must stay on native-tls with platform roots)
- No `rand` crate; randomness comes from the seeded `textgen::Rng` in `src/textgen.rs`
- No ML framework and no embedded LLM; the weakness model is plain Rust in `src/model.rs` and `src/model/`

## Configuration

**Environment variables read by the code:**
- `ANTHROPIC_API_KEY` - optional Claude API key; read in `src/claude.rs` (`env_key_present`, `resolve_auth`). Value is never stored by the app.
- `TIPPEN_DB` - overrides the SQLite file path; read in `src/storage.rs` `Store::open` (default `%APPDATA%\tippen\tippen.db`)
- `TIPPEN_EVAL_DB` - path to a read-only copy of a DB for the evaluation tests; read in `src/model.rs` and `src/model/eval.rs`

**Persistent settings (stored in SQLite, not in files):**
- `settings` table (`key TEXT PRIMARY KEY, value TEXT`) in `src/storage.rs`, accessed via `Store::get` / `Store::set`
- `claude_model` key holds the Claude model ID (default `claude::DEFAULT_MODEL` = `claude-opus-5-5`, `src/claude.rs`, edited in `src/app.rs`)

**Secrets:**
- Claude API key: Windows Credential Manager, generic credential target `tippen/anthropic-api-key` (`src/claude.rs` `store_key`, `read_key`, `delete_key`, constant `CRED_TARGET`). Never in SQLite, settings or logs.

**Build:**
- `Cargo.toml` (edition 2024, release profile with thin LTO)
- `Cargo.lock` (committed)
- `.gitignore`: `/target` and `.claude/worktrees/`
- No `rust-toolchain*`, no `.cargo/config*`, no `rustfmt.toml` or `clippy.toml` detected

## Platform Requirements

**Development:**
- Windows (the app depends on Win32 Raw Input, Credential Manager and SChannel; `windows` crate, `std::os::windows` usage in `src/claude.rs`)
- Rust toolchain >= 1.95 with MSVC target `x86_64-pc-windows-msvc`
- No Linux or macOS support in code paths (Win32 calls are unconditional)

**Production:**
- Single-user local Windows desktop application. Distributed as a built executable; no packaging, installer or deployment configuration is in the repository.
- Runtime data: `%APPDATA%\tippen\tippen.db` (SQLite, WAL mode per `src/storage.rs`)

---

*Stack analysis: 2026-12-23*
