# Roadmap: Tippen

## Overview

The existing app gets a beginner path first and topic texts second. Phases 1 and 2 work offline for every user: fairer unlocking with less frustration, then a guided practice phase for each new letter. Phases 3 and 4 need an API key: first clicked topics with words to type, together with the privacy and cost fixes and the paid measurement they depend on, then sentences and whole texts. Every phase ends with something the user can use in the app.

## Phases

**Phase Numbering:**
- Integer phases (1, 2, 3): Planned milestone work
- Decimal phases (2.1, 2.2): Urgent insertions (marked with INSERTED)

- [ ] **Phase 1: Fair Unlocking, Less Frustration** - Early stages unlock on accuracy, the display is honest, blocking keys ease off, breaks are suggested
- [ ] **Phase 2: Guided New Letters** - Each new letter gets its own short practice phase with visible progress and a skip button
- [ ] **Phase 3: Topics and First Topic Words** - The user clicks topics and types words about them, with consent and a budget that holds
- [ ] **Phase 4: Topic Sentences and Whole Texts** - The user types sentences and later uninterrupted texts of the chosen kind, with drills in between

## Phase Details

### Phase 1: Fair Unlocking, Less Frustration
**Goal:** As a beginner, I want to advance through the first stages on accuracy and see exactly what is still missing, so that I keep practising without frustration.
**Mode:** mvp
**Depends on**: Nothing (first phase)
**Requirements**: GATE-01, GATE-02, GATE-03, GATE-04, GATE-05, EASE-01, EASE-02, EASE-03, EASE-04
**Success Criteria** (what must be TRUE):
  1. A slow typist with at most 10 % measured errors on every key gets through stages 1 to 5; typing speed never holds them back there
  2. From stage 6 on, the required speed and the error limit tighten over several stages for all keys until they reach today's rule; no single stage jumps to the full rule
  3. The user sees what the blocking key still needs, and the next stage unlocks exactly when the display says nothing is missing
  4. A key that has blocked progress for too long stops being drilled extra for a while; after a clear rise in errors or about 15 to 20 minutes without a pause, a dismissible suggestion for a break or change appears without interrupting typing
  5. A user who updates with an existing database finds the same stage and history as before
**Plans:** 3 plans

Plans:
- [ ] 01-01-PLAN.md — Unlock rule by stage, exact display of what is missing, speed line at stage 6
- [ ] 01-02-PLAN.md — Rest from extra practice for a stuck key
- [ ] 01-03-PLAN.md — Break and change suggestion, replay test on a database copy

**UI hint**: yes

### Phase 2: Guided New Letters
**Goal:** As a beginner, I want to practise each new letter in its own short phase, so that I feel ready for it without getting stuck on it.
**Mode:** mvp
**Depends on**: Phase 1
**Requirements**: LETT-01, LETT-02, LETT-03, LETT-04, LETT-05, LETT-06
**Success Criteria** (what must be TRUE):
  1. When a letter unlocks, the user practises it in a targeted phase that ends on good accuracy or at the maximum duration, and then continues with today's practice text
  2. If the letter is not ready at the maximum duration, it keeps appearing in the practice text and no further letter unlocks until it is ready
  3. A new user in stage 1 meets the eight keys in small groups one after another, and is still in stage 1 the whole time
  4. The user sees the progress of the phase in a quiet line and can end the phase with one click
**Plans**: TBD
**UI hint**: yes

### Phase 3: Topics and First Topic Words
**Goal:** As a user with an API key, I want to click topics I care about and type words about them, so that practice stays interesting from an early stage.
**Mode:** mvp
**Depends on**: Phase 2
**Requirements**: PRIV-01, PRIV-02, COST-01, COST-02, COST-03, TOPIC-01, TOPIC-02, TOPIC-03, TOPIC-05, TOPIC-06, TEXT-01, TEXT-07, TEXT-08, TEXT-09, TEXT-10
**Success Criteria** (what must be TRUE):
  1. Using clicks only, the user picks one or more suggested topics, loads other suggestions, answers one or two follow-up questions, and can change or switch off the topics at any time
  2. Before any interest leaves the PC, the user sees what goes to Claude and agrees, and sees once that AI texts can contain errors; if the user declines, nothing about interests is sent
  3. From the measured start stage on, the user types words and word groups on the chosen topics, alternating between several topics and using only unlocked characters
  4. Without an API key the user sees a notice that topics need one; without a key, network or usable answer, practice goes on with local text and never waits
  5. The monthly budget stops requests for every model and counts every billed answer, stalled or failing requests end by themselves, and the measurement that sets the start stages for words, sentences and whole texts has cost at most $5 in total
**Plans**: TBD
**UI hint**: yes

### Phase 4: Topic Sentences and Whole Texts
**Goal:** As a user with an API key, I want to type sentences and later whole texts of a kind I choose, so that I read something worthwhile while training my weak letters.
**Mode:** mvp
**Depends on**: Phase 3
**Requirements**: TOPIC-04, TEXT-02, TEXT-03, TEXT-04, TEXT-05, TEXT-06
**Success Criteria** (what must be TRUE):
  1. The user picks informative, short story, funny, or everyday life and dialogues by clicking, can change it at any time, and the following texts match the choice
  2. As stages unlock, the user moves from topic words to short lower-case sentences and later to whole texts, at the start stages set by the measurement
  3. A running text can be typed from start to end without drills or repeated words appearing in it, even after mistakes
  4. Between two texts the user gets a targeted drill on their weak letters, and those letters also appear noticeably often in the texts themselves
**Plans**: TBD
**UI hint**: yes

## Ordering Constraints

- **Offline first:** Phases 1 and 2 do not use Claude. "Texts" in LETT-02 and LETT-03 means today's practice text until topic texts exist.
- **Inside Phase 3:** first the extended privacy rule in `AGENTS.md`, consent and the cost fixes, then the measurement, then the start stages. No request carries interests before the first step is done.
- **Consent wording:** the Phase 3 consent names interests and text kind from the start, so Phase 4 needs no second consent.
- **Measurement (TEXT-10):** covers words, sentences and whole texts in one go. The $5 is a hard total cap agreed with the user; do not raise it.

## Progress

**Execution Order:**
Phases execute in numeric order: 1 → 2 → 3 → 4

| Phase | Plans Complete | Status | Completed |
|-------|----------------|--------|-----------|
| 1. Fair Unlocking, Less Frustration | 0/3 | Not started | - |
| 2. Guided New Letters | 0/TBD | Not started | - |
| 3. Topics and First Topic Words | 0/TBD | Not started | - |
| 4. Topic Sentences and Whole Texts | 0/TBD | Not started | - |
