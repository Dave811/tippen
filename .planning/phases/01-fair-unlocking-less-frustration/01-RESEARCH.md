# Phase 1: Fair Unlocking, Less Frustration - Research

**Researched:** 2026-12-23
**Domain:** unlock gate, honest status display, relief for a stuck key, break suggestion (brownfield Rust + egui app, offline)
**Confidence:** HIGH for code facts and gate arithmetic, MEDIUM for the proposed design, LOW for anything that depends on how real people type

<user_constraints>
## Addendum 2026-12-23: user decisions after research (these win over the text below)

1. **Stages 1 to 5 allow 10 % measured errors, not 8 %.** Wherever this file says 8 % for stages 1 to 5, read 10 %. Stage 15 and later stay exactly at today's rule (8 % limit, `z = 0.84`, 70 % speed), so `Rule` needs a third field: `max_err = 0.10 - 0.02 * f`, exactly `GATE_MAX_ERR` at `f = 1`. The limits below are computed from the Wilson formula (`p <= L - z*sqrt(L(1-L)/n)`), not simulated. They replace the ramp table in Pattern 1:

| Stage | max_err | z | Speed share | Limit at n_eff 20.6 | at 40 | at 100 |
|---|---|---|---|---|---|---|
| 1-5 | 10.0 % | 0.000 | 0 % | 10.0 % | 10.0 % | 10.0 % |
| 6 | 9.8 % | 0.084 | 7 % | 9.2 % | 9.4 % | 9.6 % |
| 7 | 9.6 % | 0.168 | 14 % | 8.5 % | 8.8 % | 9.1 % |
| 8 | 9.4 % | 0.252 | 21 % | 7.8 % | 8.2 % | 8.7 % |
| 9 | 9.2 % | 0.336 | 28 % | 7.1 % | 7.7 % | 8.2 % |
| 10 | 9.0 % | 0.420 | 35 % | 6.4 % | 7.1 % | 7.8 % |
| 11 | 8.8 % | 0.504 | 42 % | 5.7 % | 6.5 % | 7.4 % |
| 12 | 8.6 % | 0.588 | 49 % | 5.0 % | 6.0 % | 7.0 % |
| 13 | 8.4 % | 0.672 | 56 % | 4.3 % | 5.5 % | 6.5 % |
| 14 | 8.2 % | 0.756 | 63 % | 3.6 % | 4.9 % | 6.1 % |
| 15+ | 8.0 % | 0.840 | 70 % | 3.0 % | 4.4 % | 5.7 % |

   The simulated unlock times and clean-hit counts for stages 1 to 14 in this file were made with 8 % and are too pessimistic now. Re-run them before quoting them. A user whose stage is already 6 to 14 still gets a rule no stricter than today's.
2. **Every failing key counts toward the 60 hits (D-07)**, as recommended in Pattern 3.
3. **The replay test on a database copy is wanted (D-15)**: `#[ignore]`, read-only, counts only, run by the user.

## User Constraints (from CONTEXT.md)

### Locked Decisions

Numbers marked "start value" are judgment, not evidence, and may be tuned after simulation.

#### Ramp from stage 6
- **D-01:** Today's full rule (70 % of target WPM, strict error limit) applies again from stage 15. The ramp runs from stage 6 to stage 15 in ten small steps. Stages 1 to 5 use at most 8 % measured errors and ignore speed (already locked by GATE-01).
- **D-02:** Speed and error limit tighten together, a little of both at each stage, for all unlocked keys.
- **D-03:** When stage 6 unlocks, the existing "Neu freigeschaltet" banner adds one line, once: from now on speed counts too, only a little at first. No announcement at the later ramp stages.

#### Display of what is still missing
- **D-04:** For the blocking key the status bar shows the clean hits still needed, e.g. "Noch etwa 6 saubere Anschläge auf f". The number comes from running the real unlock rule forward, never from a second formula. It may go up after a mistake.
- **D-05:** It names the worst key plus how many other keys are still open, e.g. "· danach noch 2 Tasten". No full list in the status bar.
- **D-06:** If the key is accurate enough but too slow, it shows current and required speed instead, e.g. "f noch etwas schneller: 9 von 11 WPM". Only one demand per key at a time: accuracy first, then speed.

