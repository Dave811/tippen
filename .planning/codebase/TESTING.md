---
last_mapped_commit: e18fef0756c4013d40aca4f3056776377fab3bf8
last_mapped_at: 2026-12-23
---
# Testing Patterns

**Analysis Date:** 2026-12-23

## Test Framework

**Runner:**
- Built-in Rust test harness (`cargo test`). No external test runner.
- Config: none. No `[dev-dependencies]` in `Cargo.toml`; no `tests/` integration directory exists.
- Toolchain: Rust >= 1.95 on `x86_64-pc-windows-msvc` (`AGENTS.md`).

**Assertion Library:**
- `std` macros only: `assert!`, `assert_eq!`, `panic!`. Custom messages are used where the failing value helps:
  ```rust
  assert!(allowed.contains(&c), "stage {n}: '{c}' in {l:?}");   // src/textgen.rs
  assert!((w - 15.0).abs() < 1e-4, "row {r} has width {w}");    // src/keymap.rs
  ```

**Run Commands:**
```bash
cargo test                                   # Run all non-ignored tests
cargo test --release                         # Release build (model.rs notes limits are only checked in release)
cargo test <name>                            # Run tests whose name matches
cargo test -- --ignored <name>               # Run one ignored test (see list below)
cargo test -- --ignored --nocapture <name>   # Ignored diagnostics that print numbers
TIPPEN_EVAL_DB=<copy.db> cargo test -- --ignored --nocapture prequential_vs_legacy
```
No watch mode or coverage command is configured.

## Test Counts (from `grep -rc '#\[test\]' src`)

- 119 `#[test]` attributes across the crate; 7 are `#[ignore]`d, so 112 run by default.
- Per file (`#[test]` count / `#[ignore]` count):
  - `src/model.rs`: 22 / 3
  - `src/model/eval.rs`: 16 / 2
  - `src/model/features.rs`: 11 / 0
  - `src/textgen.rs`: 11 / 1
  - `src/model/error_tree.rs`: 8 / 0
  - `src/model/v2.rs`: 8 / 0
  - `src/session.rs`: 8 / 0
  - `src/stream.rs`: 8 / 0
  - `src/model/explain.rs`: 7 / 0
  - `src/claude.rs`: 4 / 1
  - `src/model/context_lr.rs`: 4 / 0
  - `src/model/position.rs`: 4 / 0
  - `src/model/latency.rs`: 5 / 0
  - `src/keymap.rs`: 2 / 0
  - `src/storage.rs`: 1 / 0
  - No tests: `src/app.rs`, `src/input.rs`, `src/corpus.rs`, `src/main.rs`
- Ignored tests (run only with `--ignored`):
  - `tls_reaches_api` in `src/claude.rs:352` (network; expects HTTP 401)
  - `prequential_vs_legacy` in `src/model/eval.rs:407` (needs `TIPPEN_EVAL_DB`)
  - `error_tree_sweep` in `src/model/eval.rs:517`
  - `replay_cost` in `src/model.rs:938`
  - `facade_on_real_db` in `src/model.rs:1000`
  - `gate_on_real_db` in `src/model.rs:1216`
  - `recovery_time_by_stage` in `src/textgen.rs:864` (exploratory simulation)

  `AGENTS.md` lists only three of these as ignored; the other ignored tests exist in the source as well.

## Test File Organization

**Location:**
- Co-located. Every test module sits at the bottom of the file it tests, behind `#[cfg(test)]`:
  ```rust
  #[cfg(test)]
  mod tests {
      use super::*;
      ...
  }
  ```
  Examples: `src/session.rs:319`, `src/keymap.rs:271`, `src/model.rs:660`, `src/textgen.rs:604`, `src/stream.rs:284`.
- Test-only submodules are gated at declaration: `#[cfg(test)] mod eval;` in `src/model.rs:5-6`; the eval harness lives in `src/model/eval.rs`.
- Test-only constructors and helpers are also `#[cfg(test)]`: `Store::memory()` and `Store::open_read_only()` in `src/storage.rs:64` and `:72`.

**Naming:**
- Test functions are `snake_case` descriptions of the behaviour, not `test_` prefixed: `stop_on_error_latency_and_words` (`src/session.rs`), `rows_are_15_units` and `qwertz_specifics` (`src/keymap.rs`), `only_allowed_chars_at_every_stage` (`src/textgen.rs`), `body_has_no_sampling_params` (`src/claude.rs`), `pricing` and `normalize_and_parse` (`src/claude.rs`).
- Simulation and diagnostic tests use `#[ignore]` and a doc comment that states how to run them: `/// Diagnostic simulation (run with --ignored --nocapture): ...` (`src/textgen.rs:861`).

