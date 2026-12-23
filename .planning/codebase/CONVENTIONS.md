---
last_mapped_commit: e18fef0756c4013d40aca4f3056776377fab3bf8
last_mapped_at: 2026-12-23
---
# Coding Conventions

**Analysis Date:** 2026-12-23

## Naming Patterns

**Files:**
- Flat `snake_case.rs` modules under `src/` (`session.rs`, `storage.rs`, `textgen.rs`), with the model split into submodules in `src/model/` (`position.rs`, `features.rs`, `error_tree.rs`, `latency.rs`, `v2.rs`, `context_lr.rs`, `explain.rs`, `eval.rs`).
- `src/model.rs` is the facade and sits next to its `src/model/` directory (no `mod.rs`). Submodules are declared in `src/model.rs` (`pub mod position;`, `mod eval;` gated by `#[cfg(test)]`).
- `src/main.rs` declares the crate modules; there are no `lib.rs` or `mod.rs` files.

**Functions:**
- `snake_case`, verb-first for actions: `insert_obs`, `all_obs`, `open_read_only`, `store_key`, `cost_usd`, `fmt_usd`, `allowed_chars` (`src/storage.rs`, `src/claude.rs`, `src/model.rs`).
- Constructors are `new` or `Type::default()`; test-only constructors are named after their role, e.g. `Store::memory()` under `#[cfg(test)]` in `src/storage.rs`.

**Variables:**
- `snake_case`; short names are common in math-heavy code (`o`, `c`, `t`, `n`, `w`), descriptive names in I/O and storage code (`session_id`, `input_tokens`, `allowed`).
- Locals often shadow the field they came from; `let km = keymap();` (`src/keymap.rs` tests).

**Types:**
- `PascalCase` structs and enums: `KeyEvent` (`src/input.rs`), `DayRow`/`UsageRow` (`src/storage.rs`), `Reply` (`src/claude.rs`), `WeaknessModel` (`src/model.rs`), `Finger` and `Out` (`src/keymap.rs`).
- Enum variants are `PascalCase` with struct-like payloads when needed: `Reply::Ok { sentences, input_tokens, output_tokens, model }` and `Reply::Err(String)` in `src/claude.rs`.
- Constants are `SCREAMING_SNAKE_CASE`: `VIEW_AHEAD`, `FADE_AHEAD`, `BUFFER_AHEAD` (`src/app.rs`), `BG`, `BG2` (colour constants via `Color32::from_rgb`), `STAGES` (`src/model.rs`).
- Name-based SQL columns mirror Rust field names in snake_case (`first_try`, `latency_ms`, `session_id` in `src/storage.rs`).

**Domain vocabulary:**
- Keep the German keyboard vocabulary as-is: `ä`, `ö`, `ü`, `ß`, `AltGr`, `Dead` (`Out::Dead` in `src/keymap.rs`). Layout names and German UI text are not translated.

## Code Style

**Formatting:**
- No `rustfmt.toml` or `.rustfmt.toml` exists. The code follows rustfmt's shape (4-space indent, trailing commas, `match`/`if` blocks) but is not normalised by it: lines longer than 100 columns are common (e.g. `src/app.rs` has 89 lines over 100 characters; `src/textgen.rs` has 34), and many one-line `if ... { a } else { b }` expressions appear (`src/storage.rs`, `DayRow::wpm`).
- Treat the surrounding file as the style guide. Keep new code in the same visual density as its neighbours.
- A few blocks use 2-space nesting inside test loops (`src/textgen.rs`, the `recovery_time_by_stage` body); do not copy that.

**Linting:**
- No clippy config file and no `[lints]` table in `Cargo.toml`. Lint suppression is done inline:
  - `#[allow(clippy::too_many_arguments)]` on the function at `src/keymap.rs:98`.
  - `#[allow(dead_code)]` on items kept for later use: `src/session.rs:37` and `:40`, `src/input.rs:211`, `src/app.rs:1300`.
- Prefer fixing the warning; only add an `#[allow]` with a reason on the same line or in a comment.
- Crate-level attributes: `src/main.rs` line 1 sets `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` so release builds have no console window.

## Import Organization

