# Pitfalls Research

**Domain:** Adaptive German QWERTZ typing trainer; adding a beginner path and Claude-written topic texts to an existing app
**Researched:** 2026-12-23
**Confidence:** HIGH for code-derived pitfalls, MEDIUM for API behaviour, LOW for anything about learners' reactions

**Evidence tags used below**

| Tag | Meaning |
|-----|---------|
| [CODE] | Read from the source, with file:line. Not reproduced by running the app unless stated. |
| [CALC] | Computed from the code's formulas or from `corpus.rs` with a throwaway script. |
| [DOC] | Official Anthropic documentation, fetched 2026-12-23. |
| [WEB-LOW] | Forum or secondary source, not authoritative. |
| [REASONING] | My inference. Thresholds tagged this way are starting values to tune, not findings. |

**Phase names used below** (phases are not numbered yet)

- **Relief**: unlock rules, blocking keys, honest display, break suggestion (offline)
- **New letter**: targeted practice phase per new letter (offline)
- **Claude setup**: consent, interest clicking, requests, cost, storage
- **Topic texts**: staged texts, validation, stream integration

## Critical Pitfalls

### Pitfall 1: Dropping the speed rule leaves the harder rule in place and creates a cliff at stage 6

**What goes wrong:**
Beginners in stages 1 to 5 stay stuck, because the error part of the gate is the strict one. It needs zero first-try misses at about 20 effective samples, at most 4.3 % at 40, 5.1 % at 63 and 5.7 % at 100. Then, at stage 6, the speed rule returns for every unlocked key at once, and a slow but accurate user is suddenly blocked on up to 13 keys.

**Why it happens:**
`readiness` checks every unlocked character, not only the newest (`src/model.rs:640-661`), and `char_ready` applies the Wilson upper bound and then 70 % of target WPM (`src/model.rs:614-636`; defaults: target 30 WPM, `src/app.rs:134`). [CODE] [CALC]

**How to avoid:**
- Define the boundary precisely: does the unlock from stage 5 to 6 need speed? Write it as a test on the current stage.
- Skip both the WPM comparison and the "noch kein Tempo gemessen" branch in the accuracy-only stages.
- At stage 6 and later, decide explicitly whether speed applies to all keys or only to keys introduced after stage 5. Applying it only to later keys avoids the cliff; if all keys are kept, show the change to the user before it bites.
- Do not assume this requirement relieves accuracy-blocked users. Pitfall 2 and the new-letter phase must cover them.

**Warning signs:**
A simulated typist at 10 WPM and 3 % errors unlocks quickly to stage 6 and then does not move. The blocker message switches from errors to "Tempo" for keys from stage 1.

**Phase to address:** Relief

---

### Pitfall 2: Blocking-key relief that never fires, or fires and never unblocks

**What goes wrong:**
Three separate failures:
1. The "blocked too long" timer keys on the current blocker. The blocker flips between keys, the timer restarts, and relief never triggers.
2. Only the `focus` bonus is removed. The key is still boosted through its weakness weight, context targets, confusion drills, `repair_words` and delayed repetitions, so nothing feels different.
3. The key is truly practised less. Gate counts only move when that key is typed, so the stale error rate stays and the block lasts longer. Falling from 20 % to the 5.7 % limit while now typing at 3 % takes about 180 further positions of that key.

**Why it happens:**
`readiness` picks the "worst" failing key on every call, with a +5 bonus for under-sampled keys (`src/model.rs:649-660`). The blocker is amplified in `with_ctx` (`src/app.rs:204-208`, `src/textgen.rs:104-107`) and again in `src/app.rs:429-436`. The gate decays per completed position of that key only (`src/model.rs:138-142`). [CODE] [CALC]