#### Relief for a stuck key
- **D-07:** A key counts as stuck after about 60 hits on it while it is blocking (start value). Count hits on that key, not wall-clock time or active minutes. A restart must not reset the count.
- **D-08:** Relief lasts about 150 typed words (start value). After that the key may be drilled extra again.
- **D-09:** During relief all extra practice for that key stops: raised weight, delayed repetition of mistyped words, and extra words with the same letter pair. Mistakes on other keys are repeated as usual. The key still appears at its normal frequency and can become ready meanwhile.
- **D-10:** The status bar says quietly that the key is resting from extra practice, e.g. "f macht gerade Pause vom Extra-Üben". No banner. The hits still needed stay visible.

#### Break and change suggestion
- **D-11:** The suggestion is a calm line above the text, in the place of today's banner, with a small close button. It stays until it is closed or a break is taken. Typing goes on and the layout does not move.
- **D-12:** On a clear rise in errors it offers a break or a change. The change is a button ("Lieber etwas Abwechslung") that switches to text without any extra drilling for about 150 words: the relief mechanism of D-09, applied to all keys.
- **D-13:** At most one suggestion every 15 minutes, both reasons counted together. Closing one also gives at least 15 minutes of quiet.
- **D-14:** The time-based suggestion comes after 20 minutes of continuous practice (start value). Two minutes without typing count as a pause and restart the count.

### Claude's Discretion
- Exact step values of the ramp, as long as no stage jumps to the full rule (D-01, D-02)
- The threshold for "errors rise clearly" and how it is measured. Check it with seeded simulated typists, including the false-alarm rate, before fixing it
- Which message wins when the unlock banner and a suggestion fall together
- Final German wording and colours; the examples above show tone and content
- How the unlock explanation on the statistics page is rewritten. It must match the new rule

### Deferred Ideas (OUT OF SCOPE)
None — discussion stayed within phase scope
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| GATE-01 | Stages 1 to 5 unlock at most 8 % measured errors per key, speed ignored | Pattern 1 (`z = 0`, speed share 0) |
| GATE-02 | From stage 6 speed counts for all keys, rising to 70 % of target | Pattern 1 ramp table |
| GATE-03 | Display shows exactly what is missing and agrees with the rule | Pattern 2 (forward run of the same `Gate`), Pitfalls 1 to 3 |
| GATE-04 | Existing users keep stage and history | "Existing Users and Stored State" |
| GATE-05 | Error limit tightens over several stages, no jump | Pattern 1 ramp table |
| EASE-01 | Blocking key practised at normal weight for a while | Pattern 3 (counter, persistence, all drill paths) |
| EASE-02 | Suggestion on a clear rise in errors | Pattern 4 (measured detector) |
| EASE-03 | Break suggestion after continuous practice | Pattern 4 (D-13, D-14) |
| EASE-04 | No interruption, dismissible | Pattern 5 (button focus, arbitration) |
</phase_requirements>

## Project Constraints (from CLAUDE.md)

`.claude/CLAUDE.md` includes `AGENTS.md`. Directives that bind this phase:

- Offline core, no API key needed; typing, text generation and the model never wait on the network.
- Never log typed text or key identities, never send them anywhere.
- Treat the `keystroke` table as append-only; never update or delete rows.
- Timestamp keystrokes only in `input.rs`; never use egui key or `Text` events or `TextEdit` for typing input.
- One char mapping (`src/keymap.rs`); German QWERTZ only.
- No async runtime; seeded `textgen::Rng`, never `rand`; weakness model is plain Rust math.
- Local dates via `jiff`.
- Run the app only with `TIPPEN_DB` set to a scratch file.
- Planning uses GSD; `_bmad-output/` is reference only.
- No new crate without reading the stack research (not needed here).

## Summary

The whole gate change fits in one parameter. Today's rule is a one-sided Wilson upper bound with `z = 0.84` against 8 %. With `z = 0` that bound is exactly the measured decayed rate, so GATE-01 is `z = 0`, today's rule is `z = 0.84`, and the ramp is `z` growing in ten equal steps together with the speed share (0 % to 70 % of target). One function, no second rule, no jump. The "clean hits needed" number is a loop that pushes clean positions into a copy of the 24-byte `Gate` until the same function passes (worst case 285 iterations).

