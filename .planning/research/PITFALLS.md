# Pitfalls Research

**Domain:** Adaptive touch-typing trainer, Rust desktop GUI, Windows, German QWERTZ, local adaptive model plus optional Claude API text
**Researched:** 2026-12-13
**Confidence:** MEDIUM overall. The Windows and winit facts are HIGH (official docs and docs.rs). Adaptive-model and motivation advice rests on domain knowledge and community reports (Keybr forum threads), so it is MEDIUM. Items marked [UNVERIFIED] need a spike.

## Phase labels used in this file

PROJECT.md has no roadmap yet. These are suggested labels. The roadmapper may rename or merge them, but the mapping tells it which work must come first.

| Label | Scope |
|-------|-------|
| **P-Input** | Framework spike, key capture, timestamps, layout mapping, keyboard diagnostic screen |
| **P-Engine** | Typing session core: expected-text cursor, error and backspace semantics, WPM, raw event log, persistence |
| **P-Unlock** | Key unlock progression, new-key introduction, German character set (umlauts, ß, Shift) |
| **P-Model** | Weakness model: per-key, bigram/trigram, rhythm, decay, text weighting |
| **P-TextLocal** | Local text generation and the sentence/word/letter cascade |
| **P-UI** | Progress UI, heatmap, stats, daily goal, streak |
| **P-LLM** | Optional Claude API integration |
| **P-Extended** | Dead keys, AltGr characters, numbers and special characters |

---

## Critical Pitfalls

### Pitfall 1: Keystroke timestamps taken at frame time instead of at OS event time

**What goes wrong:**
Timing is read when the GUI processes the frame (`ctx.input(|i| i.time)`, a per-frame `dt`, or `Instant::now()` inside `update()`/`view()`). Several keystrokes that arrived within one frame (16.7 ms at 60 Hz) get the same or quantized timestamps. Fast bigrams show as 0 ms or exactly one frame. If the UI thread stalls (disk write, LLM response parsing, shader compile, window drag), the whole backlog is stamped identically. In egui's reactive mode the frame clock also jumps after idle sleep. The diagnosis the whole app depends on, "slow key" and "unstable rhythm", is then built on garbage.

**Why it happens:**
- Immediate-mode and Elm-style GUIs hand input to the app as a per-frame batch.
- winit's `KeyEvent` has no timestamp field. The documented fields are `physical_key`, `logical_key`, `text`, `location`, `state`, `repeat` and the `*_without_modifiers` variants (HIGH, docs.rs `winit` / `winit-core`).
- egui's `RawInput` is assembled per frame. Events inside it carry order but no individual time [MEDIUM, from the docs.rs source listings].
- The obvious alternative is also wrong. `GetMessageTime` and `MSG.time` use the `GetTickCount` clock, with a resolution of about 10 to 16 ms, and wrap (HIGH, Microsoft docs and Raymond Chen).

**How to avoid:**
- Stamp each key event the instant it leaves the OS queue, before the GUI framework batches it. Use `std::time::Instant::now()` (monotonic, backed by QueryPerformanceCounter) inside the winit `window_event` handler or a Win32 subclass. Never use `SystemTime`.
- With egui/eframe, either hook the raw winit event callback (egui-winit exposes `on_window_event` before the frame) or run your own winit loop. Push `(Instant, physical_key, logical_key, text, state)` into a channel or queue that the engine drains. The GUI only reads the queue.
- The UI thread must never block: no SQLite writes, no network, no file IO, no model refits in the input path. Do those on worker threads or in short batches between chunks.
- Use key-down to key-down intervals (flight time) as the primary metric, not key-up. Rollover and chording make key-up unreliable.
- Do not over-interpret differences below about 10 ms. Cheap USB keyboards poll at 125 Hz (8 ms) and wireless ones add jitter. Real inter-key intervals of interest are 100 to 500 ms, so this is fine as long as the model never bins at 1 ms or trusts a 5 ms difference.
- Run a profile with `opt-level >= 1` for dev builds. egui in an unoptimized debug build can take tens of ms per frame, which quantizes everything and makes every timing test misleading.

**Warning signs:**
- A histogram of inter-key intervals shows spikes at multiples of the frame time (16.7, 33.3 ms), or many exact 0 ms intervals.
- WPM or intervals look different in debug vs release builds.
- Intervals get "better" when you hold the window still and "worse" while it is being resized or moved.
- Several consecutive keys share an identical timestamp.

**Phase to address:** **P-Input** (first thing). Build a timing self-test: a debug screen that records 200 keystrokes and shows the interval histogram plus the largest frame stall. Do this before any model work.

---

### Pitfall 2: Treating "which key" and "which character" as the same thing (German layout confusion)

**What goes wrong:**
Correctness is checked by comparing key codes to expected characters, or finger/position is derived from the produced character. Typical failures:
- Y and Z are swapped. winit `KeyCode::KeyY` is the US-position key, which is the German Z. The same applies to `Semicolon`, `BracketLeft` and similar names, which do not correspond to ö, ü and so on.
- Finger assignment for ä, ö, ü, ß, `#`, `+`, `<`, `^`, `´` and `-` is wrong or inconsistent. These are exactly the pinky-area keys where QWERTZ differs from US.
- `-` is on the bottom row, not next to 0. The ISO extra key `<` is left of Y.
- The "wrong key" analysis (neighbour key, wrong hand, wrong finger) uses a US adjacency map.

**Why it happens:**
- Developers mix two concepts. `physical_key` (scancode, position) is used for finger and neighbour analysis. `logical_key`/`text` (the character the layout produced) is used for correctness.
- The Windows input layout may not be German at all (US, or Swiss German which has no ß). The trainer would then silently teach the wrong layout.

**How to avoid:**
- Decide correctness by the produced character (`KeyEvent.text` or the logical key) compared to the expected `char`. Decide finger, hand and neighbour by `physical_key` through one hard-coded table: `(PhysicalKey, shift, altgr) -> (char, finger, hand, row/col)`. Keep it as data in one module, with a test.
- Verify the table against the live system. In a dev test, load layout `00000407` (de-DE) and round-trip every table entry through `ToUnicodeEx` (use `wFlags` bit 2, see Pitfall 4) or `VkKeyScanExW`. Run it on the developer's machine, which is the real target.
- On startup, call `GetKeyboardLayout` and check the language id is de-DE (0x0407) or de-AT. If not, show a clear blocking warning ("Windows-Eingabegebietsschema ist nicht Deutsch").
- Detect a mid-session layout switch (Alt+Shift or Win+Space can change layouts). Pause the session on `WM_INPUTLANGCHANGE` or on a layout change.
- Ship the keyboard diagnostic screen (press every key, show scancode, physical key, text, finger). It is cheap and catches table bugs at once.

