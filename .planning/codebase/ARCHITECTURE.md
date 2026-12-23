---
last_mapped_commit: e18fef0756c4013d40aca4f3056776377fab3bf8
last_mapped_at: 2026-12-23
---
<!-- refreshed: 2026-12-23 -->
# Architecture

**Analysis Date:** 2026-12-23

## System Overview

```text
┌──────────────────────────────────────────────────────────────────────────┐
│                  UI thread: eframe/egui frame loop                       │
│   `src/app.rs` App::ui (1226) → handle_event (359) → views               │
├──────────────────┬──────────────────────┬───────────────────────────────┤
│  Keystroke path  │  Text generation     │  Optional Claude extra         │
│  `src/session.rs`│  `src/textgen.rs`    │  `src/claude.rs` Worker        │
│  Typing::feed    │  `src/stream.rs`     │  `src/stream.rs` ClaudeLedger  │
├──────────────────┴──────────┬───────────┴───────────────────────────────┤
│  Weakness model facade      │                                           │
│  `src/model.rs` (Model)     │                                           │
│   ├─ `src/model/v2.rs` (V2) │  `src/model.rs` legacy Stat/Gate counters  │
│   └─ explain / features /   │                                           │
│      error_tree / latency   │                                           │
├─────────────────────────────┴───────────────────────────────────────────┤
│  Persistence: `src/storage.rs` (Store, rusqlite, SQLite file)            │
└──────────────────────────────────────────────────────────────────────────┘
        ▲                                             ▲
        │ mpsc::Receiver<KeyEvent>                    │ mpsc::Receiver<Reply>
┌───────┴─────────────────────────┐        ┌──────────┴─────────────────────┐
│ Raw Input thread                │        │ Claude worker thread           │
│ `src/input.rs` imp::run         │        │ `src/claude.rs` Worker::start  │
│ thread "tippen-raw-input"       │        │ thread "tippen-claude"         │
└─────────────────────────────────┘        └────────────────────────────────┘
```

Single crate, single process, Windows only. The UI thread owns all mutable application state (`App`). Two background threads exist, both connected by `std::sync::mpsc` channels; neither touches `App` directly.

## Pattern Overview

**Overall:** Monolithic single-process desktop app. Immediate-mode GUI (egui/eframe 0.38) with a central `App` struct that owns every subsystem, plus a facade-style weakness model. No async runtime.

**Key Characteristics:**
- All state lives in `App` (`src/app.rs` line 62); the frame loop (`impl eframe::App for App`, `src/app.rs` line 1225) drains channels and dispatches each event synchronously.
- Keystrokes are captured on a dedicated Win32 Raw Input thread (`src/input.rs`), timestamped on receipt with `Instant::now()`, and forwarded only while a window of this process is in the foreground.
- The weakness model is never persisted as state: `Model::default()` is rebuilt at startup by replaying every row of the `keystroke` table (`src/app.rs` lines 128-131).
- Two weakness models run side by side. `Model::observe` (`src/model.rs` line 271) always feeds both the V2 facade and the legacy counters; the `weakness_model` setting only chooses which one answers queries (`src/model.rs` lines 337-340 and following). Switching modes needs no replay.
- Text is generated lazily to keep a look-ahead buffer; the buffer is re-targeted after mistakes and word completions (`App::retarget`, `src/app.rs` line 256).
- The core loop works fully offline. Claude is an optional, off-thread extra that is never awaited by typing or generation.

## Layers

**Input capture (OS boundary):**
- Purpose: turn Windows Raw Input keyboard messages into `KeyEvent`s with receipt timestamps.
- Location: `src/input.rs`
- Contains: `KeyEvent` (line 12), `Capture` (line 21), `start` (line 27), `imp` module with `run` (line 162) and `handle` (line 138), plus `caps_lock_on` and `german_layout` system checks.
- Depends on: `windows` crate (Raw Input, window creation), `egui::Context` for repaint requests.
- Used by: `App::new` (`src/app.rs` line 175 area, via `input::start`) and `App::ui` (drains `capture.rx`).
- Notes: the message-only window is created with `HWND_MESSAGE`; the per-thread `STATE` is a `thread_local!` (`src/input.rs` line 81-82). Foreign keystrokes are dropped inside `handle` (line 138 area) before leaving the thread.

