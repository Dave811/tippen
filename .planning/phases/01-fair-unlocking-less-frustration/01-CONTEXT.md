# Phase 1: Fair Unlocking, Less Frustration - Context

**Gathered:** 2026-12-23
**Status:** Ready for planning

<domain>
## Phase Boundary

Fairer unlocking and less frustration for every user, fully offline: stages 1 to 5 unlock on accuracy alone, the full rule returns in small steps, the display says exactly what is missing, a stuck key gets a rest from extra drilling, and a break or change is suggested without interrupting typing. Covers GATE-01 to GATE-05 and EASE-01 to EASE-04.

Not in this phase: the guided practice phase for new letters and the small groups in stage 1 (Phase 2), anything that uses Claude (Phases 3 and 4).

</domain>

<decisions>
## Implementation Decisions

Numbers marked "start value" are judgment, not evidence, and may be tuned after simulation.

### Ramp from stage 6
- **D-01:** Today's full rule (70 % of target WPM, strict error limit) applies again from stage 15. The ramp runs from stage 6 to stage 15 in ten small steps. Stages 1 to 5 use at most 10 % measured errors and ignore speed (GATE-01; raised from 8 % by the user on 2026-12-23 after the research simulation). The ramp therefore also brings the limit itself from 10 % back to today's 8 %, in the same ten steps.
- **D-02:** Speed and error limit tighten together, a little of both at each stage, for all unlocked keys.
- **D-03:** When stage 6 unlocks, the existing "Neu freigeschaltet" banner adds one line, once: from now on speed counts too, only a little at first. No announcement at the later ramp stages.

### Display of what is still missing
- **D-04:** For the blocking key the status bar shows the clean hits still needed, e.g. "Noch etwa 6 saubere Anschläge auf f". The number comes from running the real unlock rule forward, never from a second formula. It may go up after a mistake.
- **D-05:** It names the worst key plus how many other keys are still open, e.g. "· danach noch 2 Tasten". No full list in the status bar.
- **D-06:** If the key is accurate enough but too slow, it shows current and required speed instead, e.g. "f noch etwas schneller: 9 von 11 WPM". Only one demand per key at a time: accuracy first, then speed.

### Relief for a stuck key
- **D-07:** A key counts as stuck after about 60 hits on it while it is blocking (start value). Count hits on that key, not wall-clock time or active minutes. A restart must not reset the count. "Blocking" means every key that has its minimum samples and fails the current rule, not only the key named in the status bar (decided 2026-12-23).
- **D-08:** Relief lasts about 150 typed words (start value). After that the key may be drilled extra again.
- **D-09:** During relief all extra practice for that key stops: raised weight, delayed repetition of mistyped words, and extra words with the same letter pair. Mistakes on other keys are repeated as usual. That includes a word mistyped on both the resting key and another key: it is repeated for the other key. While any key rests, no cached Claude sentences are injected at all, because they do not record which key they drill; they stay stored for later (both decided 2026-12-23). The key still appears at its normal frequency and can become ready meanwhile.
- **D-10:** The status bar says quietly that the key is resting from extra practice, e.g. "f macht gerade Pause vom Extra-Üben". No banner. The hits still needed stay visible.

### Break and change suggestion
- **D-11:** The suggestion is a calm line above the text, in the place of today's banner, with a small close button. It stays until it is closed or a break is taken. Typing goes on and the layout does not move.
- **D-12:** On a clear rise in errors it offers a break or a change. The change is a button ("Lieber etwas Abwechslung") that switches to text without any extra drilling for about 150 words: the relief mechanism of D-09, applied to all keys.
- **D-13:** At most one suggestion every 15 minutes, both reasons counted together. Closing one also gives at least 15 minutes of quiet.
- **D-14:** The time-based suggestion comes after 20 minutes of continuous practice (start value). Two minutes without typing count as a pause and restart the count.
- **D-15:** The plan includes an optional, `#[ignore]`d test that replays the error-rise detector on a copy of the real database (`TIPPEN_EVAL_DB`, opened read-only) and prints counts only, never keys or text. The user runs it (decided 2026-12-23).