**Structure:**
```rust
#[cfg(test)]
mod tests {
    use super::*;

    fn ev(sc: u16, down: bool, t: Instant) -> KeyEvent {       // helper builders at the top
        KeyEvent { sc, down, repeat: false, t }
    }

    fn press(ty: &mut Typing, sc: u16, t: Instant) -> Feed {  // small domain helper
        let f = ty.feed(&ev(sc, true, t));
        ty.feed(&ev(sc, false, t));
        f
    }

    #[test]
    fn stop_on_error_latency_and_words() {                    // one behaviour per test
        let mut ty = Typing::new(1);
        ty.push_str("as df ");
        let t0 = Instant::now();
        assert!(press(&mut ty, 0x1E, t0).obs.unwrap().correct); // a
        ...
    }
}
```
(`src/session.rs:319-345`)

**Patterns:**
- Helper builders named after the domain (`obs(c, correct, typed, lat)` in `src/model.rs`, `ev`/`press` in `src/session.rs`) keep test bodies short.
- Tests explain intent with inline `// comments` on the assertion line (`// d instead of s`).
- Multi-mode tests loop over a const array of variants: `const MODES: [WeaknessModel; 2] = [WeaknessModel::V2, WeaknessModel::Legacy];` and call `*_in(mode)` helpers, so both the v2 and legacy models run (`src/model.rs`).

## Test Structure

**Suite Organization:**
- Flat: one `mod tests` per file; no nested `describe`-style grouping.
- Loop over all stages/variants inside one test instead of parameterised tests:
  ```rust
  for n in 1..=STAGES.len() {
      let (allowed, shift) = allowed_chars(n);
      ...
  }
  ```
  (`src/textgen.rs` tests)

**Setup/Teardown:**
- None global. Each test constructs its own state (`Model::default()`, `Typing::new(1)`, `Store::memory()`).
- Time is injected by passing `Instant` values: `let t0 = Instant::now(); press(&mut ty, sc, t0 + Duration::from_millis(200))` keeps latency tests deterministic (`src/session.rs`).
- Random data is seeded: `TextGen::new(42 + n as u64)` (`src/textgen.rs`). Use `textgen::Rng` with a fixed seed; never the `rand` crate (`AGENTS.md`).

**Assertion Patterns:**
- Exact equality on integers and strings: `assert_eq!(normalize("scho\u{0308}n"), "schön");` (`src/claude.rs`).
- Float tolerance: `assert!((c - 6.0).abs() < 1e-9);` and `assert!((w - 15.0).abs() < 1e-4, ...)`.
- Option/Result checks by pattern: `assert!(parse(&refusal).is_err());`, `assert_eq!(o.latency_ms.map(|x| x.round()), Some(500.0));`.
- Enum-matching with an explicit panic arm rather than `unwrap` on the wrong variant:
  ```rust
  match parse(&v).unwrap() {
      Reply::Ok { sentences, output_tokens, .. } => { ... }
      Reply::Err(e) => panic!("{e}"),
  }
  ```
  (`src/claude.rs`)

## Mocking

**Framework:** None. No mocking crate in `Cargo.toml`.

**Patterns:**
- Hand-written stand-ins with the same method shape as the real type, defined inside the test module. `FakeGen` mirrors `TextGen`'s queue contract:
  ```rust
  /// Stand-in for `TextGen` with the same queue contract: one fill at a time (a sentence or
  /// loose words), `drop(keep)` clears the queue unless it holds sentence `keep`.
  struct FakeGen { queue: VecDeque<String>, sentence: Option<u64>, plan: VecDeque<(Option<u64>, Vec<String>)>, n: usize }
  ```
  (`src/stream.rs:290`)
- No traits are defined for injection; production code is concrete.
- Network: the Claude client is not mocked. Response parsing is tested on `serde_json::json!` values passed straight to `parse(&v)` (`src/claude.rs`), so no HTTP is performed in default tests.
- Real key input is not mocked: `session.rs` tests build `KeyEvent` values directly, which is the boundary the production code receives from `src/input.rs`.

**What to Mock:**
- Replace the generator (`TextGen`) with a deterministic plan when testing queue/ledger behaviour (`src/stream.rs`).
- Build the JSON response for Claude parsing instead of calling the API.

