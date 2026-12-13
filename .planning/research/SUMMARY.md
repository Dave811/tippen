# Project Research Summary

**Project:** Tippen (adaptiver 10-Finger-Trainer, deutsches QWERTZ)
**Domain:** Adaptive, lesson-free touch-typing trainer; Rust desktop app; Windows 11; single user; offline-first
**Researched:** 2026-12-13
**Confidence:** MEDIUM-HIGH overall (crate versions and Windows/egui facts verified; adaptive-model constants are hypotheses to tune with a simulator)

## Executive Summary

Tippen is a keybr-style adaptive trainer (no lessons, endless flow, keys unlock progressively) with three differentiators the genre under-serves: a multi-dimensional weakness model (per key, bigram/trigram, confusion pattern, rhythm), German QWERTZ specifics (umlauts, Shift/capitals, dead keys, AltGr), and an offline-first text cascade (sentences, then words, then letter strings) with an optional Claude API text source. Experts build this as two loops: a hot per-keystroke loop (capture, compare, update model, no I/O) and a cold loop (snapshot weights, plan and select text, persist). The only coupling between them is an immutable weakness snapshot flowing to the text selector.

The recommended stack is pure Rust: egui/eframe 0.38 for the UI, Win32 Raw Input (via `windows` 0.101) for keystroke capture, a static German-QWERTZ key table as the single source of truth, rusqlite 0.44 (bundled) with an append-only keystroke log, plain-Rust EWMA/Beta statistics, and corpus-based text selection plus a char-level n-gram generator. No embedded LLM in v1, no tokio, no ML framework. The Claude API is an optional pool augmenter behind a validating `SentenceProvider` trait, using a hand-written `ureq` client, since no official Rust SDK exists.

The key risks are: (1) keystroke timing taken at frame time instead of at OS event time, which invalidates the whole diagnosis, so input capture must be proven by a spike before any model work; (2) German-layout and modifier edge cases (AltGr arrives as Ctrl+Alt, dead keys `^ ´ \``, Caps Lock, Y/Z position swap) that silently corrupt data; (3) unlock gating and weakness models that overfit noise or deadlock on one slow key, which must be validated by a synthetic typist simulator, not by feel. Mitigations: a GUI-free `tippen-core` crate, a Phase-0 input spike with a fallback path behind a `KeySource` trait, raw-event persistence so derived models can be rebuilt, and a hard validator on all generated text.

## Open Decision: Keystroke Capture Mechanism (resolve in Phase 0)

The researchers agree that capture must be decoupled from egui's frame-level event batching and that a Phase-0 spike must decide the mechanism. They differ on the mechanism:

| Option | Source | Pros | Cons |
|--------|--------|------|------|
| **A. Dedicated Raw Input thread** (STACK.md, recommended there) | Message-only HWND on its own thread, `RIDEV_INPUTSINK`, `WM_INPUT` (`RAWKEYBOARD`: MakeCode + E0/BREAK flags). Stamp `Instant::now()` on receipt, filter by foreground PID, map scancode via static QWERTZ table | Physical key identity (layout-independent); independent of egui focus, widgets and Space/Enter side effects; no dead-key state corruption of other apps | Must rebuild character translation ourselves (static table, AltGr/dead-key behaviour unverified); more Win32 plumbing; PID filtering needed for privacy |
| **B. Window-subclass stamping** (ARCHITECTURE.md, fallback there) | `SetWindowSubclass` on the eframe main window; stamp QPC in `WM_KEYDOWN` / `WM_CHAR` and push `(t, char)` to a channel | OS-translated characters (dead-key composition, AltGr output) come for free; stays in the app's own window; smaller change | Tied to the main window and its message ordering; `WM_CHAR` carries translated text, not physical identity (needs the scancode from `WM_KEYDOWN` lParam anyway); depends on winit/eframe not consuming messages first |

**Both designs share:** `KeySource` trait producing the same `KeyEvent{t_us, scancode, ch, dead, down}` type; the egui `Event::Text`/`TextEdit` path is never used for timing or correctness; a `WinitFallbackSource` (frame-stamped) is the last resort with acceptable ~16 ms error for 200-600 ms intervals.

**Phase-0 spike must answer:** (a) whether AltGr arrives as RAlt(E0 0x38) with or without a fake LCtrl 0x1D; (b) raw-thread stamps vs egui-frame stamps under `SendInput` injection (jitter); (c) Dead+Space and Dead+vowel results; (d) key-repeat and Caps Lock handling; (e) layout guard (`GetKeyboardLayout` = 0x0407) and `WM_INPUTLANGCHANGE` behaviour. Decision rule: prefer A if (a)-(c) match the static table; choose B if translated text is needed and A's table cannot be made to match; keep the `KeySource` trait either way.

