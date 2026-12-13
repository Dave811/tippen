# Stack Research

**Domain:** AI-assisted adaptive touch-typing trainer (German QWERTZ), Rust desktop app, Windows 11, single user, offline-first
**Researched:** 2026-12-13
**Overall confidence:** MEDIUM-HIGH (crate versions verified against crates.io on 2026-12-13; architecture claims about Win32/winit verified from docs/source where noted; items marked "verify in spike" need a hands-on test)

## TL;DR (prescriptive decisions)

| Decision | Choice | Confidence |
|----------|--------|------------|
| GUI | **egui + eframe 0.38** (wgpu backend, default) + **egui_plot 0.39** | HIGH |
| Keystroke capture | **Do NOT use the GUI toolkit's keyboard events for timing.** Dedicated Win32 **Raw Input thread** (`windows` 0.101) stamping `Instant::now()` on receipt, plus a **static QWERTZ scancode table** as single source of truth (typed char, finger map, on-screen keyboard) | MEDIUM-HIGH (design is sound; AltGr/raw-input quirks need a Phase-0 spike) |
| Persistence | **SQLite via rusqlite 0.44 (`bundled`)** + rusqlite_migration 2.9; append-only keystroke log + derived aggregates | HIGH |
| Adaptive model | **Plain Rust** (EWMA / Beta-posterior stats + Thompson-style sampling via rand 0.10 / rand_distr 0.6). No ML framework | HIGH |
| Local text generation | **Constrained corpus selection (words + real sentences) as the engine, plus a tiny char-level n-gram generator for the "Buchstabenfolgen" tier. NO embedded LLM in v1.** LLM = optional later plug-in behind a `TextSource` trait | MEDIUM-HIGH (reasoned recommendation, not benchmarked) |
| Corpus | Tatoeba German (CC BY 2.0 FR) + Leipzig Corpora German (terms say CC BY, verify) -> own build tool -> compact `postcard`+`zstd` blob | MEDIUM (license wording to re-verify at build time) |
| Claude API | **No official Rust SDK exists** (verified). Hand-written client: **ureq 3.6** (blocking, rustls) + serde_json, in a worker thread, header `anthropic-version: 2026-10-21` | HIGH (SDK absence), MEDIUM (exact request shape, check docs at implementation) |
| Async runtime | **None.** No tokio. Threads + channels | HIGH |

---

## Recommended Stack

### Core Technologies

| Technology | Version | Purpose | Why Recommended |
|------------|---------|---------|-----------------|
| Rust (stable) | 1.100.1 (2026-11-25); eframe 0.38 MSRV is **1.95** | Language / toolchain | User requirement. **Rust is NOT installed on the dev machine** (no `~/.cargo`, no `rustc`); install via rustup, target `x86_64-pc-windows-msvc`. VS Build Tools 2026 is already present (detected via vswhere). Use edition 2024. |
| egui + eframe | **0.38.0** (2026-12-01) | GUI: typing view, on-screen keyboard, stats screens | Fastest path to a polished custom-drawn UI in pure Rust. Immediate mode + `Painter` is ideal for a custom-drawn keyboard (per-key rect, finger colour, heatmap overlay) and per-character coloured text. Reactive repaint (only on input/`request_repaint`) keeps idle CPU ~0. Default features in 0.38 already include wgpu 30, winit 0.30.13, accesskit, default_fonts (covers ä ö ü ß). |
| egui_plot | **0.39.0** (compatible with egui ^0.38 - the numbering differs, verified via crates.io deps) | WPM/accuracy history, interval histograms | Maintained by the egui org; line + bar charts cover the needed stats. Heatmap is NOT in egui_plot: draw it yourself on the keyboard widget (that is what the user wants anyway). |
| windows (windows-rs) | **0.101.0** (MSRV 1.85) | Raw Input thread, foreground-window check, keyboard-layout check | Official Microsoft bindings. Needed features (confirm at implementation): `Win32_Foundation`, `Win32_UI_Input`, `Win32_UI_Input_KeyboardAndMouse`, `Win32_UI_WindowsAndMessaging`, `Win32_System_Threading`. |
| rusqlite | **0.44.0** (MSRV 1.89), feature `bundled` | Local persistence | See "Persistence" below. SQL is the right tool for stats charts/aggregations; bundled SQLite means no system DLL. |
| rusqlite_migration | **2.9.0** | Schema versioning | Tiny, rusqlite-native; the schema WILL evolve through the phases. |
| ureq | **3.6.0** (default features: `rustls`, `gzip`) | Optional Claude API client | Blocking, small, no async runtime. One request every N minutes from a worker thread does not justify tokio+reqwest. |
| serde + serde_json | 1.0.230 / 1.0.157 | (De)serialize API JSON and settings blobs | Standard. |

