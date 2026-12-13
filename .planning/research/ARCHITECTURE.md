# Architecture Research

**Domain:** Adaptive touch-typing trainer, Rust desktop app (Windows, single user, German QWERTZ)
**Researched:** 2026-12-13
**Confidence:** MEDIUM-HIGH. Component structure and algorithms come from domain knowledge of adaptive trainers (keybr-style per-key confidence and unlocking) and standard Rust patterns. The egui/winit timing constraints were checked against current docs (egui 0.38 docs.rs, winit issue #1194). Weakness-score weights and thresholds are starting values that need tuning on real typing data. They are not research findings.

---

## Standard Architecture

### The one idea that shapes everything

Adaptive trainers split into two loops with very different time constants:

- **Hot loop (microseconds to milliseconds, per keystroke):** capture, compare with the expected character, emit an observation, update the in-memory skill model. This loop is synchronous, allocation-light and never touches disk or network.
- **Cold loop (seconds to minutes):** snapshot the skill model, derive per-item weakness weights, plan and select the next text, persist, and optionally ask an LLM for better sentences.

The only coupling between the loops is a **weakness snapshot** (`ItemWeights`) flowing from the skill model to the text planner, and a **text buffer** flowing back to the session engine. Everything else follows from keeping that boundary clean.

### System Overview

```
┌──────────────────────────────────────────────────────────────────────────┐
│                     UI THREAD  (eframe / egui, immediate mode)           │
│                                                                          │
│  ┌────────────┐  ┌────────────┐  ┌────────────┐  ┌──────────────────┐    │
│  │ TypingView │  │ OnScreenKb │  │ Stats/Heat │  │ Settings / Intro │    │
│  └─────▲──────┘  └─────▲──────┘  └─────▲──────┘  └────────▲─────────┘    │
│        │ SessionSnapshot / ViewModels (read-only)          │              │
│  ┌─────┴───────────────────────────────────────────────────┴──────────┐   │
│  │                       Coordinator (app runtime)                    │   │
│  │  owns: Session, SkillModel, Progression, TextBuffer, channels      │   │
│  └──┬───────────┬──────────────┬───────────────┬──────────────┬───────┘   │
│     │           │              │               │              │           │
│ ┌───▼────┐ ┌────▼─────┐ ┌──────▼──────┐ ┌──────▼─────┐ ┌──────▼───────┐   │
│ │Input   │ │Session   │ │SkillModel   │ │Progression │ │TextPlanner + │   │
│ │Capture │ │Engine    │ │(online stats│ │(unlock +   │ │Selector      │   │
│ │(stamp) │ │(state    │ │ + weakness) │ │ intro)     │ │(cascade)     │   │
│ └────────┘ │ machine) │ └──────┬──────┘ └──────┬─────┘ └──────┬───────┘   │
│            └──────────┘        │               │              │           │
│        tippen-core (pure, no I/O, no GUI, deterministic given RNG seed)   │
│  ┌────────────────────────────────────────────────────────────────────┐   │
│  │ KeyboardModel (QWERTZ: char→stroke, key→finger→hand, neighbors,    │   │
│  │ error classification)  -  read-only static data used by everything │   │
│  └────────────────────────────────────────────────────────────────────┘   │
└─────────────────┬──────────────────────────────────────┬─────────────────┘
        mpsc (StoreCmd)                         mpsc (GenRequest)
                  │                                      │
┌─────────────────▼─────────────┐        ┌───────────────▼───────────────────┐
│ PERSISTENCE THREAD            │        │ GENERATOR WORKER THREAD           │
│ rusqlite connection (WAL)     │        │ impl SentenceProvider for         │
│ keystroke log, sessions,      │        │ ClaudeProvider (blocking HTTP,    │
│ item snapshots, unlocks,      │        │ timeout, validation, retry)       │
│ sentence pool, settings       │        │ results -> mpsc -> UI thread      │
└───────────────────────────────┘        └───────────────────────────────────┘
```

### Component Responsibilities

| Component | Owns | Does NOT own | Implementation |
|-----------|------|--------------|----------------|
| **KeyboardModel** (`layout`) | Static QWERTZ data: `char -> Stroke{key, shift, altgr}`, `KeyId -> finger/hand/row`, neighbor sets, same-finger test, `classify_error(expected, typed)` | Any state | `const`/`static` tables plus pure functions |
| **InputCapture** | Turning OS/egui events into `KeyEvent{t_us, kind}` with a monotonic timestamp taken as early as possible. Filters key-repeat and handles dead keys | Interpretation of correctness | Thin adapter in the GUI crate. Core only sees `KeyEvent` |
| **SessionEngine** | Expected text, cursor, per-character state (pending/correct/corrected/error), pause detection, the stream of `Observation`s, live WPM/accuracy | Which text comes next, long-term stats | Pure state machine: `on_key(KeyEvent) -> SmallVec<SessionEvent>` |
| **SkillModel** | Online per-item stats (unigram/bigram/trigram/class), error confusion counts, rhythm metrics, decay. Produces `ItemWeights` and per-key `confidence` | Text choice, unlock decisions | Pure struct with `observe(&Observation)`, `weights(&Ctx)`, `snapshot()/restore()` |
| **Progression** | Unlock order, unlocked set, unlock rule evaluation, "introduced" flags, intro-drill specification | Stats math (it reads `confidence`) | Pure struct fed by `SkillModel` outputs. Emits `Unlocked(key)` |
| **TextPlanner** | Cascade decision (sentences, words, pseudo-words) from `allowed_set` plus candidate-pool sizes. Builds a `TextRequest` | Actual sampling | Pure function over corpus coverage |
| **Selector** | Weighted sampling of words, sentences and pseudo-word characters from `ItemWeights` | Corpus loading | Pure, takes `&mut impl Rng` |
| **Corpus** (`Lexicon`, `SentenceCorpus`, `PseudoWordModel`) | Bundled, build-time-generated German data, filtered per `allowed_set` and cached | Network | Binary assets built by `xtask`, loaded with `include_bytes!` |
| **SentenceProvider** (trait) | Sources of extra sentences: `BundledProvider` (instant), `ClaudeProvider` (slow, optional) | Selection. Providers only *add to the pool* | Trait plus two impls |
| **TextBuffer** | Queue of upcoming text chunks, low-water refill signal, flush on unlock | Generation | `VecDeque<Chunk>` on UI thread |
| **Store** | SQLite schema, migrations, batched writes, queries for history/heatmap | Domain logic | rusqlite on a dedicated thread, commands over channel |
| **Goals** | Daily minutes, streak calculation | | Pure functions over `daily_activity` rows |
| **GUI** | Rendering from snapshots. Never mutates domain state directly, only sends intents/key events to the Coordinator | | egui/eframe |
| **Coordinator** | Wiring: channel draining each frame, ordering of the hot path, lifecycle (start, pause, shutdown flush) | Domain rules | One struct in the app crate, driven from `App::update` |

---

## Recommended Project Structure

A Cargo workspace with a **pure core crate** is the key structural decision. It makes the adaptive logic testable headlessly (including a simulated typist) and keeps egui/rusqlite/HTTP out of the domain.

```
tippen/
├── Cargo.toml                    # workspace
├── assets/                       # generated by xtask, embedded via include_bytes!
│   ├── lexicon.bin               # words + frequency (+ lowercase variants)
│   ├── sentences.bin             # filtered German sentences with precomputed char sets
│   └── markov.bin                # char-level n-gram (order 2-3) for pseudo-words
├── crates/
│   ├── tippen-core/              # NO egui, NO rusqlite, NO http. Time = u64 µs passed in.
│   │   └── src/
│   │       ├── layout/           # qwertz_de.rs, finger.rs, strokes.rs, confusion.rs
│   │       ├── session/          # engine.rs, events.rs, rhythm.rs, metrics.rs
│   │       ├── skill/            # item.rs (ItemKey), stats.rs (EWMA/Beta), model.rs,
│   │       │                     # weakness.rs, replay.rs
│   │       ├── progression/      # order.rs, unlock.rs, intro.rs
│   │       ├── textgen/          # corpus.rs, planner.rs, selector.rs, pseudo.rs,
│   │       │                     # provider.rs (traits), validate.rs, buffer.rs
│   │       ├── goals.rs
│   │       └── sim/              # SimTypist for tests (feature "sim")
│   ├── tippen-app/               # binary
│   │   └── src/
│   │       ├── main.rs
│   │       ├── runtime/          # coordinator.rs, channels.rs, pipeline.rs
│   │       ├── gui/              # typing_view.rs, keyboard_widget.rs, stats_view.rs,
│   │       │                     # settings_view.rs, intro_overlay.rs, theme.rs
│   │       ├── input.rs          # egui -> KeyEvent adapter, timestamping
│   │       ├── store/            # schema.rs, migrations/, writer.rs, queries.rs
│   │       └── llm/              # claude.rs (ClaudeProvider), prompt.rs
│   └── xtask/                    # `cargo xtask corpus` builds assets from raw corpora
└── tests/                        # integration: simulated typist convergence
```

### Structure Rationale

- **`tippen-core` is pure:** time arrives as a `u64` microsecond timestamp, randomness as `&mut impl Rng`, and persistence as plain `serde` structs. This gives deterministic tests, replay of recorded sessions, and a headless simulator that proves "the text adapts" without a GUI.
- **Traits live in core, impls in app:** `SentenceProvider` is defined in core. `ClaudeProvider` (needs HTTP) lives in `tippen-app/llm`. The core never learns that a network exists.
- **`xtask` for corpora:** corpus processing (filtering, frequency counts, Markov training) is an offline build step. The runtime only loads compact binaries and needs no parsing.
- **`layout` is a leaf module:** every other component depends on it and it depends on nothing.

---

## Architectural Patterns

### Pattern 1: Event-sourced skill model (raw log is truth, model is a cache)

**What:** Persist every keystroke observation (append-only). The `SkillModel` state (item stats) is a derived snapshot that is saved for fast startup but can be **rebuilt by replaying the log** (`skill::replay`).
**When to use:** Always here. The weakness algorithm will be retuned several times and you do not want to lose history or be stuck with old parameters.
**Trade-offs:** Slightly more schema (a log table plus a snapshot table). Volume is trivial: about 3,000 keystrokes per day, roughly 1M per year, which SQLite handles without trouble. Replay of 1M events is a one-off cost of about a second.

```rust
// core: the unit of truth. Everything downstream derives from this.
pub struct Observation {
    pub t_us: u64,                 // monotonic timestamp of the keydown
    pub expected: char,
    pub typed: char,               // == expected when correct
    pub prev: Option<char>,        // within-word predecessor (None at word start)
    pub prev2: Option<char>,
    pub latency_us: Option<u32>,   // since previous *accepted* keystroke; None for first key / after pause
    pub first_attempt: bool,       // false when this slot had an earlier wrong keystroke
    pub session_id: u32,
}
```

### Pattern 2: Hierarchical (shrinkage) statistics for sparse n-grams

**What:** Bigram and trigram stats are sparse (thousands of items, few samples each). Give each n-gram a **prior borrowed from a coarser class**: the unigram baseline of its second key, then a layout class (same-finger bigram, same-hand adjacent finger, hand alternation, row jump). Flag an n-gram only when its *excess* latency over the prediction from its parents is large and well-sampled.
**When to use:** For all bigram/trigram weakness. Otherwise "slow key" and "slow combination" are indistinguishable and every bigram containing a slow key lights up.
**Trade-offs:** More bookkeeping. It is the difference between "ö is slow" and "the transition `ei` specifically is slow", which is what the project requires ("problematische Bigramme/Trigramme").

```rust
// excess = how much slower than expected given the second key alone
let expected = unigram[b].lat_ewma_us;
let excess = (bigram.lat_ewma_us - expected).max(0.0) / target_us;
// shrink toward 0 when n_eff is small
let shrink = bigram.n_eff / (bigram.n_eff + K_PRIOR);   // K_PRIOR ~ 8
let slow_component = excess * shrink;
```

### Pattern 3: Thompson-style uncertainty in weakness (explore vs exploit)

**What:** The weakness of an item is not just "how bad is the point estimate" but also "how unsure are we". Sample the error rate from its Beta posterior (or add a `1/sqrt(n_eff+1)` exploration bonus). Rarely seen items then get re-tested naturally, and a lucky streak cannot hide a weak key forever.
**When to use:** In `weights()`. This covers the "decay / forgetting / confidence" requirement with one mechanism: counts decay over time, so uncertainty grows again and stale items resurface.
**Trade-offs:** Weights vary run to run (stochastic). Use a seeded RNG in tests. In production the variation is a feature.

### Pattern 4: LLM as pool augmenter, not as the realtime text source

**What:** Do not stream LLM text straight into the typing view. Instead the LLM batch-generates validated sentences for a given `(allowed_set, focus items)` request. The sentences go into the **sentence pool** (memory plus a SQLite table), and the **same Selector** that handles bundled sentences chooses among them using current weights.
**When to use:** Always for the Claude path.
**Why this beats "generate on demand":**
- Latency becomes irrelevant. The typist never waits, and the pool is persisted so offline sessions still benefit from earlier generations.
- The adaptivity logic exists once (the Selector), not once per source.
- Validation happens once at ingest (see Pattern 5).
- Cost is controlled: a few batched calls (for example 20 sentences) instead of one per line.
**Trade-offs:** Adaptation to a very recent weakness lags until the next batch. That is acceptable because local selection from the pool re-weights immediately.

### Pattern 5: Hard validation gate on all generated text

**What:** Every sentence from any provider passes `validate(text, allowed_set)`: all characters must be in the allowed set (after case policy), length within bounds, no double spaces, normalized quotes and dashes, Unicode NFC. Failures are discarded or repaired deterministically. The Claude prompt asks for compliance, but the code never *trusts* it.
**When to use:** At every provider boundary. LLMs routinely violate "only use these letters", and one stray `ß` before unlock destroys the premise of progressive unlocking.

### Pattern 6: Capability-driven cascade, blended per chunk

**What:** The cascade (sentences, words, pseudo-words) is chosen from **corpus coverage**, not from a hard-coded unlock level. For each tier compute `|candidates(allowed_set)|` and whether it has enough items touching the current focus. With 8 home-row keys there are only a handful of real words and no sentences, so the planner naturally selects pseudo-words with a few real words mixed in. As keys unlock, the higher tiers cross their thresholds on their own.
**Blend, do not switch:** use for example 70% from the best available tier and 30% from the tier below. This avoids abrupt style jumps and keeps text varied.

```rust
pub enum Tier { PseudoWords, Words, Sentences }

pub fn plan(allowed: &CharSet, corpus: &Corpus) -> TierMix {
    let words = corpus.words_for(allowed).len();           // cached per allowed-set hash
    let sents = corpus.sentences_for(allowed).len();
    match (words, sents) {
        (_, s) if s >= 40 => TierMix::new(Tier::Sentences, 0.7, Tier::Words, 0.3),
        (w, _) if w >= 25 => TierMix::new(Tier::Words, 0.7, Tier::PseudoWords, 0.3),
        _                 => TierMix::new(Tier::PseudoWords, 0.8, Tier::Words, 0.2),
    }
}
```

### Pattern 7: Passive, append-only text stream

**What:** Once a chunk is visible to the typist it never changes. New text is appended at word or sentence boundaries, only beyond the visible lookahead (about 2 lines, 60-120 chars). Do not regenerate or reshuffle text under the user's eyes.
**Why:** Moving targets break blind typing and corrupt timing data.

---

## Data Flow

### Hot path (per keystroke, all on the UI thread, no I/O)

```
OS key event (winit) ──► egui Event::Text / Event::Key{repeat}
        │
        ▼
InputCapture: stamp t_us = monotonic_now()  (earliest possible point), drop repeat=true
        │  KeyEvent{t_us, Char(c) | Backspace | Escape...}
        ▼
SessionEngine.on_key()
   - compares with expected char at cursor
   - correct  -> advance cursor, emit Observation{latency vs prev accepted key}
   - wrong    -> mark error, cursor does NOT advance, emit Observation{typed != expected}
   - pause gap > ~2 s -> latency recorded as None (hesitation counted separately)
        │  Vec<Observation>, SessionEvent (WordDone, ChunkDone, ...)
        ├──► SkillModel.observe()     O(1): updates ~3 unigram/bigram/trigram items + classes
        ├──► Progression.check()      O(#unlocked keys), only at word boundaries
        └──► store_tx.send(StoreCmd::Keystroke(obs))   non-blocking send into mpsc buffer
        ▼
UI renders next frame from SessionSnapshot (colored chars, cursor, WPM, next-key highlight)
```

### Cold path (word/chunk boundaries and background)

```
SessionEngine: ChunkDone / lookahead < low-water
        ▼
Coordinator: weights = SkillModel.weights(target_us, now)        ItemWeights (normalised 0..1)
             ctx     = PracticeContext{ allowed, weights, new_key_quota, recent_words }
        ▼
TextPlanner.plan(ctx) ──► TierMix
        ▼
Selector.pick(ctx, TierMix, rng) ──► Chunk{ text, tier, targeted_items }   (~1-3 ms, cached pools)
        ▼
TextBuffer.push_back(chunk)  ──► SessionEngine.append(chunk)

Background:
  pool_size(for current allowed set) < N  OR  unlock happened  OR  periodic
        ▼ GenRequest{allowed, focus_items (top-k weights), n=20}  (snapshot, no shared state)
  Generator worker: ClaudeProvider.fetch() -> validate() -> GenResult(Vec<Sentence>)
        ▼ mpsc
  Coordinator drains in update(): add to SentenceCorpus pool + store_tx.send(SavePool)
```

### Unlock and introduction flow

```
Progression.check() -> Unlocked(key)
   1. TextBuffer.truncate_after_current_word()     (do not interrupt mid-word)
   2. allowed_set += key (+ derived chars; Shift/AltGr variants per group rules)
   3. Intro session: IntroSpec{ key, finger, hand, position, drill_chars: ~30 }
      GUI shows overlay with highlighted key on the on-screen keyboard
   4. Persist Unlocked{key, t}, introduced=true; selector's new_key_quota gives the key
      ~35-40% of chars for the next ~150 characters, then the normal weights take over
```

### State Management

State is **single-owner on the UI thread**. There are no `Arc<Mutex<…>>` around domain state.

```
Coordinator { session, skill, progression, buffer, corpus, rng, goals }
     ▲ drain try_recv() each frame: GenResult, StoreAck, ...
     │
App::update(ctx, frame):
     1. input = collect key events (each already timestamped)
     2. coordinator.handle_keys(input)          // hot path
     3. coordinator.drain_channels()            // cold results
     4. coordinator.tick(now)                   // refill, pause, daily-goal accounting
     5. gui.render(&coordinator.view())         // read-only snapshots
Workers get a cloned egui::Context and call ctx.request_repaint() after sending results
(egui's Context is cheap to clone and safe to use from other threads).
```

### Key Data Flows

1. **Keystroke to model:** `KeyEvent -> Observation -> SkillModel.observe -> (async) Store log`. The model is updated before the next frame, so it adapts within a session.
2. **Model to text:** `SkillModel -> ItemWeights -> Selector -> Chunk -> Session`. This is the adaptivity loop and the product's core value. It must be testable headlessly.
3. **Model to progression:** `SkillModel.confidence(key) -> Progression -> Unlocked -> allowed_set -> Planner/Corpus filter`. A one-way dependency. Progression never writes to the model.
4. **LLM to pool:** `GenRequest(snapshot) -> worker -> validate -> pool -> Selector`. The LLM never touches the session directly.
5. **Persistence:** log events stream out. Snapshots are written periodically (every ~60 s, at session end, and on exit). Startup loads the snapshot, then replays only log rows newer than it.

---

## Threading Model

| Thread | Owns | Blocks on | Notes |
|--------|------|-----------|-------|
| **UI** (main, eframe) | All domain state, rendering, RNG, text selection | Nothing external | Frame budget is much smaller than 16 ms. The hot path is microseconds. Selector is about 1-3 ms and uses a pool cached per `allowed_set` hash (recomputed only on unlock) |
| **Persistence** | SQLite connection | `rx.recv()` on `StoreCmd` | Batches keystrokes (flush every ~2 s or 200 events, in one transaction). Flushes synchronously on shutdown |
| **Generator** | `ClaudeProvider`, HTTP client | `rx.recv()` on `GenRequest` | At most one request in flight. Timeout (~20 s), exponential backoff, circuit breaker after N failures, silent fallback to bundled pool |

**Recommendation: plain `std::thread` plus `std::sync::mpsc` (or `crossbeam-channel`), blocking HTTP client, no tokio in v1.** Claude calls are rare (a batch every few minutes at most) and need no streaming, so an async runtime is added complexity that buys nothing. Revisit only if streaming responses become a requirement.

**Why no separate "model thread":** the per-keystroke update is O(1) and costs microseconds. Moving it behind a channel adds latency and synchronization bugs for no benefit. Keep it on the UI thread and push only *persistence* off-thread.

**Keystroke timing capture (verified constraint):**
- egui `Event::Key` and `Event::Text` carry **no timestamp** (checked in the egui 0.38 docs). `Event::Key` has `key`, `physical_key`, `pressed`, `repeat`, `modifiers`. `Event::Text` is just a `String`.
- winit does not yet expose OS event timestamps (issue #1194 is open, an implementation PR is in progress). Windows `GetMessageTime` has only about 16 ms resolution and uses a different clock from `Instant` anyway, so it would not be better.
- **Therefore timing precision equals the latency to your own timestamp.** Stamp `Instant::now()` (converted to µs since session start) as early as possible, in egui's `raw_input_hook` or at the start of `update`. In reactive mode a repaint is triggered by each input event, so jitter is bounded by about one frame (about 16 ms at 60 Hz, about 7 ms at 144 Hz).
- 16 ms of jitter against typical 100-250 ms inter-key intervals is acceptable for **statistical** models, provided you use robust statistics (log-latency, EWMA, median/MAD, no raw min/max). It is not acceptable for single-event decisions.
- **Mitigation if the spike shows it matters:** subclass the window procedure (`SetWindowSubclass` via the `windows` crate) and stamp `QueryPerformanceCounter` in `WM_KEYDOWN`/`WM_CHAR`, pushing `(t, char)` into a channel the UI thread drains. That gives per-message arrival time independent of frame rate. Because `InputCapture` produces the core's `KeyEvent` type, swapping the source changes nothing downstream. **This is the single most important early spike.**

---

## Core Algorithms

### A. Keyboard model (German QWERTZ)

```rust
pub struct Stroke { pub key: KeyId, pub shift: bool, pub altgr: bool }
pub enum Finger { LPinky, LRing, LMiddle, LIndex, RIndex, RMiddle, RRing, RPinky, Thumb }
pub fn stroke_for(c: char) -> Option<Stroke>;          // 'A' -> Shift+KeyA ; '@' -> AltGr+KeyQ
pub fn finger_of(k: KeyId) -> Finger;                  // Q/A/Y/1 -> LPinky etc.
pub fn neighbors(k: KeyId) -> &'static [KeyId];        // physically adjacent on same/adjacent rows
pub fn shift_hand_for(k: KeyId) -> Hand;               // shift is pressed by the *opposite* hand
pub fn classify_error(expected: Stroke, typed: Stroke) -> ErrorKind;
// ErrorKind: Neighbor, SameFingerOtherRow, SameHandOtherFinger, OtherHand,
//            MissingShift, MissingAltGr, Transposition(next expected), Doubled, Skipped
```

- Mapping is defined by **physical key position**, with characters derived from it. Finger assignment follows position, not glyph.
- `Transposition` is detected when `typed == next expected char`. This is a very common error and is distinct from a fingering confusion.
- `Shift` and `AltGr` are tracked as their own skill items (for example `Mod(ShiftL)`, `Mod(ShiftR)`) because "capital letters are slow" is usually really "the shift hand is slow or wrong".
- German-specific: `^`, `´` and `` ` `` are **dead keys** on the German layout and produce no `Event::Text` until the next key. Handle them as a unit (see Pitfalls) or unlock them last.
- Unlock units are **key groups**: base keys, then Shift plus capitals, then punctuation, digits, and AltGr symbols (`@ € | \ { [ ] } ~`).

### B. Latency attribution and cleaning

```
latency(i) = t_keydown(correct press of char i) - t_keydown(accepted press of char i-1)
```

- Attribute latency to the **expected char** (and its bigram/trigram context), and only when `first_attempt == true`. If the slot had an error, the interval includes recovery. Store it separately as `recovery_us` and exclude it from speed stats. Error stats pick it up instead.
- Drop `latency` (set to `None`) when the gap exceeds `PAUSE_US` (about 2 s, or about 5x the user's median). It is a pause, not slowness. Count it as a "hesitation" event instead.
- Work in **log space** (`ln(latency_ms)`). Latencies are log-normal, so means in linear space are dominated by outliers.
- Space is a key like any other and has its own stats. Bigrams may span word-start/word-end including space. Trigrams stay within a word.
- Ignore events while the window is unfocused. Auto-pause on focus loss. Ignore `repeat == true`.

### C. Online item statistics (decay, EWMA, Beta)

```rust
pub struct ItemStats {
    pub n_eff: f32,          // effective sample count (decayed)
    pub lat_mean: f32,       // EWMA of ln(latency_ms)
    pub lat_var: f32,        // EW variance of ln(latency_ms)
    pub err_a: f32,          // Beta(err_a, err_b): errors vs successes, decayed
    pub err_b: f32,
    pub last_seen_us: u64,
}
// prior: Beta(1, 19) -> ~5% error expectation. Prevents 0/1 extremes.

fn observe(&mut self, now: u64, obs: &Observation, p: &Params) {
    self.decay_to(now, p);                                   // lazy exponential forgetting
    if obs.first_attempt { if obs.correct { self.err_b += 1.0 } else { self.err_a += 1.0 } }
    if let (true, Some(l)) = (obs.correct && obs.first_attempt, obs.latency_us) {
        self.n_eff += 1.0;
        let alpha = (1.0 / self.n_eff).max(p.ewma_alpha_min);   // 1/n early, floor ~0.10-0.15
        let x = (l as f32 / 1000.0).ln();
        let d = x - self.lat_mean;
        self.lat_mean += alpha * d;
        self.lat_var = (1.0 - alpha) * (self.lat_var + alpha * d * d);
    }
}

fn decay_to(&mut self, now: u64, p: &Params) {
    let dt_days = (now - self.last_seen_us) as f32 / 86_400e6;
    let g = 0.5f32.powf(dt_days / p.half_life_days);          // half-life ~ 7-14 days
    self.n_eff *= g;
    // pull Beta counts toward the prior rather than toward zero
    self.err_a = PRIOR_A + (self.err_a - PRIOR_A) * g;
    self.err_b = PRIOR_B + (self.err_b - PRIOR_B) * g;
    self.last_seen_us = now;
}
```

- `ItemKey` is an enum: `Uni(char)`, `Bi(char,char)`, `Tri(char,char,char)`, `Class(ClassId)`, `Mod(ModKey)`. Store in a `HashMap<ItemKey, ItemStats>`.
- Bound trigram growth: prune items with `n_eff < 0.5` that are older than a threshold (an LRU cap of about 20k entries).
- **Per-user baseline:** also maintain a rolling median of the user's own latencies (`user_baseline_us`). Selection weights use **slowness relative to the user's baseline** (what is *specifically* weak). Unlock decisions use **slowness relative to the target WPM** (what is *objectively* too slow). Mixing these up is a classic mistake: a uniformly slow beginner would otherwise see "everything is weak" and get no useful focus.

### D. Weakness score and per-key confidence

```
target_us   = 60_000_000 / (5 * target_wpm)             // 5 chars per word convention
speed_ratio = target_us / exp(lat_mean)                 // >= 1.0 means at/above target
confidence  = clamp(speed_ratio, 0, 1.5) * (1 - err_mean/ERR_CAP)  // single number for unlock + display

// weakness in [0,1] for selection:
err   = clamp(err_sample / 0.10, 0, 1)                 // 10% error or worse == max
slow  = clamp(rel_slowness, 0, 1)                      // vs user's baseline, plus excess for n-grams (Pattern 2)
unc   = 1 / sqrt(n_eff + 1)                            // exploration bonus
weakness = 0.45*err + 0.40*slow + 0.15*unc             // starting values - tune on real data
weight   = BASE + weakness.powf(GAMMA)                 // BASE ~ 0.05, GAMMA ~ 2: concentrates mass on the worst
```

- `err_sample` is drawn from the Beta posterior (Pattern 3). Use the posterior mean for display and for unlock decisions (deterministic), and the sample for selection (exploration).
- **Rhythm** (`session::rhythm`): over a rolling window of about 20 within-word intervals compute `cv = std(ln interval)` and `stumble_rate = share of intervals > 2.0 x window median`. Store per session (for the history graph). Attribute stumbles to the key *preceding* the stumble (`Mod`/`Uni` items get a `stumble_before` counter) so rhythm problems can influence selection. Rhythm is the lowest-priority signal: start with display only, then fold into `slow`.
- **Confusion tracking:** `HashMap<(KeyId expected, KeyId typed), u32>` plus per-`ErrorKind` and per-finger aggregates. This is the data behind finger-level diagnoses ("right ring finger lands on middle finger's key"). It also feeds selection: a confused pair `(a,b)` adds weight to words where `a` and `b` occur near each other.

### E. Unlock rule (progression)

```
unlock_next when, for ALL currently unlocked keys k:
    n_eff(k)      >= MIN_SAMPLES (about 30-50)
    confidence(k) >= 1.0           // at or above target speed
    err_mean(k)   <= ERR_OK (about 4-5%)
AND the key most recently unlocked has been practiced for at least ~X characters
```

- Evaluate only at word boundaries (cheap, avoids flicker).
- Order = a static list in `progression::order`: home row `a s d f j k l ö`, then `e n` (very frequent), `i r t`, then `g h`, `u o`, and so on. Alternate hands for balance and defer pinky and stretch keys. A later refinement: pick the next key that **maximizes the number of newly formable words per unit of difficulty** (greedy over the lexicon). Start static, it is easier to reason about.
- Unlock **units** are groups where required (for example Shift is unlocked together with "capitals"; `ä ö ü ß` each as a key). Because Shift is a skill in its own right, unlocking it triggers an intro drill with an emphasis on the opposite hand.
- Provide a manual escape hatch (setting: "unlock next now" / "relock"). It costs almost nothing and avoids a stuck user because of a mis-tuned threshold.

### F. Adaptive text selection (words)

```rust
/// Weighted sampling without replacement (Efraimidis-Spirakis): key = u^(1/w); take top-n.
fn pick_words(pool: &[Word], w: &ItemWeights, st: &ChunkState, n: usize, rng: &mut impl Rng) -> Vec<&Word> {
    let mut keyed: Vec<(f32, &Word)> = pool.iter().filter_map(|word| {
        if st.recent.contains(word.id) { return None; }               // no repeats within last K words
        // sum of item weights, discounted for items already covered in this chunk (diversity)
        let mut s = EPS;
        for item in word.items() {                                    // precomputed uni/bi/tri keys
            s += w.get(item) * st.coverage_discount(item);            // 0.5^times_already_used
        }
        s /= (word.len() as f32).sqrt();                               // do not let long words dominate
        s *= word.freq.powf(FREQ_BETA);                                // FREQ_BETA ~ 0.3: prefer common words
        Some((rng.gen::<f32>().powf(1.0 / s), word))
    }).collect();
    keyed.select_nth_unstable_by(n, |a, b| b.0.partial_cmp(&a.0).unwrap());
    keyed.into_iter().take(n).map(|(_, w)| w).collect()
}
```

Policy around the raw sampler (this matters more than the sampler itself):

- **Focus/free mix:** about 65% of words from the weakness-weighted sampler, about 35% from a frequency-weighted "natural" sampler. Without the free share the text collapses onto the worst 2-3 items (boring, overfits) and the model stops seeing fresh data on the other keys.
- **New-key quota:** the most recently unlocked key (for about 150-300 chars) is guaranteed in about 35-40% of words, regardless of weights.
- **Diversity:** each use of an item in a chunk halves its remaining weight. Same-word repeats are forbidden within the last K (about 30) words.
- **Cost:** a pool of 50k filtered words times about 10 items is under 1 M operations (a few ms). The pool is **cached per `allowed_set` hash**, so scoring touches only the filtered subset (usually a few thousand words). No inverted index is needed in v1.
- **Case policy:** until Shift is unlocked, the corpus is **lowercased** (including nouns and sentence starts). Real German capitalization appears when Shift/capitals unlock. This is a deliberate trade-off (slightly odd-looking text early on versus violating the unlock model).

### G. Sentence selection

`score(sentence) = mean item weight over its n-grams` (density, not sum, so length does not bias selection). Sample the top-K (K about 50) via softmax with temperature T about 0.5 for variety. Sentences come from the same pool for bundled and Claude-generated text, so selection treats both identically. Tag the provenance for display.

### H. Pseudo-words (tier C, local "model")

A char-level Markov model (order 2-3) trained offline on a German lexicon, restricted at runtime to the allowed alphabet and renormalized. Pronounceable letter sequences that stay "German-shaped" come out of this directly.

```
p'(c | ctx) ∝ p_markov(c | ctx) * (1 + λ*w_uni(c) + λ*w_bi(last, c) + λ*w_tri(ctx2, c))
```

The same weakness weights bias generation toward weak bigrams/trigrams. This **reuses the weights from F** and gives the local generator "adaptivity" without a neural model. Typical word length is 3-7, with a space after each. For the earliest stage (about 8 keys) add deterministic bigram drills (`jfj ff jj dkd`) when a single bigram dominates the weakness list.

**Recommendation for the "local model" question:** an n-gram/Markov model plus real-word and real-sentence retrieval covers the whole cascade offline, runs in microseconds, ships as a few hundred KB, and is trivially testable. An embedded mini-LLM (for example via candle/llama.cpp) costs hundreds of MB, adds a heavy dependency, and cannot reliably obey "only these letters" without the same validation gate that is needed anyway. If sentence quality in the middle stages (about 15-20 keys, where few real sentences exist) turns out to be the weak spot, the Claude path (Pattern 4) is the designed escape hatch. Research on this point is flagged for the text-generation phase.

### I. Provider traits

```rust
// core
pub struct PoolRequest { pub allowed: CharSet, pub focus: Vec<ItemKey>, pub count: usize, pub case_policy: CasePolicy }
pub trait SentenceProvider: Send {
    fn name(&self) -> &'static str;
    /// May block (network). Called only from the generator worker thread (or at startup for the bundled one).
    fn fetch(&self, req: &PoolRequest) -> Result<Vec<String>, ProviderError>;
}
// app: BundledProvider (instant, filters sentences.bin), ClaudeProvider (blocking HTTP + prompt + validate)
```

Prompt design for Claude (details for the later phase): pass the allowed characters explicitly, the focus bigrams as "try to include words with …", target length (about 40-90 chars per sentence), and a request for a JSON array. Always run `validate()` on the result. API key storage: **Windows Credential Manager** (`keyring` crate) rather than plaintext in the DB or a config file.

### J. Session policy decisions (make these explicit in the roadmap)

- **Error handling:** recommended default is that the cursor does **not advance** on a wrong key (the char is highlighted red) and the correct key must be pressed. No Backspace is required. This keeps data clean: every slot has exactly one correct press and N wrong attempts. Backspace is accepted but not required, and is never punished. This is the keybr-style choice. Alternatives (free-flow with Backspace correction) produce messier observations. The data model above supports both, so this stays a Settings option.
- **Session = unit of daily accounting:** a day counts toward the goal by *active typing minutes* (time with keystrokes, excluding pauses over about 5 s). "Day" is defined in local time (decide the rollover hour, for example 04:00, so late-night practice does not break streaks).

---

## Persistence Schema (SQLite, WAL)

| Table | Purpose | Notes |
|-------|---------|-------|
| `keystrokes` | Append-only observation log (the truth) | `(id, session_id, t_us, expected, typed, prev, prev2, latency_us, first_attempt)`. Index on `session_id`, `t_us` |
| `sessions` | start/end, active_ms, target_wpm at the time, chars, errors, WPM, accuracy, rhythm cv | History graphs |
| `item_stats` | Snapshot of `SkillModel` | `(item_key, blob/columns, updated_at)`. Rebuildable from the log |
| `confusions` | `(expected, typed, count)` | Rebuildable |
| `unlocks` | `(key, unlocked_at, introduced_at)` | Never rebuilt. Part of the user's state |
| `sentence_pool` | Generated + bundled-additions | `(id, text, source, allowed_hash, created_at, used_count)` |
| `daily_activity` | `(date, active_ms)` | Streak/goal; derivable from sessions but kept for speed |
| `settings` | key/value (target WPM, daily goal, policy flags) | API key is NOT stored here |

Use `PRAGMA user_version` plus a small migration runner (for example `rusqlite_migration`). Store it in `%APPDATA%` (via the `dirs` crate). Write on the persistence thread only. Flush on session end and on shutdown, and do not rely on Drop alone (add a window-close hook that waits for the writer thread).

---

## Suggested Build Order (dependency-driven)

```
layout ─► session engine ─► input capture+GUI typing ─► persistence ─► skill model ─► text selection ─► progression/intro
  (1)           (2)                 (3, TIMING SPIKE)         (4)            (5)             (6)               (7)
                                                                                                                │
                                         sentences+charset growth (8) ─► stats/goals (9) ─► Claude provider (10)
```

| # | Slice | Why here | Delivers / de-risks | Research flag |
|---|-------|----------|---------------------|---------------|
| 1 | Workspace + `tippen-core` skeleton, **KeyboardModel** (QWERTZ, fingers, neighbors, `classify_error`), unit tests | Everything depends on it, zero dependencies | Correct char to key mapping, AltGr/Shift/dead keys documented | Standard |
| 2 | **SessionEngine** state machine with fixed text, Observation emission, latency cleaning | Pure and testable before any GUI | Core data contract (`Observation`) frozen early | Standard |
| 3 | **eframe window + InputCapture + TypingView + OnScreenKeyboard** (static text, finger colors) | First playable thing. **Timing spike:** measure jitter and event-to-timestamp latency, test `Event::Text` vs `Event::Key`, dead keys, repeat, focus loss | Validates (or forces the WM subclass fallback for) the project's key latency constraint | **Deeper research/spike: input timing on Windows** |
| 4 | **Store** (keystroke log, sessions, migrations, writer thread) | Needs a stable `Observation`. Data starts accumulating from now on, so every later tuning can replay it | Persisted history, shutdown-safe | Standard |
| 5 | **SkillModel** (item stats, decay, weights, confusions, rhythm) + `replay` + **SimTypist** headless test | The product's brain. Build it before text selection so the selector has real weights to consume | Proof of adaptation without a GUI. Heatmap view possible | **Tuning phase: parameters need real data** |
| 6 | **Corpus (`xtask`) + Lexicon + PseudoWordModel + Planner/Selector + TextBuffer** wired into the live flow | Closes the adaptive loop with tiers 1-2 (pseudo-words, words) | The "endless flow that adapts" is demonstrable here | **Research: corpus source/licence, Markov restricted-alphabet quality** |
| 7 | **Progression + Intro mode** (unlock rule, order, intro overlay) | Needs both skill confidence and allowed-set filtering | Home-row start to progressive unlock | Standard (tune thresholds) |
| 8 | **Sentence tier**, Shift/capitals, punctuation, digits, AltGr groups, case policy | Needs unlock groups and corpus coverage thresholds | Full char range | Mixed: AltGr and dead keys need care |
| 9 | **Stats views, heatmap, history, goals + streak, settings** (WPM target) | Reads existing data, low risk | Visible progress, daily habit | Standard |
| 10 | **ClaudeProvider + generator worker + pool + key storage** | Strictly additive and optional. The app is complete without it | Natural sentences | **Research: prompt design, validation failure rates, cost** |

**Ordering rationale:**
- The `Observation` struct (step 2) is the contract between hot path, model, and store. Freeze it early. Changing it later invalidates the log.
- Step 4 (persistence) comes **before** the skill model so real typing data accumulates during development and the model can be tuned against it by replay.
- The skill model (5) precedes text selection (6) because the selector's inputs are the model's outputs, and the SimTypist test is the only way to verify the core value without hours of manual typing.
- Claude (10) is last: it plugs into an existing trait and pool, so deferring it cannot block anything.
- Steps 6 and 7 can be developed in parallel after 5 if desired. The allowed-set parameter is the interface between them.

---

## Anti-Patterns

### Anti-Pattern 1: Timing keystrokes by frame time or `ctx.input().time` alone

**What people do:** read the per-frame input time for all events of that frame.
**Why it's wrong:** several keys in one frame share a timestamp, latency becomes quantized to frame length, and the "rhythm" signal turns into a rendering artifact.
**Do this instead:** one dedicated `InputCapture` that stamps each event once, as early as possible (and, if the spike demands it, from a window-procedure hook). Keep timestamps monotonic (`Instant`), never wall clock.

### Anti-Pattern 2: Blocking or I/O on the keystroke path

**What people do:** write each keystroke to SQLite or call the LLM inline, "just for now".
**Why it's wrong:** one disk stall or slow network call produces visible lag and corrupts timestamps of the next keys.
**Do this instead:** channel to the persistence thread, LLM only via the pool and worker. The UI thread never waits.

### Anti-Pattern 3: Persisting only aggregates

**What people do:** save the current averages and discard the keystrokes.
**Why it's wrong:** it locks in the first version of the weakness algorithm. History graphs, heatmaps over time and retuning all become impossible.
**Do this instead:** event-sourced log plus a rebuildable snapshot (Pattern 1).

### Anti-Pattern 4: Trusting LLM output

**What people do:** show whatever the model returns.
**Why it's wrong:** it will contain characters outside the unlocked set, odd quotes, line breaks, and sometimes refusals or preambles.
**Do this instead:** strict `validate()` at ingest (Pattern 5), pool persistence, silent fallback.

### Anti-Pattern 5: Absolute latency as the selection signal

**What people do:** rank keys by raw milliseconds.
**Why it's wrong:** a beginner is slow everywhere, so all keys are "weak" and the focus carries no information. Raw ms also confounds key difficulty with the preceding key.
**Do this instead:** relative-to-user-baseline for selection, relative-to-target for unlocking, and excess-over-parent for n-grams (Pattern 2).

### Anti-Pattern 6: Over-focusing on the single worst item

**What people do:** weight the top weakness at about 100%.
**Why it's wrong:** the text turns into `ei ei ei`, practice becomes boring and the model gets no fresh data about other items (so it cannot notice improvement either).
**Do this instead:** focus/free mix, diversity discount, a `BASE` weight floor, and the exploration bonus.

### Anti-Pattern 7: Changing text under the cursor

**What people do:** regenerate the visible text whenever the weights change.
**Why it's wrong:** it breaks blind typing and makes timing data incomparable.
**Do this instead:** append-only stream (Pattern 7). Adaptation takes effect at the next chunk, about 2 lines ahead.

### Anti-Pattern 8: GUI types in the core, shared mutable domain state

**What people do:** `Arc<Mutex<AppState>>` shared between UI and worker threads, egui types inside the domain.
**Why it's wrong:** it blocks headless tests and the SimTypist, and creates lock contention on the hot path.
**Do this instead:** single-owner state on the UI thread, immutable snapshots to workers, results returned over channels.

### Anti-Pattern 9: Deriving the finger from the typed glyph on an unknown OS layout

**What people do:** assume the OS keyboard layout is German.
**Why it's wrong:** if Windows is set to US or another layout, `Event::Text` and physical positions disagree, and every finger diagnosis is wrong.
**Do this instead:** compare `Event::Text` (layout-aware, the char the user produced) against the expected char for *correctness*, and use the expected char's stroke for *finger attribution*. On startup, verify the active layout is German (or show a warning) using the physical key versus produced char pair.

---

## Scaling Considerations

The scaling axis here is **data volume per single user over time**, not user count.

| Scale | Architecture Adjustments |
|-------|--------------------------|
| 1 month (about 100k keystrokes) | Everything in memory. Startup replays from the snapshot. Nothing to optimize |
| 1 year (about 1M keystrokes) | Always load the snapshot and replay only newer log rows. Add indexes (`session_id`, `t_us`). Prune trigram items below a count/age threshold |
| 5 years (about 5M+ keystrokes) | Optional: roll old log rows into per-day aggregates (keep the raw log for the last N months). History graphs query `sessions`, not `keystrokes` |

### Scaling Priorities

1. **First bottleneck:** trigram `HashMap` growth and startup replay time. Fix with the snapshot, pruning and a cap.
2. **Second bottleneck:** per-chunk scoring of a large filtered pool. Fix with per-`allowed_set` caching (already in the design) and, only if needed, an inverted index `item -> words`.

---

## Integration Points

### External Services

| Service | Integration Pattern | Notes |
|---------|---------------------|-------|
| Claude API | `ClaudeProvider` on the generator worker, blocking HTTP client (for example `ureq` with rustls), JSON-array response, `validate()` | Optional. Timeout, backoff, circuit breaker. Key in Windows Credential Manager. Check current model IDs and pricing when implementing (do not hard-code from memory) |
| Windows keyboard layout | `GetKeyboardLayout` check at startup (optional) | For the layout-mismatch warning (Anti-Pattern 9) |

### Internal Boundaries

| Boundary | Communication | Notes |
|----------|---------------|-------|
| GUI to Coordinator | Method calls on the UI thread (`handle_keys`, `view()`) | GUI never mutates domain state directly |
| Coordinator to Store | `mpsc::Sender<StoreCmd>`, fire-and-forget. Request/response only at startup | Batched on the writer. Flush-and-join at shutdown |
| Coordinator to Generator | `mpsc::Sender<GenRequest>` with an owned snapshot | At most one request in flight |
| Generator to Coordinator | `mpsc::Receiver<GenResult>` drained with `try_recv` in `update()` | Worker calls `ctx.request_repaint()` |
| SkillModel to Progression | Pure function call: `confidence(key)`, `err_mean(key)`, `n_eff(key)` | One-way. Progression never mutates the model |
| SkillModel to Selector | `ItemWeights` value (immutable snapshot) | The adaptivity interface. Test it headlessly |
| Selector to SessionEngine | `Chunk` via `TextBuffer`, append-only | Never replaces visible text |

---

## GUI Framework Note

**Recommendation: egui/eframe.** Immediate mode matches the "render is a function of a snapshot" design. The on-screen keyboard, per-character coloring (via `LayoutJob` or the painter), the heatmap (a custom-painted keyboard) and history graphs (`egui_plot`) are all straightforward. Per-character colored text and a custom keyboard widget are the heavy parts of this UI, and both are easy with the egui painter. iced (Elm architecture, retained) is a viable alternative, but its custom canvas drawing is more ceremony for the same result, and Slint's licensing and DSL are a poor fit for a free-form, code-drawn UI. Windows-only scope removes the usual cross-platform objections to eframe. Confidence on this choice: MEDIUM-HIGH. The only technical risk is the timing path, covered by the spike in build step 3.

---

## Sources

- egui `Event` enum docs (egui 0.38.0), confirming no timestamp on `Event::Key` and `Event::Text`, and the fields `key, physical_key, pressed, repeat, modifiers`: https://docs.rs/egui/latest/egui/enum.Event.html (HIGH)
- winit issue #1194 "Input event timestamps": still open; PR #4529 in progress; Windows `GetMessageTime` has about 16 ms resolution and a different clock from `Instant`: https://github.com/rust-windowing/winit/issues/1194 (MEDIUM-HIGH, issue-thread summary)
- Rust GUI comparison (egui vs iced vs Slint), 2026 secondary sources, used only for directional framing: https://www.pistack.xyz/posts/2026-12-10-rust-gui-frameworks-egui-iced-slint-comparison/ (LOW-MEDIUM, not independently verified), https://areweguiyet.com/
- Adaptive-trainer design (per-key confidence = target time / smoothed time, unlock when all unlocked keys reach confidence, pseudo-word generation from a phonetic/n-gram model): keybr.com approach, from domain knowledge, not re-fetched this session (MEDIUM)
- Efraimidis-Spirakis weighted sampling without replacement (key = u^(1/w)): standard algorithm (HIGH)
- Beta-Bernoulli posterior, Thompson sampling, EWMA/exponential forgetting, hierarchical shrinkage: standard statistics (HIGH). The specific parameter values above are starting points (LOW until tuned on real data)

---
*Architecture research for: adaptive touch-typing trainer (Rust, egui, SQLite, German QWERTZ)*
*Researched: 2026-12-13*