**How to avoid:**
- Track blocked duration per key, counted in that key's completed positions or in active typing time, never wall clock.
- Derive it from the keystroke log or persist it; a restart must not reset it.
- Define "normal weight" as one function applied to all amplifiers (focus, `key_w`, contexts, confusions, repair, repeats) for the relieved key.
- Give relief an end (for example a number of positions) and a minimum gap before it can start again, so the app does not flip between drill and relief.
- State in the plan that relief reduces frustration but does not open the gate. If a key must never block forever, that needs its own explicit rule.

**Warning signs:**
The same key is named in the status bar for several sessions. Share of that key in generated text barely drops under relief. Relief toggles within one session.

**Phase to address:** Relief

---

### Pitfall 3: The "honest" display becomes a moving target that contradicts the accuracy figure

**What goes wrong:**
The user sees "Genauigkeit 96 %" and is still blocked, or the allowed error rate changes while they practise ("needed 3 %", later "needed 5 %"). This looks like the app cheating.

**Why it happens:**
The two numbers measure different things. The status bar shows all counted keystrokes over the last 200, including every repeated wrong press (`src/session.rs:181-194`, `src/app.rs:906`). The gate shows one key's decayed first-try rate per completed position. The real limit depends on the sample size (`src/model.rs:154-163`). The current message also prints a fixed "max. 8 %" (`src/model.rs:627-633`). [CODE]

**How to avoid:**
- Show one actionable quantity for the blocking key, preferably "about N more clean hits needed", computed by running the real gate function forward. Never a second formula in the UI.
- If a percentage is shown, label it as first-try misses of that key.
- Add a test: the displayed N, fed as clean positions into the model, opens the gate (and N-1 does not).
- Punctuation and digits need 9, not 8, samples in practice: `min_samples` is 8, but 8 clean positions give an upper bound of 8.1 %. Make sure the display handles that. [CALC]

**Warning signs:**
The number goes up after a clean word. A tester asks why 96 % is not enough.

**Phase to address:** Relief

---

### Pitfall 4: The new-letter phase and the unlock gate disagree, and the phase is lost on restart

**What goes wrong:**
- The phase ends on "good enough" after 10 hits while the gate needs 20 or more samples, so the status bar still names the new letter as blocker and the text generator keeps drilling it. The user experiences a second, hidden phase.
- The time limit ends the phase but the letter still blocks the next unlock, so the maximum duration does not do what it promises.
- The user closes the app during the phase. On restart the phase is gone.
- A long phase reproduces the complaint it should solve: short repeated sequences are monotonous.

**Why it happens:**
The introduction today is a one-off list of priority tokens created only at the moment of unlock (`src/app.rs:283-319`), held in memory, and discarded by `regenerate_upcoming` (stage change or model switch, `src/app.rs:326-339`). There is no phase state. [CODE]

**How to avoid:**
- Make the phase a persisted state (stage plus progress), and a generator mode, not a longer priority queue.
- Define "good enough" on the same first-try data as the gate, with a minimum number of positions (at least 15 to 20 [REASONING]), and define the maximum in active time or keystrokes.
- Decide and document what happens after a timeout: the letter remains in texts at raised weight and still counts for the gate; after N positions the blocking-key relief applies.
- Little material exists for some letters: `corpus.rs` adds 0 words at `y` and `q`, 1 at `x`, 5 at `ß`, 6 at `v`, so these phases are almost only letter sequences. Keep them short. [CALC]
- Define behaviour for stages that are not one letter: Shift has no characters and gets no introduction today; `.,`, digits and bracket stages add several.
- If the phase narrows the character set, fix the candidate cache first: it is keyed on set size only (`src/textgen.rs:249-254`), so two different sets of equal size reuse stale words.

**Warning signs:**
"Neue Taste" hint disappears but the same letter stays the blocker. Phase length in a simulation exceeds a few minutes at 10 WPM. Existing users get a phase for a letter they have typed for weeks.

**Phase to address:** New letter

---

### Pitfall 5: Break suggestions fire on noise or on the app's own difficulty changes

**What goes wrong:**
The app says "take a break" right after a new letter, during the drill phase, when a harder text starts, at warm-up, or immediately after the user returns from a break. A beginner reads this as "you are doing badly".