**What NOT to Mock:**
- The keymap: tests call `keymap()` and check real scancodes (`src/keymap.rs`), because the table is the single source of truth.
- The model: tests build real `Model` values and feed real `Obs` rows (`src/model.rs`).
- SQLite: use `Store::memory()` (in-memory `rusqlite` connection) rather than a fake store (`src/storage.rs`).

## Fixtures and Factories

**Test Data:**
```rust
fn obs(c: char, correct: bool, typed: char, lat: f32) -> Obs {   // src/model.rs tests
    Obs { session_id: 1, t_ms: 0.0, expected: c, typed: Some(typed), sc: 0, correct,
          first_try: correct, latency_ms: Some(lat), prev: None, prev2: None, next: None }
}
```
- Simulated typists generate observation streams: "a flawless one produces no weaknesses, a planted weakness is found" (`simulated_typist` in `src/model.rs`).
- Temporary files: `std::env::temp_dir().join("tippen-eval-missing-7f3a.db")` with an assert that it does not exist (`src/model/eval.rs:396`).

**Location:**
- Fixtures live inline in each test module. There is no `fixtures/` or `testdata/` directory.
- Real-data checks read a copy of the user's DB via `TIPPEN_EVAL_DB`, opened read-only (`src/model/eval.rs`, `src/storage.rs::open_read_only`). Do not point tests at the live `%APPDATA%\tippen\tippen.db`.

## Coverage

**Requirements:** None enforced. No coverage tool or threshold is configured.

**View Coverage:** Not configured. Use a tool of your choice (e.g. `cargo llvm-cov`) if needed; it is not part of the project.

**Untested areas (from the test counts above):**
- `src/app.rs` (1311 lines, egui UI), `src/input.rs` (Win32 Raw Input thread), `src/main.rs`, `src/corpus.rs` have no `#[test]`.
- `src/claude.rs` network and credential paths (`store_key`, `fetch`) have only the ignored TLS check and the parsing/pricing tests.

## Test Types

**Unit Tests:**
- The default suite. Covers pure logic: keymap rows, session feed/latency, model features and error tree, textgen constraints, Claude parsing and pricing, SQLite round trips in memory.

**Integration/Behavioural Tests:**
- Multi-component simulations in `src/model.rs` (simulated typists through the facade in both model modes) and `src/textgen.rs` (generation respects `allowed_chars` at every stage).

**Diagnostic/Evaluation Tests (`#[ignore]`):**
- `recovery_time_by_stage`: a learner mistypes `k` 20 % of the time; reports keystrokes until the model notices, per stage. Run with `--nocapture`.
- `prequential_vs_legacy` and `error_tree_sweep` in `src/model/eval.rs`: the AD-11 gate on a DB copy. They print aggregate numbers only.
- `replay_cost`, `facade_on_real_db`, `gate_on_real_db` in `src/model.rs`: timing and real-DB checks; they skip with a printed message when `TIPPEN_EVAL_DB` is unset.

**Network Tests (`#[ignore]`):**
- `tls_reaches_api` (`src/claude.rs:352`): requires network; expects HTTP 401 from `https://api.anthropic.com/v1/models`.

**E2E Tests:** Not used. The GUI and Raw Input path are verified manually; do not run the app against the real database to test (`AGENTS.md`); use `TIPPEN_DB=<scratch file>`.

## Common Patterns

**Invariant-over-many-inputs:**
```rust
let mut g = TextGen::new(42 + n as u64);
for _ in 0..40 {
    let l = g.line(&ctx, 44);
    assert!(!l.trim().is_empty());
    for c in l.chars() {
        assert!(allowed.contains(&c), "stage {n}: '{c}' in {l:?}");
    }
}
```
(`src/textgen.rs`)

**Timing tests:**
- Use injected `Instant` offsets, not sleeps: `press(&mut ty, 0x20, t0 + Duration::from_millis(200))`.

**Error/refusal tests:**
- Feed the failure shape as JSON and assert it is an error: `let refusal = json!({"stop_reason": "refusal", "content": []}); assert!(parse(&refusal).is_err());` (`src/claude.rs`).

**Guard tests for policy rules:**
- `body_has_no_sampling_params` asserts the Claude request body has no `temperature`/`top_p` (`src/claude.rs`). Keep such policy checks as unit tests when adding new request fields.
- `qwertz_specifics` asserts the German layout mapping, including dead keys and AltGr (`src/keymap.rs`).

**Async Testing:** Not applicable; there is no async runtime. Threaded code (`src/input.rs`, the Claude worker) is untested by the default suite.

---

*Testing analysis: 2026-12-23*