**Keystroke scoring:**
- Purpose: decide whether a press is correct, what was typed (including Shift, AltGr and dead keys), and build the observation row.
- Location: `src/session.rs`
- Contains: `Typing` (line 44), `Feed` (line 28), `WordDone` (line 21), `Mark` (line 12), `Typing::feed` (line 218).
- Depends on: `src/keymap.rs` (`keymap()`, line 229; `Keymap::output`, line 245), `src/model.rs` (`Obs`, `PAUSE_MS`).
- Used by: `App::handle_event` (`src/app.rs` line 359) and `App::end_session`.
- Notes: `feed` returns a `Feed` value (observation, flash, finished word, mistake flag) rather than mutating app state. While input is blocked (Caps Lock on, wrong layout, window unfocused, or not in Practice view), key presses are dropped and only key releases are fed to `typing.feed`, so its held-key set stays consistent (`src/app.rs` lines 386-391).

**Weakness model (domain core):**
- Purpose: learn per-key, per-bigram and per-context error and speed weakness from the keystroke log.
- Location: `src/model.rs` (facade and legacy counters) and `src/model/` (V2 pieces).
- Contains:
  - `src/model.rs`: `Obs` (line 32), `Stat` (line 53), `Gate` (line 128), `ErrClass` and `classify` (lines 166-188), `WeaknessModel` (line 221), `Model` (line 247), `STAGES` (line 535), `allowed_chars` (line 580), `readiness` (line 640), `char_ready` (line 614).
  - `src/model/v2.rs`: `V2` (line 39), with `observe` (line 62), `key_weakness` (line 115), `top_contexts` (line 162), `weakest` (line 206), `explain` (line 217).
  - `src/model/position.rs`: `Position` (line 7) and `PositionSplitter` (line 22). A position is every press from the first attempt until the correct one.
  - `src/model/features.rs`: `Features` (line 12) and `FeatureState` (line 50), per-position context and tempo features.
  - `src/model/error_tree.rs`: `ErrorTree` (line 83), hierarchical error estimate (key → finger → neighbours).
  - `src/model/latency.rs`: `LatencyModel` (line 39), word-internal key latency.
  - `src/model/explain.rs`: `Explainer` (line 60), descriptive error context for the statistics view.
  - `src/model/context_lr.rs`: `ContextLr` (line 33), logistic context layer. `ContextLr::ACTIVE` is `false` (line 47), so it never learns and is off.
  - `src/model/eval.rs`: `#[cfg(test)]` evaluation harness (declared `src/model.rs` lines 5-6).
- Depends on: `src/keymap.rs` (finger assignment), no UI or I/O.
- Used by: `App` (stats, generation weights, stage unlock), `src/textgen.rs` (through `GenCtx`, values only).