**Why it happens:**
- With a 5 % error rate and 50 keystrokes, one standard error is about 3 points, so a rise from 5 % to 10 % happens by chance regularly. Checked after every word, a simple threshold will eventually fire. [CALC] [REASONING]
- Error rate depends on the material. New letters, contrast drills, pseudo words, capitals and punctuation all raise it without any fatigue.
- `recent` (the 200-keystroke window) is **not** cleared by `new_session` (`src/session.rs:96-104`), so errors from before a 5-minute break are still in it afterwards. [CODE]
- One wrong position can add several errors, while typing on past a mistake adds none (`src/session.rs:246-280`). [CODE]

**How to avoid:**
- Build a separate detector on first-try outcomes per position, not on `accuracy_recent`.
- Compare against this session's own earlier baseline; reset on new session, stage change and phase start; ignore the new letter and the first few minutes.
- Require all of: enough positions in both windows (about 150 to 200), an absolute rise (at least 4 points) and a relative one (at least 1.5 times), sustained over two consecutive windows. [REASONING]
- At most one suggestion per session, with a cooldown; non-modal, dismissible, never blocks or interrupts typing. Word it as an offer ("Pause oder etwas anderes?"), not a verdict.
- Test with a seeded constant-error typist over many sessions: the false alarm rate must be measured, not assumed. Then test a planted rise to confirm it still fires.
- I found no validated threshold for this. Fatigue-from-keystrokes research is lab work or deep models and does not transfer. [WEB-LOW]

**Warning signs:**
Suggestions cluster after unlocks. A suggestion appears within the first minutes of a session.

**Phase to address:** Relief (revisit after New letter, which adds a new source of false alarms)

---

### Pitfall 6: The existing sentence filter silently destroys topic texts

**What goes wrong:**
- "Words and word groups first" never appears: `adapt_sentence` rejects anything with fewer than 10 letters.
- Stories have holes: sentences are validated one by one and the failing ones dropped, so the rest no longer makes sense.
- Words are corrupted: a locked hyphen is deleted and the parts are joined ("E-Mail" becomes "EMail", lower-cased to "email").
- Before punctuation unlocks, stripped sentences run into each other as one long line of lower-case words.

**Why it happens:**
The filter was built for independent practice sentences (`src/textgen.rs:233-247`), and `claude_tick` keeps whatever subset passes (`src/app.rs:459-462`). [CODE] At 90 % pass rate per sentence, a 10-sentence text survives intact only about 35 % of the time. [CALC]

**How to avoid:**
- Give topic texts their own validator and their own data type (ordered text of units). The unit of acceptance is the whole text, or the failing sentence is regenerated before the text is offered.
- Separate rules per step: word groups (no 10-letter minimum), lower-case sentences, full texts.
- Reject, do not strip, anything that changes a word (internal hyphen, apostrophe).
- Keep a visible boundary between sentences while `.` is locked.
- Re-validate at display time, not only at receipt: a manual stage decrease makes cached texts invalid.

**Warning signs:**
"x von y Sätzen übernommen" below 100 % for story requests. Sentences starting with "dann" or "er" with no antecedent.

**Phase to address:** Topic texts

---

### Pitfall 7: High rejection turns into a paid retry loop, and failed requests are invisible to the budget

**What goes wrong:**
Money is spent with little or nothing to show, mostly in early stages, and the monthly limit reports less than the real bill.

