---
last_mapped_commit: e18fef0756c4013d40aca4f3056776377fab3bf8
last_mapped_at: 2026-12-23
---
# Codebase Concerns

**Analysis Date:** 2026-12-23

Scope: the single Rust crate in `src/` (about 8,700 lines including tests), read against `AGENTS.md`. Deliberate decisions recorded there (Windows only, QWERTZ only, native-tls, append-only `keystroke` table, `context_lr` gated off) are not listed as defects. Items marked "unverified" were reasoned from the source but not reproduced by running the app or the tests.

## Known Bugs

**"Heute" (today's minutes) and the streak count the current session twice after visiting Statistics:**
- Symptoms: after switching to the Statistik view during a session, the status bar shows more minutes for today than were typed, and the streak can gain a day early. The overstatement lasts until the session ends (idle longer than 5 minutes, then the next key starts a new session).
- Files: `src/app.rs` lines 1266-1268 (on switching to Stats: `flush()` writes the open session to the DB, then `self.days = self.store.days()` reloads it, which now includes the open session), `src/app.rs` lines 444-449 (`today_minutes` adds `self.typing.active_ms` to the reloaded stored total while `session_started_in_db` is true), `src/app.rs` lines 890-895 (`status_bar` uses both).
- Trigger: open the Stats view, then return to Practice in the same session, with at least one word typed.
- Workaround: none in the app. Restarting the app or waiting for the session to end corrects the displayed value.
- Fix approach: either do not reload `self.days` while a DB session is open, or subtract the open session's flushed `active_ms` from the reloaded row before adding `typing.active_ms`.

**The monthly Claude budget guard ignores usage whose model has no price entry:**
- Symptoms: requests keep going past the configured `claude_budget` if the model string is not in the price table. Cost is then shown as "Preis unbekannt" in the statistics, and the guard never sees it.
- Files: `src/claude.rs` lines 20-36 (`price_per_mtok` returns `None` for any model not in the match), `src/storage.rs` lines 43-45 (`UsageRow::cost` returns `None`), `src/app.rs` lines 517-520 (`month_cost` uses `filter_map(|u| u.cost())`, so unknown-model rows add 0), `src/app.rs` line 490 (the budget check that relies on this sum), `src/app.rs` line 603 (the UI notes that unknown-price requests are not counted).
- Trigger: the model setting (`claude_model`, free text, `src/app.rs` line 625) is set to a model not in the table, or the API response echoes a model ID the table does not contain (`src/claude.rs` line 284 stores the response's `model`, and that value is what `add_usage` records).
- Fix approach: treat an unknown price as a worst-case estimate for the budget check (for example, the highest known output price times the token counts), or refuse requests for models without a price. Keep the price table current; it is labelled "Stand 2026-11-03" and this audit cannot verify it against current list prices.

**Generated text is not reproducible for a fixed seed:**
- Symptoms: `TextGen::new(seed)` should be deterministic (`AGENTS.md` asks for the seeded `textgen::Rng`), but the output depends on the process, because `HashSet` iteration order is randomized per process.
- Files: `src/textgen.rs` line 268 (`letters` in `pseudo_word` is collected from `ctx.allowed.iter()`, and the weighted pick indexes into it), line 314 (`extra` in `decorate`, same problem), line 501 (`next_token` fallback uses `find` over the set). `ctx.allowed` is a `HashSet<char>` (`src/model.rs` line 580). Contrast `src/model/v2.rs`, which uses `BTreeMap` for exactly this reason (AD-3).
- Impact: unverified. Seeded tests and the ignored simulation `recovery_time_by_stage` (`src/textgen.rs` line 864) may give different numbers from run to run, which makes regressions hard to compare.
- Fix approach: collect `allowed` into a sorted `Vec<char>` (or `BTreeSet`) before any indexed pick.

**Claude requests can stall forever with no timeout on the credential helper:**
- Symptoms: if the `ant` CLI hangs during `ant auth print-credentials`, the worker thread never returns. `claude_inflight` stays `true` (`src/app.rs` line 479 never clears), so no further Claude requests are made and the status line keeps saying "Erzeuge neue Sätze …". The core typing path is not affected.
- Files: `src/claude.rs` lines 115-122 (`std::process::Command::new("ant")...output()` with no timeout), `src/claude.rs` line 73-76 (worker runs `fetch` synchronously), `src/app.rs` lines 513 and 479.
- Note: the 120 s `timeout_global` on the `ureq` agent (`src/claude.rs` line 230) covers only the HTTP request, not the subprocess.
- Fix approach: run the subprocess with a deadline (spawn, poll `try_wait`, kill after a few seconds), or move credential resolution to the UI-independent worker with its own timeout.

**Keystroke persistence failures are silent:**
- Symptoms: if an insert into `keystroke` fails (for example `SQLITE_BUSY` from another process holding the database, or a disk error), the keystrokes are dropped with no message. The in-memory model keeps the observations, so the drift only shows after a restart.
- Files: `src/storage.rs` line 224 (`let Ok(tx) = ... else { return }`), line 226-231 (prepare failure returns silently), line 234-246 (`let _ = st.execute(...)` per row), line 249 (`let _ = tx.commit()`), and `src/storage.rs` line 133-137 (`set` ignores errors, so settings such as `stage` can silently fail to persist).
- Related: no `busy_timeout` is set anywhere (`rg busy_timeout src` finds nothing), so a second instance or an open read-only connection makes writes fail immediately rather than wait.
- Fix approach: log or surface the error (without logging key identities; a counter is enough), add `busy_timeout`, and return `Result` from `insert_obs` so `flush` can keep `pending` when the write fails.

**Corrupt or unreadable rows disappear without a trace:**
- Symptoms: rows that fail to map are removed by `filter_map(|x| x.ok())`, so the model is rebuilt from an incomplete log and the statistics are silently wrong.
- Files: `src/storage.rs` lines 302-305 (`read_obs`), line 177 (`usage`), lines 194-197 (`claude_sentences`), lines 263 and 275 (`days`, `sessions`). `read_obs` also maps a NULL `expected` to `' '` (line 293), which would be counted as a space keystroke.
- Fix approach: count and report mapping failures at startup; treat NULL `expected` as an error.

## Security Considerations

**API key handling is mostly sound, with two small gaps:**
- Risk: the key typed into the settings field stays in plain memory (`App.key_input`, `src/app.rs` lines 107 and 636) after it is saved, and the copy held in the `store_key` blob is zeroed only after `CredWriteW` (`src/claude.rs` line 145).
- Current mitigation: the key is written to the Windows Credential Manager, never to SQLite, settings or logs (`src/claude.rs` lines 129-147); the field is a password field; `key_input` is cleared after a successful save (`src/app.rs` line 640); keystrokes while the settings view is open are not recorded (`src/app.rs` lines 379 and 386-391).
- Recommendations: clear `key_input` as soon as the field loses focus or the view changes, not only on successful save; consider zeroizing the `String`.

**Diagnostics panel holds key identities in memory (not persisted):**
- Risk: `diag_events` keeps scancodes, press/release state and timing for every key pressed outside the Settings view (`src/app.rs` lines 378-384), and the F12 panel displays them. This is in memory only and is not written anywhere, but `AGENTS.md` says key identities must not be logged.
- Current mitigation: nothing is written; the buffer is capped at 40 entries.
- Recommendation: confirm this is acceptable under the policy, or limit the buffer to timing data only.

**Claude request contents are limited by design, but the request can be served by a different model:**
- Risk: the request body sets `"fallbacks": "default"` (`src/claude.rs` line 223) and the beta header `server-side-fallback-2026-07-01` (`src/claude.rs` line 250). If the API routes a request to a fallback model, the user's chosen `claude_model` is not the model that answered. The cost is then recorded for the model the response names (`src/claude.rs` line 284), which may have no price entry (see the budget bug above).
- Current mitigation: the payload is only the allowed characters and weak letters/pairs (`src/claude.rs` lines 170-200), and the response is re-validated (`src/app.rs` lines 459-462).
- Recommendation: decide whether silent fallback is wanted; if not, drop the fallback field and the beta header. A dated beta header that is retired would turn every request into an error (retried every 300 s, `src/app.rs` line 474).

**Credential-file and `.env` handling:** no `.env` or secret file exists in the tracked tree (`git ls-files`). The only secret source is the Credential Manager or `ANTHROPIC_API_KEY`. No issues found.

## Performance Bottlenecks

**Model queries run once per generated token on the UI thread:**
- Problem: `App::gen_token` (`src/app.rs` lines 215-230) calls `with_ctx`, which builds `key_w` for every unlocked key, calls `top_bigrams(40)`, `top_confusions(6)`, `readiness` (when stage > 1) and `top_contexts(40)`. `ensure_lookahead` calls `gen_token` in a loop until the lookahead is full (`src/app.rs` lines 234-244), and `handle_event` calls `ensure_lookahead` on every event (`src/app.rs` line 441).
- Cause: each call recomputes model summaries from scratch. `V2::top_bigrams` and `V2::top_contexts` walk all pairs (`src/model/v2.rs` lines 145-203), and `top_contexts` builds a prevs-by-nexts cross product per key.
- Impact: unmeasured in the app. The only timing test (`replay_cost`, `src/model.rs` lines 937-960) measures replay and one query, not per-token cost. The bound is the alphabet size (about 70 characters), not the history length, so this is probably fine on current data, but it has not been profiled.
- Improvement path: cache the summaries and invalidate them in `observe` (the `refs` cache in `src/model/v2.rs` lines 79-96 already does this for one value).

**Word candidate lists are cloned and re-scored per word:**
- Problem: `fill_queue` clones `cand_words` for every word (`src/textgen.rs` line 465), clones `cand_sent` for every sentence attempt (line 443), and each `pick_scored` call scores every candidate, with `score` allocating several vectors per call (`src/textgen.rs` lines 112-125, 292-299). `pick_scored` is called up to six times per word when repetitions are rejected (lines 466-472).
- Improvement path: keep candidates in an index, score lazily, or precompute the per-word weight once per model change.

**Full keystroke log is loaded and replayed at every startup:**
- Problem: `Store::all_obs` materializes every `keystroke` row into a `Vec<Obs>` (`src/storage.rs` lines 252-254, 282-306) before `App::new` replays it (`src/app.rs` lines 128-131). The table is append-only by policy, so startup cost and peak memory grow with lifetime keystrokes.
- Measured: `replay_cost` replays 1,000,000 synthetic rows and asserts under 1 s in release (`src/model.rs` lines 937-960). Real history size is not known from the repository.
- Improvement path: stream rows instead of collecting them, or snapshot the model state with the row id it covers and replay only the newer rows (the state hash in `src/model/v2.rs` lines 228-243 already exists and could validate a snapshot).

**Synchronous SQLite writes on the UI thread:** `flush` runs at every word completion and on Statistics switches (`src/app.rs` lines 341-349, 438, 1267). The writes are small transactions in WAL mode with `synchronous=NORMAL` (`src/storage.rs` lines 80-81), so this is probably not noticeable, but it has not been measured on a slow disk.

## Fragile Areas

**`textgen` cache key depends only on the size of the allowed set:**
- Files: `src/textgen.rs` lines 142 and 249-251 (`cache_key = (ctx.allowed.len(), ctx.shift)`).
- Why fragile: two different sets of the same size would share a cache. Stages only grow the set, so this is safe today, but any change that removes characters (for example a future layout or a reset) would reuse stale candidate words.
- Safe modification: key the cache on the set itself (for example a sorted `Vec<char>` or a hash of it).
- Test coverage: none for this path.

**Stop-on-error and follow-through logic in `Typing::feed`:**
- Files: `src/session.rs` lines 218-316.
- Why fragile: scoring depends on `wrong_here`, `follow` offsets and `hist`, and the `follow_through` branch silently drops statistics for keys typed after an unnoticed mistake. The `Feed` fields `follow_through` and `ignored` are marked `#[allow(dead_code)]` (`src/session.rs` lines 37-41), which means the tests, not the app, are the only consumer of part of the state.
- Safe modification: change only together with the tests in `src/session.rs` (lines 319 onwards).

**Replay-versus-live equivalence is assumed, not enforced:**
- Files: `src/model.rs` lines 271-274 (`observe` runs live), `src/app.rs` lines 128-131 (replay at startup), `src/model/position.rs` lines 28-60 (`PositionSplitter` decides positions from `session_id` changes and `correct`).
- Why fragile: the live path sets `session_id` through `open_session` after `feed` has already scored the first key (`src/session.rs` lines 113-118, `src/app.rs` lines 403-409). Any change to the order of these steps changes what a replay produces.
- Safe modification: keep the `state_hash` equality tests (`src/model/v2.rs` lines 346-358, "same log gives the same state") green when changing this path.

**Unlock stage indexing:**
- Files: `src/app.rs` line 133 (`clamp(1, STAGES.len())`), `src/app.rs` line 316-318, `src/model.rs` lines 535-570 (`STAGES` as a positional list), `src/app.rs` line 286 (`&STAGES[self.stage - 1]`).
- Why fragile: the saved `stage` setting is a bare index into `STAGES`. Inserting or reordering a stage silently changes what existing users have unlocked. There is no version or migration.

**Input thread lifecycle:**
- Files: `src/input.rs` lines 27-39 (the thread is never joined; there is no shutdown path), lines 195-198 (`RegisterRawInputDevices` failure is reported correctly), line 158 (`let _ = st.tx.send(...)` ignores a dropped receiver).
- Why fragile: low impact because the process exits with the window, but the design has no way to stop capture cleanly, which blocks any future test of the thread.

**Windows FFI with raw pointers:**
- Files: `src/input.rs` lines 111-136 (`wndproc` with `GetRawInputData` and a `RAWINPUT` union read), `src/claude.rs` lines 129-166 (`CREDENTIALW` built from pointers into local vectors; `read_key` frees the credential with `CredFree`).
- Why fragile: the credential code is correct as far as it can be checked from source (the `target`/`user`/`blob` vectors outlive the `CredWriteW` call, and `CredFree` runs after the bytes are copied), but no test exercises it. Only `tls_reaches_api` is an ignored network test; there is no test of store/read/delete.

**Eval harness depends on a local database copy:** `src/model.rs` lines 1000-1050 and 1215-1250 are `#[ignore]`d and read `TIPPEN_EVAL_DB` in read-only mode. They panic when the variable is missing or the file cannot be opened (`src/model/eval.rs` line 382, `src/model.rs` lines 1006 and 1222). The ignored tests print results and assert little, so a passing run does not show the model is good.

## Scaling Limits

**Keystroke log:**
- Current capacity: unbounded by design; one row per scored keystroke, with the whole table loaded at startup (see Performance).
- Limit: startup time and memory grow linearly with lifetime keystrokes. The policy forbids updating or deleting rows, so there is no retention path.
- Scaling path: periodic snapshot of the model plus replay of newer rows, using the existing state hash to check it.

**Claude sentence pool:**
- Current capacity: the pool is refilled up to 10 usable sentences (`src/app.rs` lines 486-489); each request asks for 20 (`src/app.rs` line 511).
- Limit: pool rows that never match the unlocked set stay in `claude_sentence` until they become usable. They are not pruned (`src/storage.rs` lines 181-202). Growth is bounded by the monthly budget, but no hard cap on stored rows exists.

## Dependencies at Risk

**Claude API beta header and version:**
- Risk: `anthropic-version: 2026-10-21` (`src/claude.rs` line 15) and the beta `server-side-fallback-2026-07-01` (`src/claude.rs` line 250) are pinned constants. A retired beta or version fails every request.
- Impact: Claude sentences stop; typing is unaffected. Errors are retried every 300 s (`src/app.rs` line 474).
- Migration plan: check the API docs before each release; keep the constants in one place (they already are).

**Manual price table:** `src/claude.rs` lines 20-32 is a hand-maintained list with a stated date that is older than the current date. Costs and the budget guard depend on it (see Known Bugs).

**`egui`/`eframe` 0.38 and `windows` 0.61:** pinned in `Cargo.toml`. No advisory was checked in this audit (no network access was used).

## Missing Critical Features

**Schema versioning and migration:**
- Problem: `Store::init` creates tables with `CREATE TABLE IF NOT EXISTS` and no `user_version` (`src/storage.rs` lines 78-119). Any future column change has no defined upgrade path.
- Blocks: safe schema changes to `keystroke`, which is append-only and cannot be rebuilt from anything else.

**Backup or export of the typing history:**
- Problem: the only copy of the keystroke log is the SQLite file under `%APPDATA%`. There is no export or backup function in the app.
- Blocks: recovery after corruption, and moving history to another machine.

**Startup error handling:** `Store::open` failure aborts the app with a panic (`src/app.rs` line 127, `expect`). A locked or unwritable database produces no user-visible message.

## Test Coverage Gaps

**Application state machine (`src/app.rs`):**
- What's not tested: `handle_event` (idle split into a new session after 5 minutes, blocked states for Caps Lock and layout, flush on word completion, `try_unlock`), `claude_tick` (budget stop, pool top-up, error back-off), `today_minutes` and the status-bar streak. `src/app.rs` has no `#[cfg(test)]` module at all.
- Files: `src/app.rs`.
- Risk: the double-count bug above would not be caught; regressions in session splitting and budget handling are not detected.
- Priority: High.

**Persistence error paths (`src/storage.rs`):**
- What's not tested: failed inserts, busy databases, rows that fail to map, the `usage` and `claude_sentences` error branches. Only the round trip and streak are tested (`src/storage.rs` lines 335-366).
- Priority: Medium.

**Claude module outside parsing:** `resolve_auth`, `fetch`, the `ant` subprocess path, and the credential store/read/delete are untested. Only `parse`, `normalize`, pricing, and the absence of sampling parameters are (`src/claude.rs` lines 324-384). `tls_reaches_api` needs network and is `#[ignore]`d.
- Priority: Medium.

**Input capture (`src/input.rs`):** no tests. The `handle` function's logic (E0 and E1 flags, fake shift filtering, held-set bookkeeping, foreground filtering) could be unit-tested without Win32 by passing synthetic flags, but currently is not.
- Priority: Medium.

**Generator determinism (`src/textgen.rs`):** no test checks that the same seed gives the same output; the randomized `HashSet` order described above would fail such a test.
- Priority: Medium.

**Ignored tests:** `tls_reaches_api` (`src/claude.rs` line 351), `prequential_vs_legacy` and `error_tree_sweep` (`src/model/eval.rs` lines 406 and 516), `replay_cost` (`src/model.rs` line 937), `facade_on_real_db` (`src/model.rs` line 999), `gate_on_real_db` (`src/model.rs` line 1215), `recovery_time_by_stage` (`src/textgen.rs` line 864). These only run on demand; CI-style checks of the model on real data are not part of any default run.

## Tech Debt

**Dead-code allowances:** 12 `allow(dead_code)` markers across `src/app.rs` (line 1300, a placeholder `_unused` function), `src/input.rs` (line 211, unused `Tx` alias), `src/session.rs` (lines 37 and 40), and the model modules (`src/model.rs` lines 10-19, 346, 356; `src/model/v2.rs` lines 130, 229). The model ones are intentional for the harness; the `app.rs` placeholder and the `input.rs` alias are leftovers.

**Gated-off context layer:** `ContextLr::ACTIVE` is a constant `false`, so `ctx.observe` is never called (`src/model/v2.rs` lines 66-69), but its state still feeds `state_hash` (`src/model/v2.rs` line 235). This is the documented gate in `AGENTS.md`, noted here only because the code path is dead in production.

**Duplicated legacy and V2 paths:** `Model` keeps two complete weakness systems and switches between them with `WeaknessModel` (`src/model.rs` lines 246-259, 337-425). Both always observe (`src/model.rs` lines 271-274), so every keystroke updates twice. Removing the legacy path is blocked until the setting is retired.

**Large functions:** `App::handle_event` (`src/app.rs` lines 359-442), `App::claude_tick` (lines 451-515), and `App::cost_view` / `App::claude_settings` (lines 522-693) mix persistence, state transitions and drawing. The UI code (`src/app.rs` 697-1222) is 500+ lines in one `impl`.

**Hard-coded magic numbers:** cadence and thresholds are literals in several files, for example `CLAUDE_EVERY = 12` (`src/stream.rs` line 236), `REPEAT_AFTER = 30` (`src/stream.rs` line 63), the 60-token `guard` (`src/stream.rs` line 111), the 300-second idle split (`src/app.rs` line 395), and the 200-row accuracy window (`src/session.rs` line 73).

**Silent `unwrap_or` fallbacks in production paths:** `ch(...).unwrap_or(' ')` in `read_obs` (`src/storage.rs` line 293), `unwrap_or_default` on the `next_token` fallback (`src/textgen.rs` line 501), and `ProjectDirs` falling back to `"."` (`src/storage.rs` lines 54-56) which would place the database in the working directory.

**`unwrap` and `expect` in production code:** the only ones outside tests are `src/input.rs` line 33 and `src/claude.rs` line 81 (thread spawn), `src/app.rs` line 127 (database open), and `src/textgen.rs` line 567 is inside the `#[cfg(test)]` function `line` (not production). `src/stream.rs` line 96 (`pop_front().unwrap()` in `word_typed`) is guarded by the preceding `is_some_and` check; `src/stream.rs` line 316 is inside the test-only `FakeGen`. In test code, unwraps are used throughout (for example `src/session.rs` tests, `src/model/*.rs` tests) and are expected.

**Unversioned constants that reach the network:** the price table, API version, beta header and model default (`src/claude.rs` lines 13-32) are constants without a single documented update procedure.

---

*Concerns audit: 2026-12-23*
