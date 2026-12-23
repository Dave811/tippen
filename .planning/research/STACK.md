# Stack Research

**Domain:** Adaptive German QWERTZ touch-typing trainer (Rust, egui, Windows). Adding Claude-written topic texts and a gentler beginner path to the existing app.
**Researched:** 2026-12-23
**Confidence:** HIGH for API facts and "no new crate". LOW for how well models write under a small letter set (nobody has measured it here; no live API call was made).

## Verdict

**Add no crate and upgrade nothing.** `ureq` 3.6, `serde_json`, `rusqlite`, egui 0.38 and `std::thread` + `mpsc` cover everything. The beginner-path measures are local model and UI logic with no stack impact. The work is in request shapes, local validation, per-model capability handling and the price table. (HIGH)

## Recommended Stack

### Core Technologies (all existing)

| Technology | Version | Purpose here | Why |
|------------|---------|--------------|-----|
| Messages API, `POST /v1/messages` | `anthropic-version: 2026-10-21` (current) | All three new request types | Already in `claude.rs`. No Files, Batches, tools or threads needed. (HIGH) |
| Structured outputs, `output_config.format` | GA, no beta header | Topic list, follow-up questions, word pool, texts | Parseable JSON without tool use. Forced `tool_choice` returns 400 on current Opus and Sonnet, so tools are the wrong way to get JSON. (HIGH) |
| `output_config.effort` | GA | `low` by default | Thinking cannot be turned off on Opus 5.5/5.6 and Sonnet 5.6; effort is the only cost and latency control. Their default is `medium`, so set it explicitly. (HIGH) |
| `ureq` | 3.6.0 (locked) | Blocking calls on worker threads | `RequestBuilder::config()` allows a per-request timeout (checked in the 3.6.0 source). Keep native-tls with platform roots. (HIGH) |
| `serde_json` | 1.x (locked) | Schemas via `json!`, parsing via `Value` | Three small shapes do not justify derive macros. (HIGH) |
| `rusqlite` | 0.44 (locked) | Cache topics, word pools, texts, text progress | New tables next to `claude_sentence`. A started text must survive a restart. (HIGH) |
| egui / eframe | 0.38 (locked) | Clickable topics, answers, text kind, disclosure notice | Plain buttons and selectable labels are enough. No `TextEdit` is needed for answers. (HIGH) |

### Supporting Libraries

None. Reuse what is in the code:

| Need | Existing piece |
|------|----------------|
| Charset check, lower-casing, dropping locked punctuation | `TextGen::adapt_sentence` |
| NFC for umlauts, typographic quotes and dashes | `claude::normalize` |
| Seeded choice and word-group assembly | `textgen::Rng` |

`adapt_sentence` rejects results with fewer than 10 letters. Word items need their own validator (every char in the allowed set, no length floor of 10). (HIGH)

## Request Design

### Three request types, one schema each

| Request | Sends | Schema (every object `additionalProperties: false`, all keys `required`) | Effort |
|---------|-------|--------|--------|
| Topics | Nothing about the user; optionally titles already shown | `{topics: [string]}` | `low` |
| Follow-ups | Clicked topic strings | `{questions: [{question: string, options: [string]}]}` | `low` |
| Text / word pool | Topics, clicked answers, text kind, allowed characters, weak letters and pairs | `{title: string, sentences: [string]}` or `{words: [string], groups: [string]}` | `low`; test `medium` for tight letter sets |

Schema limits to design around (HIGH):

- **Counts cannot be enforced.** Only `minItems` 0 or 1 is supported; `maxItems` is not. Ask for the count in the prompt and truncate in code.
- **Lengths are not enforced.** `maxLength` is accepted and ignored. Reject over-long button labels in code.
- **Never put interests into the schema** (`enum`, `const`, property names). Schemas are cached on the server for up to 24 h apart from the message content.
- **No sampling parameters exist for variety.** For new suggestions, send the previously shown titles and ask for different ones.
- **Answers stay clicks on Claude's own strings**, so no typed text can reach the request.