**Why it happens:**
- While fewer than 10 sentences are usable, a new request follows 20 s after any reply that yielded at least one; only a zero yield waits 600 s (`src/app.rs:468-489`). A 1-of-20 yield therefore repeats at full speed. [CODE]
- `parse` returns an error for `refusal`, `max_tokens` and unreadable JSON before reading `usage` (`src/claude.rs:265-285`), so billed tokens are not recorded. These errors retry every 300 s. A `max_tokens` cut at 16,000 output tokens on Opus 5.5 is about $0.32 each. [CODE] [DOC pricing: Opus 5.5 $4/$20 per MTok, matches the table in code]
- Thinking cannot be turned off on Opus 5.5 and bills as output; effort is the only control. [DOC]
- With `fallbacks: "default"`, declined attempts are listed in `usage.iterations`, which the app does not read. [DOC]
- Known bug: models without a price entry bypass the budget (CONCERNS.md).

**How to avoid:**
- Record usage from every response that carries it, before judging the content. Fix the unknown-price bypass in the same work.
- Track yield per (stage, kind). Back off exponentially on low yield; cap requests per day and per unlocked stage; stop asking for a form that the current letters cannot support.
- Request on demand with a small lookahead (next text or two), not "until 10".
- Set the minimum stage per form from data: with built-in sentences as a sample, 75 % of letters are locked at stage 1, 40 % at stage 4, 27 % at stage 6, 9 % at stage 11. An English lipogram study found meaning degrades steadily as more letters are excluded and collapses past roughly 40 % of character frequency. [CALC] [WEB-LOW, different task and models]
- Spike a `pattern` constraint in the JSON schema (for example `^[...]*$` built from the unlocked set). Structured outputs support `pattern` with simple regexes [DOC], and on 5.5 and earlier models the schema is compiled to a grammar. It can remove charset violations, but it cannot make the text good: the model may answer with non-words or transliterations. Also verify non-ASCII classes, the per-stage grammar compile delay, and behaviour on the other models a user can type into the settings. None of this is verified for this use.
- Before committing to stage thresholds, run a small offline harness: N requests per stage and kind, report pass rate, cost and latency, and read the output.

**Warning signs:**
Usage rows seconds apart; `kept` far below `sentences`; Console bill higher than the in-app figure.

**Phase to address:** Claude setup (recording, backoff, budget); Topic texts (yield per stage, `pattern` spike)

---

### Pitfall 8: Text that passes the charset check but is wrong German or wrong facts

**What goes wrong:**
- Transliteration: "ueber", "fuer", "maedchen" while `ü` and `ä` are locked (stages 18 and 19), "strasse" or "heiss" while `ß` is locked (stage 20). All characters are legal, the spelling is not.
- Invented or bent words, telegraphese without articles, odd inflections chosen only because the right one needs a locked letter.
- Informative texts that are false because the correct term was unavailable and the model substituted a near one. Numbers cannot be typed before stage 28, so quantities get vague or wrong.
- A beginner copies a misspelling many times.

**Why it happens:**
The only local check is the character set. The current prompt asks for correct grammar and also "as often as possible" the weak letters (`src/claude.rs:176-190`), which pushes toward tongue-twisters. [CODE] [REASONING]

**How to avoid:**
- Prompt: never replace umlauts or ß; choose a different word instead. Prefer fewer sentences over forced ones. Quality ranks above letter density.
- Cheap local heuristic: while ä, ö, ü or ß is locked, flag "ae", "ue", "ss" words against a short list of common offenders; do not blanket-reject (those sequences are often legitimate).
- Start informative texts later than word groups and stories (a high letter coverage, around stage 14 or higher [REASONING]).
- Ask for general, stable knowledge; no figures, dates, named people, or health and ergonomics claims.
- Keep the decided one-time notice. It is not a quality measure.
- Human review of sample output per stage and kind before fixing thresholds.

**Warning signs:**
"ae/oe/ue" in accepted text; sentences a native speaker would not say; same stock filler words in every sentence.

**Phase to address:** Topic texts

---

### Pitfall 9: A "running text" gets interrupted, or cannot be resumed

**What goes wrong:**
Repair words, delayed repetitions or new-key drills appear between two sentences of a story. Or the story vanishes when the user changes a setting, or restarts in the middle after closing the app.