**Text generation:**
- Purpose: produce practice words and sentences restricted to the unlocked charset, biased toward weak keys, pairs and contexts.
- Location: `src/textgen.rs` (generator), `src/corpus.rs` (static word list and sentence list).
- Contains: `Rng` (line 9, seeded; the crate's only RNG), `Targets` (line 49), `GenCtx` (line 92), `TextGen` (line 128), `TextGen::new` (line 152), `next_token` (line 487), `repair_words` (line 516), `line` (line 553), `adapt_sentence` (line 235).
- Depends on: `src/corpus.rs` (`WORDS` line 5, `SENTENCES` line 33).
- Used by: `App::gen_token` and `App::with_ctx` (`src/app.rs` lines 198-232).
- Notes: `GenCtx` is built fresh on every generation call in `App::with_ctx` from model queries; the generator itself holds no model reference.

**Token stream (look-ahead buffer):**
- Purpose: keep an ordered buffer of upcoming text, with a priority queue (new-key introduction, repetitions), delayed repetitions of mistyped words, and cuts/retargets.
- Location: `src/stream.rs`
- Contains: `Token` (line 13), `Step` (line 36), `Stream` (line 46), `REPEAT_AFTER` (line 63), `ClaudeLedger` (line 240), `CLAUDE_EVERY` (line 236).
- Depends on: `src/session.rs` (`Typing` for cursor and upcoming length).
- Used by: `App::ensure_lookahead` (`src/app.rs` line 234), `App::retarget`, `App::handle_event`.

**Claude extra (optional, network):**
- Purpose: fetch practice sentences from the Anthropic API for the unlocked charset and weak letters/pairs, on a worker thread.
- Location: `src/claude.rs`
- Contains: `DEFAULT_MODEL` (line 13), `API_VERSION` (line 15), `Request` (line 45), `Reply` (line 55), `Worker` (line 60), `Worker::start` (line 66), credential helpers `store_key` (line 129), `read_key` (line 155), `resolve_auth` (line 105), `body` (line 202), `fetch` (line 244), `normalize` (line 290).
- Depends on: `ureq` (native TLS, blocking), `serde_json`, Windows Credential Manager, `ANTHROPIC_API_KEY`.
- Used by: `App::claude_tick` (`src/app.rs` line 451) sends `Request` (line 505) and drains `Reply` values; `App::gen_token` injects cached sentences (`src/app.rs` line 215).
- Notes: returned sentences are re-validated with `TextGen::adapt_sentence` before storage (`src/app.rs` lines 455-471); any error becomes `Reply::Err` and is handled silently.

**Persistence:**
- Purpose: append-only keystroke log, sessions, settings, Claude sentence cache and usage ledger.
- Location: `src/storage.rs`
- Contains: `Store` (line 8), `Store::open` (line 53; path from `directories::ProjectDirs` or `TIPPEN_DB`), `Store::open_read_only` (line 73), `init` schema (lines 78-120: `session` line 82, `keystroke` line 90, `settings` line 105, `claude_sentence` line 106, `claude_usage` line 107), `insert_obs` (line 220), `all_obs` (line 252), `read_obs` (line 282), `streak` (line 310).
- Depends on: `rusqlite` (bundled SQLite), `jiff` for local dates (`today`, line 48).
- Used by: `App` (every write path goes through `App::flush`, `src/app.rs` line 341).

**Presentation:**
- Purpose: three views (Practice "Üben", Stats "Statistik", Settings "Einstellungen"), a status bar, an on-screen keyboard, a diagnostics overlay (F12).
- Location: `src/app.rs` (all of it, 1311 lines).
- Contains: `View` (line 49), `App::draw_text` (line 697), `draw_keyboard` (line 791), `status_bar` (line 890), `overlay` (line 950), `practice` (line 978), `stats` (line 998), `settings` (line 1124), `diagnostics` (line 1173), `claude_settings` (line 613), `cost_view` (line 522).
- Depends on: all of the above.

**Keyboard map (shared static table):**
- Purpose: the single source for scancode → character, finger and on-screen key geometry.
- Location: `src/keymap.rs`
- Contains: `Finger` (line 8), `Out` (line 40), `Kind` (line 47), `KeyDef` (line 59), `Keymap` (line 82), `build` (line 112), `keymap()` (line 229, `OnceLock`).
- Used by: `session.rs`, `model/features.rs`, `model/error_tree.rs`, `app.rs`.

## Data Flow

### Primary Keystroke Path

1. The OS delivers a WM_INPUT message; `imp::handle` builds a `KeyEvent` with `Instant::now()` (`src/input.rs` lines 138-158) and sends it on the `mpsc` channel. The channel is created in `input::start` (`src/input.rs` line 27).
2. The UI frame loop calls `self.capture.rx.try_recv()` in a loop and calls `App::handle_event` for each event (`src/app.rs` lines 1247-1249).
3. `handle_event` updates diagnostics and idle state, then routes to `Typing::feed` (`src/app.rs` line 359 onward; `src/session.rs` line 218).
4. `Typing::feed` maps the scancode through `keymap().output(sc, shift, altgr)` and returns a `Feed`. Its `obs` field is the scored `Obs` row (`src/session.rs` line 28).
5. If an `Obs` was produced, `App` lazily opens a DB session (`store.new_session()`), calls `model.observe(&o)` (`src/model.rs` line 271) and pushes the row onto `pending` (`src/app.rs` lines 403-411).
6. On a mistake (`f.mistake`), `App::retarget` regenerates the unseen part of the stream (`src/app.rs` line 256).
7. On a completed word (`f.word_done`), `App` consumes the Claude ledger if needed, schedules delayed repeats, pushes priority repair words, calls `flush()` (writes `pending` via `Store::insert_obs`, `src/storage.rs` line 220), then `try_unlock()` (`src/app.rs` line 271), then `ensure_lookahead()`.

### Text Generation Path

1. `App::ensure_lookahead` (`src/app.rs` line 234) asks `Stream::step` (`src/stream.rs` line 110) whether more text is needed (target `VIEW_AHEAD + BUFFER_AHEAD`).
2. `Step::Priority` tokens come from the stream's priority queue; `Step::Generate` calls `App::gen_token` (`src/app.rs` line 215).
3. `gen_token` may inject one unread Claude sentence (when `ClaudeLedger::may_inject` allows it) into the generator queue; otherwise it calls `App::with_ctx` (`src/app.rs` line 198), which builds `GenCtx` from `model.key_weakness`, `top_bigrams`, `top_confusions`, `top_contexts` and the stage blocker (`model::readiness`).
4. `TextGen::next_token` (`src/textgen.rs` line 487) returns a word or a sentence fragment; `Stream::push` appends it.

### Claude Path (optional)

1. `App::claude_tick` (`src/app.rs` line 451) polls `claude.rx` each frame, and sends a new `Request` (line 505) when enabled, not in flight, and the retry timer has elapsed. The request carries the unlocked charset (sorted), a `shift` flag, and the weakest letters and pairs (`src/app.rs` lines 484-516, inside `claude_tick`). It does not carry typed text.
2. `Worker` (`src/claude.rs` line 60) runs `fetch` on the `tippen-claude` thread and sends a `Reply`, then calls `ctx.request_repaint()`.
3. On `Reply::Ok`, `claude_tick` filters sentences with `TextGen::adapt_sentence`, stores them with `Store::add_sentences` and records usage with `Store::add_usage` (`src/app.rs` lines 452-471).

### State Management

- All mutable state is on the UI thread in `App`; there are no locks in the application code.
- Durable state is the SQLite file: `keystroke` (append-only, ground truth), `session`, `settings` (key/value, read with `Store::get`/`get_f64`, written with `Store::set`), `claude_sentence`, `claude_usage`.
- The model and generator are derived state, rebuilt from the keystroke log at startup (`src/app.rs` lines 128-131).
- Persistence is batched: pending observations are written on word completion, on switching to the Stats view (`src/app.rs` lines 1266-1267, inside `App::ui`), at session end after 300 s idle (`App::end_session`, `src/app.rs` line 351), and on exit (`App::on_exit`, `src/app.rs` line 1295).

## Key Abstractions

**`Obs` (one scored keystroke):**
- Purpose: the row format of the persistent log and the unit the model learns from.
- Definition: `src/model.rs` line 32.
- Pattern: plain data, `Clone + Debug`; replays are deterministic functions of `Vec<Obs>`.

**`Position` and `PositionSplitter` (learning unit):**
- Purpose: group all presses for one target character from first attempt until the correct press. The model learns one first-try outcome per position.
- Definition: `src/model/position.rs` lines 7 and 22.
- Pattern: streaming splitter; `push` returns `Some(Position)` only when a correct row arrives.

**`Model` facade:**
- Purpose: one API for the rest of the app that dispatches to V2 or legacy depending on `WeaknessModel`.
- Definition: `src/model.rs` line 247.
- Pattern: each query method is `match self.mode { V2 => self.v2.…, Legacy => self.legacy_… }`. Examples: `key_weakness` (line 337), `bigram_weakness` (line 347), `top_bigrams` (line 364), `top_contexts` (line 374).
- Constraint: `V2` and the legacy counters both see every row, so switching modes is free.

**`WeaknessModel`:**
- Purpose: which answer set is used. Stored as setting `weakness_model`; `"legacy"` selects the fallback, any other value (or none) selects V2.
- Definition: `src/model.rs` lines 221-244.

**`Typing` and `Feed`:**
- Purpose: the current practice text, cursor, marks, per-session counters and modifier state; `feed` is the only place a keystroke becomes an `Obs`.
- Definition: `src/session.rs` lines 44 and 28.

**`Stream` and `Token`:**
- Purpose: ordered look-ahead buffer with cut/retarget semantics and delayed repetition.
- Definition: `src/stream.rs` lines 46 and 13.

**`GenCtx` and `Targets`:**
- Purpose: read-only snapshot of model weights for one generation call.
- Definition: `src/textgen.rs` lines 92 and 49.

**`Store`:**
- Purpose: the only SQL access point.
- Definition: `src/storage.rs` line 8.

## Entry Points

**Process entry:**
- Location: `src/main.rs`, `fn main` (line 14).
- Triggers: the executable starts. The `windows_subsystem = "windows"` attribute applies in release builds only.
- Responsibilities: builds `eframe::NativeOptions` (title "Tippen – 10-Finger-Trainer", 1280×760, minimum 1024×640) and calls `eframe::run_native` with `app::App::new`.

**App construction:**
- Location: `src/app.rs`, `App::new` (line 112).
- Triggers: `eframe` creation context.
- Responsibilities: visuals and fonts, `Store::open`, model replay over `store.all_obs()`, reads settings (`stage` clamped to `1..=STAGES.len()`, `target_wpm` default 30, `goal_min` default 10), starts the Raw Input capture (`input::start`) and the Claude worker (`claude::Worker::start`, line 175).

**Frame loop:**
- Location: `src/app.rs`, `impl eframe::App for App` `fn ui` (line 1226).
- Triggers: each egui repaint.
- Responsibilities: system checks every 250 ms (Caps Lock, German layout, focus), drains keystroke channel, runs `claude_tick`, draws top tab bar, bottom status bar, the active view, and the overlay.

**Exit hook:**
- Location: `src/app.rs`, `fn on_exit` (line 1295).
- Responsibilities: final `flush()` of pending observations.

**Test-only and ignored entry points:**
- `tls_reaches_api` in `src/claude.rs` (line 352), needs network.
- `recovery_time_by_stage` in `src/textgen.rs` (line 864), exploratory simulation.
- `prequential_vs_legacy` and `error_tree_sweep` in `src/model/eval.rs` (lines 407 and 517), evaluation harness, reads `TIPPEN_EVAL_DB` read-only.

## Architectural Constraints

- **Threading:** three threads. The UI thread (egui frame loop and all of `App`), the `tippen-raw-input` thread (Win32 message pump, `src/input.rs` line 162), and the `tippen-claude` thread (blocking HTTP, `src/claude.rs` line 66). There is no async runtime. The UI thread also performs SQLite writes and reads synchronously.
- **Global state:** `thread_local! STATE` in `src/input.rs` line 81-82 (Raw Input thread only); `keymap()` `OnceLock` in `src/keymap.rs` line 229; `ContextLr::ACTIVE` const in `src/model/context_lr.rs` line 47. `Store` and `Model` are owned by `App`; there are no other shared mutable singletons.
- **Circular imports:** `src/model.rs` declares `pub mod v2` and `v2.rs` imports `super::Obs` and `super::context_lr` etc. `src/model.rs` also uses `v2::V2`. Rust modules allow this; no runtime cycle. `src/stream.rs` depends on `src/session.rs`, which does not depend back.
- **Keystroke timestamps:** only `src/input.rs` may timestamp typing input (`Instant::now()` on WM_INPUT). Typing input must not come from egui events; `session.rs` takes `ev.t` from `KeyEvent`.
- **Storage invariant:** the `keystroke` table is append-only; the model is rebuilt from it on every start, so rows must never be updated or deleted.
- **Dependency direction:** `keymap` is a leaf used by `session`, `model/*` and `app`. in non-test code `model` depends only on `keymap` and receives `Obs` values; its tests and the `eval` harness read the database through `storage` (`src/model.rs` lines 1005 and 1099, `src/model/eval.rs` line 384). `textgen` depends only on `corpus` and receives model values through `GenCtx`.

## Anti-Patterns

### Dual-model maintenance in the hot path

**What happens:** `Model::observe` (`src/model.rs` line 271) calls `self.v2.observe(o)` and `self.legacy_observe(o)` for every keystroke; `V2::observe` (`src/model/v2.rs` line 62) also runs the error tree, latency model, explainer and feature state.
**Why it's wrong:** the cost is paid on every keystroke and on every startup replay, even when the legacy model is selected. Parallel state also makes it easy for the two answer sets to drift.
**Do this instead:** keep both only while the legacy fallback exists (it is kept so the mode can be switched without replay, per the comment in `src/model.rs` line 267-269). When removing legacy, delete `legacy_*` methods in `src/model.rs` (lines 435-530) and the `WeaknessModel` match arms together.

### Synchronous database writes on the UI thread

**What happens:** `App::flush` (`src/app.rs` line 341) calls `Store::insert_obs` and `update_session` directly; it runs inside `handle_event` on every completed word (`src/app.rs` lines 417-438).
**Why it's wrong:** a slow disk stalls the frame loop and keystroke drawing. Keystroke capture itself stays unaffected because timestamps are taken on the Raw Input thread.
**Do this instead:** keep writes batched (already done via `pending`). Any future move to a writer thread should use the same `mpsc` pattern as `claude::Worker`.

### Unused-in-production code kept for the harness

**What happens:** several model modules are `pub mod` with `#[cfg_attr(not(test), allow(dead_code))]` (`src/model.rs` lines 10-23), and `context_lr` is compiled but its learning branch is gated by `ContextLr::ACTIVE == false`.
**Why it's wrong:** production builds carry code that never runs; a reader must check the gate to know what is live.
**Do this instead:** before changing these modules, check `ContextLr::ACTIVE` and the `weakness_model` setting. Make the gate explicit at call sites rather than adding more `allow(dead_code)`.

### Stray doc comment above `baseline`

**What happens:** the doc comment "Weakness of a single character in [0, 3]..." sits above `Model::baseline` (`src/model.rs` lines 315-322), while `key_weakness` (line 337) has only a one-line comment.
**Why it's wrong:** rustdoc and readers attribute the text to the wrong function.
**Do this instead:** move that comment to `key_weakness`.

## Error Handling

**Strategy:** errors are absorbed at the boundary and never shown as crashes during typing. Store operations discard errors (`let _ = …`, `.ok()`), and missing data falls back to defaults.

**Patterns:**
- SQLite: `Store::get` returns `Option<String>` (`src/storage.rs` line 121); writes ignore errors.
- Startup: `Store::open` uses `.expect("Datenbank konnte nicht geöffnet werden")` in `App::new` (`src/app.rs` line 127), the only hard failure.
- Raw Input: setup failures are sent back through a `ready` channel and reported as `Capture { ok: false, error }` (`src/input.rs` lines 27-40); the app keeps running without capture.
- Claude: any failure becomes `Reply::Err` (`src/claude.rs` worker loop, lines 66-80; UI handling `src/app.rs` line 472); UI shows a status message and keeps local text. Returned sentences are re-validated; invalid ones are dropped silently.

## Cross-Cutting Concerns

**Logging:** no logging framework. Typed text and key identities are not logged (AGENTS.md policy). Diagnostics are an in-app overlay toggled by F12 (`src/app.rs` line 1244, `App::diagnostics` line 1173) that shows scancodes and timing for the last events only, and is not recorded in settings view.

**Validation:** input validated by scancode table in `src/keymap.rs`; generated and Claude text validated against the unlocked charset by `TextGen::adapt_sentence` (`src/textgen.rs` line 235); stage unlocks validated by `model::readiness` (`src/model.rs` line 640).

**Authentication:** Claude API key only, via Windows Credential Manager (`claude::store_key`, `src/claude.rs` line 129) or `ANTHROPIC_API_KEY`; never stored in SQLite or settings. No user accounts.

**Time and dates:** `std::time::Instant` for latencies (input and session); `jiff` for local calendar dates (`storage::today`, `src/storage.rs` line 48).

**Randomness:** seeded `textgen::Rng` (`src/textgen.rs` line 9); no `rand` crate.

---

*Architecture analysis: 2026-12-23*
