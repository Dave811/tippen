# Architecture Research

**Domain:** adaptive touch-typing trainer (German QWERTZ, single Rust crate, egui/eframe), subsequent milestone
**Researched:** 2026-12-23
**Confidence:** HIGH for what the existing code does (read from source, not run); MEDIUM for the proposed design; thresholds and level boundaries are assumptions to tune.

No web sources were used. All statements come from the repository.

## Verdict

Add two pure modules and keep everything else where it is:

- `src/coach.rs`: what kind of material comes next (new-letter phase, drill block, topic text), blocker relief, break detection. No egui, no SQL, no network.
- `src/topics.rs`: interests, text kind, text level, text validation, `TextLedger`. No egui, no network.

Reason: `src/app.rs` (1311 lines) has no tests. Rules written there cannot be verified.

The existing "sentence id" mechanism already keeps a multi-sentence text whole if the whole text gets one id. What does not work as it is: the cadence counter, the "used on first word" rule, sentence validation, and the single-purpose Claude worker.

## System Overview

```
UI thread
┌──────────────────────────────────────────────────────────────────────┐
│ app.rs   views: Üben | Themen (new) | Statistik | Einstellungen      │
│          handle_event → session.rs (Typing::feed, unchanged)         │
├───────────────┬───────────────────────┬──────────────────────────────┤
│ coach.rs NEW  │ topics.rs NEW         │ stream.rs                    │
│ Plan, Relief, │ Profile, Level,       │ Stream (unchanged core),     │
│ BreakWatch    │ adapt_text, TextLedger│ ClaudeLedger (no-topics path)│
├───────────────┴───────────┬───────────┴──────────────────────────────┤
│ model.rs  gate rules,     │ textgen.rs  drill mode for new letters,  │
│ needed-error-rate         │ inject() for whole texts                 │
├───────────────────────────┴──────────────────────────────────────────┤
│ storage.rs  settings (new keys), topic_text (new table)              │
└──────────────────────────────────────────────────────────────────────┘
          ▲ KeyEvent                          ▲ Reply
     input.rs (unchanged)              claude.rs worker (job enum)
```

### Component Boundaries

| Component | Owns | Reads | Must not |
|-----------|------|-------|----------|
| `coach.rs` (new) | `Plan` state, relief counters, break window | `Model` (read only), `STAGES`, per-keystroke outcomes passed in | touch `Store`, egui, network |
| `topics.rs` (new) | `Profile` (interests, kind), `Level`, text validation, `TextLedger` | `allowed_chars`, `textgen` helpers | send requests, draw |
| `model.rs` | gate rule incl. "speed counts after stage 5", computed allowed error rate | keystroke replay | know about phases or texts |
| `textgen.rs` | how drill words look | `GenCtx` | decide when a phase starts or ends |
| `stream.rs` | token order, contiguity of a unit, delayed repeats | `Typing` | know what a topic is |
| `claude.rs` | prompts, schemas, HTTP for each job | `Request` only | see the database or typed text |
| `storage.rs` | the only SQL | | change `keystroke` |
| `app.rs` | wiring, views, asks `coach` then calls generator or injects a text | all of the above | hold rules |

## Recommended Project Structure

```
src/
├── coach.rs      # NEW: Plan state machine, blocker relief, break watch (+ tests)
├── topics.rs     # NEW: profile, level, adapt_text, TextLedger (+ tests)
├── claude.rs     # job enum: sentences | topic suggestions | follow-ups | text
├── storage.rs    # + topic_text table, settings keys
├── textgen.rs    # + drill token source for a focus set
├── model.rs      # gate change, honest limit
└── app.rs        # + View::Topics, scheduling call in gen_token
```

## Data Flow

### Next token (replaces the single condition at `app.rs:218`)

```
ensure_lookahead (app.rs:234)
  → Stream::step            priority tokens first, unless a unit is open (stream.rs:116)
  → Step::Generate → gen_token
        generator queue not empty?  → drain it (running sentence/text)
        coach.plan():
          Intro{chars}   → textgen drill on chars         (offline)
          Text due       → gen_.inject(text) + TextLedger (only if a valid text is cached)
          Drill          → with_ctx(next_token)           (offline; relief applied in with_ctx)
```

A missing text always falls through to `Drill`. Nothing waits on the network.

### Keystroke feedback