**Why it happens:**
The unit the stream protects is one sentence (`Stream.open`, `queue_sentence`; `src/stream.rs:108-122`, `167-201`). Between sentences, priority tokens come first. `try_unlock` pushes introduction tokens to the front on any finished word (`src/app.rs:271-319`). `regenerate_upcoming` clears the queue. A sentence is deleted from the database when its first word is typed (`src/app.rs:421-423`), and position is not stored. [CODE]

**How to avoid:**
- Introduce a text-level lock in `Stream` with the same tests as today's sentence lock: mistake, retarget, unlock and due repetition during a text must all wait.
- Queue (do not drop) repairs and unlock announcements until the text ends; cap the backlog so the user is not buried in drills afterwards.
- Persist text id and sentence position; mark the text consumed at the end, not at the first word.
- Keep texts short (a few sentences). A long uninterrupted text delays the weak-letter training and the new-letter phase.
- Provide one way out of a disliked or unreadable text (finishing on stage change is enough; no discard button, per scope).

**Warning signs:**
Hint changes from the topic to "Wiederholung" mid-text. Stories start at sentence 2.

**Phase to address:** Topic texts

---

### Pitfall 10: Storage and cache: no migration, no topic on cached sentences, repeats

**What goes wrong:**
- A new column (topic, kind, order) is added to `CREATE TABLE IF NOT EXISTS claude_sentence`. On existing databases nothing changes, inserts and selects fail, and both are swallowed, so Claude text just silently stops.
- After changing interests, old-topic and old single sentences keep appearing and count toward "enough in stock".
- The same three openings and facts return, because each request is stateless with the same topic and nearly the same letters.

**Why it happens:**
There is no `user_version` (`src/storage.rs:78-119`); read and write errors are ignored (`src/storage.rs:181-202`); the pool has only `id, text, created`; `add_sentences` does not deduplicate. [CODE]

**How to avoid:**
- Add schema versioning first, or use new tables for topic texts. Test opening a database created by the current version. Never alter the `keystroke` rows.
- Tag cached texts with topic, kind and stage; invalidate or deprioritise on interest change.
- Vary requests locally (rotate clicked sub-topics, angle, kind) using the seeded RNG; remember hashes of served sentences and reject duplicates. Do not send history to the API: that widens what is transmitted.
- Offline or budget exhausted: show which fallback is active. Cached texts stop containing the newest letter as stages advance.

**Warning signs:**
Pool count is 0 after upgrade although requests succeed. A user recognises a text.

**Phase to address:** Claude setup

---

### Pitfall 11: Privacy wording and consent that do not match what is sent

**What goes wrong:**
The settings text still says only characters and weak letters are sent (`src/app.rs`, `claude_settings`, lines 679-688) after interests are added. Users who already enabled Claude get interests sent without seeing the notice. The notice promises more than is true ("anonymous", "not stored").

**Why it happens:**
The rule is stated in four places: `AGENTS.md`, `src/claude.rs:5-6`, the settings text, and the request code. [CODE]

**How to avoid:**
- Update all four in the change that first adds interests to a request; `AGENTS.md` before that.
- Gate on a stored consent version, checked at the point where the request is built, so no path (background refill, follow-up question, retry) can skip it. Re-ask if the field list grows.
- Say what, to whom and on whose account: unlocked characters, weak letters and pairs, chosen interests and text kind go to Anthropic with the user's key; never typed text. Weak letters are derived from typing and should stay listed.
- Retention: standard API inputs and outputs are deleted within 30 days, with exceptions (usage-policy violations, legal requirements); retained data is not used for training without express permission. [DOC] Do not write "nothing is stored". Structured-output schemas are cached up to 24 hours, so keep interests in the message, never in the schema. [DOC]
- Interests are clicked from Claude-suggested options: tell the model not to offer health, religion, politics or sexuality, and do not let option text carry anything about the user beyond the choice.
- Add a test on the request body: only the allowed fields appear.

**Warning signs:**
A request is sent on a fresh profile before the notice was shown. A grep for "nur die freigeschalteten Zeichen" still matches.

