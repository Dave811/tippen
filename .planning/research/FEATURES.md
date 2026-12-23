# Feature Research

**Domain:** Adaptive touch-typing trainer (German QWERTZ, Windows), beginner path and topic texts
**Researched:** 2026-12-23
**Confidence:** MEDIUM for how other trainers work; LOW for the concrete numbers (no study tests them for this use)

**How to read claims.** Each is marked:
- **[E]** evidence: a study or meta-analysis
- **[C]** convention: what a product or guideline does
- **[J]** my judgment, to be tuned by testing
- **[S]** my own calculation or simulation from the current code

## Headline findings

1. **The current gate is stricter than it looks, and only the display is planned to change.** [S] With `GATE_Z` 0.84 and `GATE_MAX_ERR` 0.08 (`src/model.rs`), a key passes at 20 samples only with **zero** errors, at 30-40 with at most 1, at 50 with 2, at 100 with 5. Continuous equivalent: 2.9 % (n=20), 3.8 % (n=30), 4.8 % (n=50), 5.7 % (n=100). Accuracy-only unlocking in stages 1-5 removes the speed hurdle but leaves a 94-97 % accuracy hurdle. Requirements should decide this explicitly (see Open Questions).
2. **Relief for a blocking key does not unblock it.** [S] Normal weighting means the key appears less often, so its gate counts move more slowly. It reduces annoyance, not the wait. It must alternate with raised weight rather than replace it for good.
3. **Claude will not reliably write text from very few letters.** [E] Lipogram work finds that meaning degrades steeply once more than a few percent of letter frequency is banned ([Gatsby without the "e"](https://arxiv.org/html/2505.20501v2)); models also break letter bans ([Roush et al.](https://arxiv.org/pdf/2306.15926)). [J] For the early tiers, have Claude return **topic word lists** and let the app filter them locally by unlocked charset.
4. **Getting stuck on one key is the best-documented frustration in the closest competitor.** keybr users report hours on one letter ([forum](https://groups.google.com/g/keybr/c/b4D1xFvS-48), [forum](https://groups.google.com/g/keybr/c/aY3DYV0yUj4)). Anecdotes, but consistent with the tester feedback.
5. **Not found:** a trainer that combines adaptive weakness drills, clicked interests and texts limited to unlocked letters. Topic-based AI texts alone already exist, so they are not unique by themselves.

## Feature Landscape

### Table Stakes (Users Expect These)

Only features not already built. Existing items (on-screen keyboard, statistics, weak-key drills, repeated words) are assumed.

| Feature | Why Expected | Complexity | Notes |
|---------|--------------|------------|-------|
| Targeted phase for each new key | [C] Trainers introduce keys before using them: [TIPP10](https://www.tipp10.com/doc/html/de/content/features.html) has 20 stepwise lessons; TypingClub introduces keys in a score-free step ([handbook](https://static.typingclub.com/m/edclubdocs/media/pdf/typing-jungle-handbook.pdf)) | MEDIUM | Today only `announce_stage`. Values below |
| Phase always ends (accuracy or cap) | [E/anecdote] Being stuck drives quitting (finding 4) | LOW | Cap is part of the phase, not a later add-on |
| Accuracy first for beginners | [C] TypingClub: "focus on accuracy first" and scoring weights accuracy over speed ([handbook](https://static.typingclub.com/m/edclubdocs/media/pdf/Grade9_Typing_Handbook.pdf)); [Typing.com](https://www.typing.com/blog/typing-accuracy/) says the same. [E] I found **no** controlled study comparing accuracy-first with speed-first | LOW | Stages 1-5: drop the WPM check in `char_ready` |
| Honest progress message | [J] A limit that says 8 % but behaves like 3 % reads as a bug | LOW | Show what is needed now, e.g. "noch X fehlerfreie Anschläge" or the inverted threshold. A count is clearer than a percentage |
| Blocker relief | [C] keybr's default unlock uses the *best* speed ever reached, so a key that once passed never blocks again ([source](https://github.com/aradzie/keybr.com/blob/master/packages/keybr-lesson/lib/guided.ts)) | LOW-MEDIUM | Focus is set in `app.rs` from `readiness(...).blocker` when `stage > 1` |
| Without a key: clear notice, practice unchanged | [J] A missing feature must not look broken | LOW | Settled in PROJECT.md |
| Disclosure before interests are sent | [J] Consent before new data leaves the PC | LOW | `AGENTS.md` rule must be extended first |
| Silent fallback to local text | Existing rule | LOW | Topic mode must never leave an empty screen or a wait |
| Visible end of a text, no stall between texts | [J] A "whole text" needs a start and an end | MEDIUM | Prefetch the next text while the current one runs |

### Differentiators (Competitive Advantage)

| Feature | Value Proposition | Complexity | Notes |
|---------|-------------------|------------|-------|
| Clicked topic onboarding with 1-2 follow-ups | [C] Other apps offer fixed categories ([AI-Powered Typing Practice](https://apps.apple.com/us/app/ai-powered-typing-practice/id6464156378)) or a free prompt box ([Typking](https://typking.in/ai-typing-practice), [typing-trainer](https://github.com/nickolu/typing-trainer)). Guided clicking suits people who cannot type yet | MEDIUM | [J] Show 6-10 topics, multi-select, "other suggestions" button, max 2 follow-ups, changeable later, skippable |
| Choice of text kind | Same topic, different tone | LOW | Four kinds, settled |
| Texts grow: word groups, sentences, whole texts | [J] Real words from a chosen topic from early on; answers the monotony complaint | HIGH | Hardest item (finding 3). Tiers below |
| Weak letters woven into the text, drills between texts | [C] keybr and TIPP10 adapt, but TIPP10's manual says the adaptive text often makes little sense ([parameters](https://www.tipp10.com/doc/html/de/content/parameters.html)). Readable *and* adaptive is the gap | HIGH | Treat coverage of weak letters as best effort; the drill between texts is the guarantee |
| Break or change suggestion from the error rate | [J] Answers "challenge, do not overtax"; I found no trainer documenting this (not an exhaustive check) | LOW-MEDIUM | `session.rs` already keeps a recent window of 200. Values below |
| One-time notice that AI texts can contain errors | Trust without clutter | LOW | Settled |

**On interest and learning.** [E] Personalising to interests raised situational interest and some learning results in algebra tutoring ([Walkington 2013 coverage](https://edsurge.com/news/2013-11-08-can-interest-based-personalization-deliver-better-learning-outcomes); follow-up by Bernacki and Walkington 2018). That is maths, not typing: it supports "may help people stay", not "types better".

### Anti-Features (Commonly Requested, Often Problematic)

| Feature | Why Requested | Why Problematic | Alternative |
|---------|---------------|-----------------|-------------|
| Drill one key until it is perfect | Feels thorough | Stuck users quit; contradicts the core value | Phase with a cap, then keep practising the key inside texts |
| Failing or repeating a "lesson", stars, pass/fail screens | [C] Typing.com and TypingClub use them for classrooms | Brings lessons back into a no-lessons app; public failure | Quiet progress line |
| WPM targets or red speed warnings in stages 1-5 | Visible progress | [E] Touch typing starts far slower than hunting (8 vs 18 wpm) and that gap drives relapse ([Yechiam et al. 2003](https://yeldad.net.technion.ac.il/files/2016/12/type.pdf), n=22) | Show accuracy and keys learned |
| Forced break or locked screen | "Healthy" | [J] Feels like punishment; the error signal is noisy | Dismissable suggestion |
| Blocking modal pop-ups while typing | Easy to build | Breaks flow, eats keystrokes | Inline hint between words or texts |
| Drills inside a running topic text | More drill intensity | Settled out of scope | Drill between texts |
| Free-text topics, chat | Flexibility | Settled out of scope | Clicked choices |
| Topics or new built-in texts without a key | Fairness | Settled out of scope | Notice |
| AI label or discard button on each text | Caution | Settled out of scope | One-time notice |
| Sending typed text or per-key history to get "better" texts | Personalisation | Breaks the privacy rule | Charset, weak letters and pairs, interests, text kind only |

## Recommended Values

None of these is proven for typing beginners. Make them named constants and tune with testers.

### New-key phase

| Parameter | Start value | Basis |
|-----------|-------------|-------|
| Measured on | First-try hits of the new key, last 30 occurrences | [J] matches how the gate counts |
| Exit on accuracy | at least 30 occurrences and at most 3 errors in the last 30 (90 %) | [C] Typing.com suggests 90-95 % for older learners; [J] lower end because the key is brand new |
| Cap | 100 occurrences **or** 5 minutes of active typing, whichever comes first | [J] |
| Share of the new key | about 25-35 % of characters, mixed with known keys in words where possible | [J]; tester wants words rich in the letter |
| Scope | Also for the multi-key stages (`.,`, digits); skip or adapt for stage 1 (8 keys at once) and Shift | [J] stage 1 needs its own handling |
| After a capped exit | No failure message; raised weight continues inside texts | Core value |

[S] With this rule a user at 12 % error or better usually leaves at the 30-occurrence minimum; at 18 % after about 60, with 77 % leaving by accuracy; at 25 % most reach the cap. A stricter "1 error in 20" passes only about half of users at 8 % error on any one check.

The phase exit (90 %) is deliberately looser than the unlock gate (about 94-97 %). The UI must not suggest that finishing the phase unlocks the next key.

[E] On mixing: random practice beats blocked practice in lab motor tasks, but in applied settings the advantage is small and not significant ([Czyż et al. 2024](https://pmc.ncbi.nlm.nih.gov/articles/PMC11349744)). This supports a short focused phase followed by mixed text, not a long single-key block.

The "85 % rule" ([Wilson et al. 2019](https://pmc.ncbi.nlm.nih.gov/articles/PMC6831579)) comes from models of binary classification. Do **not** use it as a typing threshold.

### Blocker relief
[J] All of the following:
- "Too long" = the same key has blocked for about 10 minutes of active typing or 150 of its own occurrences, counted across sessions.
- Relief = normal weight for about 5 active minutes, then raised again, alternating.
- The gate stays as it is; the status line keeps saying which key is open and what is missing.

This state must be derivable from the keystroke log or stored as a setting; the `keystroke` table stays append-only.

### Break suggestion
[J/S] Suggest when errors in the last 100 keystrokes reach **both** twice the session baseline and baseline + 5 points. Baseline = the first few hundred keystrokes of the session, or recent history. Ignore the minutes right after a new key appears. At most once per 15 minutes. Offer both options: short pause, or switch to a text.

[S] At a 5 % baseline this fires falsely in about 3 % of windows and catches a jump to 12.5 % about 80 % of the time (assumes independent errors; real errors cluster, so expect more false alarms). At a 3 % baseline it misses half of such jumps.

### Session and break length
- [E] Postmen learning to type did best with one 1-hour session a day and worst with two 2-hour sessions; the best group was the least satisfied ([Baddeley and Longman 1978](https://gwern.net/doc/psychology/spaced-repetition/1978-baddeley.pdf)). Spread practice out.
- [C] [HSE](https://www.hse.gov.uk/msd/dse/work-routine.htm): short frequent breaks, e.g. 5-10 minutes per hour.
- [E] Self-timed micro-breaks of about 27 s did not change error rate in a data-entry study ([Henning](https://stacks.cdc.gov/view/cdc/205111)); do not promise that a break will fix errors.
- [C] TIPP10 defaults to 5-minute lessons. [J] Suggest a pause after about 15-20 minutes of continuous practice for beginners; keep the daily goal small.

### Text tiers
[J] Stage numbers are guesses. Replace them with a measured rule: the share of Claude output (or topic words) that survives charset validation.

| Tier | Roughly from | Content | Source |
|------|--------------|---------|--------|
| 0 | stages 1-4 | No topic text; new-key phases and today's practice. Say when topic words will start | local |
| 1 | about stage 6 (`e n i r t`) | Topic words and pairs | Claude word list, filtered locally |
| 2 | about stage 11 | Short lower-case sentences | Claude, over-generate and validate |
| 3 | about stage 15-18 | Short connected texts, lower case | Claude |
| 4 | stage 25 on | Normal German with capitals and `.,` | Claude |

Before stage 24/25, German is lower case without punctuation. [J] Say once that this is intentional. `ü ä ß` arrive at stages 18-20, which also limits sentences.

## Feature Dependencies

```
[New-key phase] ──requires──> [per-key counts from the log]
[New-key phase] ──enhances──> [Accuracy-only stages 1-5]
[Accuracy-only stages 1-5] ──requires──> [Honest display]   (same code: char_ready)
[Blocker relief] ──requires──> [notion of "blocking since"]
[Break suggestion] ──requires──> [baseline + recent error rate]
[Break suggestion] ──conflicts──> [New-key phase]           (errors rise on a new key)
[Blocker relief] ──conflicts──> [New-key phase]             (both set the focus key)

[Privacy rule update + disclosure]
    └──> [Topic choice]
             └──> [Text kind]
                      └──> [Tier 1 words]
                               └──> [Tier 2 sentences]
                                        └──> [Tier 3/4 whole texts]
                                                 └──> [Drills between texts]
[New-key phase] ──> [switch to texts afterwards]
[Claude timeout + budget fixes] ──> [any topic feature]
```

### Dependency Notes

- **One focus arbiter:** new-key phase, blocker and weak keys all want to steer the text. [J] Priority: new-key phase, then relief, then blocker, then weaknesses.
- **Break vs new key:** suppress the break check during a phase, or it fires right after every new key.
- **Topic texts need the known Claude bugs fixed** (stalls, budget guard ignoring unpriced models; `.planning/codebase/CONCERNS.md`), because whole texts cost more and are waited for more visibly than single sentences. The `HashSet` order bug makes phase behaviour hard to test.
- **The offline measures do not depend on Claude** and should come first.

## MVP Definition

### Launch With (v1)
- [ ] Accuracy-only unlock in stages 1-5, with honest display
- [ ] New-key phase with accuracy exit and cap
- [ ] Blocker relief
- [ ] Break suggestion
- [ ] Privacy rule, disclosure, clicked topic and text kind, error notice, no-key notice
- [ ] Tier 1 and 2 topic texts

### Add After Validation (v1.x)
- [ ] Tier 3 and 4 whole texts: after validation pass rates at tier 2 are known
- [ ] Tuning of thresholds: after testers reach stage 6 and beyond
- [ ] A small "what did you just learn" variety, e.g. rotating topics: if testers report repetition

### Future Consideration (v2+)
- [ ] Separate, gentler first-start path for stage 1 (without new built-in texts): if stage 1 is still where people quit

## Feature Prioritization Matrix

| Feature | User Value | Implementation Cost | Priority |
|---------|------------|---------------------|----------|
| Accuracy-only stages 1-5 + honest display | HIGH | LOW | P1 |
| New-key phase with cap | HIGH | MEDIUM | P1 |
| Blocker relief | HIGH | LOW | P1 |
| Break suggestion | MEDIUM | LOW | P1 |
| Topic choice, kind, disclosure, notices | HIGH | MEDIUM | P1 |
| Tier 1-2 topic texts | HIGH | HIGH | P1 |
| Tier 3-4 whole texts, drills between | MEDIUM | HIGH | P2 |

**Priority key:** P1 must have, P2 should have, P3 later. All Active items in PROJECT.md remain in scope; P2 only means "after".

## Competitor Feature Analysis

| Feature | keybr | TIPP10 / classroom trainers | Our approach |
|---------|-------|-----------------------------|--------------|
| New key | [C] Added automatically when all keys reached target speed (default 175 chars/min); weakest key focused ([source](https://github.com/aradzie/keybr.com/blob/master/packages/keybr-lesson/lib/guided.ts)) | Fixed lesson order; TypingClub needs 1 star to advance, adjustable by teachers | Own short phase with cap, then text |
| Accuracy vs speed | Unlock code uses time per key, not error rate | Stars mix speed and accuracy | Accuracy only until stage 5 |
| Stuck key | Best-ever confidence by default; users still report being stuck | Teachers can change the requirement (TypingClub) | Cap, relief, honest message |
| Text | Pseudo-words plus real words | Lesson drills, themed free lessons | Chosen topics, growing with letters |
| Topics | Books, custom text | TIPP10: fixed themed dictations, own text | Clicked interests, Claude |
| Breaks | Not checked | Lesson time limit (TIPP10: 5 min) | Error-based suggestion |

Monkeytype is a speed test without a key progression ([features](https://www.mintlify.com/monkeytypegame/monkeytype/features), third-party mirror); it offers stop-on-error and a minimum-accuracy fail, neither of which suits beginners here.

## Open Questions for Requirements

1. **Should the unlock threshold itself be loosened?** Today one error in the first 20 occurrences delays the unlock. Options: keep (the core value then rests on phase, relief and display), or for stages 1-5 check the measured error rate at about 8 % instead of the upper bound. [J] I recommend loosening for stages 1-5; PROJECT.md neither asks for it nor excludes it.
2. **What happens in stage 1?** Eight keys at once; the single-new-key phase does not fit, and without a key the text stays thin (accepted).
3. **Does "maximum duration" also need a minimum?** [J] Yes: 30 occurrences.

## Gaps

- No study found on error thresholds, phase length or break triggers for typing beginners.
- keybr's help pages were not read; the behaviour above comes from its source.
- TypingClub and Typing.com default pass thresholds were not found.
- Validation pass rate of Claude text per stage is unmeasured; a short spike should precede planning of the text tiers.
- [E] Skilled typists leave about 1.2 % of errors uncorrected ([Dhakal et al. 2018](https://www.pokristensson.com/pubs/DhakalEtAlCHI2018.pdf)); this is not comparable to first-try error rates of beginners and was not used for thresholds.

## Sources

Linked inline. Confidence by the project's source tiers: web search and fetch results are LOW on their own and MEDIUM where checked against the primary document. Read directly: keybr source, Yechiam et al. 2003, Baddeley and Longman 1978, Dhakal et al. 2018, TIPP10 manual, TypingClub handbook, Typing.com accuracy article, this project's `src/model.rs`. Everything else rests on search summaries.

---
*Feature research for: adaptive touch-typing trainer*
*Researched: 2026-12-23*