**Warning signs:**
- Pressing the key labelled Z on the on-screen keyboard registers as a Y-position event in logs.
- Heatmap shows "errors" on keys that were typed correctly.
- ö/ä/ü/ß always show as wrong or never register.

**Phase to address:** **P-Input** (table plus diagnostic) and **P-Unlock** (finger intros use the table).

---

### Pitfall 3: Dead keys (^ ´ `) break the one-key-one-character assumption

**What goes wrong:**
On German QWERTZ, `^`, `´` and `` ` `` are dead keys. Pressing `^` produces no character. The next key either combines (`^` then `a` gives `â`) or, with Space, emits the plain `^`. If the engine assumes "one key press = one character":
- The dead-key press looks like an error or a missing character and desyncs the cursor.
- The next letter arrives as a different character (`â` instead of `a`) and is counted wrong.
- winit docs say that on Windows, when a dead key was pressed earlier and cannot combine, `KeyEvent.text` can hold two characters (the dead character plus the current one) (HIGH, docs.rs `KeyEvent`). Code that takes only the first or assumes length 1 mis-scores.
- Calling `ToUnicode`/`ToUnicodeEx` yourself for translation consumes the kernel's stored dead key unless you pass `wFlags` bit 2 (documented for Windows 10 1607 and later) (HIGH, Microsoft docs). A "helper" translation can silently break the user's next real keystroke.

**Why it happens:**
Dead keys are rare in everyday US-centric typing-tool development, so test suites never exercise them.

**How to avoid:**
- Model `^`, `´` and `` ` `` as a two-stroke unit "dead key + Space" in the expected-text layer, with the target as the unit and timing taken on completion. A lone dead-key press with no text must not count as an error and must not advance the cursor.
- If the event's `text` has more than one `char`, expand it into separate logical keystrokes, each scored independently.
- Never call `ToUnicode*` on the live key path. If a translation helper is unavoidable, always use the no-state-change flag.
- Unlock these characters last, in **P-Extended**. Many exercises never need them. `^` is almost never used in German prose, and `´` and `` ` `` are rare.
- Consider making `^ ´ `` optional "advanced" unlocks. The model must not stall waiting for characters the generator never produces.
- Test with real input: `^` then Space, `^` then `a`, `´` then `e`, `` ` `` then Space, `^` `^`. Automate with `SendInput` under the German layout.

**Warning signs:**
- Typing `^` makes the cursor stick or flags an error.
- After a dead key, the next correct letter shows as wrong.
- A letter appears accented in the typed text display.

**Phase to address:** **P-Extended** (behavior), with the event model in **P-Input** designed to allow multi-char text from day one.

---

### Pitfall 4: AltGr, Shift and modifier handling (Windows reports AltGr as Ctrl+Alt)

**What goes wrong:**
`@ € { } [ ] \ | ~ ² ³ µ` require AltGr. Windows delivers AltGr as a fake Left-Ctrl press plus Right-Alt, so apps see Ctrl+Alt (HIGH, Wikipedia and a Sublime Text forum report of AltGr+E arriving as Ctrl+Alt+E followed by a separate character event for €). Consequences:
- The injected Ctrl press is counted as a stray keystroke and error.
- Code that suppresses text input when Ctrl is held (a common rule for shortcuts) drops `@` and `€`. GUI libraries have had exactly this bug (bevy_egui PR #149 fixes it by treating Ctrl as active only when Alt is not also held).
- App shortcuts (Ctrl+...) fire accidentally while typing AltGr characters.
- Caps Lock is on: "A" arrives without Shift and the trainer scores a "Shift error" on a capital that was actually correct, or the reverse.
- Shift timing: the capital's measured latency includes the Shift press, so capitals look "slow".
- Sticky Keys (Shift pressed 5 times), Alt/F10 menu activation and the Win key can steal focus or open dialogs mid-session.

**Why it happens:**
Modifier flags are used as the source of truth, and the AltGr quirk is a Windows-only legacy.

**How to avoid:**
- Treat modifier-only key events (Shift, Ctrl, Alt, AltGr, CapsLock) as non-scoring. Never count them as errors or as characters.
- Detect AltGr as Right-Alt, or as Ctrl+Alt whose Ctrl press carries the same instant as an Alt press. Collapse them to a single `AltGr` modifier and discard the synthetic Ctrl.
- Derive the typed character from `text`, never from key plus modifier flags.
- Define app shortcuts so they never use Ctrl without checking Alt is not held. Better, use few or no keyboard shortcuts in typing mode.
- Measure each character's latency from the previous character, not from the modifier press. Record the modifier lead time as a separate feature ("Shift came early/late"), and use it for Shift-hand diagnosis (left Shift for right-hand letters).
- Detect Caps Lock state (`GetKeyState(VK_CAPITAL)`) and show a warning banner. Do not score while it is on.
- Introduce AltGr with a dedicated intro screen: AltGr is the right thumb or right Alt, and some characters also need Shift.
- Exclude Alt-only, F10 and Win key from the typing path where possible. Document the Sticky Keys risk. It is low frequency but disruptive.

**Warning signs:**
- `@` or `€` never registers, or registers with an additional "Ctrl" error.
- An unexplained error appears before every AltGr character.
- Capitals are systematically 100 to 150 ms slower than the same lowercase letter.

**Phase to address:** **P-Input** (modifier normalization), **P-Unlock** (Shift), **P-Extended** (AltGr).

---

### Pitfall 5: IME/text-input events and raw key events both fire, and the app double-counts or loses characters

**What goes wrong:**
Frameworks expose several parallel channels: key events (press/release, physical and logical), text/character events, and IME events (preedit/commit). egui emits both `Event::Key` and `Event::Text` for one press. winit adds `Ime` events when `set_ime_allowed(true)`. If both are consumed, a character is counted twice. If only key events are used, composed characters (dead key results, AltGr output) are missed. Key repeat (`repeat: true`) and synthetic events when focus returns (`is_synthetic`) inject extra characters. Focus loss mid-sentence leaves held keys "stuck".

**Why it happens:**
Each channel looks sufficient in a hello-world test with plain ASCII letters.

**How to avoid:**
- Pick one authoritative channel for "a character was typed". Recommended: key-down events with `repeat == false` and `is_synthetic == false`, using `KeyEvent.text` for the character. Use key events only for timing and physical key.
- Keep IME disabled (`set_ime_allowed(false)`, the default). A German keyboard needs no IME, and enabling it changes how dead keys are delivered [MEDIUM, winit Ime docs].
- Ignore key repeat for scoring, and flag the session as invalid if repeat is detected on a non-backspace key.
- On window focus loss, pause the session and reset modifier and dead-key state. Do not score events that arrive immediately after focus regain.
- Ensure no focused widget steals Space, Enter or Tab. After clicking any button, return focus to the typing area, or the next Space press may "click" the button again.

**Warning signs:**
- Doubled characters, or exactly twice as many keystrokes as expected.
- Typing works for letters but not for `^` or `@`.
- After Alt-Tab, a few random characters appear.

**Phase to address:** **P-Input**.

---

### Pitfall 6: Error counting and backspace semantics left implicit

**What goes wrong:**
- Comparing the typed buffer to the target by index: one inserted or deleted character shifts the alignment, so the rest of the line scores as dozens of errors.
- A corrected error disappears from the stats (only the final text is diffed), so the weakness model never sees it.
- The time cost of an error (pause, backspace, retype) is attributed to the retyped key and makes it look "slow", while the real cause is the error.
- Repeated wrong attempts on one expected character count as several errors, or the first error is overwritten.
- A transposition (`ie` typed for `ei`) counts as two independent key errors instead of one bigram problem.
- Shift errors, wrong-case, `ß` vs `s`, and neighbour-key errors all collapse into "wrong".
- The cursor can be moved with arrows or mouse, which breaks the alignment model.

**Why it happens:**
"Error" is defined by the UI behavior of the first prototype, then bent to fit later.

**How to avoid:**
Decide and write down the semantics before the model exists:
- **Mode:** prefer block-on-error (the cursor does not advance until the expected character is typed; the wrong key is logged as an error event). It keeps alignment trivial and gives clean per-expected-character data. If a "forgiving" mode is also wanted, it must still log every keystroke.
- **Source of truth:** an append-only raw log of every key event: `(t, physical_key, typed_char, expected_char, kind)` including backspaces and modifiers. All statistics are derived from it, never the other way round.
- **Error is counted at keypress time**, once per expected character (the first wrong attempt, plus a "retries" counter). A corrected error still counts as an error for the model. It counts as zero uncorrected errors for net WPM.
- **Post-error slowing:** flag the 1 to 2 keystrokes after an error and exclude them from latency statistics.
- **Classify errors:** wrong key (with neighbour/finger/hand relation), wrong case, transposition, omission, extra key. Use `physical_key` for the relation.
- **Backspace rules:** single Backspace only. Disable Ctrl+Backspace, Delete, arrows and mouse cursor placement during a session.
- **Accuracy** = correct first-attempt keystrokes divided by all scored keystrokes. This is the same idea as Monkeytype's "percentage of correctly pressed keys" [MEDIUM, from its About page].

**Warning signs:**
- A single typo creates a burst of errors on the following characters.
- The per-key error count is lower than what you actually experience.
- A key that is hit right after an error always looks slow.

**Phase to address:** **P-Engine** (define semantics and the raw log schema before **P-Model**).

---

### Pitfall 7: WPM computed inconsistently, and compared across incomparable text

**What goes wrong:**
- Using real word count instead of the "5 characters = 1 word" convention. German words are longer (about 6 or more characters), so the user's WPM looks lower than every benchmark and any WPM target.
- Gross vs net confusion. Monkeytype's WPM counts characters in correct words (including spaces) divided by 5, normalized to 60 s. Raw WPM includes incorrect words [MEDIUM, About page]. Classic net WPM subtracts uncorrected errors per minute [MEDIUM].
- The timer starts when the text is displayed, so reaction time is inside the number. Short chunks (one line) have huge variance. The first character has no interval.
- Pauses (bathroom break) are included in the denominator.
- WPM for random letter strings is far lower than for real words, because there is no chunking. The user's WPM chart "drops" every time the text cascade falls back or advances stages.
- The per-key target in ms is derived naively: 40 WPM equals 300 ms per character on average, but hard keys, Shift characters and digits are legitimately slower.

**How to avoid:**
- Fix one definition, document it in code and UI: 5 characters = 1 word, spaces included, WPM computed from correct first-attempt characters over active typing time. Measure active time from first keystroke to last keystroke. Cap any inter-key gap above about 2 s (or exclude it) so pauses do not deflate speed.
- Store per-key ms as the primary data, and derive WPM from it. This allows redefinition later.
- Tag every chunk with its text type (sentence/word/letter string/with symbols), and show or compare WPM within a type only. Optionally normalise.
- Relate the target WPM to per-key targets with per-key difficulty factors (finger, row, Shift, digit), not a flat `60000/(5*WPM)`.
- Smooth displayed speed (rolling median over the last N chunks). Raw instantaneous WPM is too jittery for motivation.

**Warning signs:**
- WPM jumps by 30% when the text type changes.
- The same session produces different WPM in different screens.
- WPM looks low compared to keybr or Monkeytype for the same typist.

**Phase to address:** **P-Engine** (definition), **P-UI** (display, normalization).

---

### Pitfall 8: Unlock thresholds that frustrate or bore

**What goes wrong:**
- **Frustrating:** the unlock requires every unlocked key to reach the target speed. One slow key (a pinky key, or one rarely sampled) blocks all progress for days. Keybr users report being stuck on a single key for a long time and wanting to quit, and report rushing through many letters and then getting stuck on one (Keybr forum threads; the exact confidence formula and default target are not confirmed in official docs) [LOW to MEDIUM]. The target is also applied with a flat ms per key although some keys are inherently slower.
- **Boring or overwhelming:** the unlock fires after too few samples (3 correct hits), so keys arrive faster than the finger memory forms, and the text becomes error-ridden. Alternatively, accuracy is ignored and the user learns fast-but-sloppy habits.
- **Misleading signal:** the gating statistic is noisy (see Pitfall 9), so a lucky streak unlocks a key and an unlucky streak locks progress.
- **Sampling starvation:** the gating key is rare in generated text, so its statistic never converges.
- **German specific:** with only `asdf jklö` unlocked there are almost no real German words, so the "words" stage is empty (see Pitfall 11). The user stays in nonsense strings far longer than a US-English trainer would, and boredom sets in.

**How to avoid:**
- Gate on **accuracy first, then speed**: for each unlocked key require both (a) a minimum number of scored samples (for example at least 30 to 50, across at least 2 sessions) and (b) a smoothed accuracy of about 95% or better, and then (c) a speed that is within a tolerance of its *per-key* target (for example 70 to 80% of target speed while still beginning, tightening later). Make these constants configurable and testable.
- The gating statistic is a lower confidence bound of the smoothed estimate, not a raw mean (see Pitfall 9).
- Guarantee exposure: the generator must over-sample the key(s) currently gating unlock so statistics converge in a few minutes, not days.
- Add escape valves: if a key has been the sole blocker for N sessions and accuracy is fine, lower its speed bar, or unlock the next key anyway in "preview" state, or offer a manual "unlock next" button. The user is the only user and the app must never feel like a wall.
- Never re-lock keys. Use weighting to revisit weak keys instead.
- Choose the unlock order deliberately for German: home row `asdf jklö`, then frequency plus ergonomics (`e n r i t` early), `ä ü ß` later, capitals after lowercase letters, digits and punctuation last. A pure keyboard-position order gives few words early.
- Build a **synthetic typist simulator** (log-normal inter-key times, per-key error rates, learning curve) and replay thousands of sessions in tests to verify the unlock pace: a typical learner should get a new key every 1 to 3 days, not every 5 minutes and not every 3 weeks. Tune the constants against the simulator before the user does.

**Warning signs:**
- In simulation, one key holds the unlock for more than about 5 sessions.
- In real use, you notice you are practicing the same letter for a long time with no visible bar movement.
- Keys unlock in the first 10 minutes.

**Phase to address:** **P-Unlock**, validated with the simulator built in **P-Model**. Simulator scaffolding should exist by the end of **P-Engine** (pure-Rust core crate with no GUI dependency).

---

### Pitfall 9: Weakness model overfits noise (too few samples, outliers, no decay, feedback loop)

**What goes wrong:**
- **Tiny samples:** a key hit 4 times, one slow, becomes the top "weakness" and floods the text.
- **Wrong statistic:** mean of raw ms. Typing intervals are right-skewed (log-normal-like) with a heavy tail from pauses and distractions. A single 3 s pause ruins the mean.
- **Newly unlocked key flagged as weak:** a key is slow because it is new, not because it is a persistent weakness.
- **Per-key latency conflated with transition cost:** the interval into a key depends on the previous key. Same-finger bigrams (`de`, `ed`) are slower than alternating hands. A per-key mean mixes in whatever preceded it.
- **Bigram/trigram sparsity:** about 30 letters give 900 bigrams and 27000 trigrams. With a few thousand keystrokes a day most n-grams never reach a meaningful count. Reporting top-k "worst" trigrams then reports noise.
- **No decay, or wall-clock decay:** old errors haunt the user forever, or a weekend off wipes the history. Decay by elapsed time penalizes days off, so use decay by number of observations.
- **Feedback loop:** weak keys get more text, more samples, more variance. Strong keys get stale. Text becomes unnatural and monotone ("weak-letter spam"), and drills of repeated pairs measure motor priming, not real skill.
- **Rhythm metric confounded:** the variance of inter-key intervals mostly reflects text difficulty and word boundaries, not "unsteady rhythm".
- **Over-engineering:** a neural model on a few thousand keystrokes a day.

**How to avoid:**
- Work in log-space with robust statistics: per-key EWMA of log-latency, median/MAD for outlier rejection, and censor gaps above about 2 s (exclude, do not clamp, from the speed model).
- Use shrinkage (empirical Bayes): `estimate = (n * observed + k * prior) / (n + k)`, with the prior being the user's own global mean for that finger/row class. Error rate uses a Beta prior. Only call a key "weak" once `n >= N_min` (for example 20 to 30) and the interval is clearly separated from the global estimate.
- Treat the first M occurrences (for example 40 to 50) after unlock as a "learning phase" with relaxed thresholds. Do not mark it weak.
- Model the n-gram as a *residual*: `observed - (key baseline + transition-class baseline)`, where classes are same finger, same hand, alternating hand, row jumps. Report n-grams only above a minimum count, with a hierarchical fallback to the class mean.
- Decay by observation count (for example half-life of about 200 occurrences per key), not by clock time.
- Keep an exploration floor in text selection: every unlocked key keeps some minimum probability, and the weakness-weighted share is capped (for example 30 to 40% of characters). Use a softmax temperature, never `argmax`.
- Measure speed in context (real words and n-grams), not from drills of repeated characters.
- Defer the rhythm metric until the key/bigram model works. Compute it on residuals within word runs of matched difficulty.
- Start with transparent statistics (EWMA, Beta, shrinkage). Add heavier ML only if the simulator shows a measurable gain.
- Persist raw events (see Pitfall 13) so the model can be re-fitted when it changes. It will change.

**Warning signs:**
- The "top weak keys" list changes completely from one session to the next.
- The same two or three characters dominate the text.
- Weakness scores for a key swing wildly after one session.
- In simulation, the model chases a typist who has no real weakness (false positives).

**Phase to address:** **P-Model**. Check with the simulator: a typist with no planted weakness must produce no persistent weakness list, and a typist with one planted weak key must be detected within a bounded number of sessions.

---

### Pitfall 10: Repetitive, unnatural, or unusable generated text (local generator)

**What goes wrong:**
- **Char-level Markov/N-gram:** low order yields non-words and loops (`lalalal`). High order copies the corpus verbatim and cannot be steered toward weak n-grams.
- **Tiny vocabulary early:** with 8 to 12 keys unlocked, the real-word list is small (`das`, `als`, `all`, `fall`, `lass`...). Weighting makes the same handful of words repeat. The user memorizes them, so typing becomes recall, and measured speed is inflated (chunking).
- **Sentence retrieval finds nothing:** filtering a corpus by allowed character set yields almost no sentences until nearly all letters, Shift, comma and period are unlocked.
- **Case and German orthography:** German nouns are capitalized. Lowercasing a sentence or word list while Shift is locked produces wrong German. Nouns in a lowercase-only stage look like spelling errors.
- **Weighted vs natural conflict:** forcing "sch" or "ck" into every word makes text read as nonsense. Hard weighting and fluency pull in opposite directions.
- **Corpus quality:** web corpora contain names, English, abbreviations, offensive words, Swiss spelling (no ß), reformed vs old orthography, and Hunspell lists contain inflections you may not want. Licenses (Wikipedia is CC BY-SA, subtitle corpora have restrictions) matter if the corpus or model ships in the binary.
- **Embedded mini-LLM:** large binary and runtime, slow inference, and constrained decoding to a character subset (token masking) degrades fluency exactly when the constraint is tightest (early stages).

**How to avoid:**
- Implement the cascade with explicit **entry gates**, not just "try sentences, fall back": the words stage requires a minimum count of distinct qualifying words (for example 150 or more) and a minimum type-token ratio. The sentence stage requires enough corpus sentences that survive filtering. Until then use pseudo-words from a syllable/letter-n-gram model that follows German phonotactics.
- Add a no-repeat window (same word not twice within about 20 words, same n-gram pattern not over-represented), and sub-linear frequency weighting (log or sqrt).
- Use **retrieval plus scoring** over a precomputed index for sentences and words. Score by (a) 100% coverage by unlocked characters (hard filter), (b) overlap with currently weak n-grams, (c) novelty vs recent history. This is more natural than free generation.
- Precompute per-sentence/word character-set bitmasks at build or first-run time so the filter is O(1) per item.
- Handle capitalization explicitly: while Shift is locked, either use only lowercase-valid words (non-nouns) or accept lowercase nouns as a clearly marked "practice" stage. Do not silently de-capitalize sentences.
- Pick a clean German word list and sentence corpus up front, with attribution and licensing recorded.
- Keep local generation simple and dependable (word-level and syllable-level models plus retrieval). Treat an embedded LLM as a research item, with the decision driven by measured quality and size, not by the idea of "KI".
- Quality gate: a test that generates 1000 chunks per stage and reports diversity (distinct words, repetition rate), the fraction of non-words, and the weak-n-gram share.

**Warning signs:**
- The same 10 words in the first hour of the words stage.
- Text reads like gibberish in the words/sentences stage.
- The generator returns an empty list for some unlocked-set and weakness combinations.
- Speed is much higher on words than random strings by an unusual margin (memorization).

**Phase to address:** **P-TextLocal**, with the "entry gates" shaped by the unlock order from **P-Unlock**.

---

### Pitfall 11: LLM text with locked characters, or slow/unavailable API

**What goes wrong:**
- The LLM does not reliably obey "use only these letters". It returns locked letters, and also typographic characters that are not on a German keyboard: `„ “ ‚ ‘ ’ – — …`, non-breaking space, soft hyphen, zero-width characters, emojis, ligatures, decomposed (NFD) umlauts (`a` + U+0308), or `ss` where `ß` is expected.
- "Auto-repair" by character replacement breaks words.
- The UI waits for the response. Typing stalls for seconds, or the app freezes. A 429/529 or a timeout during a session leaves an empty buffer.
- Cost and rate: one call per chunk is wasteful. The model name hard-coded in the binary eventually gets deprecated.
- The API key is stored in plaintext in the settings file or logged.
- The prompt leaks more than needed (typing stats).

**How to avoid:**
- **Validate every returned string in code** before it enters the queue: Unicode NFC normalization, map or reject typographic characters (decide explicitly whether to map `„“` to `"` etc. or to reject), then check that every character is in the unlocked set. Reject, never repair. Also check required coverage (does it contain the target n-grams?) and length bounds.
- Ask for **batches of candidates** (many short sentences/words per call, for example 10 to 20), validate each, and keep the survivors. Expect a significant rejection rate in early stages. Use the LLM mainly once many letters are unlocked, and the local generator always for the early stages.
- **Always-available local fallback**: the session must never depend on the API. The engine pulls from a queue that is fed by local generation, and API results are only a bonus source.
- **Prefetch**: a background worker keeps at least 2 to 3 chunks of buffered text ahead. It runs on its own thread with a hard timeout (about 8 to 10 s), retry with backoff on 429/5xx/overload, a circuit breaker after repeated failures ("API off for this session"), and no UI-thread involvement.
- Never switch text source mid-word or mid-line, and apply new text only at chunk boundaries.
- Keep the model name in configuration (not a constant), cap `max_tokens`, and cache accepted sentences in the local store so they can be replayed offline.
- Store the API key in the Windows Credential Manager (for example the `keyring` crate) or at least in a user-only file. Never log it. Send only the allowed character set and weak n-gram targets, not typing history.
- Surface status in the UI quietly ("Online-Texte aktiv / offline").