**Order (observed in `src/storage.rs`, `src/input.rs`, `src/model.rs`):**
1. Crate-internal `use crate::...` items (`use crate::model::Obs;`, `use crate::keymap::{Finger, keymap};`).
2. External crates (`use rusqlite::{Connection, OptionalExtension, params};`, `use egui::...`).
3. `std` imports (`use std::sync::mpsc::{Receiver, Sender, channel};`, `use std::path::PathBuf;`).

This is not enforced by tooling; follow the file you are editing. Multi-item imports use braces on one line (`use std::collections::{HashMap, HashSet};`, `src/model.rs`).

**Path Aliases:**
- None. Modules are referenced via `crate::` paths.

**Glob imports:**
- `use super::*;` is used in every `#[cfg(test)] mod tests` block and in a few sibling modules. Do not use glob imports in production code.

## Error Handling

**Patterns:**
- Two error styles are in use, by layer:
  - Fallible operations that reach the user return `Result<T, String>` with a German, user-readable message: `pub fn store_key(key: &str) -> Result<(), String>` (`src/claude.rs:129`), `pub fn char_ready(...) -> Result<(), String>` (`src/model.rs:614`), and the HTTP helpers `fn fetch(req: &Request) -> Result<Reply, String>` (`src/claude.rs:244`).
  - Persistence returns the `rusqlite` error type: `pub fn open() -> rusqlite::Result<Store>` (`src/storage.rs:53`).
- Errors are converted with `map_err` and `format!`, not with custom error enums or `Box<dyn Error>`:
  ```rust
  let mut resp = r.send_json(body(req)).map_err(|e| format!("Verbindung fehlgeschlagen: {e}"))?;
  let v: Value = resp.body_mut().read_json().map_err(|e| format!("Ungültige Antwort (HTTP {status}): {e}"))?;
  ```
  (`src/claude.rs:255-257`)
- Writes to the database are best-effort. Failures are discarded with `let _ =` and the function returns normally: `let _ = std::fs::create_dir_all(&dir);` (`src/storage.rs:61`), and `let _ = st.execute(params![...]);` in `insert_obs`. Keep this for non-critical persistence; do not use it where a failure must be surfaced.
- Silent fallback is required for Claude output. Any error from the API or a sentence that fails validation falls back to local text without a message (`AGENTS.md`, `src/stream.rs`).
- `unwrap()`/`expect()` in non-test code is rare: `Store::open().expect("Datenbank konnte nicht geöffnet werden")` in `src/app.rs:127` is the startup failure path. `src/claude.rs`, `src/input.rs` and `src/stream.rs` each have one more. Do not add new ones on the keystroke or generation paths.
- Let-else is used for early exits on `Result`/`Option` where no error is needed: `let Ok(tx) = self.conn.transaction() else { return };` (`src/storage.rs`).

**Panics:**
- `panic!` appears only in test-only code (e.g. the `TIPPEN_EVAL_DB` checks in `src/model/eval.rs:382-385`).

## Logging

**Framework:** None. There is no `log`, `tracing`, or logger crate in `Cargo.toml`.

**Patterns:**
- `println!` appears only inside `#[ignore]`d diagnostic tests and the eval harness (`src/model.rs` tests, `src/model/eval.rs`). Output is aggregate numbers only.
- Never log typed text or key identities (`AGENTS.md` policy). Do not add `eprintln!` in the keystroke path.
- User-visible status is put in `app` state strings, not logs: `self.claude_status = ...` and `self.banner = Some((format!(...), Instant::now()))` in `src/app.rs`.

## Comments

**Language:**
- Code comments are predominantly English (about 440 of roughly 640 comment lines contain English function words; a few are German, e.g. `src/model/explain.rs:75`). UI strings, error messages shown to the user, and the Claude prompt are German (`src/app.rs`, `src/claude.rs`).

**When to Comment:**
- Explain why, not what: the Raw Input timing rule is stated in the module doc of `src/input.rs`; the AltGr fake-LCtrl quirk is commented where it is handled (`src/session.rs:214`, `src/input.rs:142`).
- Keep the rule-level constraints from `AGENTS.md` next to the code they constrain: e.g. `// TIPPEN_DB overrides the location (used for testing without touching real data).` (`src/storage.rs:58`).