### Input capture (the critical subsystem)

**Finding (HIGH, verified from egui-winit/eframe source and winit PR status):**
1. `egui::Event` carries **no per-event timestamp**; `RawInput` has only a frame-level time. eframe offers **no hook on raw winit events** (only `App::raw_input_hook`, which runs after conversion).
2. **winit 0.30.x (stable) provides no event timestamps** on any platform. PR rust-windowing/winit#4562 (adds `timestamp: Instant`) is still an *open draft* as of 2026-07 with merge conflicts and no milestone; on Windows it would merely call `Instant::now()` in `WindowProc` anyway. Do not plan on it.
3. egui-winit maps `Key::Dead(_)` to `None` (no composition logic of its own) and suppresses `Event::Text` whenever Ctrl is held. On Windows, AltGr is delivered as Ctrl+Alt, so **AltGr characters (@ € { } [ ] \ | ~) are at risk of being swallowed** depending on how winit reports modifiers (not confirmed either way - another reason to bypass).
4. The UI thread blocks in present/vsync (up to ~16 ms @ 60 Hz); keys queued during that window would get late stamps if stamped at frame time.

**Therefore: capture is decoupled from the GUI toolkit.**

```
 Win32 Raw Input thread (own message-only HWND, RIDEV_INPUTSINK, WM_INPUT)
   on each keyboard WM_INPUT:  t = Instant::now()   (std Instant = QueryPerformanceCounter on Windows)
   drop if GetForegroundWindow's process id != our pid     (privacy: never record other apps)
   track make/break + modifier state (LShift 0x2A, RShift 0x36, RAlt = AltGr; discard the fake LCtrl that precedes AltGr)
   scancode(+E0 flag) + modifiers  --static QWERTZ table-->  KeyEvent { t, scancode, ch: Option<char>, dead: bool, down/up }
   send over std::sync::mpsc  +  egui::Context::request_repaint()   (thread-safe)
 UI thread: drains channel each frame; egui never sees typing as text input.
```

