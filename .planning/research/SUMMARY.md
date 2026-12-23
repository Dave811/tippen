# Project Research Summary

**Project:** Tippen
**Domain:** Adaptive German QWERTZ touch-typing trainer (Rust, egui/eframe 0.38, Windows). Adds a beginner path and Claude-written topic texts to an existing, working app.
**Researched:** 2026-12-23
**Confidence:** MEDIUM overall. HIGH for code facts and API facts, LOW for learner outcomes and for text quality under small letter sets.

## Executive Summary

Tippen already works offline: a local weakness model unlocks keys stage by stage and builds practice text from the unlocked characters. This milestone adds two things. The first is a gentler beginner path (accuracy-only unlocks in stages 1 to 5, a targeted practice phase per new letter, relief for a blocking key, an honest display of what is really needed, and an error-based break suggestion). All of it runs offline and can be tested. The second is a Claude layer: clicked topics, follow-up answers, a text kind, and texts that grow with the unlocked letters (words first, then sentences, later whole texts).

The recommended approach adds no crate. `ureq` 3.6, `serde_json`, `rusqlite` and egui 0.38 cover the new Claude request shapes, which use structured outputs and a new SQLite table. The new logic goes into two pure modules, `coach.rs` and `topics.rs`, because `app.rs` has no tests. Every returned item is validated locally against the unlocked charset. Topic text is injected as one unit in the existing stream, so it stays whole. Phase state is derived from the replayed keystroke log plus one persisted latch, so the append-only `keystroke` table is untouched.

The main risks are these. Claude output under a small letter set is the largest technical unknown, and it is unmeasured. The speed rule returning at stage 6 can create a cliff for slow but accurate users. Relief and break logic can look random or fire falsely. Cost and privacy gaps exist today: no price entry for `claude-opus-5-6` or `claude-sonnet-5-6`, billed refusals are not recorded, and the consent text does not cover interests. Mitigation: build the offline measures first, do the cheap privacy and budget fixes before any interest is sent, and run a capped measurement spike before any stage threshold for topic text is fixed.

## Key Findings

### Recommended Stack

No new dependency. The current stack is kept and the work is in request design and local logic (STACK.md, HIGH for API facts).

**Core technologies (all existing):**
- Messages API `POST /v1/messages`, `anthropic-version: 2026-10-21`: all three new request types. No Files, Batches, tools or threads.
- Structured outputs (`output_config.format`, GA): parseable JSON without tool use. Forced `tool_choice` returns 400 on current models.
- `output_config.effort` set explicitly (default `low`, `medium` for tight letter sets). Thinking cannot be turned off on the newest models, so effort is the only cost control.
- `ureq` 3.6 with native-tls, blocking, on worker threads. Per-request timeout via `RequestBuilder::config()`. Keep native-tls, not rustls.
- `rusqlite` for new tables next to `claude_sentence`. A started text must survive a restart.
- egui/eframe 0.38: clickable topics, answers and text kind. No `TextEdit` is needed.

**Critical version and schema facts:**
- `minItems` is the only count limit enforced. `maxItems` and `maxLength` are ignored, so counts and lengths are checked in code.
- Interests and text kind go into the message, never into the schema (schemas are cached up to 24 h).
- `temperature`, `top_p` and `top_k` return 400. Variety comes from prompting, with previously shown titles sent along.
- Accept output only on `stop_reason == "end_turn"`. Read the last `text` block. Record usage before validating content, on every HTTP 200.
- `pattern` on string items may enforce the charset at source. Untested for this use; adopt only if a human read confirms real words.
- Prompt caching: do not use. Prompts are short and the app's own SQLite cache saves more.
- Model IDs stay a free-text user setting, with no date suffix. Capabilities differ per model: send `effort` only where supported, and gate `fallbacks` by model. Price, effort and fallback support belong in one per-model table.

**Models:** Default move from `claude-opus-5-5` to `claude-opus-5-6` (same price) only after the spike. Cheaper options (`claude-sonnet-5-6`, `claude-haiku-5-5`) are the user's choice, judged on the spike. Estimated cost: about $3 a month on Opus at about 100 texts, which exceeds the current $2 default budget (estimates, LOW).

### Expected Features

Only features not already built. Existing ones (on-screen keyboard, statistics, weak-key drills, repeated words) are assumed (FEATURES.md, MEDIUM for competitor behaviour, LOW for numbers).