Three things the prior research did not show, all measured here in a scratch copy of the crate. (1) Setting the resting key's weight to 0 does not give "normal frequency": in stage 1 the key drops to 41 % of its neutral share when other keys are weak. Use the mean weight of the other keys. (2) The simple break rules in FEATURES.md and PITFALLS.md give false alarms in 20 to 65 % of sessions with a constant error rate. A stricter rule (below) stays under about 7 % with moderate noise, at the price of slower and weaker detection. (3) Because all keys must pass at once, the 8 % limit of GATE-01 is still hard for someone whose true rate is near 8 % (see Open Question 1).

No new dependency, no schema change. New pure logic goes to `src/coach.rs` (relief, break watch); the gate stays in `src/model.rs`.

**Primary recommendation:** Implement `rule(stage) -> {z, wpm_share}` in `model.rs`, derive both the unlock decision and the display from it, then add `coach.rs` for relief and break watch with `app.rs` as wiring only.

## Architectural Responsibility Map

Single-process desktop app, so the tiers are modules.

| Capability | Primary | Secondary | Rationale |
|------------|---------|-----------|-----------|
| Stage-dependent rule, hits needed | `model.rs` | — | Gate, `char_ready`, `readiness` live here and are tested |
| Stuck counter, relief, weight neutralising | `coach.rs` (new) | `app.rs` wiring | `app.rs` has no tests |
| Persisting relief state | `storage.rs` settings (via `app.rs`) | — | Existing key/value table, no migration |
| Break detection, cooldown, block timer | `coach.rs` | — | Pure, `Instant` injected |
| Delayed-repeat removal for resting keys | `stream.rs` | — | Owns the queues |
| Status bar, banner, buttons, stats text | `app.rs` | — | UI only |

## Standard Stack

No new libraries. Everything uses the existing crates (`egui`/`eframe` 0.38, `rusqlite` 0.44, `serde_json` 1) [VERIFIED: Cargo.toml]. `serde_json` serves the relief-state string.

## Package Legitimacy Audit

Not applicable: the phase installs no external package.

## Current Code Facts

Quoted from files read this session.

**Gate constants** [VERIFIED: src/model.rs:116-122]
```rust
const GATE_DECAY: f64 = 0.99;
const GATE_Z: f64 = 0.84;
const GATE_MAX_ERR: f64 = 0.08;
```
**Minimum samples** [VERIFIED: src/model.rs:610-612]: `if c.is_alphabetic() { 20 } else { 8 }`. The comparison is on the decayed count (`g.n < need as f64`, line 617), so it really takes **23** positions for a letter and **9** for other characters [VERIFIED: simulation].

**Speed rule** [VERIFIED: src/model.rs:630]: `let need_wpm = target * 0.7;`, with `None => Err("noch kein Tempo gemessen".into())` (line 634).

**Stage and target settings** [VERIFIED: src/app.rs:133-134]
```rust
let stage = (store.get_f64("stage", 1.0) as usize).clamp(1, STAGES.len());
let target_wpm = store.get_f64("target_wpm", 30.0);
```
The stored stage is written only in `try_unlock` (app.rs:278-279) and `set_stage` (app.rs:317-318), both `self.store.set("stage", self.stage)` style.

**Callers to change** [VERIFIED: grep over src, then read]: `readiness` at app.rs:205 (focus), 891 (status bar), 1117 (stats); `try_unlock` at app.rs:271-281, called only at app.rs:439 (word end); stats text at app.rs:1110-1116; tests in model.rs that call `char_ready`/`readiness`: `simulated_typist_in`, `answers`, `unlock_gate_holds_at_12_percent`, `u_at_12_percent_blocks`, `gate_opens_at_3_percent`, `gate_needs_samples`, `gate_error_part_ignores_mode`, `replay_real_db_u_not_ready`. `eval.rs` does not use them.

**Gate counts** are fed per completed position, independent of the model mode [VERIFIED: src/model.rs:296-297]: `self.gate.entry(c).or_default().push(!o.first_try);`. Capitals are stored under the capital and `readiness` only walks `STAGES` strings (model.rs:643-647), so capitals are not gated. The doc comment at model.rs:638-639 claims otherwise. Leave the behaviour as it is in this phase.

## Architecture Patterns

### Data flow