```
Feed.obs     → model.observe → coach.on_obs (break window, intro progress)
Feed.word_done → ledger.word_typed → coach.on_word (drill-block counter, relief counter)
               → repairs/repeats → flush → try_unlock → coach.on_unlock
```

### Topic setup (all clicks, `View::Topics`)

```
no key      → notice "topics need an API key"; practice unchanged
consent     → show exactly what will be sent; store topic_consent
AI notice   → shown once ("texts can contain errors")
suggest job → click topics → follow-up job → click 1-2 answers → click text kind
            → settings (topic_profile) → first text job
```

`handle_event` already scores nothing outside `View::Practice` (`app.rs:386`), so the new view needs no input change.

## New State

### `coach::Plan`

```rust
enum Plan {
    Intro { stage: usize },        // new-letter phase
    Drill { words_left: u32 },     // block between texts
    Text  { id: i64 },             // a topic text is running
}
```

Transitions:
- unlock → `Intro`, but only after a running `Text` ends
- `Intro` → `Drill`/`Text` when (min samples reached AND accuracy good) OR cap reached
- `Text` done → `Drill`
- `Drill` exhausted AND text cached → `Text`

**Derive phase progress from the replayed log, not from new tables.** `model.gate[c]` already holds `positions` (undecayed) and the decayed error rate for each character (`model.rs:128-150`), and is rebuilt at startup. Persist only one latch, setting `intro_done_stage`; without it a later error spike would reopen a finished phase. After a restart or idle split the phase then resumes by itself.

Notes:
- "Maximum duration": a cap on occurrences of the new letter survives restarts for free. A time cap needs a persisted `active_ms` counter. Decide in phase discussion.
- Stage 1 (eight keys) should not have a phase.
- `Stage::Shift` has no characters, and `gate` is keyed by `expected`, so capitals are stored under `A`, not `a`. `readiness` only checks `STAGES` strings (`model.rs:643-647`), so capitals are not gated at all, despite the doc comment at `model.rs:639`. The Shift phase must aggregate over upper-case entries.
- Multi-character stages (`.,`, `-?!`, digits) need the criterion over the set.
- The phase replaces the priority-queue introduction in `announce_stage` (`app.rs:302-313`). Keep the banner; drop the pushed `intro_line` tokens, or show one `intro_line` as the first tokens of the phase. Generate phase words as loose words (`queue_sentence = None`) so that `retarget` can remove them the moment the phase ends.

### Text store and `TextLedger`

New table; do not extend `claude_sentence` (different lifecycle, and `Store::init` has no migration path, `storage.rs:78-119`):

```sql
CREATE TABLE IF NOT EXISTS topic_text (
    id INTEGER PRIMARY KEY, created TEXT NOT NULL,
    topic TEXT NOT NULL, kind TEXT NOT NULL,
    level INTEGER NOT NULL, stage INTEGER NOT NULL,
    text TEXT NOT NULL, done INTEGER NOT NULL DEFAULT 0
);
```

- `text` is the normalized original. Re-adapt at injection time with the current `allowed`/`shift`.
- Skip cached texts whose `level` is below the current level (a word list is stale once sentences are possible).
- Prefetch only one or two. Focus letters go stale and each text costs money.
- At unlock, request the next text at once and add the new letter to the focus letters explicitly: `weakest()` omits rarely seen keys, and already cached texts cannot contain it. The intro phase covers the waiting time.
- Mark `done` on the **last** word, not the first. A restart or idle then restarts the text rather than losing it.

`Level` is a pure function of the stage: word groups, then lower-case sentences, then whole texts (whole texts need Shift, stage 24, and `.,`, stage 25). The lower boundary is a tuning value.

`adapt_text` is needed beside `TextGen::adapt_sentence` (`textgen.rs:235-247`): the latter rejects anything with fewer than 10 letters, which discards short sentences such as "er las es." and most word groups. Validate per sentence or group. For word groups and early sentences, drop failing items. For stories and whole texts, reject the whole text, because a missing sentence breaks it.

## Conflicts With Existing Mechanisms