Note: Rust is **not installed** on the dev machine (rustup needed; eframe 0.38 requires MSRV 1.95). VS Build Tools 2026 is present.

## Key Findings

### Recommended Stack (see STACK.md)
- **egui + eframe 0.38 (+ egui_plot 0.39):** custom-drawn keyboard, per-char colouring, charts; pure Rust; keep all `egui*` crates on the same minor.
- **windows 0.101:** Raw Input thread, foreground-window PID check, keyboard-layout check.
- **rusqlite 0.44 (`bundled`) + rusqlite_migration 2.9:** crash-safe WAL store; SQL for history and heatmap aggregates.
- **Plain Rust statistics (rand 0.10, rand_distr 0.6, rand_chacha 0.10 for seeded tests):** EWMA on log-latency, Beta posteriors, Thompson-style exploration. No ML framework.
- **Corpus pipeline (xtask):** Tatoeba German (CC BY 2.0 FR) and Leipzig German sentence sets, NFC-normalised, filtered, compiled to a `postcard` + `zstd` blob with per-entry char-set bitmasks.
- **ureq 3.6 + serde_json (optional `claude` feature):** blocking HTTP on a worker thread; `anthropic-version: 2026-10-21`; never send `temperature`/`top_p`/`top_k`. `keyring` 4.2 for the API key (Windows Credential Manager).
- **Excluded:** tokio, Tauri/webview, Slint (licence, no charts), `WH_KEYBOARD_LL`, `GetMessageTime` for timing, `ToUnicodeEx` without flag 0x4, embedded LLM in v1, the unofficial `anthropic` crate.

**Text generation decision:** constrained corpus selection (sentences, words) as the engine, plus a small char-level n-gram generator for letter strings. Charset constraint is a `u128` bitmask subset test; weakness targeting is a weighted sample; deterministic under seeded RNG. A local LLM stays a later `LocalLlmSource` plug-in behind `TextSource`, only if measured quality demands it.

### Expected Features (see FEATURES.md)

**Must have (table stakes, v1):**
- Precise per-keystroke capture with key-down timestamps, layout-aware expected-char comparison, repeat ignored
- On-screen QWERTZ keyboard with next-key highlight and 8-colour finger map
- Immediate per-character correct/incorrect feedback; default error policy = stop-until-correct key, no backspace required
- Endless flow: text refills in chunks; never blocks on generation
- Progressive unlock from home row (`a s d f j k l ö`, then `e n`, then `i r t h g u`, ...), strict gate, one-time new-key intro card
- Per-key stats persisted across restarts (speed EMA, accuracy, sample count)
- Weakness-weighted word and pseudo-word generation (per key)
- Target WPM setting (drives gate and colours); live WPM/accuracy shown muted; session summary
- Daily goal in active-typing minutes + forgiving streak; per-key heatmap; WPM/accuracy history
- Idle/pause handling: gaps above about 2-3 s excluded from speed stats and active time

**Should have (v1.x):** Shift/capitals, then punctuation, digits, special characters as unlock stages (Shift needed around 18-20 letters); bigram/trigram weakness with excess-over-parent latency; confusion pairs and finger/hand classification; sentence tier with lowercase-sentence intermediate tier (labelled as practice text); rhythm/consistency once the bigram model works; hint fading / blind mode; new-key grace period; spaced review.

**Defer (v2+):** optional Claude API text (validated, batched, cached, never in the keystroke path); progress forecast, calendar heatmap, data export, fixed-text benchmark, notifications, font/accessibility options.

**Anti-features (do not build):** lessons or course plans, Monkeytype-style test modes and themes, accounts/sync/leaderboards, XP/badges, typing games, re-locking keys, unlimited custom-text import, live Claude generation, `WH_KEYBOARD_LL`, camera-based finger detection, wall-clock timers.

### Architecture Approach (see ARCHITECTURE.md)
Cargo workspace with a pure core crate (`tippen-core`: no egui, rusqlite, HTTP or Win32; time as `u64` µs; randomness as `&mut impl Rng`) plus `tippen-app` (eframe, Win32 capture, store thread, Claude worker) and `xtask` (corpus build). Single-owner state on the UI thread; persistence thread fed by mpsc; generator worker with at most one request in flight.