**Phase to address:** Claude setup

---

### Pitfall 12: Topic texts starve the gate and bend the weakness data

**What goes wrong:**
During uninterrupted texts the new or blocking letter hardly occurs, so its error bound does not improve and unlocking stalls. Reading content makes in-word pauses longer, so keys look slow. Familiar topic words look like improvement. Weak-pair lists then reflect the topic's vocabulary.

**Why it happens:**
Gate counts move only when a key is typed (`src/model.rs:138-142`, `295`); natural German rarely uses some new letters; latencies up to 2.5 s count (`src/model.rs:50`, `src/session.rs:281-288`). The keystroke log has no field saying which kind of text a key came from (`src/storage.rs:90-103`). [CODE] [REASONING]

**How to avoid:**
- Alternate texts and drills on a measured budget: after each text, check how often the focus letters occurred and size the drill accordingly.
- Count the new letter's and blocker's occurrences in an accepted text; prefer cached texts that contain them.
- Do not filter keystrokes out of the model; first measure. If later analysis needs the text kind, store it beside the log (additive), not by rewriting rows.
- Compare error rate and latency between drill and text on a copy of the database before tuning anything.

**Warning signs:**
Stage progress per active minute drops after enabling topics. Weak keys change abruptly with the topic.

**Phase to address:** Topic texts

---

### Pitfall 13: Interactive setup waits behind background requests, and offline cases show nothing

**What goes wrong:**
The user clicks "topics" and sees nothing for a long time, or forever. Without a key, with a wrong key, offline or over budget, the screen is empty or the app silently behaves as before.

**Why it happens:**
One worker processes requests in order, non-streaming, with a 120 s timeout (`src/claude.rs:65-83`, `228-242`); the `ant` sign-in subprocess has no timeout at all (`src/claude.rs:114-122`, CONCERNS.md). The only error surface is a status line in settings. `has_stored_key`/`env_key_present` do not cover the `ant` sign-in path, so using them to decide "no key" mislabels those users. [CODE]

**How to avoid:**
- Separate channel or thread for interactive questions; spinner, cancel, and typing stays available throughout.
- Fix the subprocess timeout before adding any interactive call.
- Define one visible message each for: no key, rejected key, offline, refused, budget reached. Without a key: the decided notice, once, not at every start.
- Cap topic questions at the decided one or two.
- Never make onboarding a blocking first-run screen.

**Warning signs:**
"Erzeuge neue Sätze …" that never ends; setup tried with network off shows no message.

**Phase to address:** Claude setup

## Changes for Existing Users

| Risk | Why [CODE] | Prevention | Phase |
|------|------------|------------|-------|
| Stage number changes meaning | `stage` is a bare index into `STAGES` (`src/app.rs:133`) | Do not insert or reorder stages | All |
| One unlock per word in a row | A user who lowered the stage by hand has data for later keys; the looser rule opens them immediately | Test with stage 2 and a long history; decide whether a new-letter phase applies to known keys (it should not) | Relief, New letter |
| Instant relief on upgrade | A long-standing blocker already exceeds any history-derived threshold | Acceptable if intended; make it a conscious choice and show why practice changed | Relief |
| Surprise phase or onboarding after update | A missing setting read as "not done yet" | Missing setting means "already done" for stages already reached; offer topics, do not force them | New letter, Claude setup |
| Consent assumed from `claude_enabled` | Old opt-in covered less data | New consent before interests are sent | Claude setup |
| Old cached sentences | No topic tag | Treat as untagged; drop or use only between texts | Claude setup |
| Testing damages real history | App writes to `%APPDATA%\tippen` without `TIPPEN_DB` | Always test with a copy | All |

## Technical Debt Patterns