**Doc comments:**
- `///` on public items and on non-obvious private items; `//!` module headers on the core modules: `src/input.rs`, `src/storage.rs`, `src/model.rs`, `src/model/*.rs`, `src/textgen.rs`, `src/stream.rs`.
- Test functions carry a `///` description when they encode a behavioural claim, e.g. `/// Network check (no credentials, free): TLS must work and the API must answer 401.` (`src/claude.rs`) and the simulation tests in `src/model.rs`.
- No JSDoc/TSDoc equivalent; no `# Examples` doc tests exist.

## Function Design

**Size:** Most functions are short; the large files are dominated by UI layout (`src/app.rs`, 1311 lines) and by test modules. Split functions when they cross a layer boundary (e.g. `input.rs` raw-event parsing vs `session.rs` feed logic).

**Parameters:**
- Pass references for read-only data: `&Model`, `&[Obs]`, `&Request`.
- Bundle many arguments into a struct instead of growing the list. `GenCtx { allowed, shift, key_w, bigram_w, confusions, focus, targets }` in `src/textgen.rs` is the pattern; the one function that still takes many arguments is allowed explicitly (`src/keymap.rs:98`).
- Accept `impl` or concrete `std` types (`&std::path::Path`, `Option<&std::ffi::OsStr>`) rather than `String` where possible (`load_eval_db(std::env::var_os("TIPPEN_EVAL_DB").as_deref())`).

**Return Values:**
- Use `Option` for "no data yet" in the model (`latency_ms: Option<f32>`, `typed: Option<char>` in `Obs`).
- Use `Result<_, String>` for user-facing failures; use an enum for a closed set of outcomes (`Reply::Ok`/`Reply::Err`).

## Data Types and Derives

- Plain data gets `#[derive(Clone, Debug)]`; numeric or small-value types add `Copy`, `PartialEq`, `Eq`, `Default` as needed. Observed combinations (counts from grep):
  - `#[derive(Clone, Debug, Default)]`: 7 uses (e.g. `DayRow` in `src/storage.rs`)
  - `#[derive(Clone, Copy, PartialEq, Eq, Debug)]`: 4 uses
  - `#[derive(Clone, Copy, Debug)]`: `KeyEvent` in `src/input.rs`
- The Claude API key is passed as `&str` to `store_key` (`src/claude.rs:129`) and is never put in a struct that derives `Debug`; keep it that way.

## Module Design

**Exports:**
- Items are `pub` when used across modules; `pub(crate)` appears in a few places (8 occurrences in `src/`). Helpers without a caller outside their file stay private.
- The model facade (`src/model.rs`) does not re-export its submodules; callers import from `crate::model` directly (e.g. `use crate::model::{STAGES, allowed_chars};` in `src/textgen.rs` tests).

**Barrel Files:**
- None. There are no `mod.rs` or re-export modules.

**Global state:**
- State lives in owned structs (`Model`, `Store`, `Typing`). Module-level `const` holds tunables and palette values (`src/app.rs`).

## Testing-Linked Conventions

- Production code takes its dependencies as plain values so tests can build them directly: `Model::default()`, `Typing::new(1)`, `Store::memory()`; see `.planning/codebase/TESTING.md` for the test layout.
- No trait-based dependency injection is used. Where the test must replace a component, a hand-written stand-in with the same method names is defined in the test module (`FakeGen` in `src/stream.rs:290`).

## Project-Specific Rules (from `AGENTS.md`)

- Timestamp keystrokes only in `src/input.rs` (`Instant::now()` on WM_INPUT).
- Derive characters only through the table in `src/keymap.rs`; never add a second mapping.
- No async runtime, no `tokio`/`reqwest`. Use `std::thread` + `mpsc` and blocking `ureq`.
- Use `textgen::Rng` (seeded), not the `rand` crate.
- Dates with `jiff`, never UTC arithmetic by hand (`src/storage.rs` `today()` uses `jiff::ZonedDateTime::now().date()`).
- Claude requests: `anthropic-version` header, no sampling parameters, model id from the `claude_model` setting.
- The `keystroke` table is append-only; never update or delete rows.

---

*Convention analysis: 2026-12-23*