1. **KeyboardModel** (`layout`): static QWERTZ tables (char to stroke, key to finger/hand/row, neighbours, `classify_error`).
2. **InputCapture** (app; spike-dependent): stamps each key once, as early as possible, drops repeats.
3. **SessionEngine** (core): pure state machine emitting `Observation` (the frozen data contract).
4. **Store** (persistence thread): append-only `keystrokes` log is ground truth; `item_stats`, `confusions`, `sessions`, `daily_activity` are rebuildable caches; `unlocks` never rebuilt.
5. **SkillModel** (core): online item stats, count-based decay, confusions, rhythm; `weights()` yields an immutable `ItemWeights` snapshot.
6. **Progression** (core): unlock order, gate evaluation at word boundaries, intro spec. Reads the model; never writes it.
7. **TextPlanner + Selector + TextBuffer** (core): cascade tier mix from corpus coverage per allowed set; weighted sampling; append-only text stream.
8. **SentenceProvider** (trait in core; `BundledProvider`, `ClaudeProvider` in app): providers only add to the pool; every item passes `validate(text, allowed_set)`.

Patterns: event-sourced skill model; hierarchical shrinkage for sparse n-grams; Thompson-style uncertainty; LLM as pool augmenter; hard validation gate at every provider boundary; capability-driven cascade blended per chunk; passive append-only text stream; relative-to-user-baseline for selection vs relative-to-target for unlocking (do not mix).

### Critical Pitfalls (see PITFALLS.md, 15 items)
1. **Frame-time timestamps:** quantised intervals invalidate the diagnosis. Stamp at OS-event time; add an interval-histogram self-test; never judge timing in debug builds.
2. **Key vs character / QWERTZ mapping:** Y/Z swapped against US-based code. One data table `(key, shift, altgr) -> (char, finger, hand, row)` with a round-trip test against layout 00000407; warn if the system layout is not German.
3. **Dead keys (`^ ´ \``):** no char until next key; model as a two-stroke unit; never call `ToUnicode*` without flag 0x4 on the live path; unlock last.
4. **AltGr / Shift / Caps Lock:** AltGr arrives as Ctrl+Alt; collapse to one AltGr modifier, discard the synthetic Ctrl; derive character from translated text; score nothing while Caps Lock is on.
5. **Error and backspace semantics:** stop-until-correct default; count first wrong attempt per expected char; exclude the 1-2 keystrokes after an error from speed stats; append-only raw log.
6. **Unlock gate and weakness overfitting:** gate on accuracy and speed with minimum samples; log-space EWMA and robust stats; shrink n-gram estimates to class baselines; count-based decay; exploration floor. Validate with a null typist and a planted-weakness typist, plus unlock pacing (roughly one key per 1-3 days, no single-key deadlock).
7. **Persistence:** save per chunk, not on exit; WAL SQLite in `%APPDATA%` (not OneDrive/Documents); `PRAGMA user_version`; single-instance lock; UTC plus local-day key; atomic temp-and-rename for non-SQLite files.

Also: bytes vs chars (`Vec<char>`, NFC on entry); LLM output validation and fallback; WPM definition (5 chars = 1 word, correct first-attempt chars over active time); fonts/DPI/focus stealing (Space re-triggering buttons).

## Implications for Roadmap

Phase 0 is a gate, not a feature.

### Phase 0: Toolchain and Input Spike (decision gate)
**Rationale:** capture mechanism is the largest unresolved technical risk; researchers disagree. Everything downstream depends on it.
**Delivers:** Rust installed (rustup, `x86_64-pc-windows-msvc`); throwaway harness comparing raw-thread stamps with egui-frame stamps under `SendInput`; findings on AltGr, dead keys, Caps Lock, repeat, layout change; written decision (option A or B) and the `KeySource` trait.
**Avoids:** Pitfalls 1, 2, 3, 4, 5, 15 (timing side).
**Research flag:** YES (empirical).

### Phase 1: Core Foundation (pure, no GUI)
**Rationale:** frozen contracts first; `Observation` changes later invalidate the log.
**Delivers:** workspace (`tippen-core`, `tippen-app`, `xtask`); QWERTZ table with round-trip tests; `classify_error`; session state machine with stop-until-correct and latency cleaning; WPM as one shared function; `Vec<char>` with NFC; property tests.
**Avoids:** Pitfalls 2, 6, 7, 12.
**Research flag:** standard.

### Phase 2: Typing Window and Input Vertical Slice
**Rationale:** first playable thing; validates capture end-to-end; diagnostic screen catches table bugs early.
**Delivers:** eframe window, custom-painted typing view with per-char colouring, on-screen QWERTZ keyboard with finger colours, keyboard diagnostic screen, timing self-test (interval histogram, largest frame stall), no focusable widgets while typing, caps-lock and layout banners, `windows_subsystem` and file logging.
**Avoids:** Pitfalls 1, 5 (single input channel, IME off), 15.
**Research flag:** light (DPI and font checks at 100/125/150/200%).