**Warning signs:**
- The rejection rate of API sentences is above about 50% at the current stage.
- A visible pause when a chunk ends.
- The user cannot type with the network off.
- An unexpected character shows up in the text that cannot be typed.

**Phase to address:** **P-LLM**. The text-source abstraction (queue, validator, fallback) should be built in **P-TextLocal** so P-LLM is a plug-in.

---

### Pitfall 12: Rust string handling mismatch (bytes vs chars vs graphemes)

**What goes wrong:**
`ä ö ü ß €` are multi-byte in UTF-8. Using `str::len()` for lengths, byte-index slicing (`&s[i..]`), or `as_bytes()` for the cursor gives wrong positions and runtime panics ("byte index is not a char boundary"). Text with decomposed umlauts (NFD) has two scalar values for one visible character. Shaping engines can apply ligatures (for example `fi`, `fl`) to a proportional font, breaking per-character colouring and the cursor.

**How to avoid:**
- Represent expected text as `Vec<char>` (or `Vec<String>` per grapheme if non-NFC input is possible), normalized to NFC on entry from any source (corpus, LLM, user config). Use character indices everywhere, and compute WPM from the character count.
- Use a monospace font for the typing field (or explicit per-glyph layout) so cursor, error colour and line wrap line up. Disable ligatures where the toolkit shaping supports it (iced/cosmic-text or Slint do shaping, egui's basic layout does not).
- Unit tests for strings with `äöüß€` at the start, middle and end.

**Warning signs:**
- A panic on first use of `ö`, or an off-by-one cursor after any umlaut.
- WPM higher than expected because byte length is used.

**Phase to address:** **P-Engine**.

---

### Pitfall 13: Data loss and unrecoverable model state in persistence

**What goes wrong:**
- The full state is saved only on exit, so a crash, power loss, `taskkill` or Windows logoff (`WM_ENDSESSION`, which may not give a clean close event) loses the whole session.
- A JSON/TOML file is overwritten in place. A crash mid-write leaves a truncated or empty file and the whole learning history is gone.
- Only aggregates are stored (per-key mean and counts). When the model changes (it will), the history cannot be re-fitted.
- The data file lives next to the exe (Program Files is not writable) or inside a OneDrive/Documents-redirected folder, where sync and locking can corrupt a SQLite WAL database.
- No schema version, so a later app version cannot read old data or silently resets it.
- Streak and daily goal are computed from timestamps with naive local time: midnight rollover, DST changes, timezone changes, or the system clock being set back all break the day count.
- Two app instances write the same database.

**How to avoid:**
- Use SQLite (rusqlite) with WAL, `synchronous=NORMAL` or `FULL`, in `%LOCALAPPDATA%` or `%APPDATA%` (via the `directories` crate). Do not use Documents or OneDrive folders.
- **Event-source design:** append raw keystroke events (batched per completed chunk, in one transaction) as the source of truth. Derived tables (per-key stats, n-gram stats, daily totals) are caches that can be rebuilt from the raw log. Raw log volume is small (thousands of events a day, a few million a year).
- Flush at every chunk boundary, not only on exit. Add a panic hook and handle `CloseRequested`. Accept that logoff may skip handlers, which is why chunk-level flushing matters.
- Store a schema version (`PRAGMA user_version`) with explicit migrations, and a model/algorithm version with derived tables.
- If any non-SQLite file is written (settings), write to a temp file and rename (atomic replace on the same volume), and keep a rolling backup.
- Store timestamps in UTC plus the local-day key computed at write time. Keep monotonic and wall-clock time separate. Detect clock moving backwards and do not break streaks because of it.
- Enforce a single instance (named mutex or lock file).
- Offer a simple "export/backup database" action.

**Warning signs:**
- Killing the process mid-session loses the whole session.
- After a crash, settings or stats load as defaults.
- Model results change after an app update with no way back.

**Phase to address:** **P-Engine** (raw log, schema, migrations). Re-check in **P-Model** (rebuildable derived data) and **P-UI** (day boundaries).

---

### Pitfall 14: Motivation pitfalls (streak anxiety, speed over accuracy, fatigue)

**What goes wrong:**
- A hard streak counter makes a missed day feel like losing everything. Users either stop the app for good after the first break or "game" it with a 30 s session.
- The daily goal is counted by time with the window open, not active typing.
- Raw WPM charts go up and down with text type and fatigue, and a bad day looks like regression.
- A target WPM pushes the user toward speed at the expense of accuracy, which reinforces sloppy habits and contradicts "blind typing with high accuracy".
- A permanently visible on-screen keyboard that highlights the next key trains the user to look down, which is the opposite of blind typing.
- Long sessions: accuracy drops after about 20 to 30 minutes of drilling.
- A red-heavy error display discourages.

**How to avoid:**
- Soften the streak: a forgiving definition (a rest day or "freeze" allowance per week, or "days practiced in the last 7"), and show a personal best streak next to the current one. Reaching the daily goal is celebrated, missing it is never punished in the UI.
- Count the daily goal in active typing minutes.
- Show accuracy before speed, and smooth speed charts (7-day median, text-type-aware). Show "personal best" and trend, not only the last session.
- If accuracy falls below a threshold (for example 94%), show a gentle "langsamer, genauer" hint and do not reward speed gained at that accuracy. Make unlock require accuracy.
- Make the on-screen keyboard fade or hide progressively. Show it fully only during a new key's introduction, make the next-key highlight optional, and offer a "blind mode" that hides it.
- Suggest a break after about 20 minutes, and cap the useful session length.

**Warning signs:**
- You skip the app after missing one day.
- You try to finish the goal with one-minute sessions.
- Accuracy keeps falling while the target WPM is being reached.

**Phase to address:** **P-UI** (streak and charts), **P-Unlock** (accuracy gate, on-screen keyboard fading).

---

### Pitfall 15: Windows/Rust GUI gotchas (fonts, DPI, GPU backend, build config)

**What goes wrong:**
- **Fonts and glyph coverage:** a default font lacks glyphs for key-cap symbols (`⇧ ⌫ ⏎ ⇥ ↵`), `€`, typographic quotes, or combining marks, and shows empty boxes. Umlauts and ß are usually covered by default Latin fonts, but this must be checked for every font used, including monospace.
- **DPI:** with 125%, 150% or 200% Windows scaling, text is blurry (not DPI-aware) or the on-screen keyboard drawn with fractional pixel sizes shows seams. Moving the window between monitors with different scale factors changes the layout.
- **GPU backend:** wgpu on some Windows machines fails to initialize (DX12/Vulkan driver issues). A glow/OpenGL fallback may be needed.
- **Present mode and latency:** vsync adds one or two frames before the typed character appears on screen. This is fine visually, but it again shows why timestamps must not depend on frames.
- **Reactive repaint:** in egui reactive mode, timers (session clock, pause detection, animations) do not run unless `request_repaint_after` is called.
- **Console window:** release builds without `#![windows_subsystem = "windows"]` show a console. With it, panics and logs vanish unless logged to a file.
- **Debug builds** are far slower than release, especially with egui (see Pitfall 1).
- **Key-stealing widgets:** focused buttons/text fields in the GUI consume Space/Enter/Tab.
- **Framework choice itself changes timing and keyboard fidelity:** a webview (Tauri/WebView2) gives browser `KeyboardEvent` with a high-resolution `timeStamp` and `event.code`, whereas winit-based toolkits (egui, iced, Slint) do not give per-event OS timestamps. Whichever is chosen, verify with the P-Input spike rather than assuming.

**How to avoid:**
- Embed one Latin font with `include_bytes!` (a UI font plus a monospace font), and verify coverage for `äöüÄÖÜß€§°²³µ@{}[]\|~<>^´` plus the key-cap symbols. Use drawn shapes or an icon font for Shift/Backspace/Enter/Tab labels.
- Test the UI at 100%, 125%, 150% and 200% scaling and across a monitor move. Snap key rectangles to physical pixels.
- Provide a backend fallback or a documented switch (wgpu to glow).
- Use `request_repaint_after` for timers. Set the `windows_subsystem` attribute for release builds and write logs to `%LOCALAPPDATA%`.
- Add a dev profile with optimized dependencies: `[profile.dev.package."*"] opt-level = 2`, or run timing tests in release.
- After any click on a non-typing widget, explicitly give focus back to the typing area.

**Warning signs:**
- A tofu box anywhere in the UI, particularly on the keyboard.
- Blurry text on a laptop screen at 150%.
- App does not start on a different GPU.
- Timers freeze while the user is idle.

**Phase to address:** **P-Input** (framework spike, fonts, DPI smoke test) and **P-UI** (full DPI and font polish).

---

## Technical Debt Patterns

| Shortcut | Immediate Benefit | Long-term Cost | When Acceptable |
|----------|-------------------|----------------|-----------------|
| Timestamp in `update()` / per-frame | Zero extra plumbing | Whole diagnosis invalid, requires reworking the input path and re-collecting data | Never |
| Store only aggregated per-key stats | Simple schema | Model cannot be re-fitted, no new features from old data | Never. Store the raw log, aggregate as cache |
| Save on exit only | Trivial | Data loss on crash/logoff | Never. Save per chunk |
| JSON file rewritten in place | No SQL dependency | Corruption on crash | Only for tiny settings, with temp-file plus rename |
| Hard-coded finger map written from memory | Fast | Silent wrong fingers, wrong diagnoses | Only if backed by a test against `00000407` layout |
| Mean of raw ms | One line | Outlier-dominated weakness list | Never. Use log-space and robust stats |
| One monolithic crate with GUI and model together | Faster first demo | Model cannot be tested or simulated headlessly | Never. Keep a GUI-free core crate |
| Calling LLM synchronously from UI | Simple | Freezes, timeouts | Never |
| Embedding a mini-LLM in v1 | Sounds "AI" | Large binary, slow, poor constrained quality | Only after a spike shows value over n-gram plus retrieval |
| Hard-coded model name for Claude | Works today | Breaks on deprecation | Only as a default value in editable config |
| Using key-up/dwell as primary timing | Extra feature data | Rollover noise | Only as secondary feature, never for flight time |

## Integration Gotchas

| Integration | Common Mistake | Correct Approach |
|-------------|----------------|------------------|
| Windows keyboard layout | Assume the active layout is de-DE | Check `GetKeyboardLayout` at start and on layout change, warn or pause |
| `ToUnicode`/`ToUnicodeEx` | Call on the live path, eating the stored dead key | Use `wFlags` bit 2 (Windows 10 1607+) or avoid, rely on `KeyEvent.text` |
| winit `KeyEvent.text` | Assume exactly one `char` | Handle 0, 1 or 2 chars (dead-key combos) |
| winit IME events | Enable IME and double-handle text | Leave `set_ime_allowed(false)`, single input channel |
| egui `Event::Key` + `Event::Text` | Count both | One authoritative channel for typed characters |
| Claude API | One call per chunk, trust output, block UI | Batch candidates, validate in code, prefetch on background thread with timeout and fallback |
| Claude API key | Plain text in config, logged | Credential Manager (`keyring`), never log |
| SQLite | DB in OneDrive/Documents, no migrations | `%LOCALAPPDATA%`, WAL, `user_version` migrations, single-instance lock |
| German corpus/word list | Take as is | Clean (names, English, ß/ss, orthography), record license and attribution |

## Performance Traps

| Trap | Symptoms | Prevention | When It Breaks |
|------|----------|------------|----------------|
| Disk write on UI thread per keystroke | Frame stalls, batched timestamps | Buffer events, write per chunk on a worker | Immediately on slow disks/AV scan |
| Refit the whole model after every key | Hitches during typing | Incremental EWMA update per key, full refit between chunks or on idle | After a few weeks of data |
| Full-corpus scan for each text request | Gap between chunks | Precomputed index with character-set bitmasks | Corpus above about 100k sentences |
| Unbounded n-gram table | Memory and noisy results | Limit to observed n-grams with minimum counts, hierarchical fallback | Trigrams after a few months |
| Debug build for timing tests | Misleading latency | Release or `opt-level` for dependencies in dev | Always in egui |
| Repaint every frame at idle | CPU/GPU use for an app that sits open all day | Reactive repaint with `request_repaint_after` | Always on laptops |

## Security Mistakes

| Mistake | Risk | Prevention |
|---------|------|------------|
| API key stored plaintext or logged | Key theft, billing abuse (MEDIUM) | Windows Credential Manager, redact logs |
| Sending typing history/personal data to the API | Privacy leak (LOW to MEDIUM) | Send only the allowed character set and weak n-gram targets |
| Rendering LLM output unvalidated | Unusable text, weird characters (LOW) | Strict character-set validation (see Pitfall 11) |
| Global keyboard hook (`WH_KEYBOARD_LL`) to get better timestamps | Looks like a keylogger, flagged by antivirus, captures other apps' input | Avoid. Use window-level events. If a hook is truly needed, only active while the app is focused and clearly disclosed |
| Raw keystroke log retained forever | Might include accidental typed secrets if focus bug captures text from another window | Only record while the typing field has focus, and offer "delete history" |

## UX Pitfalls

| Pitfall | User Impact | Better Approach |
|---------|-------------|-----------------|
| On-screen keyboard always highlighting next key | User looks down, no blind typing | Fade after intro, optional highlight, blind mode |
| Showing only the current word | No look-ahead, slows reading | Show at least the next 1 to 2 lines, stable scrolling (no jumping) |
| Scoring Caps Lock or layout errors as typing errors | Confusing, unfair | Banner and pause |
| Red error flood | Discouraging | Subtle error indicator, summary at chunk end |
| New key intro as a long "jjjjj" drill | Boredom, false confidence | Short intro with finger/position, then mix into words immediately |
| Streak loss shown as big failure | Quitting | Forgiving streak, personal best |
| WPM chart without text-type context | Looks like regression | Per-type or smoothed series |
| Settings change typing area focus | Lost keystrokes | Return focus to typing area after UI interaction |

## "Looks Done But Isn't" Checklist

- [ ] **Timing:** verify the interval histogram has no frame-time quantization, and numbers match in release and debug.
- [ ] **German keys:** every character `a-z äöüß A-Z ÄÖÜ 0-9` and punctuation registers correctly and maps to the right finger, checked against a de-DE layout round-trip.
- [ ] **Dead keys:** `^`+Space, `^`+`a`, `´`+`e`, `` ` ``+Space do not desync the cursor and the test is automated.
- [ ] **AltGr:** `@ € { } [ ] \ | ~` register as one keystroke with no stray Ctrl error and no shortcut firing.
- [ ] **Caps Lock / wrong layout:** both produce a clear warning.
- [ ] **Backspace:** a typo and its correction produce an error in the log, correct net WPM, and no alignment drift.
- [ ] **WPM:** the same session gives the same number everywhere, documented definition, pauses excluded.
- [ ] **Crash safety:** kill the process mid-session, restart, and at most the current chunk is lost.
- [ ] **Offline:** the whole app is fully usable with no network and no API key.
- [ ] **LLM validation:** feed hostile outputs (curly quotes, NFD umlauts, emoji, locked letters) and none reach the typing field.
- [ ] **Unlock pace:** simulator shows sensible unlock cadence and no single-key deadlock.
- [ ] **Model sanity:** a typist with no weakness gives no stable weakness list.
- [ ] **Text variety:** no word repeats inside the no-repeat window, per stage diversity report passes.
- [ ] **Fonts and DPI:** no tofu, crisp at 100/125/150/200%.
- [ ] **Focus:** after clicking Settings and returning, typing resumes without clicking into the field, and Space does not re-trigger a button.

## Recovery Strategies

| Pitfall | Recovery Cost | Recovery Steps |
|---------|---------------|----------------|
| Frame-bound timestamps shipped | HIGH | Re-plumb input capture, discard or flag old timing data (raw log lacks true timestamps), restart the model |
| Only aggregates stored | HIGH | Cannot reconstruct. Start collecting raw events now and reset the model |
| Weakness model overfitting | MEDIUM | Raise `N_min`, add shrinkage and decay, re-fit from the raw log |
| Unlock thresholds wrong | LOW | Config constants, tune with simulator, add manual unlock |
| Dead key or AltGr handling wrong | MEDIUM | Fix the event normalizer, re-derive stats from raw log if it kept physical keys and text |
| Wrong finger map | LOW to MEDIUM | Fix table, re-derive derived tables from raw log |
| Corrupt settings or database | MEDIUM | Restore from rolling backup, rebuild derived tables from raw log |
| LLM text invalid | LOW | Strengthen validator, fall back to local, tune prompt |
| Streak causes churn | LOW | Change to a forgiving definition (no data migration required if per-day activity is stored) |

## Pitfall-to-Phase Mapping

| Pitfall | Prevention Phase | Verification |
|---------|------------------|--------------|
| 1 Frame-bound timestamps | P-Input | Interval histogram shows no frame quantization, stall test stays accurate |
| 2 Key vs character, QWERTZ mapping | P-Input, P-Unlock | Layout round-trip test against de-DE, diagnostic screen |
| 3 Dead keys | P-Extended (event model in P-Input) | Automated `SendInput` tests for dead-key sequences |
| 4 AltGr/Shift/modifiers | P-Input, P-Unlock, P-Extended | AltGr characters score as one stroke, Caps Lock banner |
| 5 IME and double events | P-Input | Count of events equals count of keystrokes in a scripted run |
| 6 Error and backspace semantics | P-Engine | Replay tests with scripted typos and corrections |
| 7 WPM definition | P-Engine, P-UI | Known-input unit tests, one shared calculation function |
| 8 Unlock thresholds | P-Unlock (simulator from P-Engine/P-Model) | Simulator pace and no-deadlock tests |
| 9 Weakness model overfitting | P-Model | Null-typist and planted-weakness simulations |
| 10 Local text quality | P-TextLocal | Diversity and non-word report per stage |
| 11 LLM validation, latency, fallback | P-TextLocal (queue/validator), P-LLM | Hostile-output tests, network-off test |
| 12 Bytes vs chars | P-Engine | Tests with `äöüß€` at every position |
| 13 Persistence and data loss | P-Engine, then P-Model and P-UI | Kill-process test, schema migration test, rebuild derived data |
| 14 Motivation | P-UI, P-Unlock | Forgiving streak behavior, accuracy gate, on-screen keyboard fading |
| 15 Windows/Rust GUI gotchas | P-Input, P-UI | Font coverage and DPI checklist, backend fallback check |

## Research flags for the roadmap

- **P-Input needs a spike before planning:** pick the GUI framework only after measuring real key-timestamp fidelity and dead-key/AltGr behavior on the user's German Windows. Candidate stacks: egui/eframe, iced, Slint, or a WebView-based one. Verification target: raw-event interception before frame batching.
- **P-TextLocal needs deeper research:** corpus selection and licensing, the minimum vocabulary needed per unlocked-set size, and whether an embedded model beats n-gram plus retrieval.
- **P-Model needs a design doc and the simulator:** the statistical model (shrinkage, decay, residual n-grams) is domain-specific and should not be improvised during coding.
- **P-Unlock constants (accuracy bar, samples, speed fraction, escape valve)** are tuning parameters, not research. Treat them as config validated against the simulator.
- **Standard patterns, little research needed:** SQLite persistence, daily-goal/streak UI, charts and heatmap.

## Gaps

- Exact current winit/egui/iced behavior for per-event timestamps and AltGr/dead-key delivery was inferred from docs.rs listings and issue discussions, not from running code. Verify in the P-Input spike.
- Keybr's actual unlock rule (speed only or speed plus accuracy) and default target speed are not confirmed by official docs, only by forum reports. The recommended gate here is a design choice, not a copy.
- Whether Sticky Keys, F10 or Alt menu activation interrupt a winit window on this setup is untested [UNVERIFIED].
- Egui button activation via Space/Enter when focused is based on general behavior knowledge [UNVERIFIED for the version chosen].
- Timing granularity of a given USB or wireless keyboard (poll rate) is hardware-dependent and was not measured.

## Sources

- winit `KeyEvent`, `Key::Dead`, `text` semantics: [docs.rs kas-core KeyEvent](https://docs.rs/kas-core/0.17.0/kas_core/event/struct.KeyEvent.html), [docs.rs winit-core keyboard.rs](https://docs.rs/winit-core/0.31.0-beta.2/src/winit_core/keyboard.rs.html), [docs.rs winit-core event.rs](https://docs.rs/winit-core/0.31.0-beta.2/src/winit_core/event.rs.html) (HIGH)
- winit dead-key regression discussion: [winit issue 2040 mirror](https://github-redirect.dependabot.com/rust-windowing/winit/issues/2040), [winit issue 1497](https://github.com/rust-windowing/winit/issues/1497) (MEDIUM)
- egui input structure: [egui 0.31 data/input.rs](https://docs.rs/egui/0.31.0/src/egui/data/input.rs.html) (MEDIUM)
- GLFW/SDL timestamp discussion: [GLFW forum, getting timestamp of key events](https://discourse.glfw.org/t/getting-timestamp-of-key-events/910) (LOW, context only)
- `GetMessageTime` and tick clock resolution: [Microsoft Learn GetMessageTime](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getmessagetime), [The Old New Thing, "What clock do MSG.time and GetMessageTime use?"](https://devblogs.microsoft.com/oldnewthing/20140122-00/?p=2013) (HIGH)
- `ToUnicodeEx` flag bit 2: [Microsoft Learn ToUnicodeEx](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-tounicodeex) (HIGH)
- AltGr as Ctrl+Alt on Windows: [Wikipedia AltGr](https://Www.wikipedia.org/wiki/AltGR), [Sublime Text forum thread](https://forum.sublimetext.com/t/resolved-rightalt-letter-doesnt-work-on-windows/4452), [bevy_egui PR 149](https://github.com/mvlabat/bevy_egui/pull/149), [edtui key input](https://docs.rs/crate/edtui/latest/source/src/events/key/input.rs) (MEDIUM to HIGH)
- WPM conventions: [Monkeytype About](https://monkeytype.com/about), [A Note on Calculating Text Entry Speed (MacKenzie)](https://www.yorku.ca/mack/RN-TextEntrySpeed.html) (MEDIUM)
- Keybr unlock behavior and complaints: [Keybr help](https://keybr.com/ro/help), [Keybr forum: stuck on the same key](https://groups.google.com/g/keybr/c/b4D1xFvS-48), [Keybr forum: rushed through letters, stuck on J](https://groups.google.com/g/keybr/c/aY3DYV0yUj4) (LOW to MEDIUM)
- Statistical, motivation and text-generation advice: domain knowledge of adaptive trainers (Keybr, Monkeytype) and standard robust-statistics practice. No single authoritative source. (MEDIUM, validate with the simulator)

---
*Pitfalls research for: adaptive German QWERTZ typing trainer, Rust, Windows*
*Researched: 2026-12-13*