**Must have (table stakes, this milestone):**
- Targeted phase for each new letter, with an accuracy exit and a cap, so nobody is stuck on one key.
- Accuracy-only unlock in stages 1 to 5, with honest display (a count of clean hits still needed, not "max. 8 %").
- Blocker relief: the blocking key gets normal weight for a while, alternating with raised weight. It reduces frustration but does not open the gate.
- Privacy rule update and disclosure before interests are first sent; no-key notice that keeps practice unchanged; silent fallback to local text.
- Visible end of a text and no stall between texts (prefetch the next text).

**Should have (differentiators):**
- Clicked topic onboarding: 6 to 10 topics, multi-select, at most 2 follow-up questions, changeable later, skippable.
- Choice of text kind (informative, story, funny, everyday and dialogues).
- Texts that grow with the unlocked letters (tiers below).
- Weak letters woven into texts, with drills between texts as the guarantee.
- Error-based break or change suggestion, non-modal and dismissible.
- One-time notice that AI texts can contain errors.

**Text tiers (stage numbers are guesses; see Gaps):**
- Tier 0, stages 1 to 4: no topic text; new-letter phases and today's practice.
- Tier 1: topic words and word pairs, filtered locally.
- Tier 2: short lower-case sentences, over-generated and validated.
- Tier 3 and 4: connected short texts, then normal German with capitals and `.,`. Shift arrives at stage 24, `.` and `,` at 25.
- `ü ä ß` arrive at stages 18 to 20, which further limits sentences.

**Defer (v1.x or later):**
- Tiers 3 and 4 (whole texts) until tier 2 pass rates are known.
- Tuning of thresholds once testers reach stage 6 and beyond.
- Rotation of topics, if testers report repetition.
- A separate gentler first-start path for stage 1, if stage 1 is still where people quit.

**Anti-features (do not build):** drilling one key until perfect; lesson failure, stars or pass/fail screens; WPM targets or red speed warnings in stages 1 to 5; forced breaks or locked screens; blocking modal pop-ups while typing; drills inside a running topic text; free-text topics or chat; topics without an API key; a permanent AI label or discard button; sending typed text or per-key history.

### Architecture Approach

Add two pure modules and keep the rest in place (ARCHITECTURE.md, HIGH for what the code does, MEDIUM for the design).

**Major components:**
1. `src/coach.rs` (new): phase state (`Intro`, `Drill`, `Text`), blocker relief counters, break window. No egui, no SQL, no network. Decides once per word, not per token.
2. `src/topics.rs` (new): profile (interests, text kind), level as a pure function of the stage, text validation (`adapt_text`), `TextLedger`. No network.
3. `src/model.rs`: gate rule gets "speed counts after stage 5" and a function for the honest limit. The gate itself stays as it is.
4. `src/textgen.rs`: drill token source for a focus set. `inject()` for whole texts.
5. `src/stream.rs`: one sentence id per whole text, so the text stays contiguous. Text-level lock matching today's sentence lock.
6. `src/claude.rs`: request and reply become enums (`Sentences`, `Suggest`, `FollowUp`, `Text`). One body and schema per job. A second worker for interactive setup, so a background refill cannot block a click.
7. `src/storage.rs`: new `topic_text` table and settings keys. No change to `keystroke`, and no new columns on existing tables (there is no schema version).
8. `src/app.rs` (1311 lines, untested): wiring, views (`Themen` added), and a single call in `gen_token`.

**Patterns to follow:** one unit id per text; derived state plus a latch (persist only `intro_done_stage`, derive the rest from the replayed model); pure decision module with thin wiring.

**Anti-patterns:** a second stream for texts; turning off `retarget` during a text; storing phases as priority tokens; adding columns to existing tables; moving `Gate` when legacy code is removed.

**Existing mechanisms that conflict with long texts:**
- `ClaudeLedger` counts every further word of a text toward `CLAUDE_EVERY`, so the next text would follow with no drill. Must change.
- `ClaudeLedger` consumes a sentence on its first word. Texts must be marked done on the last word.
- `regenerate_upcoming` cuts a running text on a manual stage change. Acceptable; abort and re-adapt.
- Repeats that fall due during a text pile up and come out after it. Acceptable as "drills between texts", with a cap.

### Critical Pitfalls

Top items (PITFALLS.md; code facts HIGH, API facts MEDIUM, learner reactions LOW):

