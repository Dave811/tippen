# Tippen

## What This Is

Adaptive touch-typing trainer for German QWERTZ on Windows. There are no lessons: the user just types, and a local weakness model picks practice text that drills wrong keys, slow keys and problem combinations. It is for the author and a few acquaintances, many of them beginners and some without an API key.

This project adds two things to the existing app: a beginner path that does not get boring or frustrating, and Claude-written texts about topics the user cares about.

## Core Value

Beginners keep going: they get through the first stages without frustration or boredom. When goals conflict, this wins over richer texts and over maximum drill intensity.

## Requirements

### Validated

<!-- Inferred from the existing code (.planning/codebase/). -->

- ✓ Keystrokes are captured through Raw Input with receipt timestamps and scored, including Shift, AltGr and dead keys — existing
- ✓ A local weakness model learns weak keys, pairs and contexts, and is rebuilt from the append-only keystroke log — existing
- ✓ Practice text uses only unlocked characters and is weighted toward weaknesses, including words rich in the drilled letter — existing
- ✓ 34 stages unlock characters step by step, from the home row to dead keys — existing
- ✓ Mistyped words come back after a delay — existing
- ✓ Claude can optionally supply single practice sentences, with a sentence cache, usage ledger and monthly budget — existing
- ✓ The API key is kept in the Windows Credential Manager or read from `ANTHROPIC_API_KEY` — existing
- ✓ Statistics, daily goal, streak, on-screen keyboard and settings — existing
- ✓ The whole core works offline without an API key — existing

### Active

**Topics and texts (with API key)**

- [ ] Claude suggests topics and asks one or two follow-up questions; the user answers everything by clicking, can pick several topics, load other suggestions and change the choice later
- [ ] The user picks a kind of text: informative, short story, funny, or everyday life and dialogues
- [ ] Topic texts grow with the unlocked characters: words and word groups first, then short lower-case sentences, later whole texts
- [ ] A running topic text is not interrupted; Claude works the weak letters into it, and targeted drills come between texts
- [ ] Before interests are sent for the first time, the app shows what is sent to Claude
- [ ] A one-time notice during topic setup says that AI texts can contain errors
- [ ] Without an API key, the app explains that topics need one and keeps practising as today

**New letters**

- [ ] A new letter gets its own targeted practice phase
- [ ] The phase ends when accuracy is good enough or a maximum duration is reached; then the app goes to texts and keeps practising the letter there, and the next letter waits until it is ready
- [ ] In stage 1, the eight keys come in small groups one after another
- [ ] The user sees the progress of the phase and can skip it

**Claude costs and reliability**

- [ ] The monthly budget covers every model and every billed request; stalled or failing requests stop

**Less frustration (for everyone, offline)**

- [ ] Stages 1 to 5 unlock on accuracy only, at up to 10 % measured errors per key; from stage 6 on, speed and the stricter error limit come in over several stages
- [ ] A key that blocks progress for too long is practised at normal instead of raised weight for a while
- [ ] When the error rate rises clearly, or after about 15 to 20 minutes without a pause, the app suggests a break or a change
- [ ] The display shows the error rate that is really needed, not "max. 8 %"

### Out of Scope

- Topics without an API key (fixed topic list with built-in texts) — decided against; users without a key get a notice instead
- New built-in sentences or knowledge texts in `corpus.rs` — decided against; without a key the text content stays as it is today
- Free-text topics or a typed chat with Claude — beginners cannot type all keys blind yet, so answers are clicked
- Drills or repetitions mixed into a running topic text — a text should be readable from start to end
- A permanent label or a discard button on AI texts — a one-time notice is enough
- Moving from Rust to Rattle — see Key Decisions
- Other keyboard layouts and platforms — German QWERTZ on Windows only

## Context