| Piece | Choice | Why |
|-------|--------|-----|
| Source of key identity | WM_INPUT `RAWKEYBOARD` (MakeCode + Flags RI_KEY_E0/BREAK) | Hardware scancode = physical key = exactly what a finger-mapping trainer needs; layout-independent; no dead-key state corruption of other apps. |
| Timestamp | `std::time::Instant::now()` at WM_INPUT receipt on a dedicated thread | Sub-millisecond vs. dispatch; immune to UI frame blocking. Do NOT use `GetMessageTime` (ms tick, historically ~16 ms coarse) or WH_KEYBOARD_LL (hook timeouts, AV keylogger heuristics, global). Residual error = USB HID polling (1-8 ms), unavoidable and irrelevant vs. human variance. |
| Char translation | **Static German-QWERTZ table**: scancode x {base, Shift, AltGr} -> char. Dead keys (^ ´ `) are marked `Dead`; `Dead` + `Space` yields the literal char (document: trainer teaches exactly that sequence) | Layout is fixed to QWERTZ by project scope. Deterministic, unit-testable, no `ToUnicodeEx` side effects. The same table drives: on-screen keyboard geometry, finger assignment, and "which key/modifier produces target char X". |
| Layout guard | On start and on `WM_INPUTLANGCHANGE`/focus: `GetKeyboardLayout` LANGID must be 0x0407 (de-DE); otherwise show a banner | The static-table approach is only valid on a German layout; fail loudly instead of recording garbage. |
| Escape hatch | Keep a `KeySource` trait (`RawInputSource`, `WinitFallbackSource`) | If the Phase-0 spike shows raw input problems, fall back to `egui` events with frame-level stamps (acceptable for 200-600 ms inter-key intervals) without touching the model. |

**Phase-0 spike (must precede phase planning of input):** (a) confirm raw input reports AltGr as RAlt(E0 0x38) with/without a fake LCtrl 0x1D; (b) inject keys with `SendInput` and compare raw-thread stamps vs. egui-frame stamps to quantify jitter; (c) confirm Dead+Space and Dead+vowel behavior; (d) confirm Caps Lock / key-repeat (ignore make codes while key already down). Confidence that the design works: MEDIUM-HIGH; these are empirical details, not feasibility risks.

### Persistence

| Technology | Version | Purpose | Why |
|------------|---------|---------|-----|
| SQLite (rusqlite `bundled`) | 0.44.0 | One DB file in `%APPDATA%\tippen\` | Queryable history for charts (WPM over time, per-key error rates) via plain SQL; crash-safe (WAL); single file backup; no server. |
| Schema shape | - | - | **Append-only `keystroke` table** (session_id, seq, t_us since session start, expected_char, typed_char, scancode, mods, is_correct) is the ground truth; **derived tables** (`key_stats`, `bigram_stats`, `trigram_stats`, `session_summary`, `daily_summary`, `unlock_state`, `settings`) are recomputable from it. Rationale: the weakness-model algorithm WILL be revised; with raw events kept you can re-derive state instead of losing history. ~10 chars/s x 1 h/day = ~13 MB/yr: trivial. |
| directories | 6.0.0 | `ProjectDirs` -> `%APPDATA%` paths | Standard, tiny. |
| jiff | 1.1.1 | Local-date logic for daily goal + streak (DST/timezone-correct) | Modern API, tz-aware; chrono 0.4.46 also fine. Streak bugs around midnight/DST are a classic pitfall - use a real date library, store local date strings. |

Writes: one dedicated persistence thread receiving batched events; flush per N keystrokes + at line end + on exit (never block the UI/input thread on disk).

### Adaptive weakness model (local "AI")

**Plain Rust, no ML framework.** Volume is tiny (tens of keys, hundreds of bigrams), updates are closed-form, and explainability ("why did it give me *ck*?") is a product feature.

| Library | Version | Purpose | When to Use |
|---------|---------|---------|-------------|
| rand | 0.10.5 | RNG | Weighted sampling of text candidates |
| rand_distr | 0.6.0 (requires rand ^0.10 - verified) | `Beta` distribution | Thompson-sampling over "which weakness to drill next" (explore/exploit without hand-tuned schedules) |
| rand_chacha | 0.10.0 | Seeded deterministic RNG | Reproducible tests of the text selector |

Model sketch (informs ARCHITECTURE, not a library choice): per key / bigram / trigram keep (a) error posterior Beta(a,b), (b) latency as EWMA of log-time + robust spread (median/MAD) normalised by the user's own baseline for that finger transition, (c) rhythm = coefficient of variation of inter-key intervals in a sliding window; combine into a weakness score in [0,1] that gates unlocking (target-WPM-relative thresholds) and weights text selection. Misspress classification (neighbour key / same-hand / wrong finger) comes from the static key table (adjacency + finger map).

### Local text generation - decision

**Question asked by user: n-gram/Markov vs. embedded small LLM (0.5-2B GGUF) vs. constrained word-list selection. Recommendation: constrained selection from a German corpus as the engine, with a small char-level n-gram model for the fallback tier. No embedded LLM in v1.**

| Criterion | Corpus selection + char n-gram (RECOMMENDED) | Embedded 0.5-2B LLM (llama.cpp / candle / mistral.rs) |
|-----------|----------------------------------------------|--------------------------------------------------------|
| Hard constraint "only unlocked chars" | Trivial: precomputed `u128` char-set bitmask per entry, subset test `mask & !allowed == 0` | Needs GBNF grammar or per-step logit masking; with home row only (`asdfjklö`) a LLM cannot produce natural text anyway and degenerates |
| Weakness targeting (boost "sch", "ck", ...) | Direct: score = sum of n-gram weakness weights, sample by softmax; char n-gram: multiply next-char probabilities by (1 + beta*weakness) | Indirect: logit bias on tokens, tokens != typing n-grams, brittle |
| German text quality | **Real** human sentences/words (Tatoeba, Leipzig) = always grammatical; n-gram tier only produces pseudo-words by design | 0.5-1B models make German grammar errors; ~2B is acceptable but heavy |
| Latency / footprint | Sub-millisecond; ~10-30 MB blob; instant start | 0.4-1.5 GB GGUF download, seconds of load, ~10-30 tok/s CPU for 1B; needs background pre-generation queue |
| Build/dev cost on Windows | Pure Rust, zero native deps | `llama-cpp-2` 0.1.161 (llama-cpp-sys-2 compiles llama.cpp via cmake + needs C++ toolchain/libclang; crate "does not follow semver meaningfully" per its README; none of cmake/clang is on this machine's PATH). `mistralrs` 0.8.1 (last release 2026-04) and `candle-core` 0.11.1 are pure-Rust alternatives but heavier dependency graphs and GPU-server oriented |
| Determinism / testability | Seeded RNG -> reproducible | Non-deterministic, hard to unit-test |
| Offline | Yes | Yes |

Why this is also the product-correct answer: the cascade in PROJECT.md (sentences -> words -> letter sequences) maps exactly onto (1) **sentence selection** from a real-sentence corpus filtered by char-set, (2) **word selection** from a frequency list filtered by char-set (+ words repeated/combined to flow), (3) **char n-gram generation** for letter sequences when too few real words exist (home-row stage). "Natural, topical, personalised prose" is the one thing a LLM would add, and that is precisely the *optional Claude API* feature - which is far better at German than any 1B local model.

Revisit-the-LLM trigger (defer, don't build): if later phases show the corpus sentences feel repetitive *and* the user dislikes the API dependency, add a `LocalLlmSource` behind the existing `TextSource` trait using `llama-cpp-2` with a ~1-2B instruct GGUF (e.g. Gemma-3-1B / Qwen3-1.7B class, user-supplied file, never bundled), grammar-constrained to the unlocked char set, pre-generating in a background thread and **validating every output against the char-set filter** before use. Confidence this is the right call: MEDIUM-HIGH (reasoned from constraints; no German-LLM benchmark performed - state this honestly).

| Library | Version | Purpose | When to Use |
|---------|---------|---------|-------------|
| postcard | 1.2.0 | Compact serialization of the corpus blob | Build-time tool writes, app reads. Actively maintained (updated 2026-12-13). |
| zstd | 0.14.5 | Compress corpus blob | Keeps repo/binary small; decompress once at startup (~tens of ms). |
| rust-embed | 8.14.0 | Optionally embed the blob into the exe | Single-file distribution; otherwise just ship `corpus.bin` next to the exe. |
| unicode-normalization | 0.1.26 | NFC-normalize corpus text (ä as one code point, not a + U+0308) | Mandatory in the corpus build tool - mixed normalization silently breaks char-set filters. |
| unicode-segmentation | 1.14.0 | Grapheme/word splitting in the build tool | Tokenizing corpus sentences. |

Corpus build pipeline: a separate workspace member (`xtask`/`corpus-build`) that reads raw downloads (kept OUT of git), NFC-normalizes, filters (length 20-90 chars for sentences; drop digits/odd symbols until those are unlocked; drop pre-1996 spelling, ALL-CAPS, URLs, proper-noun-heavy junk), computes per-entry charset bitmask + n-gram inventory, and emits `corpus.bin`. Word frequencies are **derived from the same sentence corpus** (avoids a second license and a second source of spelling conventions).

### German corpus / word-list sources and licenses

| Source | Use | License (verified wording) | Notes |
|--------|-----|----------------------------|-------|
| Tatoeba German sentences (weekly export, `deu`) | Short natural sentences - ideal typing length | **CC BY 2.0 FR** (German not in the CC0 subset) - verified on tatoeba.org/downloads | Attribution required; quality varies (translations, some odd content) -> filter. |
| Leipzig Corpora Collection (Wortschatz), German news/web/Wikipedia, 10K-1M sentence sets | Large pool of real sentences + frequency statistics | Terms page states downloadable corpora are **CC BY**, but another passage mentions CC BY-NC for private/scientific use - **re-verify wording on wortschatz.uni-leipzig.de/en/usage before redistributing anything**; fine for private use either way (confidence MEDIUM). Download page sits behind an Anubis bot challenge: fetch manually in a browser. | Sentences are shuffled/context-free: great for typing. Pick the newest `deu_news_*` / `deu_wikipedia_*` sets (post-2006 spelling). |
| hermitdave/FrequencyWords (`content/2018/de`) | Optional cross-check of word frequency ranking | Code MIT, content **CC BY-SA 4.0**; subtitle-derived (spoken register, names) | ShareAlike: avoid unless needed; not required. |
| Project Gutenberg / Gutenberg-DE | Public-domain prose | Public domain (text) | **Avoid for v1**: old orthography (ss/ß, "Thür") teaches wrong spellings. |
| Hunspell/igerman98 dictionary | Real-word validation | Copyleft (GPL/LGPL family) - verify | Not needed if frequency-filtered corpus is used; avoid the licensing question. |

Because this is a personal, non-distributed tool, license risk is low; still keep a `NOTICE`/attribution screen listing Tatoeba (CC BY 2.0 FR) and Leipzig (CC BY) so the repo can be published later.

### Optional Claude API integration

**Verified (HIGH):** Anthropic's official client SDKs are Python, TypeScript, C#, Go, Java, PHP, Ruby (platform.claude.com/docs/en/cli-sdks-libraries/overview). **There is no official Rust SDK.** The crates.io name `anthropic` was *transferred to Anthropic* (owner `anthropic-crates`; v0.0.9 published 2026-12-03 still carries the old unofficial `AbdelStark/anthropic-rs` description and says "future versions are published by Anthropic"). Treat it as a name reservation, **do not depend on it yet**; re-check crates.io when the integration phase starts. Other crates (`anthropic-ai-sdk` 0.2.27, `misanthropy`, `clust`, `genai` 0.7.7, `rig-core` 0.47.2) are community projects - unnecessary weight for ONE endpoint.

| Aspect | Recommendation |
|--------|----------------|
| Client | ~150 lines of own code: `ureq` 3.6 + `serde_json`, run on a worker thread (never on UI/input thread), result delivered by channel |
| Endpoint | `POST https://api.anthropic.com/v1/messages` |
| Headers | `x-api-key: <key>`, `anthropic-version: 2026-10-21` (API versions page: latest recommended; **`temperature`/`top_p`/`top_k` are removed in 2026-10-21 and 400 on every model - do not send them**), `content-type: application/json` |
| Model | Make the model ID a **user setting**. Current IDs (cached 2026-11-03 per Anthropic skill docs): `claude-opus-5-5` ($4/$20 per MTok, thinking cannot be disabled, default effort `medium`), `claude-sonnet-5-5` ($2/$10), `claude-haiku-5-5` ($0.10/$0.50). Texts are a few hundred tokens, so even Opus costs cents/day; default choice is the user's. Never append date suffixes to IDs. |
| Request shape | Non-streaming (short output, `max_tokens` ~1-2K). Ask for a JSON array of practice sentences via structured output (`output_config.format`) or a strict prompt; include allowed charset, target n-grams/words to weave in, German-only, length bounds. Check `stop_reason` (handle `"refusal"` and `max_tokens`) before reading `content`. |
| **Never trust output** | Validate every returned sentence locally with the same charset-bitmask filter used for the corpus; drop/repair violators; fall back to local engine on any error/timeout. Claude must be a `TextSource` that can fail silently. |
| Prefetch | Generate batches in the background (e.g. 20 sentences per call) and cache them in SQLite; the typing flow must never wait on network. |
| Key storage | `keyring` 4.2.0 (default feature `v1` enables `windows-native-keyring-store` -> Windows Credential Manager); 4.x moved to `keyring-core` + store crates, so **check the 4.x init API at implementation time**. Fallback: `ANTHROPIC_API_KEY` env var. Never write the key to the SQLite DB or logs. |

### GUI framework comparison (for low input latency and keyboard fidelity)

Key insight: because capture is decoupled (Raw Input thread), **the toolkit's keyboard fidelity and event timing no longer matter** - choose on drawing power, chart ecosystem, and iteration speed.

| Criterion | egui/eframe 0.38 (CHOSEN) | iced 0.14.0 | Slint 1.19.1 | Tauri 2.13 |
|-----------|---------------------------|-------------|--------------|------------|
| Language fit ("Rust desktop app") | Pure Rust | Pure Rust | Rust + `.slint` DSL | **Rust backend + JS/TS web frontend** (violates "Rust" constraint in spirit; two codebases) |
| Custom-drawn keyboard / heatmap | Excellent (`Painter`, immediate) | Good (`Canvas`) | Possible (Path), more awkward | Excellent (SVG/CSS) |
| Charts | `egui_plot` 0.39 (official) | 3rd-party (`plotters-iced`) | None built-in | Best (Chart.js/uPlot/D3) |
| Key events: timestamps | None per event (frame-level only) | None per event | None per event | `KeyboardEvent.timeStamp` (high-res, OS-derived in Chromium - MEDIUM confidence) |
| Key events: physical key | `physical_key` limited to `egui::Key` (no ä/ö/ü/ß codes); dead keys -> `None`; Text dropped when Ctrl held (AltGr risk) | winit-based: `physical_key`, `text`, `modified_key` available | Text-oriented key events; **no scancode/physical key as far as I know (MEDIUM, unverified)** | `event.code` + `key`; `Dead`, `getModifierState('AltGraph')`; composition events |
| Input->pixel latency | ~2 frames reactive (2023 Linux measurement by Kalbertodt: egui 2, iced 3, Tauri 2-3 frames) - irrelevant for timing since capture is separate | Same class | Same class | Extra IPC/webview hop |
| Maturity / cadence (Dec 2026) | Very active (0.38.0 on 2026-12-01, 36M downloads) | **Last release 2025-12-07** (slow cadence) | Active (1.19.1, 2026-11-24); GPLv3 / royalty-free-with-attribution / commercial license | Very active |
| Verdict | **Use** | Reasonable alternative if retained-mode Elm architecture is preferred | Avoid: license, no plotting, weaker custom drawing | Avoid: JS stack, WebView2 dependency, IPC hop; only wins on charts |

### Development Tools

| Tool | Purpose | Notes |
|------|---------|-------|
| rustup + stable 1.100.1, `x86_64-pc-windows-msvc` | Toolchain | Not yet installed locally. VS Build Tools 2026 detected. |
| `[profile.dev.package."*"] opt-level = 2` | Make egui/wgpu usable in debug builds | Standard egui advice; unoptimized egui is sluggish. |
| `[profile.release] lto = "thin"`, `codegen-units = 1` | Smaller/faster exe | Optional. |
| `#![windows_subsystem = "windows"]` | No console window | Add icon/manifest via a build-script resource crate (check current crate at implementation). |
| tracing 0.1.44 + tracing-subscriber 0.3.23 | Structured logs to file | Log timing-jitter diagnostics from the input thread; never log typed content/keys. |
| proptest 1.12.0 | Property tests (charset filter never emits locked chars; model monotonicity) | Core logic must be GUI-free crates so this is testable. |
| insta 1.49.0 | Snapshot tests for text-selector output with seeded RNG | |
| egui_kittest 0.38.0 | Headless UI tests/snapshots | Matches egui 0.38. |
| criterion 0.8.2 | Benchmark selector (budget: < 1 ms per line) | Optional. |
| cargo workspace | `tippen-core` (keymap, model, selector, no GUI/Win32), `tippen-input` (Win32), `tippen-app` (egui), `xtask/corpus-build` | Keeps the weakness model and text engine unit-testable and OS-free. |

## Installation

```toml
# Cargo.toml (workspace deps) - versions verified on crates.io 2026-12-13
[workspace.dependencies]
eframe = "0.38"            # default features: wgpu, accesskit, default_fonts, ...
egui = "0.38"
egui_plot = "0.39"
windows = { version = "0.101", features = [
  "Win32_Foundation", "Win32_UI_Input", "Win32_UI_Input_KeyboardAndMouse",
  "Win32_UI_WindowsAndMessaging", "Win32_System_Threading" ] }   # confirm exact feature list at implementation
rusqlite = { version = "0.44", features = ["bundled"] }
rusqlite_migration = "2.9"
directories = "6"
jiff = "1"
rand = "0.10"
rand_distr = "0.6"
rand_chacha = "0.10"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
ureq = "3.6"               # optional-API feature gate recommended: cargo feature "claude"
keyring = "4.2"            # optional, behind same feature; verify 4.x init API
postcard = { version = "1.2", features = ["use-std"] }
zstd = "0.14"
tracing = "0.1"
tracing-subscriber = "0.3"
anyhow = "1"
thiserror = "2"

[workspace.dev-dependencies]
proptest = "1.12"
insta = "1.49"
egui_kittest = "0.38"
```

```bash
# Toolchain (not installed yet)
winget install Rustlang.Rustup   # or https://rustup.rs
rustup default stable            # 1.100.1 at time of writing; eframe 0.38 needs >= 1.95
```

Corpus-build-only deps (`unicode-normalization` 0.1.26, `unicode-segmentation` 1.14.0, `rust-embed` 8.14.0 optional) live in `xtask`, not in the app.

## Alternatives Considered

| Recommended | Alternative | When to Use Alternative |
|-------------|-------------|-------------------------|
| egui/eframe | iced 0.14 | You prefer retained-mode Elm-style state and accept 3rd-party charting and a slower release cadence. |
| Raw Input thread + static QWERTZ table | winit/egui events with frame-level `Instant::now()` | Fallback if the Phase-0 spike finds raw-input quirks; error <= one frame (~16 ms), acceptable for 200-600 ms inter-key intervals but loses precision for rhythm diagnosis and risks AltGr/dead-key loss. |
| Raw Input | `WH_KEYBOARD_LL` hook | Never for this app: global, hook timeouts, antivirus heuristics, only ms-resolution `time`. |
| `ToUnicodeEx` translation | Static table | Only if multiple layouts become in-scope (currently out of scope). Use flag 0x4 (don't alter dead-key state) if ever used. |
| SQLite (rusqlite) | redb 5.0.1 / fjall 3.1.13 (pure-Rust KV) | If you wanted zero C code. You lose SQL aggregation for charts; not worth it. |
| rusqlite (sync) | sqlx 0.9.1 | Only with an async runtime; unnecessary here. |
| ureq (blocking) | reqwest 0.13.5 + tokio 1.54 | If the app later needs many concurrent async I/O tasks (it does not). |
| Hand-rolled Anthropic client | Community crates (`anthropic-ai-sdk`, `genai`, `rig-core`) | `genai`/`rig-core` only if multi-provider support becomes a goal. |
| Corpus selection + n-gram | Local LLM via `llama-cpp-2` 0.1.161 | Later, optional plug-in if the user wants unlimited fresh prose offline (see revisit trigger). `mistralrs` 0.8.1 / `candle-core` 0.11.1 if pure-Rust is mandatory (heavier, GPU-oriented). |
| jiff | chrono 0.4.46 / time 0.3.55 | Equivalent for this need; pick one, don't mix. |

## What NOT to Use

| Avoid | Why | Use Instead |
|-------|-----|-------------|
| egui `Event::Text` / `TextEdit` for the typing field | No per-event timestamp, drops text when Ctrl set (AltGr), dead keys map to `None`, widget focus/Tab/Space side effects | Custom-painted typing view fed by the Raw Input channel; no focusable widgets while typing |
| `GetMessageTime`, `WH_KEYBOARD_LL`, `GetAsyncKeyState` polling | Coarse/global/lossy timing | Raw Input + `Instant::now()` |
| `ToUnicodeEx` without flag 0x4 | Mutates the system dead-key buffer, corrupting other apps' composition | Static table |
| tokio / async-std | No concurrency need; adds compile time and complexity | `std::thread` + `std::sync::mpsc` (add `crossbeam-channel` 0.5.17 only if `select!` is needed) |
| Tauri / webview stack | JS/TS frontend contradicts the Rust-desktop constraint | egui |
| ML frameworks (burn, linfa, ndarray, tch) for the weakness model | Tens of parameters, closed-form updates; explainability matters | Own Beta/EWMA code (+ rand_distr) |
| Embedded LLM in v1 | Constraint satisfaction, German quality, 0.4-1.5 GB model, cmake/C++ toolchain, non-determinism | Corpus selection + char n-gram; Claude API as the optional "natural text" path |
| Depending on the `anthropic` crate (0.0.9) | Name transferred to Anthropic but current release is the old unofficial code | Own client; re-check when Anthropic publishes a real SDK |
| Sending `temperature`/`top_p`/`top_k` to Claude | Removed in API version 2026-10-21; HTTP 400 | Omit; steer via prompt |
| Gutenberg(-DE) texts, pre-1996 orthography corpora | Teach outdated spelling | Post-2006 news/web/Tatoeba |
| Storing the API key in SQLite/plain config | Secrets in a user-readable file | Windows Credential Manager via `keyring` (or env var) |
| `slint` | GPLv3/royalty-free-attribution/commercial licensing, no charts, text-centric key events | egui |
| Mixing `bincode` for the corpus | Not needed, version-history churn | `postcard` |

## Stack Patterns by Variant

**If the Phase-0 spike shows Raw Input is unreliable (e.g. AltGr/fake-Ctrl inconsistencies, remote-desktop/VM keyboards, accessibility tools):**
- Use `WinitFallbackSource`: stamp `Instant::now()` in `App::update`/`raw_input_hook`, take `physical_key` + `Event::Text`; accept frame-level jitter; keep the same `KeyEvent` type so the model is unchanged.
- Because the capture layer is a trait, this is a swap, not a rewrite.

**If the user later wants unlimited offline prose:**
- Add `LocalLlmSource` (llama-cpp-2, user-supplied GGUF, grammar-constrained, pre-generated queue, mandatory charset validation).

**If sharing the repo publicly:**
- Ship only the corpus-build tool and an attribution/NOTICE; users fetch raw corpora themselves (keeps CC BY / CC BY-SA obligations simple).

## Version Compatibility

| Package A | Compatible With | Notes |
|-----------|-----------------|-------|
| eframe 0.38.0 | egui 0.38, egui-winit 0.38, egui-wgpu 0.38, winit ^0.30.13, wgpu ^30 | MSRV 1.95. Keep all `egui*` crates on the same minor. |
| egui_plot 0.39.0 | egui ^0.38 | Version number is one ahead of egui; verified from crates.io dependency list. |
| egui_kittest 0.38.0 | egui 0.38 | |
| rand_distr 0.6.0 | rand ^0.10 | verified |
| rand_chacha 0.10.0 | rand_core ^0.10 | verified |
| rusqlite 0.44.0 | rusqlite_migration 2.9.0 | Check migration crate's rusqlite requirement when pinning (not verified). |
| windows 0.101.0 | MSRV 1.85 | Fine with 1.95+. Do not mix `windows` and `windows-sys` major versions needlessly (both 0.101.0). |
| ureq 3.6.0 | MSRV 1.85, rustls by default | No OpenSSL needed on Windows. |
| keyring 4.2.0 | MSRV 1.88; `keyring-core` ^1.0.0 | Default feature `v1` enables `windows-native-keyring-store`. |

## Confidence Assessment

| Area | Level | Basis |
|------|-------|-------|
| Crate versions | HIGH | crates.io API queried 2026-12-13 |
| egui/eframe lacks event timestamps & raw-event hooks | HIGH | egui-winit/eframe source read; docs.rs RawInput |
| winit has no timestamps (0.30.x) | HIGH | winit PR #4562 status (draft, unmerged) |
| Raw Input architecture / AltGr behavior | MEDIUM | Standard Win32 design; AltGr/fake-Ctrl in raw stream not empirically verified -> spike |
| No official Rust SDK for Claude | HIGH | Official SDK page lists 7 languages; GitHub org has no Rust SDK repo; `anthropic` crate is a transfer placeholder |
| Claude request details / model IDs/pricing | MEDIUM | From Anthropic API-versions docs and cached skill tables (2026-11-03); re-check at implementation |
| Local text generation recommendation | MEDIUM-HIGH | Reasoned from constraints; no German small-LLM quality benchmark was run |
| Corpus licenses | MEDIUM | Tatoeba verified; Leipzig terms have conflicting CC BY vs CC BY-NC phrasing |
| Slint key-event limits, Tauri `timeStamp` semantics | LOW-MEDIUM | Not verified from primary docs; not decision-critical |

## Sources

- crates.io API (versions/MSRV/deps/features), queried 2026-12-13: eframe, egui, egui_plot, egui-winit, egui-wgpu, winit, windows, rusqlite, rusqlite_migration, ureq, keyring, rand, rand_distr, rand_chacha, postcard, zstd, llama-cpp-2, mistralrs, candle-core, iced, slint, tauri, anthropic (owner `anthropic-crates`) - HIGH
- https://raw.githubusercontent.com/emilk/egui/master/crates/egui-winit/src/lib.rs - `on_keyboard_input`: Dead keys -> None, Text suppressed when Ctrl held, no per-event time - HIGH
- https://raw.githubusercontent.com/emilk/egui/master/crates/eframe/src/native/epi_integration.rs - only `raw_input_hook` (post-conversion) - HIGH
- https://raw.githubusercontent.com/emilk/egui/master/CHANGELOG.md - 0.37/0.38 notes, MSRV 1.95 - HIGH
- https://github.com/rust-windowing/winit/pull/4562 - event timestamps PR, open draft, Windows impl = `Instant::now()` in WindowProc - HIGH
- https://platform.claude.com/docs/en/cli-sdks-libraries/overview - official SDK list (no Rust) - HIGH
- https://platform.claude.com/docs/en/api/versioning - `anthropic-version: 2026-10-21`, removal of temperature/top_p/top_k - HIGH
- Anthropic Claude API skill reference (model IDs, pricing, refusal/thinking behavior; cached 2026-11-03) - MEDIUM
- https://tatoeba.org/en/downloads - CC BY 2.0 FR for German sentences - HIGH
- https://wortschatz.uni-leipzig.de/en/usage (via search summary; page blocked by bot challenge) - MEDIUM
- hermitdave/FrequencyWords README (via search summary) - CC BY-SA 4.0 content - MEDIUM
- https://github.com/utilityai/llama-cpp-rs - llama-cpp-2 README ("does not follow semver meaningfully") - MEDIUM
- https://tritium.legal/blog/desktop, https://www.pistack.xyz/posts/2026-12-10-rust-gui-frameworks-egui-iced-slint-comparison/ - general GUI comparisons; 2023 latency measurement (Kalbertodt) - LOW-MEDIUM
- Microsoft docs / Raymond Chen on `GetMessageTime` clock semantics (via search) - MEDIUM

---
*Stack research for: AI-assisted adaptive German touch-typing trainer (Rust, Windows)*
*Researched: 2026-12-13*