### Phase 3: Persistence
**Rationale:** data accumulates from now on so later tuning can replay it.
**Delivers:** rusqlite store on its own thread; append-only `keystrokes` batched per chunk; `sessions`, `unlocks`, `settings`; `user_version` migrations; single-instance lock; kill-process test.
**Avoids:** Pitfall 13.
**Research flag:** standard.

### Phase 4: Skill Model and Synthetic Typist
**Rationale:** the brain precedes text selection; the simulator is the only way to verify adaptivity and pacing without hours of manual typing.
**Delivers:** per-key stats (log-EWMA, Beta error posterior, shrinkage, count-based decay); confusion tracking; rhythm (display only first); `replay` from log; `SimTypist`; null-typist and planted-weakness tests.
**Avoids:** Pitfalls 8, 9.
**Research flag:** YES for design (constants are hypotheses); short design doc before coding.

### Phase 5: Corpus, Text Selection and Cascade (letters through words)
**Rationale:** closes the adaptive loop; corpus licensing settled here.
**Delivers:** `xtask` corpus build (manual download, NFC, filter, bitmasks, derived frequencies, Markov tables); `Lexicon`; pseudo-word generator restricted to allowed set; planner with coverage-based tier mix and entry gates; selector (weighted sampling, diversity, no-repeat window, ~65/35 focus/free mix); append-only `TextBuffer`; attribution data; per-stage diversity and non-word report.
**Avoids:** Pitfalls 10; Anti-patterns 6, 7.
**Research flag:** YES (Leipzig licence conflict; minimum vocabulary per unlocked-set size; Markov quality on restricted alphabets).

### Phase 6: Progression and Intro (letter unlocks)
**Rationale:** defining genre feature; needs model confidence and allowed-set filtering.
**Delivers:** static letter order (home row, then `e n`, `i r t`, `g h u`, then `c m o b w z p ä ü v`); strict gate (min samples across sessions, accuracy ~95%+, speed relative to target WPM with per-key difficulty factor); one-time intro card with guided drill; grace period; "why is progress stalled" display; manual unlock-next escape valve; never re-lock.
**Avoids:** Pitfall 8; Anti-pattern 5.
**Research flag:** none; thresholds tuned with Phase-4 simulator.