1. **Speed cliff at stage 6.** Dropping the speed rule for stages 1 to 5 leaves the strict error bound in place, and the speed rule returns for all unlocked keys at stage 6. Decide and test the boundary. Avoid by applying speed to keys introduced after stage 5, or by showing the change to users.
2. **Relief that never fires or never unblocks.** The timer keys on the current blocker, which flips. Relief must remove all amplifiers for that key (focus, key weight, contexts, confusions, repairs, repeats), not only the focus bonus. Track blocked time in the key's own completed positions or in active time, never wall clock. Persist it so a restart does not reset it. Add a minimum gap so relief does not flip within one session.
3. **Honest display that contradicts the gate.** Show one quantity for the blocking key, computed by running the real gate forward ("about N more clean hits"). Test: N clean positions open the gate, N-1 do not. Label any percentage as first-try misses of that key.
4. **Phase and gate disagree; phase lost on restart.** Make the phase a derived state with one latch. Define "good enough" on the gate's data, with a minimum number of positions. Corpus has no words for `y` and `q`, and nearly none for `x`, so letter phases are mostly letter sequences. Keep them short.
5. **False break alarms.** Use a separate detector on first-try outcomes, not `accuracy_recent`, which is not cleared by a new session. Compare with the session's own baseline. Suppress during a new-letter phase. Test with a seeded constant-error typist, measuring the false-alarm rate.
6. **The sentence filter destroys topic texts.** `adapt_sentence` rejects anything under 10 letters, which removes all word groups and short sentences. Stripping failing sentences from a story leaves holes. Topic texts need their own validator per step. Reject, do not strip, anything that changes a word (for example "E-Mail" becomes "EMail").
7. **Retry loop and unrecorded usage.** Refusals, `max_tokens` and unreadable JSON return an error before usage is read, so billed tokens are lost. Requests repeat at full speed after a partial yield. Fix the unknown-price bypass in the same change.
8. **Wrong German or wrong facts.** Transliteration ("ueber", "strasse") passes the charset check. Ask for stable general knowledge only; no figures, dates, named people or health claims. Human review of samples per stage and kind.
9. **Interrupted or lost text.** Repairs, due repeats and new-letter phases must not land inside a running text. Persist text id and position. Mark done on the last word.
10. **Privacy wording mismatch.** The rule is stated in four places: `AGENTS.md`, `src/claude.rs` header, the settings text and the request code. Update all four before the first request that carries interests. Gate on a stored consent version at the point the request is built. Do not write "nothing is stored"; retention is up to 30 days.
11. **Silent failure in setup.** No key, rejected key, offline, refused and budget reached each need one visible message. The `ant` subprocess has no timeout. Never make onboarding a blocking first-run screen.

## Implications for Roadmap

Research supports three phases (coarse granularity). ARCHITECTURE's build order merges the offline phases; topic setup and texts are split because the text validator and the spike need separate verification.

### Phase 1: Gentle offline beginner path
**Rationale:** Serves every user, with or without a key. No schema change, no network, fully testable in `coach.rs`. The new-letter phase reuses the same gate counts, so it belongs here too.
**Delivers:**
- Accuracy-only unlock in stages 1 to 5, with the speed boundary decided (see Open Decisions).
- Honest display: N clean hits still needed, computed by the gate, tested by forward simulation.
- Blocker relief with one weight function across all amplifiers.
- Session-only break suggestion, offered at a word end, lowest banner priority.
- New-letter phase: derived progress, one persisted latch, cap in occurrences or active time, replaces the pushed intro tokens. Stage 1 handled separately.
**Addresses:** accuracy-first stages, honest display, blocker relief, break suggestion, new-letter phase.
**Avoids:** pitfalls 1 to 5; existing-user risks (stage numbers unchanged, no surprise phase for known keys, missing settings mean "already done").
**Research flag:** needs decisions before planning (speed rule, exit minimum, break thresholds). Simulation harness with seeded typists is needed before tuning. Standard patterns otherwise.

### Phase 2: Claude setup, budget fixes and measurement spike
**Rationale:** Interests must not leave the PC before the privacy rule, consent and budget are fixed. The spike results set the stage thresholds for Phase 3, so they come first.
**Delivers:**
- `AGENTS.md`, `src/claude.rs` header and settings text extended before the first interest request; consent gate with stored version; request-body test that only allowed fields appear.
- Price table gets `claude-opus-5-6` and `claude-sonnet-5-6`; an unknown model counts against the budget at a high assumed price or blocks.
- Usage recorded on every HTTP 200 before validation; `refusal`, `max_tokens` and `schema_enforcement_failed` handled; `usage.iterations` summed when fallback is used.
- `ant` subprocess timeout; second worker for interactive calls (45 s), background at 120 s; stale replies ignored by request ID.
- Request enums with one schema each, `effort` and `fallbacks` gated per model.
- Topic setup view: click topics, 1 to 2 follow-ups, text kind, notice, no-key notice; profile settings.
- New `topic_text` table; old `claude_sentence` rows treated as untagged.
- Spike (capped budget): valid-item share, real-word quality, tokens, cost and latency per stage (5, 8, 11, 13, 16) and text kind, with and without `pattern`, on two or three models.
**Addresses:** topic setup, disclosure, no-key notice, budget and timeout fixes.
**Avoids:** pitfalls 7, 10, 11, 13.
**Research flag:** yes. Re-check API docs, model IDs and prices at planning time. The spike is the gate for Phase 3.