- **Source:** `docs/anforderungen-anfaenger-und-themen.md` (wishes, tester feedback, code findings, open questions).
- **Tester feedback (beginner's view):** the home row soon becomes monotonous, and boredom makes errors rise again. Real sentences that teach something draw the eyes away from the hands. Challenge without overtaxing: do not stay on one key too long, do something else or take a break in between.
- **Stage 1 has little material:** only 13 words fit, and about 75 % of normal practice text is letter sequences (`textgen.rs`, `fill_queue`). Built-in sentences start at stage 11 (`m`), because at least 6 must fit.
- **Characters limit topic texts:** capital letters come at stage 24, `.` and `,` at stage 25, `-?!` at stage 26. Earlier topic texts have no capitals or punctuation.
- **One key blocks progress:** `model::readiness` requires every unlocked character to be ready, and from stage 2 the blocking key is also practised more.
- **The displayed limit misleads:** the gate checks the upper bound of the error rate, so about 3 % (20 keystrokes) to 6 % (100 keystrokes) is really needed, not 8 %. On top of that comes 70 % of the target WPM.
- **Claude today:** single practice sentences only, at most one per 12 words, without a topic (`claude.rs`, `ClaudeLedger`).
- **New keys today:** a new key is only introduced briefly (`announce_stage`); there is no practice phase with an end criterion.
- **Accepted consequence:** users without a key keep the thin stage 1 text. For them, only the measures against frustration address the monotony.
- **Known bugs in touched areas** (`.planning/codebase/CONCERNS.md`): the monthly budget guard ignores models without a price entry, Claude requests can stall, and seeded text generation is not reproducible because of `HashSet` order.

## Constraints

- **Offline core:** typing, text generation and the model never wait for the network — the app must stay fully usable without a key
- **Privacy:** typed text and key identities never leave the PC. Claude requests may carry the unlocked charset, the weak letters and pairs and, new, the chosen interests and text kind — `AGENTS.md` still states the old rule and must be extended before interests are sent
- **Secrets:** the API key is never stored in SQLite, settings or logs
- **Validation:** all Claude text is checked against the unlocked charset; on any error the app silently falls back to local text
- **Data:** the `keystroke` table is append-only; the model is rebuilt from it at startup
- **Tech stack:** single Rust crate, egui/eframe 0.38, `ureq` with native-tls, no async runtime, no ML frameworks
- **Text:** post-1996 German spelling, NFC-normalized

## Key Decisions

| Decision | Rationale | Outcome |
|----------|-----------|---------|
| Core value is that beginners keep going | Tester feedback: boredom and frustration come first; decides conflicts with text richness and drill intensity | — Pending |
| Audience is the author and acquaintances | Beginners without an API key are a normal case, not an edge case | — Pending |
| Interests are chosen by clicking | Beginners cannot type all keys blind yet | — Pending |
| Interests and text kind may be sent to Claude, after the app shows this | Topic texts need them; typed text stays local | — Pending |
| Topics need an API key; no new built-in texts | User decision; accepts thin early text without a key | — Pending |
| Topic texts start in steps, from words to whole texts | Few characters allow no real sentences in the first stages | — Pending |
| A topic text runs uninterrupted, drills come between texts | Reading flow keeps users interested; Claude covers the weak letters in the text | — Pending |
| A new letter's phase ends on accuracy or a maximum duration | Nobody should get stuck on one letter | — Pending |
| Stages 1 to 5 unlock at up to 10 % measured errors, without speed | Beginners should learn accuracy first; today's rule forgives no error in 20 keystrokes | — Pending |
| From stage 6, speed and the stricter error limit rise step by step for all keys | A sudden jump would be a wall for slow but accurate beginners | — Pending |
| After the maximum duration, the next letter still waits | The letter is practised in texts meanwhile; unlocking stays tied to accuracy | — Pending |
| Stage 1 introduces its eight keys in small groups | Eight new keys at once do not fit a single-letter phase | — Pending |
| A paid measurement of at most $5 sets the start stages for words, sentences and whole texts | How well Claude writes with few letters is unmeasured | — Pending |
| Stay with Rust, no move to Rattle | Rattle is an unmaintained research preview (x86-64 Linux only), has no known replacement for egui, SQLite, ureq or the Windows API, and does not help these requirements. Check again when Windows is officially and stably supported; first candidate would be `src/model/` | — Pending |

## Evolution

This document evolves at phase transitions and milestone boundaries.

**After each phase transition** (via `/gsd-transition`):
1. Requirements invalidated? → Move to Out of Scope with reason
2. Requirements validated? → Move to Validated with phase reference
3. New requirements emerged? → Add to Active
4. Decisions to log? → Add to Key Decisions
5. "What This Is" still accurate? → Update if drifted

**After each milestone** (via `/gsd-complete-milestone`):
1. Full review of all sections
2. Core Value check — still the right priority?
3. Audit Out of Scope — reasons still valid?
4. Update Context with current state

---
*Last updated: 2026-12-23 after defining requirements*