### Claude's Discretion
- Exact step values of the ramp, as long as no stage jumps to the full rule (D-01, D-02)
- The threshold for "errors rise clearly" and how it is measured. Check it with seeded simulated typists, including the false-alarm rate, before fixing it
- Which message wins when the unlock banner and a suggestion fall together
- Final German wording and colours; the examples above show tone and content
- How the unlock explanation on the statistics page is rewritten. It must match the new rule

</decisions>

<canonical_refs>
## Canonical References

**Downstream agents MUST read these before planning or implementing.**

### Requirements and scope
- `.planning/REQUIREMENTS.md` — GATE-01 to GATE-05, EASE-01 to EASE-04
- `.planning/ROADMAP.md` — Phase 1 goal and success criteria
- `.planning/PROJECT.md` — core value, constraints, key decisions
- `AGENTS.md` — policy and conventions (append-only `keystroke` table, offline core, seeded RNG)
- `docs/anforderungen-anfaenger-und-themen.md` — original wishes, tester feedback, code findings (German)

### Research
- `.planning/research/PITFALLS.md` — Pitfalls 1 (speed cliff), 2 (relief that never fires), 3 (display contradicts the gate), 5 (false break alarms)
- `.planning/research/ARCHITECTURE.md` — proposed `src/coach.rs` module and integration
- `.planning/research/SUMMARY.md` — overview and contradictions. Its open decisions 1 and 2 are settled by the requirements and D-01/D-02

### Codebase
- `.planning/codebase/ARCHITECTURE.md` — keystroke and text generation paths
- `.planning/codebase/CONVENTIONS.md` — code style, German UI strings
- `.planning/codebase/TESTING.md` — test patterns

</canonical_refs>

<code_context>
## Existing Code Insights

Read from source, not run.

### Reusable Assets
- `src/model.rs`: `Gate` (decayed first-try counts, `err_rate`, `upper`), `wilson_upper`, `char_ready`, `readiness`. The gate already holds the measured rate that stages 1 to 5 need. `min_samples` is 20 for letters, 8 for other characters.
- `src/app.rs` `banner` and `practice`: 40 px above the text are always reserved, so a line there does not move the layout. The banner is painted only, has no button and disappears after 12 s.
- `src/session.rs` `Typing`: `last_activity` and `active_ms` for pause and practice time.
- `src/model.rs` tests: seeded simulations of the gate that can be extended to ramp, relief and break detection.

### Established Patterns
- `char_ready` and `readiness` do not know a stage-dependent rule yet; `char_ready` gets only the target WPM. The gate, the status bar, the statistics page and the generator focus all use `readiness`, so they stay consistent if the rule changes there.
- The model is rebuilt from the `keystroke` table at startup. The stage is a stored setting. No change to `keystroke`.
- `app.rs` has no tests, so new logic belongs in a pure, tested module.
- `accuracy_recent` covers the last 200 keystrokes and is not cleared by a new session, so it does not suit break detection.

### Integration Points
- `src/app.rs` `with_ctx`: focus key (from stage 2 on), `key_w`, letter pairs, confusions and context targets are set here. Relief must reach all of them for the resting key.
- `src/app.rs` `handle_event`, `word_done` branch: delayed repetition (`schedule_repeat`), `repair_words`, `try_unlock`. Relief also applies here, and suggestions can be checked here at a word end.
- `src/app.rs` `announce_stage`: extra line at stage 6.
- `src/app.rs` `status_bar`: new display. The amber "Übt gezielt" list there must not name a resting key.
- `src/app.rs` `stats`: the "Freischaltung" text states the old fixed rule.

</code_context>

<specifics>
## Specific Ideas

- Tone: calm and short, an offer rather than a verdict. The user picked the quiet option wherever there was one between silence and a banner.
- Never more than one demand on the user at a time (D-06).

</specifics>

<deferred>
## Deferred Ideas

None — discussion stayed within phase scope

</deferred>

---

*Phase: 1-Fair Unlocking, Less Frustration*
*Context gathered: 2026-12-23*