| Mechanism | What happens with a long text | Action |
|-----------|------------------------------|--------|
| `retarget` after mistake and word end (`app.rs:415`, `424`; `stream.rs:170-201`) | A started unit is kept whole, including the generator queue. An unit not yet visible is cut, then `release` returns it and it is re-injected | **Reuse.** One sentence id for the whole text |
| Priority tokens: repairs, intro (`stream.rs:116-120`) | Held while a unit is open, so no drill lands inside the text | **Reuse.** Add a test with a multi-sentence unit |
| Delayed repeats (`stream.rs:63-101`) | Keep ticking during the text, become due, and pile up in `priority`; they come out right after the text | Acceptable as "drills between texts". Cap how many run in one block. `priority_len() < 6` (`app.rs:432`) only limits repairs |
| `ClaudeLedger` cadence (`stream.rs:249-266`) | After the first word the sentence leaves `pending`, and **all further words of the text count toward `CLAUDE_EVERY`**. The next text would follow back to back with no drill | **Must change.** `TextLedger` keeps `active` until the last word and counts only words outside it |
| `ClaudeLedger` consume on first word (`app.rs:420-423`) | A long text is deleted after one word | **Must change** for texts: mark done at the end |
| `CLAUDE_EVERY` single sentences (`app.rs:218`) | Would be mixed into drill blocks next to topic texts | Use the sentence path only when no topic profile exists. Stop its refill (`claude_tick`) otherwise |
| Built-in sentences in `fill_queue` (`textgen.rs:441-455`) | Can appear in drill blocks. They use ids, and injection waits for an empty queue | No conflict |
| `regenerate_upcoming` (`app.rs:330-339`) | Manual stage change or model switch cuts the running text | Stage change: abort and re-adapt later. Model switch: call `retarget` instead, the text stays |
| Unlock during a text (`app.rs:271-281`) | Charset only grows, so the text stays valid. `announce_stage` calls `retarget`, which keeps it | Start `Intro` after the text. Banner may show at once |
| Idle split after 5 min (`app.rs:394-398`, `end_session` 351-357) | Stream survives, so the text continues. `Typing::recent` and `last_activity` are not reset (`session.rs:101-108`) | Reset the break window in `end_session`. Do not reuse `accuracy_recent` for break detection |
| Restart | Stream, ledger, priority and repeats are lost. Model, stage, cached texts survive | Phase derived from the log plus latch; text restarts from the top; relief counter in `settings` |
| `textgen` cache keyed on set size (`textgen.rs:250`) | Unaffected by texts | Keep in mind if any design removes characters from `allowed`. Relief must change weights, not the set |

## Frustration Relief: Where It Goes

**Accuracy-only for stages 1 to 5.** `model::char_ready` (`model.rs:614-636`): skip the WPM test by stage number; pass `n_stages` in from `readiness`. Update the text at `app.rs:1111-1116`.
- Confirm the reading: "while at stage 1 to 5, speed is ignored for unlocking the next one".
- Risk: at the boundary, the speed rule suddenly applies to **all** earlier keys at once (`readiness` checks every one). A slow beginner hits a wall exactly there. Consider requiring speed only for keys introduced after stage 5, or a softer ramp. Needs a user decision.

**Honest limit.** Add a function beside `wilson_upper` that returns the largest measured rate that passes at the current `n`. Use it in the blocker message (`model.rs:623-628`) and the statistics text. Keep the gate itself unchanged.

**Blocker relief.** The raised weight has more than one source: `focus` adds 1.5 (`app.rs:203-208`, `textgen.rs:106`), and `key_w`, `targets`, `confusions`, `bigram_w` and repairs raise it too. Removing `focus` alone does not give "normal weight". While a key is relieved, in `with_ctx`: set `focus = None`, set its `key_w` to the neutral value, filter it out of targets, confusions and pairs, and leave it out of Claude `focus_chars` (`app.rs:495`). `coach` counts words per blocking character (a map, because the blocker can alternate) and switches raised → relieved → raised. The status bar should not claim "Übt gezielt" for a relieved key (`app.rs:922-933`). The gate stays unchanged.

**Break suggestion.** `coach::BreakWatch`: compare the first-try error rate of a recent window with the earlier part of the same session, with a minimum sample and a cooldown. Session-only, never persisted or logged. Show it non-modally at a word end. `banner` is a single slot shared with the unlock message (`app.rs:75`, `301`), so give it priority or a second slot. If the suggestion has buttons in the practice view, verify that Space or Enter during typing cannot activate them (not checked).

## Claude Worker Changes

Today `Request`/`Reply` describe one job, the worker is one FIFO thread, and `claude_inflight` is one flag (`claude.rs:44-88`, `app.rs:99`, `452-515`).