| Shortcut | Immediate Benefit | Long-term Cost | When Acceptable |
|----------|-------------------|----------------|-----------------|
| Put topic sentences into the existing sentence pool | No new schema or stream code | Holes in stories, interruptions, stale topics | Never for stories; acceptable for independent word groups |
| Keep phase, relief and break state in memory only | Less code | Restart resets them; behaviour looks random | Break cooldown only |
| Thresholds as literals in `app.rs` | Fast | `app.rs` has no tests (CONCERNS.md); rules cannot be simulated | Never: put phase, relief and break logic in testable modules |
| New flags added to `App` | Fast | Phase, text lock, relief and break interact | Never beyond a trivial flag; define one practice state (drill, new letter, text) |
| Generator tests that rely on exact seeded output | Easy asserts | `HashSet` order makes output differ between runs (CONCERNS.md) | Only after sorting `allowed` |

## Integration Gotchas

| Integration | Common Mistake | Correct Approach |
|-------------|----------------|------------------|
| Structured outputs | Expecting `maxItems` or `maxLength` to limit output | Only `minItems` 0 or 1 is supported; `maxLength` is not enforced; check locally [DOC] |
| Structured outputs | Parsing any 200 response | Parse only on `end_turn`; newer models can return `schema_enforcement_failed` [DOC] |
| Refusals | Treating as HTTP error | It is HTTP 200 with `stop_reason: "refusal"`, and can be billed [DOC] |
| Fallback | Assuming a schema request always falls back | With a schema, a refusal can stand [DOC] |
| Model setting | Assuming every typed model ID behaves alike | Effort support, `pattern` enforcement, price and data retention differ (Fable, Mythos and Opus 5.6 require 30-day retention) [DOC] |

## Performance Traps

| Trap | Symptoms | Prevention | When It Breaks |
|------|----------|------------|----------------|
| Running a break detector or "N more hits" forward simulation on every frame | UI stutter | Compute on word completion, cache | Immediately if done in `status_bar`, which already calls `readiness` per frame |
| Deriving blocked duration by replaying the log each time | Slow unlock or start | Update incrementally in `observe` | Large histories |
| Re-adapting the whole text pool per token | Lag with a large pool | Index by stage at insert | Hundreds of cached sentences |

## UX Pitfalls

| Pitfall | User Impact | Better Approach |
|---------|-------------|-----------------|
| Topic setup offered at stage 1 with no visible result | "The AI does nothing" | Say from which letter texts start and show progress toward it |
| Lower-case nouns without explanation | Looks like errors in the text | One line until Shift unlocks |
| Relief or phase changes the text with no explanation | App feels erratic | Short hint in the existing hint slot |
| Several banners and notices at once (unlock, AI errors, break) | Ignored or annoying | One message at a time, break suggestion lowest priority |

## "Looks Done But Isn't" Checklist

- [ ] **Accuracy-only stages:** check the unlock from stage 5 to 6 and the first word at stage 6 with a slow typist.
- [ ] **Blocking-key relief:** measure the key's share in generated text with and without relief; restart mid-relief.
- [ ] **Honest display:** feed exactly the shown number of clean hits; the gate opens.
- [ ] **New-letter phase:** restart mid-phase; time out; stage set by hand; Shift and multi-character stages; `q` and `y`.
- [ ] **Break suggestion:** simulated constant-error typist gives (nearly) no alarms; return after 10 minutes gives none.
- [ ] **Topic texts:** make a mistake, unlock a key and have a repetition fall due inside a text; restart inside a text.
- [ ] **Topic setup:** fresh profile with no key, wrong key, network off, budget 0.
- [ ] **Upgrade:** open a database from the current release; existing cached sentences and usage still load.
- [ ] **Consent:** no request containing interests before acknowledgement, including for `claude_enabled=1` profiles.
- [ ] **Budget:** a refusal and a truncated response appear in usage.

## Recovery Strategies