### Phase 3: Topic texts
**Rationale:** Depends on the Phase 2 profile, jobs and spike thresholds, and on Phase 1's phase logic, so new letters can hand over to texts.
**Delivers:**
- Topic-text validator (no 10-letter floor; per-step rules; whole-text rejection for stories, item dropping only for word groups).
- Levels as a pure function of stage, with boundaries from the spike.
- One stream unit per text; text-level lock in `stream.rs` with tests for mistake, retarget, unlock and due repeat during a text.
- `TextLedger`: counts only words outside the active text; done on the last word.
- Drill block between texts, capped; prefetch one text ahead; cached texts re-validated at display time.
- Weak letters placed in texts on a best-effort basis; the drill between texts is the guarantee.
- One-time AI-error notice; no discard button.
- Tiers 1 and 2 first. Tiers 3 and 4 (whole texts) only if spike pass rates support them.
**Addresses:** texts that grow, text kinds, weak letters in texts, visible end of text.
**Avoids:** pitfalls 6, 8, 9, 12.
**Research flag:** yes. Yield per stage, German quality (human review of samples), and the `pattern` decision are unknown until measured. Likely needs `/gsd-plan-phase --research-phase` treatment.

### Phase Ordering Rationale
- Phase 1 is offline and serves the core value (beginners keep going) for everyone. It also fixes the gate and display that texts will depend on.
- Phase 2 must come before any interest is sent, and must fix the budget gap first, because the spike spends money.
- Phase 3 is the most uncertain part and comes last, so it can use the spike's numbers instead of guesses.
- The break suggestion and the new-letter phase both steer focus. One focus arbiter (phase, then relief, then blocker, then weaknesses) is needed in Phase 1.

### Research Flags
Phases likely needing deeper research during planning:
- **Phase 1:** decide the speed boundary and the phase exit minimum; build a seeded simulation for break false-alarm rate and relief effect.
- **Phase 2:** re-check the API (structured outputs, effort, fallback, prices, retention) at planning time; run the measurement spike.
- **Phase 3:** yield and quality per stage and kind; `pattern` behaviour with German letters; whether whole texts are worth building.