### Phase 7: Full Character Set (Shift, punctuation, digits, sentences, AltGr, dead keys)
**Rationale:** needs unlock groups and corpus coverage; AltGr and dead keys carry highest correctness risk, so last.
**Delivers:** Shift/capitals stage (lowercase corpus until Shift unlocks; L/R Shift tracking); punctuation and digits in small groups; sentence and lowercase-sentence tiers; AltGr intro and single-stroke handling; dead-key two-stroke unit (`^`+Space, `^`+a, `´`+e, `` ` ``+Space); bigram/trigram weakness and confusion diagnosis (may start earlier as v1.x).
**Avoids:** Pitfalls 3, 4, 10.
**Research flag:** YES for AltGr and dead keys (Phase-0 spike and `SendInput` automation).

### Phase 8: Stats, Goals and Settings
**Delivers:** keyboard heatmap (speed, error, weakness, samples); WPM/accuracy history with smoothed series and per-type context; slowest bigrams; confusion list; daily goal in active minutes; forgiving streak with personal best; settings (target WPM, daily goal, error mode, keyboard fading).
**Avoids:** Pitfalls 7, 13, 14.
**Research flag:** standard.

### Phase 9: Optional Claude Text Source
**Rationale:** strictly additive; plugs into existing trait, pool and validator.
**Delivers:** `ClaudeProvider` (ureq; prompt with allowed charset and focus n-grams; JSON array; `stop_reason` handling incl. refusal and max_tokens); batched background prefetch into pool with timeout, backoff, circuit breaker; key in Credential Manager; online/offline status; hostile-output and network-off tests.
**Avoids:** Pitfall 11; Anti-patterns 2, 4.
**Research flag:** YES (prompt design, rejection rate, current model IDs and API version re-checked on the day).

### Phase Ordering Rationale
- Phase 0 before everything: timing path decides the `Observation` contract and error model.
- Phases 1-3 freeze the data contract and start real data accumulation early.
- Phase 4 before 5: selection consumes model weights; simulator is the only verification route.
- Phases 5-6 form the adaptive core and can overlap once the allowed-set interface is fixed.
- Phase 7 is the highest-risk character work, deliberately late.
- Phase 9 is additive; the app is complete without it.

### Research Flags
Needs deeper research or spikes: Phase 0 (input behaviour, capture decision); Phase 4 (statistical design); Phase 5 (licence wording, vocabulary minimums, Markov quality); Phase 7 (AltGr, dead keys); Phase 9 (Claude request shape, model IDs, API version, validator failure rates).
Standard patterns (skip research-phase): Phase 1 (pure Rust domain code), Phase 3 (SQLite WAL and migrations), Phase 6 (gate logic is tuned by simulation, not research), Phase 8 (charts, heatmap, streak UI).

## Confidence Assessment

| Area | Confidence | Notes |
|------|------------|-------|
| Stack | MEDIUM-HIGH | Versions verified on crates.io 2026-12-13. Raw Input AltGr/fake-Ctrl behaviour is standard Win32 but unverified on this machine. Claude model IDs and API version from cached docs (2026-11-03); re-check. |
| Features | MEDIUM | Genre mechanics corroborated, keybr internals not verifiable. Gate and order are own design choices. German letter frequencies corpus-dependent. |
| Architecture | MEDIUM-HIGH | Component structure sound. Algorithm parameters are starting values. Timing claims verified against egui and winit docs. |
| Pitfalls | MEDIUM | Windows and winit facts HIGH. Adaptive-model and motivation advice is domain knowledge. UNVERIFIED items need the Phase-0 spike. |

**Overall confidence:** MEDIUM-HIGH for stack and architecture; MEDIUM for adaptive model and unlock design until simulator and real data exist.

### Conflicts Between Research Files (resolve during planning)
- **Capture mechanism:** Raw Input thread (STACK) vs window-subclass stamping (ARCHITECTURE). See open decision.
- **Correctness channel:** STACK says the static table determines characters; ARCHITECTURE and PITFALLS compare produced `text` to expected char. Resolve together with the capture decision.
- **Gate constants:** FEATURES (confidence >= 1.0 on min(speed, accuracy), ~30 samples); ARCHITECTURE (n_eff >= 30-50, error <= 4-5%); PITFALLS (~95% accuracy, 70-80% of target speed while beginning). Starting points only; pick one in Phase 6 and tune.
- **Model IDs:** STACK lists specific Claude IDs; PITFALLS and ARCHITECTURE say keep them in configuration. Follow configuration rule.

### Gaps to Address
- **Input timing and layout behaviour on this machine:** unknown until Phase 0; explicit pass/fail criteria before Phase 1 completes.
- **Rust toolchain not installed:** rustup and MSRV 1.95 (eframe 0.38) required before any code.
- **Leipzig corpus licence:** conflicting CC BY and CC BY-NC wording; fetch manually and re-verify before redistribution. Tatoeba (CC BY 2.0 FR) verified. Keep a NOTICE screen.
- **Minimum vocabulary per unlock stage:** determine from corpus in Phase 5 to set cascade entry gates.
- **Unlock pacing and weakness thresholds:** hypotheses; validate with simulator and log gate decisions in early real use.
- **Dead-key and Sticky Keys behaviour with winit/egui focus:** unverified; covered by spike.
- **Keyboard poll-rate jitter:** hardware-dependent; below the relevant resolution (100-500 ms intervals).

## Sources
- **Primary (HIGH):** crates.io API (versions, MSRVs), queried 2026-12-13; egui source (egui-winit `on_keyboard_input`, eframe `raw_input_hook`) and egui 0.38 docs; winit PR #4562 and issue #1194; Microsoft Learn (GetMessageTime, ToUnicodeEx flag bit 2); Anthropic docs (no Rust SDK; `anthropic-version: 2026-10-21`; temperature/top_p/top_k removed); Tatoeba downloads (CC BY 2.0 FR); Dhakal et al., CHI 2018 (136M keystrokes).
- **Secondary (MEDIUM):** keybr.com README, help and user-group threads; Monkeytype About page; Tipp10 material; Wortschatz Leipzig usage terms (conflicting CC BY vs CC BY-NC); hermitdave/FrequencyWords (CC BY-SA 4.0); bevy_egui PR 149 and Sublime Text forum (AltGr as Ctrl+Alt); standard statistics and algorithms (EWMA, Beta-Bernoulli, shrinkage, Efraimidis-Spirakis).
- **Tertiary (LOW, context only):** GUI framework comparison blogs; GLFW forum; genre tools (ngram-type, ngrrram, ClickClack, leveltype); egno/keystrike wiki (different project; design inspiration only).

---
*Research completed: 2026-12-13*
*Ready for roadmap: yes, after the Phase-0 input spike decision is recorded (the spike gates Phase 1 completion, not the roadmap itself)*
