<!-- bmad:context -->
<!-- Verified 2026-12-21 against ed50b7c plus the uncommitted src/, Cargo.toml, Cargo.lock, _bmad/. Managed by bmad-project-context; edits inside this block are replaced on refresh. Keep anything you want preserved outside the markers. -->

## Tippen

Adaptive touch-typing trainer for German QWERTZ: no lessons, the user just types, and a local weakness model (wrong keys, slow keys, problem combinations, rhythm) picks practice text that drills exactly those. Single Rust crate (edition 2024), egui/eframe 0.38 GUI, Windows only, one user. BMad is set up (`_bmad/`); its planning artifacts and tickets go to `_bmad-output/` (empty so far). Until they exist, the code is the source of truth.

## Policy

- The core must work offline with no API key; Claude (`src/claude.rs`) is an optional extra. Never make typing, text generation or the model wait on the network.
- Never log typed text or key identities, and never send them anywhere; Claude requests carry only the unlocked charset and the weak letters/pairs.
- Never store the Anthropic API key in SQLite, settings or logs; use the Windows Credential Manager (`claude::store_key`) or the `ANTHROPIC_API_KEY` env var.
- Layout scope is German QWERTZ only (incl. ä ö ü ß, AltGr, dead keys); do not add other layouts.
- Never hand-edit `_bmad/scripts/` or `_bmad/method/`; `bmad setup` overwrites them. Put skill overrides in `_bmad/custom/` via the `bmad-customize` skill, and change settings in `_bmad/config.toml` through the BMad Agent.

## Where things are

- Keystroke path: `src/input.rs` (Raw Input thread) → `src/session.rs` → `src/model.rs` (facade, `weakness_model` switch legacy/v2, unlock gate, stages) with `src/model/` (`position`, `features`, `error_tree`, `latency`, `v2`, `context_lr` (gated off), `explain`, test-only `eval` harness) → `src/textgen.rs` (context `Targets`, draws on `src/corpus.rs`) and `src/stream.rs` (preview, Claude sentence ledger); persistence `src/storage.rs`; all UI in `src/app.rs`.
- Before adding or upgrading a crate in `Cargo.toml`, read the stack research for rationale and rejected alternatives: `git show ed50b7c:.planning/research/STACK.md`. It describes an older three-crate design; where it disagrees with this block, this block wins.

## Running and verifying

- Rust ≥ 1.95 (eframe 0.38 MSRV), target `x86_64-pc-windows-msvc`.
- Run the app with `TIPPEN_DB` set to a scratch file when testing; without it the app writes into the user's real typing history under `%APPDATA%\tippen`.
- `tls_reaches_api` (needs network, expects HTTP 401), `recovery_time_by_stage` (exploratory simulation) and `prequential_vs_legacy` (eval harness; needs `TIPPEN_EVAL_DB` pointing to a copy of the DB, opened read-only) are `#[ignore]`d; run them with `cargo test -- --ignored <name>`.

## Conventions that differ from defaults

- Timestamp keystrokes only in `input.rs` (`Instant::now()` on WM_INPUT receipt); never use egui key/`Text` events, `TextEdit`, `GetMessageTime`, `WH_KEYBOARD_LL` or `ToUnicodeEx` for typing input.
- Derive characters from scancodes via the static table in `src/keymap.rs`, the single source for typed char, finger and on-screen keyboard; never add a second mapping.
- No async runtime (no tokio/reqwest); use `std::thread` + `mpsc` and blocking `ureq` on a worker thread.
- Keep ureq on native-tls with platform roots; it works behind TLS-inspecting antivirus/proxies, so don't switch to rustls.
- Use the seeded `textgen::Rng`, not the `rand` crate; the weakness model is plain Rust math, no ML frameworks or embedded LLM.
- Treat the `keystroke` table as append-only: the model is rebuilt from it at startup (`store.all_obs()`), so never update or delete its rows.
- Compute local dates (daily goal, streak) with `jiff`, never UTC or hand-rolled date math.
- Claude API: send `anthropic-version: 2026-10-21` and never `temperature`/`top_p`/`top_k` (HTTP 400; guarded by test `body_has_no_sampling_params`); the model ID is a user setting (`claude_model`), never with a date suffix; re-validate every returned sentence against the unlocked charset and fall back to local text silently on any error.
- Practice text uses post-1996 spelling only (no Gutenberg) and is NFC-normalized; `corpus.rs` is self-written, so check the license before adding any third-party source (Tatoeba German is CC BY 2.0 FR; Leipzig is unclear, CC BY vs CC BY-NC).

<!-- /bmad:context -->