```
KeyEvent -> Typing::feed -> Obs -> Model::observe
                             |-> coach.on_position(char, miss, gate state)   (relief count, break window)
word_done -> Stream::word_typed -> coach.on_word (relief/variety countdown)
          -> repairs/repeats (filtered by coach) -> flush + save relief
          -> try_unlock -> [unlocked] coach.on_unlock
          -> coach.check(now) -> Option<Suggestion>
with_ctx  -> weights/focus/pairs/confusions/contexts -> coach.neutralise -> TextGen
status bar-> model::readiness(stage) + coach.resting
```

### Pattern 1: One parameterised rule

```rust
// model.rs  (k = 0 for stages 1..=5, 1..=10 for stages 6..=15, 10 afterwards)
pub struct Rule { pub z: f64, pub wpm_share: f64 }
pub fn rule(n_stages: usize) -> Rule {
    let f = n_stages.saturating_sub(5).min(10) as f64 / 10.0;
    Rule { z: GATE_Z * f, wpm_share: 0.7 * f }
}
// error part: wilson_upper_z(g.e, g.n, rule.z) <= GATE_MAX_ERR
// speed part: only if rule.wpm_share > 0.0 (skip the "no speed" branch too)
```
`n_stages` is the current `self.stage`: the rule at stage 5 decides the unlock of stage 6. At `z = 0` the Wilson formula reduces to `p`; at `f = 1` both values equal today's bit for bit. Keep `wilson_upper(e, n)` as a wrapper (existing test `wilson_bound_values`).

**Ramp values** (judged step size, computed limits). Limit = highest measured decayed first-try rate of a key that still passes.

| Stage | z | Speed share | WPM at target 30 | Limit at 23 positions (n_eff 20.6) | at n_eff 40 | at n_eff 100 |
|-------|------|------|------|--------|--------|--------|
| 1-5 | 0 | 0 % | none | 8.0 % | 8.0 % | 8.0 % |
| 6 | 0.084 | 7 % | 2.1 | 7.5 % | 7.6 % | 7.8 % |
| 7 | 0.168 | 14 % | 4.2 | 7.0 % | 7.3 % | 7.5 % |
| 8 | 0.252 | 21 % | 6.3 | 6.5 % | 6.9 % | 7.3 % |
| 9 | 0.336 | 28 % | 8.4 | 6.0 % | 6.6 % | 7.1 % |
| 10 | 0.420 | 35 % | 10.5 | 5.5 % | 6.2 % | 6.9 % |
| 11 | 0.504 | 42 % | 12.6 | 5.0 % | 5.8 % | 6.6 % |
| 12 | 0.588 | 49 % | 14.7 | 4.5 % | 5.5 % | 6.4 % |
| 13 | 0.672 | 56 % | 16.8 | 4.0 % | 5.1 % | 6.2 % |
| 14 | 0.756 | 63 % | 18.9 | 3.5 % | 4.8 % | 5.9 % |
| 15+ | 0.840 | 70 % | 21.0 | 3.0 % | 4.4 % | 5.7 % |

Largest step per stage: 0.5 points of error limit, 2.1 WPM. Linear is recommended: D-03 asks for "only a little at first", and a 10 WPM beginner first feels speed around stage 10.

### Pattern 2: Structured "what is missing", one source

Replace `Result<(), String>` with a value the UI formats. `readiness` returns all open keys, sorted by today's score (weakness, +5 when under-sampled), stable so ties keep `STAGES` order.

```rust
pub enum Missing { Hits(u32), Speed { have: f64, need: f64 }, NoSpeed }
pub struct Readiness { pub open: Vec<(char, Missing)> }   // ready == open.is_empty()

// uses the same push and the same passes() as the unlock decision
fn clean_hits_needed(mut g: Gate, r: &Rule, min: u64) -> u32 {
    let mut n = 0;
    while !error_passes(&g, r, min) && n < 1000 { g.push(false); n += 1; }
    n
}
```
Cost: `Gate` is `Copy`; worst case 252 (stages 1-5) to 285 (full rule) iterations per open key [VERIFIED: simulation]. Cheap enough for the current per-frame `readiness` call. It always terminates: with clean pushes `n_eff` tends to 100 and errors to 0.

Typical values: one miss among the first 23 positions needs 0 more hits up to mid-ramp and 8 under the full rule; a key with a 20 % history needs 89 (stages 1-5) to 123 (full).