- Make `Request` and `Reply` enums: `Sentences`, `Suggest`, `FollowUp`, `Text`. One body and schema per job; keep the no-sampling-parameters test for each.
- Run a second `Worker` instance for interactive setup, so a background refill (timeout 120 s) cannot block a click. Setup errors must show at once and offer retry; do not apply the 300 s back-off to them.
- Fix first, because setup and longer texts make both visible: the `ant` subprocess has no timeout (`claude.rs:115-120`); the budget check counts unknown-price models as free (`app.rs:517-520`).
- Privacy: before interests are first sent, extend `AGENTS.md`, the header of `claude.rs`, and the settings text at `app.rs:686-690`. The request type should carry only profile, charset, weak letters and pairs, so typed text has no way in.

## Patterns to Follow

### Pattern 1: One unit id per text
Inject the whole adapted text with one `gen_.inject` call. `Stream` then keeps it contiguous with no new cut logic.

### Pattern 2: Derived state plus a latch
Compute progress from the replayed model; persist only irreversible decisions (`intro_done_stage`). No new data in `keystroke`.

### Pattern 3: Pure decision module, thin wiring
`coach` takes values and returns a decision. `app.rs` executes it. This gives unit tests in the style of `stream.rs` (`FakeGen`).

## Anti-Patterns to Avoid

- **Second stream or a separate reading mode for texts.** It duplicates cursor, scoring and repeat handling. Use the existing stream.
- **Turning off `retarget` while a text runs.** Not needed; it already preserves started units, and drill material behind the text should stay fresh.
- **Storing the phase as more priority tokens.** The end criterion cannot cancel them cleanly, and `clear_upcoming` drops them (`stream.rs:204-211`).
- **Adding columns to existing tables.** There is no schema version.
- **Moving `Gate` when legacy code is removed.** `gate` is updated inside `legacy_observe` (`model.rs:283-307`) but gates unlocks in both modes, and now also drives the phase.

## Scaling Considerations

Single user, local. Only two points matter: `with_ctx` recomputes model summaries per generated token (`app.rs:198-212`), so call `coach` decisions once per word, not per token; and startup replay is unchanged by this design.

## Integration Points

| Boundary | Communication | Notes |
|----------|---------------|-------|
| app ↔ coach | direct calls: `on_obs`, `on_word`, `on_unlock`, `plan` | coach never calls back |
| app ↔ topics | `Profile`, `next_text(stage)`, `TextLedger` | app does the SQL through `Store` |
| app ↔ claude | `mpsc`, job enums | worker never touches `App` or the DB |
| coach ↔ model | read only | |
| textgen ↔ coach | none; app passes the focus set | |

## Suggested Build Order

1. **Kinder first stages (offline).** Gate change for stages 1-5, honest limit, blocker relief, break suggestion. Creates `coach.rs`. No schema, no network. First because it serves the core value and every user, with or without a key.
2. **New-letter phase (offline).** `Plan::Intro`, drill token source, latch, replaces the pushed intro. Needs `coach.rs`. It also defines the "what comes next" call in `gen_token` that texts plug into. May be merged with 1 if the roadmap wants fewer phases.
3. **Topic setup.** Privacy rule update, worker job enum, budget and timeout fixes, consent, AI notice, click-through view, profile settings, no-key notice. Ends with one stored, validated text.
4. **Uninterrupted topic texts.** `topic_text`, `adapt_text`, levels, `TextLedger`, drill blocks, prefetch at unlock, retirement of the sentence path for users with a profile.

Dependencies: 2 needs 1 (module), 4 needs 2 (scheduler) and 3 (profile, jobs). `TextLedger` and `adapt_text` have no network dependency and can be built and tested in parallel with 3 using hand-written texts. With only three phases, merge 1 and 2.

Research flags:
- Phase 1: decide the speed rule at the stage 5 boundary; tune relief and break thresholds.
- Phase 2: phase criterion and cap values.
- Phase 3: check current API docs (structured outputs, model IDs, prices) before adding jobs.
- Phase 4: how reliably the model obeys a very small charset is unmeasured. Spike it early (rejection rate per level), since it decides the level boundaries and whether whole-text rejection is affordable.

## Sources

- `src/app.rs`, `src/stream.rs`, `src/textgen.rs`, `src/claude.rs`, `src/storage.rs`, `src/session.rs`, `src/model.rs`, `src/model/v2.rs`
- `.planning/PROJECT.md`, `AGENTS.md`, `.planning/codebase/*`, `docs/anforderungen-anfaenger-und-themen.md`

---
*Architecture research for: beginner path and topic texts*
*Researched: 2026-12-23*
