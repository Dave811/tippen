# Requirements: Tippen

**Defined:** 2026-12-23
**Core Value:** Beginners keep going: they get through the first stages without frustration or boredom. When goals conflict, this wins over richer texts and over maximum drill intensity.

## v1 Requirements

Requirements for this project. Each maps to exactly one roadmap phase. Numbers marked "start value" are judgment, not evidence, and may be tuned.

### Unlocking (GATE)

- [ ] **GATE-01**: In stages 1 to 5, the next stage unlocks on accuracy alone: at most 10 % measured errors per key, speed does not count
- [ ] **GATE-02**: From stage 6 on, speed counts for all keys, and the required speed rises over several stages up to today's value (70 % of the target WPM)
- [ ] **GATE-03**: The user sees for the blocking key exactly what is still missing; the display always agrees with the real unlock rule
- [ ] **GATE-04**: Existing users keep their stage and history when they update
- [ ] **GATE-05**: From stage 6 on, the error limit tightens over several stages up to today's strict rule, without a jump

### New letters (LETT)

- [ ] **LETT-01**: The user practises a new letter in its own targeted phase
- [ ] **LETT-02**: The phase ends when accuracy is good enough or a maximum duration is reached; practice then goes on with texts (without a key: today's practice text)
- [ ] **LETT-03**: If the letter is not ready after the maximum duration, it keeps being practised in the texts, and the next letter waits until it is ready
- [ ] **LETT-04**: In stage 1, the user meets the eight keys one small group after another; the stages themselves stay the same
- [ ] **LETT-05**: The user sees the progress of the phase in a quiet line
- [ ] **LETT-06**: The user can skip the phase with one click

### Less frustration (EASE)

- [ ] **EASE-01**: A key that blocks progress for too long is practised at normal instead of raised weight for a while
- [ ] **EASE-02**: The user gets a suggestion for a break or a change when the error rate rises clearly
- [ ] **EASE-03**: The user gets a suggestion for a break after about 15 to 20 minutes of continuous practice (start value)
- [ ] **EASE-04**: Suggestions do not interrupt typing and can be dismissed

### Topic choice (TOPIC)

- [ ] **TOPIC-01**: The user picks one or more topics suggested by Claude by clicking
- [ ] **TOPIC-02**: The user can load other suggestions
- [ ] **TOPIC-03**: The user answers one or two follow-up questions by clicking
- [ ] **TOPIC-04**: The user picks the kind of text: informative, short story, funny, or everyday life and dialogues
- [ ] **TOPIC-05**: The user can change or switch off topics and text kind at any time
- [ ] **TOPIC-06**: Without an API key, the user sees a notice that topics need one, and practice goes on as usual

### Privacy and notices (PRIV)

- [ ] **PRIV-01**: Before interests are sent for the first time, the user sees what goes to Claude and agrees; the rule in `AGENTS.md` is extended first
- [ ] **PRIV-02**: The user sees a one-time notice that AI texts can contain errors

### Claude costs and reliability (COST)

- [ ] **COST-01**: The monthly budget applies to every model, including models without a known price
- [ ] **COST-02**: Every billed request counts toward the budget, even if its answer is unusable
- [ ] **COST-03**: Stalled or unsuccessful requests are aborted and not repeated endlessly

### Topic texts (TEXT)

- [ ] **TEXT-01**: The user types words and word groups on the topic at an early stage
- [ ] **TEXT-02**: The user then types short lower-case sentences on the topic
- [ ] **TEXT-03**: The user later types whole texts of the chosen kind
- [ ] **TEXT-04**: A running text is not interrupted by drills or repetitions
- [ ] **TEXT-05**: Targeted drills come between two texts
- [ ] **TEXT-06**: Claude works the user's weak letters into the texts
- [ ] **TEXT-07**: With several topics, the app alternates between them
- [ ] **TEXT-08**: Texts contain only unlocked characters; unsuitable ones are rejected, not mangled
- [ ] **TEXT-09**: If no text is available, practice goes on with local text without waiting
- [ ] **TEXT-10**: A measurement costing at most $5 in total determines the stages at which words, sentences and whole texts start

## v2 Requirements

None deferred. All items discussed are either in v1 or out of scope.

## Out of Scope

| Feature | Reason |
|---------|--------|
| Topics without an API key (fixed list with built-in texts) | Decided against; users without a key get a notice |
| New built-in sentences or knowledge texts in `corpus.rs` | Decided against; without a key the text content stays as it is |
| Free-text topics or a typed chat with Claude | Beginners cannot type all keys blind yet |
| Drills or repetitions inside a running topic text | A text should be readable from start to end |
| Permanent AI label or discard button | A one-time notice is enough |
| Unlocking the next letter although the current one is not ready | Decided against; the next letter waits (LETT-03) |
| Lesson grades, pass/fail screens, forced breaks | Work against the core value |
| Moving from Rust to Rattle | Unmaintained research preview for x86-64 Linux; does not help these requirements. Check again when Windows is officially and stably supported |
| Other keyboard layouts and platforms | German QWERTZ on Windows only |

## Traceability

Which phases cover which requirements.

| Requirement | Phase | Status |
|-------------|-------|--------|
| GATE-01 | Phase 1 | Pending |
| GATE-02 | Phase 1 | Pending |
| GATE-03 | Phase 1 | Pending |
| GATE-04 | Phase 1 | Pending |
| GATE-05 | Phase 1 | Pending |
| LETT-01 | Phase 2 | Pending |
| LETT-02 | Phase 2 | Pending |
| LETT-03 | Phase 2 | Pending |
| LETT-04 | Phase 2 | Pending |
| LETT-05 | Phase 2 | Pending |
| LETT-06 | Phase 2 | Pending |
| EASE-01 | Phase 1 | Pending |
| EASE-02 | Phase 1 | Pending |
| EASE-03 | Phase 1 | Pending |
| EASE-04 | Phase 1 | Pending |
| TOPIC-01 | Phase 3 | Pending |
| TOPIC-02 | Phase 3 | Pending |
| TOPIC-03 | Phase 3 | Pending |
| TOPIC-04 | Phase 4 | Pending |
| TOPIC-05 | Phase 3 | Pending |
| TOPIC-06 | Phase 3 | Pending |
| PRIV-01 | Phase 3 | Pending |
| PRIV-02 | Phase 3 | Pending |
| COST-01 | Phase 3 | Pending |
| COST-02 | Phase 3 | Pending |
| COST-03 | Phase 3 | Pending |
| TEXT-01 | Phase 3 | Pending |
| TEXT-02 | Phase 4 | Pending |
| TEXT-03 | Phase 4 | Pending |
| TEXT-04 | Phase 4 | Pending |
| TEXT-05 | Phase 4 | Pending |
| TEXT-06 | Phase 4 | Pending |
| TEXT-07 | Phase 3 | Pending |
| TEXT-08 | Phase 3 | Pending |
| TEXT-09 | Phase 3 | Pending |
| TEXT-10 | Phase 3 | Pending |

**Coverage:**
- v1 requirements: 36 total
- Mapped to phases: 36
- Unmapped: 0 ✓

---
*Requirements defined: 2026-12-23*
*Last updated: 2026-12-23 after roadmap creation*
