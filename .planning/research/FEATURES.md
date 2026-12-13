# Feature Research

**Domain:** Adaptive, lesson-free touch-typing (10-finger) trainer, German QWERTZ, Rust desktop app, single user, offline-first
**Researched:** 2026-12-13
**Confidence:** MEDIUM (genre mechanics well corroborated; exact internals of keybr/Typesy not verifiable from primary docs, see Sources and Gaps)

> Originality note: this document describes genre *patterns* (progressive key unlock, per-key stats, weighted text generation). The design in "Recommended Design" is deliberately our own: different unlock gate, word-coverage-driven key order, soft text cascade, rhythm layer, error policy. Nothing here should be a clone of keybr, Tipp10, Monkeytype, etc. Numbers are starting points to tune, not copied constants.

## Genre Overview (what exists)

| Product | Model | Relevant to us |
|---------|-------|----------------|
| keybr.com (and forks/clones) | Endless adaptive "lesson" of pseudo-words from a phonetic/Markov model. Letters unlocked in frequency order once all unlocked letters reach a per-key target speed. Weakest key gets extra weight. Per-key stats, heatmap, progress graphs, "lessons to target" prediction. Target speed configurable (default reported as 35 WPM). | Closest genre ancestor of the core loop (unlock + weighted generation). |
| Tipp10 (DE) | Classic fixed course (about 17 lessons) + "intelligent lessons": frequently mistyped characters are dictated more often; colored on-screen keyboard with finger hint; per-lesson report and overall learning statistics; custom texts. | German-market baseline: on-screen keyboard + finger colors + error-weighted drills are what German users know. No bigram/rhythm analysis found in sources. |
| Typing.com / Typesy / TypingClub-style | Structured curricula, videos, stars, badges, classroom features, games. | Mostly anti-pattern for us (lessons, gamification layers, accounts). Useful only as proof that on-screen keyboard + finger color + hand-position hints are table stakes for learners. |
| Monkeytype | Typing *test* site: time/words/quote/custom modes, huge settings (stop on error off/word/letter, confidence mode, freedom mode, backspace behavior), WPM/raw/accuracy/consistency, per-test charts, personal bests, themes. | Source of error-policy vocabulary and results-screen metrics. Not a learning tool (no unlock, no weakness model). |
| ngram-type, ngrrram, kb Typing Trainer, ClickClack, leveltype ("spacegrams") | Small tools focusing on n-gram drilling: practice your slowest letter pairs/n-grams; kb has "Guided" mode (unlock keys one at a time to a target speed) and "Drills" (real words from slowest letter pairs); ClickClack shows n-gram accuracy heatmap. | Validates bigram/n-gram weakness targeting as a genre feature that mainstream products under-serve. Note ngrrram counts every 5 chars as a word so short n-grams do not inflate WPM (use the standard 5-char word). |
| Research (Dhakal et al., CHI 2018, 136M keystrokes) | Fast typists: more rollover (40-70% of keystrokes overlap), better on different-hand/different-finger pairs than same-finger/repeat pairs; slower typists make more substitution errors. | Justifies bigram-level + hand/finger-pair diagnosis and rollover-aware timing. |

## Feature Landscape

### Table Stakes (Users Expect These)

Missing these = the product feels broken or not like a typing trainer.