`AGENTS.md` still forbids sending interests and text kind. Extend it before the first such request, and extend `body_has_no_sampling_params` to every new body.

### Response handling

- Accept output **only** when `stop_reason == "end_turn"`. Today `parse` rejects just `refusal` and `max_tokens`; Claude 5.6 models can also return `schema_enforcement_failed` with cut or missing JSON (billed; one resend is reasonable). (HIGH)
- Read the **last** `text` block, not all of them joined. After a mid-output fallback, unfinished JSON can precede the `fallback` block. (HIGH)
- Record usage **before** validating the content, on every HTTP 200. Today a refusal or `max_tokens` returns `Err` and the billed tokens never reach the ledger. (HIGH, from `claude.rs`)

## Writing Under a Small Letter Set

This is the main technical risk. The unlock order makes it severe. Share of the built-in word list (447 unique words) typeable per stage (measured 2026-12-23):

| Stage (last letter) | 1 (home row) | 3 (n) | 5 (r) | 8 (u) | 11 (m) | 13 (b) | 16 (p) |
|---|---|---|---|---|---|---|---|
| Typeable words | 3 % | 11 % | 19 % | 38 % | 59 % | 76 % | 92 % |

Models work on tokens, not letters, so expect poor compliance when most letters are forbidden (MEDIUM, general knowledge; yield per stage is unmeasured).

**Mitigations, in order of preference:**

1. **Gate locally.** Do not ask for topic text below a threshold stage. Below it, the app practises as today. Choose thresholds from a measurement, not a guess. Starting guess: words from about stage 7, lower-case sentences from about stage 13, full texts from stage 25 (`.` and `,`). (LOW)
2. **Word stage: harvest a vocabulary once.** Ask for a large list (about 200 to 300) of topic words and two- to three-word groups in normal German, store it, and filter locally on every stage. One request serves many stages, every word shown is provably typeable, and nothing waits on the network. (MEDIUM)
3. **Name allowed and forbidden letters.** From about stage 12 the forbidden list is the shorter, clearer one. (LOW)
4. **Over-generate and filter.** Ask for roughly twice what is needed. (MEDIUM)
5. **Lower-case locally.** `adapt_sentence` already does it, so capitals never have to be the model's problem. (HIGH)
6. **One repair request** for a text with too many invalid sentences: a fresh single-turn request listing those sentences and their offending letters. Then drop what still fails or fall back to local text. Do not loop. (MEDIUM)
7. **Spike: `pattern` on the string items**, for example `^[adefjklnsö ]+$`. Structured outputs list `pattern` with character classes and `+` as supported (HIGH), so it may remove off-charset output at the source. The risk is that a constrained model emits clipped or invented words that pass the charset check (LOW, untested). There is no local spell check to catch them. Adopt only if a human read of the output says the words are real. Every charset change compiles a new grammar (extra latency; possible 429 `schema_compilation_rate_limit_exceeded` or 529).

Local validation stays mandatory whatever the prompt or schema does.

**For a readable whole text**, request an array of sentences and persist the validated text before showing it. Dropping single sentences breaks a story, so set a minimum surviving share (start at 80 %) below which the text is discarded. A persisted text is re-checked only if the allowed set shrinks (manual stage change).

**Phase 0 spike before building on any of this:** for stages 5, 8, 11, 13, 16 and each text kind, measure valid-item share, real-word quality, coherence, tokens, cost and latency, with and without `pattern`, on two or three models. It spends real money, so agree a small cap first.

## Models

The model ID is a user setting. Keep it that way.

**Default:** move `DEFAULT_MODEL` from `claude-opus-5-5` to `claude-opus-5-6` (same $4 / $20), after the spike. Opus 5.6 requires 30-day data retention. A stored user setting is unaffected. (MEDIUM) Cheaper choices are the user's decision: `claude-sonnet-5-6` ($2 / $10) and `claude-haiku-5-5` ($0.10 / $0.50). Judge them on the spike, especially Haiku under letter limits.