Phases with standard patterns (skip research-phase):
- Gate and display arithmetic in Phase 1 (reuses `wilson_upper` and the gate's own counts).
- Storage additions in Phase 2 (new table, no migration, same style as `claude_sentence`).

## Contradictions Between Reports

Listed openly, not smoothed over.

| Topic | Source A | Source B | Status |
|-------|----------|----------|--------|
| Break threshold | FEATURES: last 100 keystrokes, at least 2x session baseline and at least +5 points; at most one per 15 min | PITFALLS: 150 to 200 positions per window, at least +4 points and 1.5x, sustained over two windows; at most one per session | Open. Choose in Phase 1 planning, measure with a seeded simulation |
| New-letter phase minimum | FEATURES: at least 30 occurrences, at most 3 errors (90 %), cap 100 occurrences or 5 min | PITFALLS: at least 15 to 20 positions, and the phase must agree with the gate's data; FEATURES itself says the phase exit is looser than the gate (about 94 to 97 %) | Open. Exit on accuracy with a cap is agreed in principle; the minimum is not |
| Speed rule at stage 6 | FEATURES: drop WPM only in stages 1 to 5 | ARCHITECTURE: apply speed to keys introduced after stage 5, or use a softer ramp; PITFALLS: decide explicitly, otherwise a cliff | Open decision |
| Loosening the error bound | FEATURES: loosen for stages 1 to 5 to about 8 % | STACK, ARCHITECTURE, PITFALLS: keep the gate; PROJECT.md is silent | Open decision |
| Stage numbers for texts | STACK: words from about 7, lower-case sentences from about 13 | FEATURES: tier 1 from about 6, tier 2 about 11, tier 3 15 to 18; PITFALLS: informative texts about 14 or later | Unmeasured; set from the Phase 2 spike |
| Keeping partial texts | STACK: persist a text if at least 80 % of sentences survive | PITFALLS and ARCHITECTURE: a story is rejected whole; a dropped sentence breaks it | Conflict. Recommended: whole-text rejection for stories, item dropping only for word groups. Decide in Phase 3 |
| Prefetch depth | STACK: one text ahead | FEATURES and ARCHITECTURE: one or two | Minor. Start with one |
| Shift stage | ARCHITECTURE: capitals stored under `A`, so Shift is not gated today | PITFALLS: Shift gets no introduction today | Consistent facts, different fixes. Phase 1 must aggregate over upper-case entries |

## Open Decisions

These stay open for requirements and planning. The reports do not settle them.

1. **Loosen the error threshold in stages 1 to 5?** Keep the gate (relief, phase and display then carry the load), or check about 8 % for stages 1 to 5. Changes gate semantics.
2. **How the speed rule applies from stage 6 on.** All keys at once, or only keys introduced after stage 5, or a softer ramp.
3. **How stage 1 works** (eight keys at once). No new-letter phase fits; without a key the text stays thin (accepted in PROJECT.md). Options: adapted phase over the eight keys, or no phase.
4. **Timeout with the letter still blocking.** When a new-letter phase hits its cap but the letter still blocks the next unlock: PITFALLS suggests the letter stays at raised weight in texts and still counts for the gate, and relief applies after a number of positions. Not decided.

## Confidence Assessment

| Area | Confidence | Notes |
|------|------------|-------|
| Stack | HIGH for API facts and "no new crate"; LOW for model output under small letter sets | API facts from official docs fetched 2026-12-23; prices and effort defaults need re-check at planning; writing quality unmeasured; no live call made |
| Features | MEDIUM for competitor behaviour; LOW for numbers | Competitor behaviour from source and manuals; no study on beginner thresholds, phase length or break triggers; numbers are judgment |
| Architecture | HIGH for what the code does; MEDIUM for the proposed design | Read from source, not run; thresholds and level boundaries are assumptions |
| Pitfalls | HIGH for code-derived pitfalls; MEDIUM for API behaviour; LOW for learner reactions | Code facts with file references; thresholds tagged as reasoning are starting values; no test run |

**Overall confidence:** MEDIUM

### Gaps to Address

- **Yield per stage, kind and model** (accepted rate, quality, cost, latency; with and without `pattern`): unmeasured. Handle with the Phase 2 spike under an agreed budget cap before Phase 3 planning.
- **Stage thresholds for each text tier:** guesses that conflict between reports. Set from spike data; do not fix in requirements before then.
- **Factual quality of informative texts** at low effort on cheaper models: unknown. Handle with human review of samples and the one-time notice; start informative texts later.
- **Phase, relief and break thresholds:** no validated numbers exist. Handle with seeded simulations (false-alarm rate, relief effect, phase length at 10 WPM) before tuning, and tune with testers.
- **Keystroke tagging by text kind:** the log cannot say which kind of text a key came from. Do not filter keystrokes now; measure on a copy of the database first.
- **Model default and budget:** `claude-opus-5-6` default and the $2 budget interact with the cost estimates. Decide after the spike.
- **Research did not run the app or call the API.** Code facts are from reading source and need confirmation by tests when built.

## Sources

**Primary (HIGH):**
- Anthropic docs, fetched 2026-12-23: structured outputs and schema rules, effort, prompt caching, refusals and server-side fallback, pricing, versioning, errors, API and data retention (`platform.claude.com/docs/en/...`). Cited in STACK.md and PITFALLS.md.
- Project code, read directly: `src/model.rs`, `src/textgen.rs`, `src/stream.rs`, `src/session.rs`, `src/claude.rs`, `src/app.rs`, `src/storage.rs`, `src/corpus.rs`, `Cargo.toml`; `ureq` 3.6.0 source.
- `.planning/PROJECT.md`, `AGENTS.md`, `.planning/codebase/CONCERNS.md`, `docs/anforderungen-anfaenger-und-themen.md`.

**Secondary (MEDIUM):**
- keybr source (`packages/keybr-lesson/lib/guided.ts`) for unlock behaviour.
- TIPP10 manual and TypingClub handbook for lesson structure and accuracy-first.
- Yechiam et al. 2003 (speed vs accuracy in beginners, n=22); Baddeley and Longman 1978 (session length); Dhakal et al. 2018 (uncorrected errors in skilled typists, not used for thresholds).

**Tertiary (LOW, needs validation):**
- Lipogram generation studies (English, other models): degradation with banned letters.
- Forum posts on keybr users stuck on one letter (anecdotal).
- Search summaries on keystroke fatigue detection (no transfer to typing).

---
*Research completed: 2026-12-23*
*Ready for roadmap: yes, with the open decisions above flagged for requirements*