| Feature | Why Expected | Complexity | Notes |
|---------|--------------|------------|-------|
| Precise per-keystroke capture (key, expected char, timestamp, correct/wrong) | All diagnosis depends on it; users feel latency | MEDIUM | Use key-down timestamps from a monotonic high-res clock; handle key repeat (ignore auto-repeat), IME/dead keys, Shift/AltGr. Windows AltGr arrives as Ctrl+Alt: handle explicitly. |
| On-screen QWERTZ keyboard with next-key highlight and finger colors | Every learner trainer (Tipp10, Typing.com) has it; German layout incl. ä ö ü ß, Shift, number row | MEDIUM | 8-color finger map, home-row bumps (F, J), thumb on space. Must render correct QWERTZ (Z top row, Y bottom row, ö ä ü ß positions). |
| Immediate correct/incorrect feedback per character | Basic learning feedback | LOW | Color state of typed text; flash expected key on error. |
| Endless flow: text refills automatically, no lessons | Core Value of this project (also keybr-style norm) | LOW-MEDIUM | Generate in chunks (about 1 line / 5-10 words ahead); never block on generation. |
| Progressive key unlock from home row | Defining genre feature; user requirement | MEDIUM-HIGH | See "Unlock design" below. |
| Introduction of a newly unlocked key (position + finger) | User requirement; Tipp10 trains it via colored keyboard | LOW-MEDIUM | See "New-key introduction" below. |
| Per-key statistics (speed, accuracy, sample count) persisted across restarts | Without it there is no adaptivity | MEDIUM | Local file/SQLite; store raw events (compacted) AND aggregates so models can be recomputed. |
| Weakness-weighted text generation (at least per key) | Core Value; Tipp10 and keybr both do this | MEDIUM-HIGH | See "Weighting design". |
| Real-word practice (not just random letter strings) | Words/real text feel meaningful; research argues word-level motor chunking | MEDIUM | German word list filtered to unlocked char set. |
| Target WPM setting that drives unlock/rating | User requirement; keybr-style | LOW | Store as setting; convert to ms/char = 12000 / WPM. |
| Live WPM + accuracy display and end-of-chunk/session summary | Universal | LOW | Standard WPM = correct chars / 5 / minutes. Show with low visual weight (distraction from blind typing). |
| Statistics view: per-key heatmap, WPM/accuracy history | User requirement; Tipp10 statistics, keybr profile | MEDIUM | Heatmap on the on-screen keyboard (toggle speed / error rate / weakness). |
| Daily goal (minutes) + streak | User requirement; habit formation | LOW-MEDIUM | Count active typing minutes, not wall-clock. |
| Pause / resume without penalty; idle detection | Real life interrupts; idle gaps would poison timing stats | LOW | Gaps above threshold (e.g. > 2-3 s) excluded from speed stats and from active-time counter. |
| Sound-off by default, simple settings (target WPM, daily goal, error mode, keyboard visibility) | Minimal settings expected | LOW | Keep settings small; this is a personal tool. |
| Full German character coverage eventually: ä ö ü ß, Shift/capitals, punctuation, digits, special chars | User requirement; German nouns are capitalized so capitals are NOT optional | HIGH (breadth) | Plus AltGr characters (@ € \ { [ ] } | ~). Dead keys (^ ´ `) need explicit decision, see Pitfalls note below. |

### Differentiators (Competitive Advantage)

Align with Core Value: "text adapts continuously and noticeably to my own errors".

| Feature | Value Proposition | Complexity | Notes |
|---------|-------------------|------------|-------|
| Multi-dimensional weakness model: key (error + slow) + bigram + trigram + finger/hand-confusion + rhythm | keybr/Tipp10 mostly weight single keys; n-gram trainers do only n-grams. Combining them in one weighted generator is the project's edge | HIGH | See "Weakness detection". |
| Error-pattern diagnosis: confusion pairs (expected -> actual), neighbor-key errors, wrong-finger vs wrong-hand, shift-side errors (L/R Shift is distinguishable from raw scancodes) | Explains *why* it goes wrong and targets exactly that | MEDIUM-HIGH | Needs a finger map + key-adjacency table for QWERTZ. Show "Du verwechselst oft b und n" in stats. |
| Rhythm / evenness layer (inter-key-interval variance, stutters, same-hand vs alternating timing) | Not offered in mainstream trainers (Monkeytype "consistency" is only whole-test WPM variance) | MEDIUM-HIGH | Per-key/bigram coefficient of variation of IKI; "stutter" = IKI > k x personal median; generate text that repeats the offending transition. |
| Word-coverage-driven unlock order (not pure letter frequency) | Choose next key by how many real German words/sentences it makes typable, with finger balance and row distance as tie-breakers; gets users to real words/sentences sooner | MEDIUM | Offline script over corpus to compute order; freeze as data file. |
| Soft text cascade (sentence/word/pseudo-word *mix* per chunk instead of hard tiers) | Natural text as soon as feasible; graceful degradation when keys are few | MEDIUM-HIGH | See "Text cascade". |
| Lowercase-sentence intermediate tier (real German sentences, case-folded, before Shift is unlocked) | German sentences otherwise need capitals + punctuation, delaying the sentence tier a long time | LOW-MEDIUM | Original idea; keeps sentences available earlier. Flag clearly as practice text. |
| Hint fading toward blind typing (keyboard visible during intro/after errors, fades during normal flow; optional fully hidden) | The real goal is blind typing; permanent keyboard becomes a crutch | MEDIUM | Setting: always / fade / hidden. Track "looked at keyboard" proxy: errors rise when hidden. |
| New-key "grace period": boosted exposure, not counted in unlock gating until N samples | Avoids the common complaint that newly added keys feel punishing and tank progress | LOW-MEDIUM | |
| Per-finger and per-hand statistics, hand-alternation analysis | Shows which finger is the real bottleneck | MEDIUM | Aggregates from key stats via finger map. |
| Optional Claude-API text (themes, natural prose constrained to unlocked chars) with local fallback and cache | More natural texts; user requirement | MEDIUM-HIGH | Must validate output against allowed char set + weakness n-grams; pre-fetch and cache batches; never in the keystroke critical path. |
| Local small text model (n-gram/Markov over German corpus) as primary generator | Offline, instant, controllable by weights | MEDIUM | See STACK/ARCHITECTURE research for model choice; for features: must support "generate words/pseudo-words containing target n-gram(s) using only allowed chars". |
| Progress forecast ("at this pace about N sessions to next key / to target WPM") | Motivation; keybr offers a similar prediction | MEDIUM | Needs enough history; show as range, low-stakes. |
| Calendar heatmap of practice days + weekly trend | Habit visibility without social features | LOW-MEDIUM | Same data as streak. |
| Forgiving streak (rest-day tokens or "2 of last 3 days") | Reduces guilt-driven abandonment | LOW | Optional; single-user so it is a pure self-motivation design choice. |
| Spaced review of keys (staleness weight ramps up when a key was not practiced for days) | Prevents decay of mastered keys | LOW-MEDIUM | Staleness term in weight formula. |

### Anti-Features (Commonly Requested, Often Problematic)

| Feature | Why Requested | Why Problematic | Alternative |
|---------|---------------|-----------------|-------------|
| Fixed lessons / course plan | Familiar from Tipp10/Typing.com | Contradicts Core Value; adds content authoring | Adaptive stream + unlock milestones |
| Monkeytype-style test modes (time/words/quote/zen), themes by the dozen, custom keymaps, funbox | Feature-envy | Huge surface, no learning value, drifts from "just type" | Single flow; a short optional "Test" snapshot (60 s fixed-text benchmark) may be added later for comparable WPM |
| Accounts, cloud sync, leaderboards, multiplayer | Competitive motivation | Out of Scope; privacy/infra cost | Personal bests and own history only |
| XP / levels / coins / badges / avatars | Gamification trend | Extrinsic, distracts from blind typing; high content cost | Streak + daily goal + visible per-key progress |
| Typing games (falling words, races) | Fun | Pressure-induced errors corrupt timing statistics | None in v1 |
| Hard stop at first error with required backspace-first on every mistake (as only mode) | "Forces accuracy" | Pollutes timing with backspace hunting; frustrating at low skill; Monkeytype restricts such modes for personal bests because they are easy to abuse | Default = block-until-correct-key without needing backspace; see "Error handling" |
| Disabling backspace entirely (Monkeytype "max") as default | Forces accuracy | Never trains correction; punishing for beginners | Offer as optional hard mode only if wanted later |
| Re-locking keys when performance drops | Seems rigorous | Frustrating, destabilizes text cascade | Keep unlocked; raise weakness weight instead |
| Unlimited custom text import / arbitrary corpus management UI | Tipp10 offers it | Breaks char-set control, needs parsing/UX | Maybe one "import text file, filter to unlocked chars" later; not v1 |
| Generating every chunk live with the Claude API | "Better text" | Latency, cost, offline failure, quality drift | Batch pre-generate + cache + local fallback |
| Wall-clock session timers that count idle time | Easy to build | Distorts WPM, goal and streak | Active-typing time only |
| Multi-layout / multi-language support | Genre norm in keybr | Out of Scope; multiplies data (finger maps, corpora) | German QWERTZ only; keep layout data-driven so it is not hard-coded |
| Camera/posture or finger detection | "Real" 10-finger verification | Out of Scope | Infer from key+timing only |
| Showing WPM prominently during practice | Gamified feel | Encourages speed over accuracy and looking at screen | Muted live indicator; details after chunk |

## Recommended Design (our own, informed by genre patterns)

### Unlock design (criteria, order, introduction)

**Gate (per unlocked key):** a key is "solid" when `confidence >= 1.0`, where
`confidence = min(speedScore, accuracyScore)`; `speedScore = targetMsPerChar / emaTime(key)` (target from Ziel-WPM: 12000 / WPM ms per char at the standard 5-char word), `accuracyScore = recentAccuracy / 0.95`. Using `min` means speed cannot compensate for errors (the genre's usual failure: fast but sloppy keys unlock the next key). Recommended extras:
- Minimum evidence: at least about 30 timed samples for a key and at least a few separate practice days or sessions before a key can count as solid (avoids lucky streaks).
- Next key unlocks when **all** unlocked keys are solid (strict). Known genre complaint (keybr forum reports): letters piling on while earlier ones are still weak. Add a cap: never more than 1 non-solid new key at once.
- Per-key target adjustment by physical difficulty (pinky and number row slower than index): scale the target by a finger/row factor, or alternatively gate on personal-baseline-relative improvement; otherwise pinky keys stall unlock forever at a high target. This is an original refinement; keep as a data table that can be tuned.
- Never re-lock; weak keys are only up-weighted.
- Always show *why* progress is stalled ("nächste Taste wartet auf: n, Genauigkeit 92 % < 95 %").

**Order for German QWERTZ** (recommendation, to be finalized by the offline word-coverage script; frequencies from Wikipedia/Duden-style corpora, approximate and corpus-dependent: e about 16-17 %, n about 10 %, i 7-8 %, s 7 %, r 7 %, a 6.5 %, t 6 %, d 5 %, h 5 %, u 4 %, l 3.4 %, c 3 %, g 3 %, m 2.5 %, o 2.5 %, b/w 1.9 %, f 1.7 %, k 1.2 %, z 1.1 %, p 0.8 %, v 0.7 %, ü 0.6 %, ä 0.5 %, ö 0.3 %, ß 0.3 %, j 0.3 %, y/x/q about 0.03-0.05 %):

1. Stage 0 (given by PROJECT.md): home row `a s d f` `j k l ö` + Space. Note this is only 8 letters; pseudo-words only. Add `e` and `n` immediately after (highest frequency; makes real words like "den", "lesen", "an", "ende" possible quickly) rather than finishing the home row `g h` first.
2. Stage 1 (high-frequency letters, alternating hands): e, n, then r, i, t, h, g, u (g and h are index home-row keys, cheap).
3. Stage 2: c, m, o, b, w, z, p, ä, ü, v (z is top row under right index in QWERTZ; ä and ü are right pinky; ä is home row right-edge).
4. Stage 3: Shift + capitals (German nouns: capitals every few words, so do this early enough, around the time about 18-20 letters are unlocked). Unlock opposite-hand-shift rule per letter; track L/R Shift usage.
5. Stage 4: `. ,` then `- ? ! : ; "` and parentheses; sentences become fully natural here.
6. Stage 5: ß, y, x, q, (j if not earlier) and rare letters.
7. Stage 6: digits `1-0` (number row, reach keys; unlock in small groups, e.g. 4 7 / 3 8 / 2 9 / 1 0 or by finger pairs).
8. Stage 7: special characters (`@ € \ { } [ ] | ~ < > # + * / = % & $ § '`) including AltGr combos; decide separately about dead keys (^ ´ `).

Unlock unit = either a single letter, or for Shift/punctuation/digits a "key group" with its own intro. Capitals should be tracked as symbols distinct from lowercase (the Shift coordination cost is a different skill than the key itself).

**New-key introduction (once, separately):** an "Einführung" card that appears at the moment of unlock: highlighted key on the on-screen keyboard, finger color, text such as "rechter Ringfinger, Reihe oben", then a short guided drill (about 8-15 reps, e.g. alternating the new key with home-row neighbors it is typed with, then 2-3 syllables) that must be completed (correct sequence, no speed demand). After that the key joins the normal flow with a grace period (boosted exposure, excluded from gating until minimum samples). Do not repeat the intro unless the user asks (button "Position nochmal zeigen"). Genre note: keybr-style trainers just start showing the new letter inside words; Tipp10 uses fixed lessons. A single guided introduction inside an otherwise lesson-free flow is our own hybrid.

### Weakness detection

| Signal | Definition (per item) | Items |
|--------|----------------------|-------|
| Wrong key | error rate = wrong presses / attempts, with expected and actual recorded; classify actual vs expected: same-hand neighbor, same-finger-column, other hand, shift missing | key, bigram (error occurs at second char given first) |
| Slow key | inter-key interval from previous *correct* key to this correct key (key-down to key-down), smoothed with EMA (about 0.1-0.2 rate); compared with target ms/char and with user's own median | key, bigram, trigram |
| Problem bigram/trigram | same metrics on n-gram transitions; require min count; compare against expected time given the keys' own single-key times (excess = "transition cost"), so a slow bigram is distinguished from two slow keys | bigram (primary), trigram (secondary, needs more data) |
| Rhythm / consistency | coefficient of variation of IKI over rolling window; stutter count (IKI > 2-2.5x rolling median); optional "rollover" indicator when key-down of next precedes key-up of previous (a sign of skilled flow, per Dhakal et al.) | key, bigram, session, global |
| Staleness | days since last practice | key, bigram |

Rules: exclude the first key after a pause/idle or after an error (recovery time) from speed stats; count error and slow separately (a correct-but-slow key and a fast-but-wrong key need different drills: slow -> repeat in flow; wrong -> repeat with its confusion partner contrasted, e.g. "b/n", "z/y"? only on adjacent keys). Timing outliers: clamp or winsorize (e.g. cap IKI at 2-3 s).

### Weighting weaknesses into generated text

- Per-item weight `w = base + a*(1 - confidence_clamped) + b*errorRate + c*rhythmPenalty + d*staleness`, cap at about 4x base (genre experience: unbounded weights create monotone, frustrating text) with a floor so every unlocked key still appears.
- Selection granularity: one *focus item* per chunk (weakest key or weakest bigram, alternate) plus 2-3 secondary weak items; guarantee at least one occurrence of the focus item per chunk; if the focus does not improve after N attempts, rotate it out for a while (avoid grinding on one key; a known genre frustration).
- Candidate scoring for words/sentences: score = sum of weights of items contained, normalized by length, plus penalty for repetition within the chunk; sample (not argmax) for variety.
- Pseudo-word generation: Markov/n-gram sampling restricted to allowed chars, with weak bigrams/trigrams boosted in the transition probabilities.
- Respect word-level structure: new/weak keys should appear inside words (not isolated drills), as chunking research argues; isolated repetitions only in the intro drill.
- Hand-alternation bias early on (alternating hands are faster and easier; Dhakal et al.), same-finger transitions injected deliberately only once the bigram model flags them.

### Text cascade (pseudo-letters -> words -> sentences)

Treat as a **soft mix per chunk**, driven by *coverage* of the unlocked char set (computed offline):

1. Compute `W` = number of corpus words typable with allowed chars (allowed = unlocked keys + Space [+ capitals/punctuation if unlocked]) and `S` = number of corpus sentences typable.
2. If `S` >= threshold (a few hundred+ sentences, otherwise it repeats quickly) -> sentences dominate, with some words for weak-item targeting.
3. Else if `W` >= threshold (about 100-200 words so repeats are not obvious) -> words dominate; fill gaps with pseudo-words generated from the Markov model.
4. Else -> pseudo-words only (stage 0-1).
Blend ratio grows smoothly with coverage (e.g. 20 % real words at W=50 to 100 % at W>=300) so there is no abrupt tier change. Include the lowercase-sentence tier (case-folded sentences) before Shift is unlocked. Excluding punctuation: sentences lacking allowed punctuation can be punctuation-stripped, or kept only when punctuation is unlocked, decision per stage. Filter profanity/odd words from the corpus; prefer common words (frequency rank cutoff) so text stays natural.

### Error handling during typing

| Policy | Behavior | Recommendation |
|--------|----------|----------------|
| Continue on error (cursor advances, mistake marked) | Fastest flow; correction optional | Optional "Fließmodus" |
| Stop on error, no backspace needed (cursor stays; wrong keypress logged, shown briefly; user presses the correct key) | Clean diagnostics (expected vs actual is unambiguous; no length drift), teaches the right motion immediately | **Default** for a learner trainer: aligns with "blind typing" goal and keeps statistics clean |
| Stop on error + backspace required | Teaches correction habit, more realistic | Optional setting |
| Monkeytype-like levels (word-level stop, "freedom mode", confidence mode, backspace off/on/max) | Test-oriented tuning knobs | Do not copy; at most expose 2-3 modes |

Always log: expected char, actual char, timestamp, whether corrected. Mark the keystroke after an error as "recovery" and exclude from speed stats. Offer optional "Fehler fixieren" visual feedback (flash the expected key and finger). Accuracy is computed on first attempt per character (not on final text).

### Target WPM

- Setting range roughly 10-100, default around 30-35 (genre default for adaptive trainers reported as 35 WPM; users commonly lower it when stuck). Show conversion to ms/char.
- Drives: unlock gate speedScore, "solid" coloring in heatmap, and green/yellow/red speed thresholds in stats.
- Changing it re-evaluates confidence immediately (stats are stored raw/aggregated, not as pass/fail flags) but never re-locks keys.
- Consider "auto-suggest" a lower target if a key has been stalled for N sessions (a hint, not an automatic change).

### Daily goal and streak

- Goal = minutes of *active* typing per day (default 10-15 min; typical genre advice: short, frequent sessions of about 15-20 min).
- Streak = consecutive days with goal met; optionally allow 1 rest token/week. Show progress ring, streak count, calendar heatmap. No notifications in v1 (single local app; optional Windows toast later).
- "Daily goal reached" is a soft celebration; typing can continue endlessly.

### Statistics and heatmaps

- Keyboard heatmap (toggle: speed vs target, error rate, weakness weight, sample count), drawn on the on-screen QWERTZ with finger color outline.
- Time series: WPM, accuracy, consistency per session/day with trend line; keys-unlocked timeline.
- Tables: slowest 10 bigrams/trigrams, most-confused pairs (confusion matrix as compact list), per-finger and per-hand summary, shift L/R usage.
- Session summary after each chunk/session: WPM, accuracy, weakest items, "heute geübt: n Minuten".
- Keep it local; export of raw data (CSV/JSON) is cheap and good for trust, low priority.

## Feature Dependencies

```
Keystroke capture + timing (high-res, key-down)
    ├──requires──> QWERTZ layout + finger map data (key, finger, hand, row, adjacency)
    └──enables──> Per-key stats store (persistent)
                      ├──enables──> Confidence/solid model ──requires──> Target WPM setting
                      │                    └──enables──> Unlock engine ──requires──> Key order data (offline word-coverage script)
                      │                                         └──enables──> New-key introduction card
                      ├──enables──> Bigram/trigram stats ──enables──> Weakness model v2 (confusions, transitions)
                      │                    └──enables──> Rhythm layer (needs IKI series per n-gram)
                      └──enables──> Heatmap + history views, Daily goal/streak (needs active-time counter)

Text generation
    ├──requires──> German corpus/word list + sentence corpus (licensing/provenance!)
    ├──requires──> Allowed-char set from Unlock engine
    ├──requires──> Weakness weights from model
    └──enhanced-by──> Claude API generator (optional, validated against allowed set)

Text cascade (sentences/words/pseudo-words) ──requires──> coverage computation over corpus + local Markov generator
Hint fading ──enhances──> On-screen keyboard
Error policy ──affects──> stats cleanliness (recovery-key exclusion)
Capitals/Shift stage ──requires──> Shift L/R detection ──requires──> raw key events (scan codes)
Special chars/AltGr stage ──requires──> AltGr/dead-key handling decision
Lowercase-sentence tier ──conflicts──> "natural sentence" expectation (must be labeled as practice text)
Backspace-required stop mode ──conflicts──> clean recovery-time exclusion (needs extra logic)
```

### Dependency Notes

- **Unlock engine requires confidence model requires stats store:** nothing adaptive works until keystroke events are captured accurately and aggregated per key.
- **Text cascade requires allowed-char set and corpus:** the corpus license/provenance decision gates the sentence tier; a Wiktionary/Leipzig-style list vs. self-written sentences is a roadmap research item.
- **Rhythm layer requires n-gram timing series:** build after bigram stats; do not start with it.
- **Claude API generator requires the same validator** (allowed chars + weak n-gram coverage) as the local generator; build validator once, reuse.
- **Special characters stage requires the AltGr/dead-key decision:** handle as late phase, not in core.

## MVP Definition

### Launch With (v1)

- [ ] Keystroke capture with accurate timestamps, QWERTZ layout + finger map data — foundation of everything
- [ ] Endless flow window with on-screen keyboard (finger colors, next-key highlight), live feedback, default error policy (stop, no backspace needed)
- [ ] Per-key stats (speed EMA, accuracy), persisted locally
- [ ] Unlock engine for letters (a s d f j k l ö + e n ... incl. ä ü ß), strict gate with target WPM; new-key intro card
- [ ] Word-list-based text generator + Markov pseudo-words, weighted by per-key weakness (cascade stages pseudo-words -> words)
- [ ] Target WPM setting, daily goal + streak, key heatmap, simple WPM/accuracy history

### Add After Validation (v1.x)

- [ ] Shift/capitals, punctuation, digits, special chars unlock stages — once core feels good with letters
- [ ] Bigram/trigram weakness + weighted generation — trigger: per-key loop works and feels adaptive
- [ ] Confusion/finger-error analysis (neighbor, hand vs finger, shift side)
- [ ] Sentence tier (+ lowercase-sentence tier) with corpus
- [ ] Rhythm/consistency metrics and targeted drills
- [ ] Hint fading / hidden keyboard mode

### Future Consideration (v2+)

- [ ] Optional Claude API text with validation + cache
- [ ] Progress forecast, spaced-review refinements, per-key difficulty-adjusted targets
- [ ] Fixed-text benchmark test snapshot, data export, optional notifications
- [ ] Reduced-motion/accessibility and font options

Note: PROJECT.md lists most of these as Active requirements. The split above is a priority/phase suggestion, not a scope cut; the Core Value (felt adaptivity) is already tested in v1 via per-key weighting. Bigram weighting should follow closely because it is the genre's most under-served and most visibly "smart" aspect.

## Feature Prioritization Matrix

| Feature | User Value | Implementation Cost | Priority |
|---------|------------|---------------------|----------|
| Keystroke capture + timing + layout/finger data | HIGH | MEDIUM | P1 |
| On-screen keyboard with finger colors | HIGH | MEDIUM | P1 |
| Per-key stats + persistence | HIGH | MEDIUM | P1 |
| Unlock engine (letters) + intro card | HIGH | MEDIUM-HIGH | P1 |
| Per-key weighted word/pseudo-word generation | HIGH | MEDIUM-HIGH | P1 |
| Target WPM + daily goal + streak | HIGH | LOW | P1 |
| Heatmap + history stats | HIGH | MEDIUM | P1 |
| Error policy (default stop-no-backspace) | HIGH | LOW | P1 |
| Shift/punct/digits/special unlock stages | HIGH | HIGH | P2 |
| Bigram/trigram weakness weighting | HIGH | MEDIUM-HIGH | P2 |
| Sentence tier + corpus | MEDIUM-HIGH | MEDIUM | P2 |
| Confusion / finger-error diagnosis | MEDIUM-HIGH | MEDIUM | P2 |
| Rhythm/consistency layer | MEDIUM | MEDIUM-HIGH | P2 |
| Hint fading / hidden keyboard | MEDIUM | MEDIUM | P2 |
| Claude API generator | MEDIUM | MEDIUM-HIGH | P3 |
| Forecast, calendar heatmap, export | LOW-MEDIUM | LOW-MEDIUM | P3 |

**Priority key:** P1 must have for launch; P2 should have, add when possible; P3 nice to have.

## Competitor Feature Analysis

| Feature | keybr-style | Tipp10 | Monkeytype | Our Approach |
|---------|-------------|--------|------------|--------------|
| Lessons | None (adaptive stream) | Fixed course + "intelligent" lessons | None (tests) | None; adaptive stream |
| Key unlock | By frequency, gated on per-key target speed (accuracy reportedly weaker factor) | By lesson order | None | Frequency + word-coverage order; strict gate on min(speed, accuracy) with evidence minimum, no re-lock |
| New-key intro | Implicit (new letter appears) | Lesson-level, colored keyboard | None | One-time intro card + short guided drill + grace period |
| Weakness model | Per-key confidence; weakest key focus | Frequently-mistyped chars repeated | None | Key + bigram/trigram + confusion + rhythm + staleness |
| Text source | Phonetic/Markov pseudo-words, then words | Fixed texts + generated drills | Word lists/quotes | Soft cascade: Markov pseudo-words / words / sentences + optional LLM |
| Error handling | Immediate marking | Per-lesson error counts | stop-on-error off/word/letter, confidence, backspace modes | Stop-until-correct default, no backspace needed; 1-2 alternate modes |
| Target WPM | Yes | Fixed goals per lesson | n/a | Yes, drives gate and colors |
| Stats | Per-key table, graphs, prediction | Report per lesson + overall | Rich per-test charts, PBs | Keyboard heatmap, n-gram tables, history, rhythm, per-finger |
| Motivation | Progress graphs | Minimal | Streak-ish, leaderboards | Daily minutes + forgiving streak + calendar heatmap |
| Keyboard layout | Many | German, others | Many | German QWERTZ only |

## Sources

- keybr.com project README (github.com/aradzie/keybr.com): unlock when target speed reached, per-key stats, weakest-key lessons, configurable target speed (HIGH for the stated points; no internal algorithm detail given there).
- keybr user-group threads and reviews (groups.google.com/g/keybr, ghacks, educatorstechnology): confidence of 1 per key gates unlocking; default target about 35 WPM; complaints about letters piling on; advice to lower target when stuck (MEDIUM; community/secondary).
- egno/keystrike wiki "Typing Pedagogy" (github.com/egno/keystrike/wiki/Typing-Pedagogy): a *different* keybr-inspired project; used only as design inspiration for min(speed, accuracy) confidence, spaced-review ramp, weight caps and focus rotation (MEDIUM-LOW as evidence about the genre; its specifics are not keybr's).
- Monkeytype docs mirrors (mintlify.com guides, GitHub release notes): stop-on-error off/word/letter; confidence mode off/on/max; freedom mode; backspace options; letter-level stop-on-error excluded from personal bests (MEDIUM; mirrors, check current behavior in-app).
- Tipp10 material (tipp10.com press/flyer, netzwelt, test.de, heise): intelligent lessons weighting frequent errors, 17 lessons, colored keyboard + finger display, per-lesson report and overall stats, custom texts (MEDIUM).
- ngram-type (github.com/ranelpadon/ngram-type), ngrrram, kb Typing Trainer, ClickClack, leveltype: n-gram-focused practice and Guided/Drills modes (MEDIUM-LOW; repo READMEs/app-store marketing).
- Dhakal, Feit, Kristensson, Oulasvirta, "Observations on Typing from 136 Million Keystrokes", CHI 2018 (userinterfaces.aalto.fi/136Mkeystrokes, cam.ac.uk): rollover 40-70% for fast typists, cross-hand/finger pairs predict speed, error types by speed (HIGH).
- German letter frequencies (Wikipedia "Letter frequency", Duden, uni-wuppertal OER, uni-mainz Kryptologie): e about 17 %, rare letters ß/ö/ä/ü/x/y/q values; exact ranks of i/s/r/a vary by corpus (MEDIUM). The final order must be computed from the chosen corpus, not copied from these tables.

## Gaps to Address

- keybr internals (smoothing constants, exact unlock rule, how many letters initially, phonetic model details) could not be verified from primary documentation (help page fetch returned no content); descriptions above are from READMEs, community posts and prior knowledge. Irrelevant for us as we design our own gate, but do not cite our numbers as "what keybr does".
- Typesy, Typing.com curriculum specifics were not examined in depth (classroom/curriculum products; assessed as low relevance).
- German corpus choice and licensing (word frequency list, sentence corpus) is unresolved; needed for key-order computation and sentence tier. Phase-specific research recommended.
- Dead keys (^ ´ `) and AltGr handling on Windows (low-level key events, raw scan codes vs layout translation) need a technical spike; affects the special-character stage and Shift-side detection.
- Thresholds (95 % accuracy, 30 samples, EMA rates, weight cap 4x, idle 2-3 s, blend thresholds) are starting hypotheses to be tuned by use with real data; validate by logging the gate decisions during the first weeks.
- Unlock order for digits/special chars is not corpus-driven (rare in prose); decide by finger/row geometry.

---
*Feature research for: adaptive German QWERTZ touch-typing trainer*
*Researched: 2026-12-13*