| Pitfall | Recovery Cost | Recovery Steps |
|---------|---------------|----------------|
| Gate too loose or too strict after release | LOW | The model is rebuilt from the log, so constants can be changed; the stored `stage` is not rebuilt, users may need to lower it |
| Bad cached texts | LOW | Delete cached topic rows (not the keystroke log) |
| Schema mistake on user databases | MEDIUM | Ship a versioned migration; keystroke data must be untouched |
| Retry loop spent money | MEDIUM | Not refundable by the app; lower default cadence and cap |
| Misspellings already typed | LOW | Model learns keys, not spelling; fix prompt and checks |
| Data sent without consent | HIGH | Cannot be recalled; prevent with a test |

## Pitfall-to-Phase Mapping

| Pitfall | Prevention Phase | Verification |
|---------|------------------|--------------|
| 1 Speed cliff and unchanged error bar | Relief | Simulated slow typist across stages 1 to 8 |
| 2 Relief ineffective or oscillating | Relief | Share test, per-key duration test, restart test |
| 3 Contradictory display | Relief | Forward-simulation test of the shown number |
| 4 Phase versus gate, lost state | New letter | State persistence and timeout tests |
| 5 False break alarms | Relief, recheck after New letter | False-alarm rate in seeded simulation |
| 6 Filter destroys texts | Topic texts | Validator tests per step |
| 7 Cost loop, unrecorded usage | Claude setup, Topic texts | Tests on refusal and truncation; yield harness |
| 8 Wrong German or facts | Topic texts | Manual review of samples per stage and kind |
| 9 Interrupted or lost text | Topic texts | Stream tests like `started_sentence_survives_retarget` |
| 10 Migration, stale cache, repeats | Claude setup | Old-database test, dedup test |
| 11 Privacy mismatch | Claude setup | Request-body and consent-gate tests |
| 12 Data skew, starved gate | Topic texts | Stage progress and focus-letter counts on a DB copy |
| 13 Hanging setup, silent offline | Claude setup | Manual runs for each failure case |

**Ordering note:** Relief and New letter share the gate and need no network; do them first. They serve the core value and users without a key. Claude setup must precede Topic texts. Topic texts is the phase most likely to need its own research (yield, `pattern`, German quality per stage).

## Open Questions

- Real acceptance rate, latency and cost per stage and text kind: not measured. No API calls were made for this research.
- Whether `pattern` with German letters is enforced well enough to help, and what it does to text quality.
- How often beginners' real data would trigger the proposed break thresholds.
- Lowest stage at which each text form is worth reading; needs human judgement on samples.

## Sources

Official documentation [DOC], fetched 2026-12-23 (the GSD confidence seam rates any fetched page LOW; these are primary sources):
- https://platform.claude.com/docs/en/build-with-claude/structured-outputs and its `schema-rules`, `troubleshooting`, `earlier-models` pages
- https://platform.claude.com/docs/en/about-claude/pricing
- https://platform.claude.com/docs/en/build-with-claude/effort
- https://platform.claude.com/docs/en/build-with-claude/refusals-and-fallback and `server-side-fallback/responses`
- https://platform.claude.com/docs/en/manage-claude/api-and-data-retention
- https://privacy.claude.com/en/articles/7996866-how-long-do-you-store-my-organization-s-data

Secondary [WEB-LOW]:
- https://arxiv.org/html/2505.20501v2 (lipogram generation; English, other models)
- https://groups.google.com/g/keybr/c/b4D1xFvS-48 and https://groups.google.com/g/keybr/c/aY3DYV0yUj4 (users stuck on one letter in a comparable trainer; titles and search summary only)
- https://pmc.ncbi.nlm.nih.gov/articles/PMC11041424/ (keystroke fatigue detection; search summary only)

Project sources [CODE]: `src/model.rs`, `src/textgen.rs`, `src/stream.rs`, `src/session.rs`, `src/claude.rs`, `src/app.rs`, `src/storage.rs`, `src/corpus.rs`, `.planning/codebase/CONCERNS.md`.

---
*Pitfalls research for: adaptive German typing trainer, beginner path and topic texts*
*Researched: 2026-12-23*