**Capabilities differ, so one fixed body is not safe for a free-text model ID** (HIGH):

| Field | Send for | Omit for |
|-------|----------|----------|
| `output_config.effort` | Fable/Mythos 5.x, Opus 4.5 and later, Sonnet 4.6 and later, Haiku 5.5 | Haiku 4.5 and unknown IDs |
| `fallbacks: "default"` + beta `server-side-fallback-2026-07-01` | Fable 5.x, Mythos 5.1/5.2, Opus 5 / 5.5 / 5.6, Sonnet 5.5 / 5.6 | Everything else, including Haiku |

The docs say `"default"` on a model without fallback models just runs that model, while a fallback *list* returns 400. Gating anyway costs a few lines and removes the doubt. Put price, effort and fallback support in one per-model table so they cannot drift apart. Offer the known IDs as clickable choices in settings and keep the free-text field.

**Price table gap (fix first):** `price_per_mtok` has no `claude-opus-5-6` or `claude-sonnet-5-6`. With either set, cost is unknown and the monthly budget never triggers. Add both, and make an unknown model count against the budget at a high assumed price or block. (HIGH)

With server-side fallback, top-level `usage` covers only the answering attempt. Sum `usage.iterations`, each at its model's price, for an accurate ledger. (HIGH)

## Sizing, Cost, Timeouts

**`max_tokens`:** keep 16000. It is a ceiling that includes thinking; unused headroom costs nothing, and a cut response is billed and useless. (HIGH)

**Sizes and cost per request** (LOW: estimates to be replaced by spike data):

| Request | Input / output tokens | Opus 5.5/5.6 | Sonnet 5.6 | Haiku 5.5 |
|---------|----------------------|--------------|------------|-----------|
| Topics or follow-ups | 500 / 600 | $0.014 | $0.007 | $0.0004 |
| Text of about 150 words | 800 / 1500 | $0.033 | $0.017 | $0.0008 |
| Word pool of 300 items | 800 / 3000 | $0.063 | $0.032 | $0.0016 |

A beginner types about 150 words in 5 minutes, so daily use can mean about 100 texts a month, around $3 on Opus against the current $2 default budget. Cache every text, prefetch at most one ahead, and regenerate only when the old one is used up.

**Timeouts and threading** (MEDIUM):

- Interactive requests (topics, follow-ups): 45 s per-request `timeout_global`, a spinner and a cancel button. Practice continues underneath.
- Background generation: keep 120 s. No streaming: it would add an SSE parser for text that is only used after validation.
- Do not queue interactive requests behind background ones. The single `Worker` handles one request at a time, so use a second thread.
- `ureq` calls cannot be aborted. Give each request an ID and ignore stale replies.
- `resolve_auth` runs `ant` without a time limit. Keep it off the UI thread and bound it, or it can stall the worker.

**Errors:** on 429 and 529 honour `retry-after` with a capped backoff; a spend-cap 429 has no such header and keeps failing. On 400 and 401 do not retry; show the message. Schema compilation can also cause 429 or 529. (HIGH)

**No key:** decide from `has_stored_key() || env_key_present()`. That misses `ant` sign-in users; cache one background `ant` probe if they should count.

## Prompt Caching: Do Not Use

(HIGH) These prompts are short (roughly 300 to 800 tokens; minimum cacheable length is 512 on the newest models, 4096 on Haiku 4.5), requests are usually more than 5 minutes apart, a changed `output_config.format` invalidates the cache, and a 1-hour entry costs 2x to write. Caching would save fractions of a cent or cost more. The app's own SQLite cache of generated content is what saves money.

## Installation

```bash
# Nothing to install. Cargo.toml stays unchanged.
```

## Alternatives Considered