Display:
- `Hits(n)`: "Noch etwa {n} saubere Anschläge auf „f“" (singular "1 sauberer Anschlag").
- `Speed`: "„f“ noch etwas schneller: {floor(have)} von {ceil(need)} WPM".
- others: "· danach noch {open.len()-1} Taste(n)".
- ready: "Bereit für die nächste Taste – Wort beenden" (today's text says "Zeile beenden" although unlock happens at word end).

Focus key in `with_ctx` = first open key that is not resting (stage > 1, as today).

**Stats page** (app.rs:1110-1116): write the text from `rule(self.stage)`: stages 1-5 "höchstens 8 % gemessene Fehler, Tempo zählt noch nicht"; 6-14 "wird mit jeder Stufe etwas strenger, jetzt mindestens {ceil} WPM"; 15+ today's text.

### Pattern 3: Relief

**Counter (design choices, judged).**
- Count a completed position of key `c` when `c` has its minimum samples and fails the rule (accuracy or speed). Count **every** failing key, not only the named one: the named blocker flips, and every failing key blocks. A key still under 23 positions cannot be "stuck".
- Pause (do not reset) while the key passes; resetting on each pass would let a key that flaps around the limit never reach 60.
- At 60: rest for 150 words, then delete the entry, so the next relief needs another 60 hits.
- Clear all entries on unlock and on a manual stage change.
- During the "Abwechslung" period, do not count.

**Persistence.** `settings` key `relief`, a JSON object such as `{"f":[34,0],"k":[60,120]}` (hits, rest words left), saved next to `flush()` at word end. Persist the remaining words too, or a restart ends the relief. A missing or unreadable value means empty. Do not use a `:`/`;` separated format: those are unlockable characters. The count cannot be rebuilt from `keystroke`, because the stage at each row is not stored.

**Everything relief must reach.**

| Path | Location | Action for a resting key `c` |
|------|----------|------------------------------|
| key weight | app.rs:200 `key_w` | set to the **mean weight of the non-resting keys** (not 0) |
| focus +1.5 | app.rs:204-208, textgen.rs:106 | never pick `c`; take next open key |
| pair weights | app.rs:201 `top_bigrams(40)` | drop pairs containing `c` |
| confusion drill | app.rs:202 `top_confusions(6)` | drop pairs containing `c` |
| context and word-edge targets | app.rs:209 `top_contexts` | drop entries with `c` as prev, key or next |
| delayed repetition | app.rs:429-430 | decide from errors **without** `c`; none left, no repeat |
| repair words | app.rs:432-435 | pass errors without `c`; set `prev = None` where prev is `c` |
| repeats already queued | stream.rs `delayed` | store the error chars with each entry; drop entries whose errors are all resting |
| text already generated | — | call `retarget()` when relief starts |
| Claude request | app.rs:495-502 | filter `focus_chars` and `focus_pairs` |
| "Übt gezielt" | app.rs:922-933 | filter out `c` |

Never remove `c` from `allowed`: the candidate cache is keyed on set size only (textgen.rs:250).

**Why mean, not 0** [VERIFIED: simulation with `TextGen`, share of the resting key relative to an all-neutral text, other keys weak]:

| Stage | weight 0 | median of others | mean of others | still weak (2.0) |
|-------|----------|------------------|----------------|------------------|
| 1 | 0.41 | 0.66 | 0.83 | 1.47 |
| 4 | 0.66 | 0.76 | 0.79 | 1.24 |
| 6 | 0.74 | 0.85 | 0.86 | 1.35 |
| 12 | 0.87 | 0.91 | 0.91 | 1.20 |

With all keys resting (D-12) all weights are 0, which is a uniform, undrilled text.

Relief does not open the gate. It lowers hits per minute on `c` (in stage 1 a focused `f` was 43 % of characters, neutral 11 %), so reaching readiness takes longer in time. That is the accepted trade in D-09.

### Pattern 4: Break watch

**Error signal:** first-try miss per completed non-space position (`!o.first_try` on the correct row). Not `accuracy_recent`: it covers 200 keystrokes and `new_session` does not clear it [VERIFIED: src/session.rs:101-108].

**Recommended detector** (start values, chosen from simulation):

| Parameter | Value |
|-----------|-------|
| recent window | last 200 positions of the block |
| baseline | all earlier positions of the block, at least 300 |
| absolute rise | at least 5 points |
| relative rise | at least 1.7 times |
| significance | rise >= 3 standard errors, `se = sqrt(b(1-b)(1/200 + 1/n_base))`, `b` floored at 0.02 |
| persistence | all conditions hold for 50 further positions |
| check | at word end |

**Measured** [VERIFIED: simulation, 4000 seeds, 1500-position sessions, rise planted as a step at position 700]. False alarms per session, constant true rate 2 / 4 / 6 / 10 / 15 %:

| Noise | False alarms | 3→6 % | 3→9 % | 5→10 % | 8→16 % |
|-------|--------------|-------|-------|--------|--------|
| independent errors | 0.1 / 0.8 / 2.2 / 1.2 / 0.5 % | 25 % | 90 % | 65 % | 84 % |
| moderate (±30 % per 100 positions, bursts 0.10) | 0.2 / 3.3 / 7.3 / 6.9 / 4.6 % | 37 % | 91 % | 72 % | 86 % |
| strong (±50 %, bursts 0.20) | 1.5 / 9.9 / 17 / 20 / 17 % | 49 % | 91 % | 77 % | 86 % |

Median delay after the rise: 205 to 330 positions.

Rejected (moderate noise): "last 100, 2x and +5 points" (FEATURES) 25 to 77 % false alarms; "100 to 200 positions, 1.5x and +4, z 2.5 to 3" (PITFALLS) 34 to 79 %. If more sensitivity is wanted: window 200, +4 points, 1.7x, z 3, 25 positions gives 4 to 14 % false alarms (moderate) and 80 % at 5→10 %.

The noise model is judged, not measured on real typing. The simulation does not model unlocks, new letters or gradual fatigue (a slow rise is partly absorbed into the baseline, so expect weaker detection). The detector needs 550 positions before it can fire (about 11 minutes at 10 WPM); the 20-minute suggestion is the backstop.

**Block, timer, cooldown.**
- A block starts with the first keystroke after a gap of 2 minutes or more (D-14). Reset window and timer then. This is independent of the 5-minute session split (app.rs:394-398).
- Skip positions of a newly unlocked key until it has `min_samples`, so new letters do not look like fatigue. Do not reset the block at unlock, or the detector rarely reaches 500 positions.
- Skip positions during "Abwechslung" and reset the window after a suggestion is closed.
- Time suggestion: 20 minutes since block start. One `quiet_until` for both reasons, set 15 minutes ahead on show and again on close (D-13).
- State is memory only; a restart counts as a break.
- A shown suggestion disappears on close, on the variety button, or after 2 minutes without typing (check at draw time; the app already repaints every 300 ms, app.rs:1235).

### Pattern 5: Banner slot

- Keep one slot in `practice` (40 px reserved, app.rs:982-990). Draw priority: unlock banner (12 s), then suggestion. The suggestion waits, it is not lost; start its cooldown when it is first drawn.
- Buttons: `ui.put(rect, egui::Button::new(..).sense(egui::Sense::CLICK))`. `Sense::click()` is focusable and a focused widget treats Space or Enter as a click [VERIFIED: egui-0.38.0 context.rs:1775-1781 and sense.rs:58-62, "Use [`Sense::CLICK`] if you don't want the widget to be focusable."]. Without this, a user who once tabbed onto the button would trigger it while typing. Typing itself comes from Raw Input and is not affected by the click.
- Stage 6 line (D-03): a second, smaller line in the same banner ("Ab jetzt zählt auch das Tempo, erst nur ein wenig."), rect height raised to at most 40 px. Persist a `speed_notice` flag so it shows once, also after the slider is moved down and the stage is unlocked again.

### Project structure

```
src/coach.rs     NEW  Relief, BreakWatch, neutralise(...) + tests (declare `mod coach;` in main.rs)
src/model.rs     rule(), wilson_upper_z, Missing, Readiness.open, clean_hits_needed
src/stream.rs    error chars on delayed entries, drop method
src/app.rs       wiring, status bar, banner, stats text
```

### Suggested slices (mode: mvp)
1. Accuracy-only stages and ramp, with the new status and stats text (GATE-01 to 05). Rule and display ship together, or the display lies in between.
2. Relief (EASE-01).
3. Break and change suggestion (EASE-02 to 04); the variety button reuses slice 2.

### Anti-patterns to avoid
- A second formula in the UI for "what is missing".
- Keying the stuck counter on the current blocker.
- Removing only the focus bonus.
- Decision logic inside `app.rs`.
- Changing `keystroke` or adding columns to existing tables.

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| Hits still needed | closed-form inverse of the Wilson bound | forward loop on a `Gate` copy | D-04; cannot drift from the rule |
| Ramp | a blend of two rules | `z` and speed share in one `rule()` | continuous, both ends exact |
| Persistence | new table or migration | `settings` + `serde_json` | no schema version exists |
| Randomness in tests | `rand` | `textgen::Rng` | project rule |

## Existing Users and Stored State

| Question | Answer |
|----------|--------|
| Stored stage | Unchanged. Same key, same meaning; `STAGES` is not touched |
| Forced relock | None possible: the rule is only used to increment the stage |
| Stage 15 and higher | Rule identical to today |
| Stage 1 to 14 | Rule is looser, so a long-blocked user may unlock at the first finished word. At most one unlock per word, and the next needs data for the new letter. A user who had lowered the stage by slider has that data and may get several unlocks in a row. Acceptable |
| Settings defaults | New keys `relief`, `speed_notice`; missing means empty / not shown. No relief on day one: counters start at 0 |
| Users already past stage 6 | Never see the speed line (the banner is only created on unlock) |
| Downgrade to the old build | Ignores the new keys |
| `keystroke` history | Untouched |

Runtime state outside the repo: stored data is the user's SQLite file (covered above); no live services, OS registrations, secret names or build artifacts are involved.

## Common Pitfalls

### Pitfall 1: Rounded speeds contradict the gate
`{:.0}` on both numbers can print "10 von 10 WPM" while still blocked (today's message does this). Use floor for current, ceil for required. Test with have 10.4, need 10.5.

### Pitfall 2: "Ready" mid-word, not yet unlocked
`try_unlock` runs only at word end, and a mistake in the rest of the word can make a key open again. That is correct behaviour; the wording must say "Wort beenden". Test: apply exactly N clean positions, `ready` is true; N-1, false.

### Pitfall 3: Sample minimum looks like 20 but is 23
The hits number includes it automatically. Tests that feed exactly 20 positions will fail.

### Pitfall 4: The old 12 % guard does not hold in stages 1 to 5
With the measured rate, a key at a true 12 % passes at about 3.5 % of positions and a single key first passes after a median 57 positions [VERIFIED: simulation]. That follows from GATE-01. Move the BUG-01/02 tests (`unlock_gate_holds_at_12_percent`, `u_at_12_percent_blocks`) to stage 15 and add separate lenient-stage tests; do not weaken their assertions.

### Pitfall 5: Status bar overflow
Window minimum is 1024 px (main.rs). The left side already holds up to seven items and the new right side is longer, plus the resting note. Drop the "Nächste Taste (x) nach:" prefix, keep the resting note short, and check at 1024 px with a long case (speed message + two other keys + resting note).

### Pitfall 6: Relief without visible effect
Easy to miss one path (table above). Test share of `c` with and without relief through the generator, and that no repeat or repair is queued for `c`.

### Pitfall 7: Pause detection order
`Typing::feed` overwrites `last_activity`. Compute the gap before `feed`, as app.rs:394-398 does.

## Code Examples

```rust
// Source: derived from src/model.rs:154-163; z becomes a parameter
pub fn wilson_upper_z(e: f64, n: f64, z: f64) -> f64 {
    if n <= 0.0 { return 1.0; }
    let p = (e / n).clamp(0.0, 1.0);
    let z2 = z * z;
    let centre = p + z2 / (2.0 * n);
    let spread = z * (p * (1.0 - p) / n + z2 / (4.0 * n * n)).sqrt();
    ((centre + spread) / (1.0 + z2 / n)).min(1.0)
}
```

```rust
// Seeded detector test in the style of model.rs iid_positions
fn false_alarms(p: f64, seeds: u64) -> usize {
    (1..=seeds).filter(|&s| {
        let mut rng = crate::textgen::Rng::new(s.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut w = BreakWatch::default();
        (0..1500).any(|_| w.push_position(rng.f() < p))
    }).count()
}
```

## State of the Art

| Old approach | New approach | Impact |
|--------------|--------------|--------|
| One fixed gate, `z = 0.84`, 70 % speed | Stage-dependent `z` and speed share | Early stages easier, end unchanged |
| Message "Fehler bis x % (…max. 8 %)" | Count of clean hits | No percentage to misread |

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | Linear ramp steps feel "small" to users | Pattern 1 | Retune two constants |
| A2 | "While blocking" means any failing key with enough samples | Pattern 3 | Relief earlier or later than the user meant; with the other reading (named key only) it fires much later |
| A3 | Mean weight of the others is an acceptable "normal frequency" (0.79 to 0.91 of neutral) | Pattern 3 | Key still slightly under-practised |
| A4 | The noise levels resemble real typing | Pattern 4 | False alarms or misses differ from the table |
| A5 | Clicking a `Sense::CLICK` button in the banner has no other side effect on typing | Pattern 5 | Check manually |

## Open Questions (RESOLVED)

1. **RESOLVED: 10 % instead of 8 % in stages 1 to 5 (user decision, see addendum; the numbers below are for the old 8 %).** **Is 8 % measured lenient enough?** It is locked and satisfies success criterion 1 as written, but all keys must pass at once. Simulated (uniform keys, independent errors, median positions until unlock):

   | True error rate on every key | 3 % | 5 % | 6 % | 8 % |
   |---|---|---|---|---|
   | Stage 1 (8 keys), lenient | 270 | 460 | 715 | 9 830 |
   | Stage 5 (12 keys), lenient | 435 | 955 | 1 840 | over 30 000 |
   | 20 keys, mid-ramp (`k = 5`) | 1 485 | 6 705 | over 30 000 | over 30 000 |
   | 20 keys, full rule | 2 810 | over 30 000 | over 30 000 | over 30 000 |

   Real practice drills the blocker more, so these are rough. The full rule's difficulty is today's behaviour. Recommendation: build as decided, tell the user these numbers in the plan summary, and do not change thresholds without asking.
2. **RESOLVED: the ignored replay test is included (D-15).** **Real error variation.** Not measured: that would mean reading the user's typing history, which was not requested. An optional ignored test on a DB copy (`TIPPEN_EVAL_DB`, numbers only) could replay the detector and count alarms before the values are fixed. Recommend offering it to the user.
3. **RESOLVED: out of scope for this phase, behaviour unchanged.** **Capitals** are not gated (see Current Code Facts). Out of scope here.

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| rustc | build | yes | 1.100.1 | — |
| cargo | build, tests | yes | 1.100.1 | — |

Baseline in a scratch copy of the current tree: `cargo test --release` 111 passed, 7 ignored (the real-DB test was filtered out).

Manual UI check: `TIPPEN_DB=<scratch file> cargo run`. A copy of an old database is the GATE-04 check.

## Security Domain

Offline, single user, no new input from outside.

| ASVS Category | Applies | Standard Control |
|---------------|---------|------------------|
| V2 Authentication | no | — |
| V3 Session Management | no | — |
| V4 Access Control | no | — |
| V5 Input Validation | yes, minor | Parse `relief` defensively (bad JSON or values give empty state); parameterised SQL via `Store::set` |
| V6 Cryptography | no | — |

| Threat | STRIDE | Mitigation |
|--------|--------|------------|
| Key identities leaking through new state | Information disclosure | `relief` stays in the local DB; never print or log it; nothing new is sent to Claude |

## Sources

### Primary (HIGH)
- Source read this session: `src/model.rs`, `src/app.rs`, `src/textgen.rs`, `src/storage.rs`, `src/session.rs`, `src/stream.rs` (lines 1-240), `src/model/v2.rs` (parts), `src/model/position.rs`, `src/main.rs`, `Cargo.toml`
- egui 0.38.0 registry source: `context.rs`, `sense.rs`, `widgets/button.rs` (`Button::sense` exists)
- Throwaway simulations with the crate's own `Rng`, `TextGen` and `allowed_chars` in a scratch copy (`sim_research.rs` in the session scratchpad; not kept). Gate and detector arithmetic in them is a re-implementation of the formulas, checked against the table's end points

### Secondary
- `.planning/research/PITFALLS.md`, `ARCHITECTURE.md`, `SUMMARY.md`; `.planning/codebase/TESTING.md`

No web or library-documentation lookups were needed.

## Metadata

**Confidence breakdown:**
- Standard stack: HIGH (no change)
- Architecture: MEDIUM (design from read code, not built)
- Gate arithmetic: HIGH (computed)
- Break and relief thresholds: LOW to MEDIUM (simulated only)

**Research date:** 2026-12-23
**Valid until:** until `src/model.rs` or `src/app.rs` change