| Recommended | Alternative | When to Use Alternative |
|-------------|-------------|-------------------------|
| Raw HTTP with `ureq` | Official `anthropic` Rust SDK (beta, 0.1+) | Only if the no-async rule were dropped. It is async-only and needs tokio. |
| Structured outputs | Strict tool use | If Claude had to call app functions. It does not. |
| Separate single-turn requests | Multi-turn conversation | If follow-ups became free dialogue, which is out of scope. |
| Non-streaming | SSE streaming | If texts grew far beyond a few hundred words or connections drop while idle. |
| One request per text | Message Batches (half price) | Bulk pre-generation where hours of delay are fine. Not worth the polling code here; fallbacks are also unavailable in batches. |
| Local validation | Spell-check crate with a German dictionary | Only if the spike shows invented words and `pattern` is still wanted. Check the dictionary licence first. |

## What NOT to Use

| Avoid | Why | Use Instead |
|-------|-----|-------------|
| `temperature`, `top_p`, `top_k` | 400 on API version 2026-10-21 | Prompt for variety; send titles to avoid |
| `thinking: disabled`, `budget_tokens`, assistant prefill, forced `tool_choice` | 400 on current models | `effort`; `output_config.format` |
| `tokio`, `reqwest`, `anthropic` crate, community SDKs | Break the no-async rule | `ureq` on `std::thread` |
| `rustls` | Breaks behind TLS-inspecting antivirus and proxies | native-tls |
| `regex`, `unicode-normalization`, `schemars`, tokenizer or retry crates | The code already does these jobs, or they are a few lines | `HashSet` check, `normalize`, `json!` |
| Embedded or local LLM | Ruled out by project convention | Claude optional, `textgen` as core |
| Web search tool for informative texts | Extra cost and latency; the decision is a one-time "may contain errors" notice | Plain generation |
| Date-suffixed model IDs | Project rule | IDs exactly as listed |

## Version Compatibility

| Item | Compatible With | Notes |
|------|-----------------|-------|
| `anthropic-version: 2026-10-21` | All models above | Current version. |
| `server-side-fallback-2026-07-01` | `fallbacks: "default"` | The older `-06-01` beta rejects `"default"`. |
| `pattern` | Structured outputs, all supported models | No lookarounds, backreferences or `\b`; keep the class escaped if punctuation is ever added. |
| `ureq` 3.6.0 | Rust 1.95+ (local toolchain 1.100.1) | No change. |

## Open Questions

- Yield and word quality per stage, model and text kind, with and without `pattern` (spike).
- Stage thresholds for words, sentences and whole texts (from the spike).
- Real token counts and latency (from the spike).
- Factual quality of informative texts at `low` effort on the cheaper models.

## Sources

Official Anthropic docs, fetched 2026-12-23 (HIGH), under `https://platform.claude.com/docs/en/`:

- `build-with-claude/structured-outputs.md`, `.../schema-rules.md`, `.../troubleshooting.md`, `.../earlier-models.md`: supported schema features, stop reasons, grammar caching
- `build-with-claude/effort.md`: supported models and defaults
- `build-with-claude/prompt-caching.md` (first 100k characters): minimums, pricing, invalidation
- `build-with-claude/refusals-and-fallback.md`, `.../server-side-fallback.md`, `.../requests.md`, `.../pricing.md`, `.../troubleshooting.md`
- `about-claude/pricing.md`: model prices
- `api/versioning.md`, `api/errors.md`

The bundled `claude-api` reference (cached 2026-12-10) gave the model lineup, the Rust SDK status and the 400 on `effort` for Haiku 4.5. Code facts come from `src/claude.rs`, `src/app.rs`, `src/textgen.rs`, `src/model.rs`, `src/corpus.rs`, `Cargo.toml` and the `ureq` 3.6.0 source. Confidence tags were assigned by source type.

---
*Stack research for: Claude topic texts and beginner path in an existing Rust typing trainer*
*Researched: 2026-12-23*
