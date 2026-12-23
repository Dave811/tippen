# Phase 1: Fair Unlocking, Less Frustration - Pattern Map

**Mapped:** 2026-12-23
**Files analyzed:** 5 (1 new, 4 modified)
**Analogs found:** 5 / 5 (one sub-feature, the clickable banner, has only a partial analog)

All paths below are git-tracked (`git ls-files src`). Line numbers refer to the tree at commit `347c8be`.

## File Classification

| New/Modified File | Role | Data Flow | Closest Analog | Match Quality |
|-------------------|------|-----------|----------------|---------------|
| `src/coach.rs` (new) | service (pure state machine) | event-driven | `src/stream.rs` (`Stream`, `ClaudeLedger`); `Gate` in `src/model.rs` | role-match |
| `src/model.rs` (mod) | model | transform | itself (`Gate`, `wilson_upper`, `char_ready`, `readiness`) | exact |
| `src/stream.rs` (mod) | store (queues) | event-driven | itself (`delayed`, `schedule_repeat`, `clear_upcoming`) | exact |
| `src/app.rs` (mod) | component / wiring | event-driven, request-response | itself (`with_ctx`, `handle_event`, `announce_stage`, `status_bar`, `practice`, `stats`) | exact (button in banner: partial) |
| `src/main.rs` (mod) | config (module list) | - | itself, lines 3-11 | exact |

Not changed: `src/storage.rs` (existing `get`/`set` suffice), `src/textgen.rs` (relief works through `GenCtx` inputs; exception: plan 01-02 changes the return type of `repair_words`), `Cargo.toml`, the `keystroke` schema.

## Pattern Assignments

### `src/coach.rs` (new: relief counter, break watch, weight neutralising)

**Analogs:** `src/stream.rs` (pure struct driven by `app.rs`, tested without UI), `src/model.rs` `Gate` (small counters with a `push`).

**Module header style** (`src/stream.rs` lines 1-9): `//!` doc stating what the module owns, then `crate::` imports before `std`.
```rust
//! Lookahead bookkeeping for the endless practice stream: which token sits where, which tokens
//! must come next (priority), and which sentence is still being continued. ...

use crate::session::Typing;
use std::collections::VecDeque;
```

**Named tunables with a reason** (`src/stream.rs` lines 60-66). Use this for the 60 hits, 150 words, 20 min, 2 min, 15 min and detector values.
```rust
/// A mistyped word comes back only after this many further typed words (A-5: an immediate
/// repetition failed 36 % of the time).
pub const REPEAT_AFTER: usize = 30;
const REPEAT_CAP: usize = REPEAT_AFTER;
```

**Word-clock countdown** (`src/stream.rs` lines 80-101). Relief and variety count typed words the same way.
```rust
    pub fn word_typed(&mut self) {
        self.typed += 1;
        while self.delayed.front().is_some_and(|d| d.2 <= self.typed) {
            ...
```

**Small counter struct** (`src/model.rs` lines 124-145): doc comment, `#[derive(Clone, Copy, Debug, Default)]`, documented fields, private `push`.
```rust
    fn push(&mut self, miss: bool) {
        self.n = GATE_DECAY * self.n + 1.0;
        self.e = GATE_DECAY * self.e + if miss { 1.0 } else { 0.0 };
        self.positions += 1;
    }
```

**Tolerant setting parse** (`src/model.rs` lines 229-236): a missing or unknown value falls back silently. Apply to the `relief` string.
```rust
    pub fn from_setting(v: Option<&str>) -> WeaknessModel {
        match v {
            Some("legacy") => WeaknessModel::Legacy,
            _ => WeaknessModel::V2,
        }
    }
```
For the JSON itself, `serde_json` is already a dependency (`src/claude.rs` line 9, `serde_json::from_str` at line 275). `relief` needs only std types (map of `char` to two integers), so no derive crate; on error use the empty default.

**Testing:** `#[cfg(test)] mod tests { use super::*; ... }` at the file end. Time-dependent logic takes an injected `Instant`, as `src/session.rs` tests do (`press(ty, sc, t)`, line 328). Seeded randomness comes from `crate::textgen::Rng` (`Rng::new(seed)`, `.f()`, `.range(n)`; `src/textgen.rs` lines 9-30).

---

### `src/model.rs` (rule by stage, `Missing`, hits needed)

**Constants** (lines 115-122): keep `GATE_Z`, `GATE_MAX_ERR`; `rule(stage)` scales them.
```rust
const GATE_DECAY: f64 = 0.99;
/// z of the one-sided 80 % Wilson upper bound the unlock gate checks (AD-8).
const GATE_Z: f64 = 0.84;
/// Highest allowed upper bound of a key's first-try error rate for an unlock.
const GATE_MAX_ERR: f64 = 0.08;
```

**Bound to parameterise** (lines 153-163). Keep `wilson_upper` as the wrapper (used by `Gate::upper` and test `wilson_bound_values`).
```rust
pub fn wilson_upper(e: f64, n: f64) -> f64 {
    if n <= 0.0 {
        return 1.0;
    }
    let p = (e / n).clamp(0.0, 1.0);
    let z2 = GATE_Z * GATE_Z;
    let centre = p + z2 / (2.0 * n);
    let spread = GATE_Z * (p * (1.0 - p) / n + z2 / (4.0 * n * n)).sqrt();
    ((centre + spread) / (1.0 + z2 / n)).min(1.0)
}
```

**Current rule to replace** (lines 603-636):
```rust
pub struct Readiness {
    pub ready: bool,
    /// worst character and what is missing for it
    pub blocker: Option<(char, String)>,
}

pub fn min_samples(c: char) -> u64 {
    if c.is_alphabetic() { 20 } else { 8 }
}

pub fn char_ready(model: &Model, c: char, target: f64) -> Result<(), String> {
    let g = model.gate.get(&c).copied().unwrap_or_default();
    let need = min_samples(c);
    if g.n < need as f64 {
        return Err(format!("{:.0}/{} Anschläge", g.n.floor(), need));
    }
    let b = g.upper();
    if b > GATE_MAX_ERR {
        return Err(format!("Fehler bis {:.0} % (...)", ...));
    }
    let need_wpm = target * 0.7;
    match model.key_wpm(c) {
        Some(w) if w >= need_wpm => Ok(()),
        Some(w) => Err(format!("Tempo {:.0} von {:.0} WPM", w, need_wpm)),
        None => Err("noch kein Tempo gemessen".into()),
    }
}
```

**Ordering to keep** (lines 640-660): `STAGES` order, space excluded, score = `key_weakness` + 5 when under-sampled, strict `>` so the first wins a tie. A stable descending sort for `open` preserves this.
```rust
    for c in chars {
        if let Err(msg) = char_ready(model, c, target) {
            let under = model.gate.get(&c).is_none_or(|g| g.n < min_samples(c) as f64);
            let w = model.key_weakness(c, target) + if under { 5.0 } else { 0.0 };
            if worst.as_ref().is_none_or(|(_, _, ww)| w > *ww) {
                worst = Some((c, msg, w));
            }
        }
    }
```

**Testing pattern** (lines 1108-1124): extend with a `stage` argument.
```rust
    fn iid_positions(m: &mut Model, c: char, n: usize, p_miss: f64, seed: u64, mut check: impl FnMut(&Model, usize)) {
        let mut rng = crate::textgen::Rng::new(seed);
        for i in 0..n {
            if rng.f() < p_miss {
                m.observe(&obs(c, false, '#', 0.0));
                let mut fix = obs(c, true, c, 250.0);
                fix.first_try = false;
                m.observe(&fix);
            } else {
                m.observe(&obs(c, true, c, 250.0));
            }
            check(m, i);
        }
    }
```
Both model modes are tested with `for mode in MODES { let mut m = model_in(mode); ... }` (lines 680-688, 1140).

**Existing tests that break with a structured `Missing`:** they match message text. `u_at_12_percent_blocks` (1140) and `replay_real_db_u_not_ready` (1097) use `starts_with("Fehler")`; `gate_needs_samples` (1178) uses `contains("Anschläge")`; `gate_error_part_ignores_mode` (1190) compares the full `"Tempo x von y WPM"` string; `gate_opens_at_3_percent` (1169) expects `Ok(())`. `unlock_gate_holds_at_12_percent` (1058) uses `is_err()`. `simulated_typist_in` (697) and `answers` (757) use `readiness(..., 1, ...)`, which becomes the lenient rule. Keep assertion strength and run the strict ones at stage 15.

---

### `src/stream.rs` (error chars on delayed entries, drop for resting keys)

**Field to extend** (lines 55-58):
```rust
    /// repetitions of mistyped words waiting until enough words were typed: (text, hint, due)
    delayed: VecDeque<(String, &'static str, usize)>,
```

**Guard clause and cap** (lines 82-90):
```rust
    pub fn schedule_repeat(&mut self, text: String, hint: &'static str) {
        if text.is_empty() || self.delayed.iter().any(|d| d.0 == text) || self.priority.iter().any(|p| p.0 == text) {
            return;
        }
        if self.delayed.len() >= REPEAT_CAP {
            self.delayed.pop_front();
        }
        self.delayed.push_back((text, hint, self.typed + REPEAT_AFTER));
    }
```

**Removal style** (lines 204-211): `retain` / `clear` on the queues.

**Gap to plan for:** RESEARCH's drop only covers `delayed`. The `priority` queue (`(String, &'static str)`, line 48) can already hold due repeats and repair words for the key, and `retarget` (lines 166-197) puts cut priority tokens back into it. These carry no error chars, so either store them there too or accept the few queued words.

**Testing** (lines 457-491, `delayed_repetition_after_thirty_words`): `Stream::default()`, `FakeGen`, `delayed_len()` / `priority_len()`. The `schedule_repeat` calls there need the new argument.

---

### `src/app.rs` (wiring only; it has no tests)

**Imports** (lines 1-13): add `use crate::coach::...;` to the alphabetical `crate::` block.

**State and loading** (lines 133-143, 158): settings are read in `App::new`; a flag is `"1"`/`"0"`.
```rust
        let stage = (store.get_f64("stage", 1.0) as usize).clamp(1, STAGES.len());
        let target_wpm = store.get_f64("target_wpm", 30.0);
        ...
        let claude_enabled = store.get("claude_enabled").as_deref() == Some("1");
```
Writing (line 618), use the same for `speed_notice`; `relief` is written with `self.store.set("relief", json)`:
```rust
self.store.set("claude_enabled", if self.claude_enabled { "1" } else { "0" });
```

**Generator context, the main relief hook** (lines 198-212):
```rust
        let key_w: HashMap<char, f64> = allowed.iter().map(|&c| (c, self.model.key_weakness(c, self.target_wpm))).collect();
        let bigram_w: HashMap<(char, char), f64> = self.model.top_bigrams(40).into_iter().collect();
        let confusions: Vec<(char, char)> = self.model.top_confusions(6).into_iter().map(|x| x.0).collect();
        // Focus on the key that blocks the next stage, so the blocker is the one drilled.
        let focus = if self.stage > 1 {
            model::readiness(&self.model, self.stage, self.target_wpm).blocker.map(|(c, _)| c)
        } else {
            None
        };
        let targets = Targets::new(self.model.top_contexts(&allowed, 40));
```
Filter all five inputs between building them and `GenCtx`. `top_contexts` returns `Vec<(Option<char>, char, Option<char>, f64)>`; filter it before `Targets::new`. `with_ctx` runs once per generated token.

**Word end, repeats, repair, unlock** (lines 413-441):
```rust
        if let Some(w) = f.word_done {
            ...
            self.retarget();
            self.stream.word_typed();
            if !w.errors.is_empty() {
                let (allowed, _) = self.allowed();
                if w.word.chars().count() <= 14 && w.word.chars().all(|c| allowed.contains(&c)) {
                    self.stream.schedule_repeat(w.word.clone(), "Wiederholung");
                }
                if self.stream.priority_len() < 6 {
                    let rep = self.with_ctx(|g, ctx| g.repair_words(ctx, &w.word, &w.errors));
                    self.stream.push_priority_front(rep.into_iter().map(|t| (t, "Wiederholung")).collect());
                }
            }
            self.flush();
            self.try_unlock();
        }
```
`w.errors` is `Vec<(Option<char>, char)>` = (previous, expected) (`src/session.rs` lines 21-25).

**Position and pause hooks** (lines 392-407): compare with `last_activity` before `feed` overwrites it; feed coach positions where the model observes.
```rust
        if let Some(last) = self.typing.last_activity {
            if ev.t.saturating_duration_since(last) > Duration::from_secs(300) && self.typing.chars > 0 {
                self.end_session();
            }
        }
        let f = self.typing.feed(&ev);
        ...
        if let Some(mut o) = f.obs {
            ...
            self.model.observe(&o);
            self.pending.push(o);
        }
```
A completed position is `o.correct` (miss = `!o.first_try`), as in `legacy_observe` (`src/model.rs` lines 296-297). The `blocked` early return (lines 385-390) already keeps unscored input out.

**Unlock and stage change** (lines 271-321): clear relief in `try_unlock` and `set_stage`; the stage 6 line goes with `announce_stage`, which sets:
```rust
        self.banner = Some((format!("Neu freigeschaltet: {label}   —   {detail}"), Instant::now()));
        ...
        self.retarget();
        self.stream.push_priority_front(toks);
        self.ensure_lookahead();
```
Call `retarget()` the same way when relief starts.

**Claude request** (lines 495-502): filter `focus_chars` and `focus_pairs` for resting keys.
```rust
        let focus_chars: Vec<char> = self.model.weakest(&allowed, self.target_wpm, 5).into_iter().map(|x| x.0).collect();
```

**Status bar, "Übt gezielt"** (lines 922-933): filter resting keys before the top 3 is cut (request more from `weakest`, then `.take(3)`).
```rust
            let focus: Vec<String> = self
                .model
                .weakest(&allowed, self.target_wpm, 3)
                .into_iter()
                .filter(|(_, w)| *w >= 0.5)
                .map(|(c, _)| format!("„{c}“"))
                .collect();
            if !focus.is_empty() {
                sep(ui);
                ui.label(egui::RichText::new(format!("Übt gezielt: {}", focus.join(" "))).color(AMBER));
            }
```

**Status bar, right side** (lines 934-946): replace the text; colours stay `MUTED` / `GOOD`.
```rust
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.stage >= STAGES.len() {
                    ui.label(egui::RichText::new("Alle Tasten freigeschaltet").color(GOOD));
                } else if let Some((c, why)) = rd.blocker {
                    let c = if c == ' ' { "Leertaste".to_string() } else { c.to_string() };
                    ui.label(egui::RichText::new(format!("Nächste Taste ({}) nach: „{c}“ {why}", ...)).color(MUTED));
                } else {
                    ui.label(egui::RichText::new("Bereit für die nächste Taste – Zeile beenden").color(GOOD));
                }
            });
```

**Banner slot** (lines 978-991): the suggestion shares this rect; `y += 40.0` stays unconditional so the layout does not move.
```rust
        let mut y = full.top() + 8.0;
        if let Some((text, t)) = &self.banner {
            if t.elapsed() < Duration::from_secs(12) {
                let r = Rect::from_min_size(pos2(full.left() + 20.0, y), vec2(full.width() - 40.0, 34.0));
                ui.painter().rect_filled(r, 6.0, mix(GOOD, BG, 0.75));
                ui.painter().text(r.center(), Align2::CENTER_CENTER, text, FontId::proportional(16.0), ACCENT);
                ui.ctx().request_repaint_after(Duration::from_millis(500));
            }
        }
        y += 40.0;
```

**Buttons (partial analog):** only ordinary widgets in the settings view exist, e.g. `if ui.small_button("Standard").clicked() {` (line 628). There is no `ui.put` or non-focusable button in the codebase; follow RESEARCH Pattern 5 (`egui::Button::new(..).sense(egui::Sense::CLICK)`) so Space/Enter cannot trigger it while typing.

**Stats text** (lines 1109-1120): rewrite from `rule(self.stage)`; the "Woran es gerade hängt" line consumes `rd.blocker` and must move to `Missing`.
```rust
            ui.strong("Freischaltung");
            ui.label(format!(
                "Eine neue Taste kommt hinzu, wenn jedes bisherige Zeichen mindestens {} Anschläge hat, ... höchstens 8 % beträgt und es {}mindestens {:.0} WPM (70 % des Ziels) erreicht.",
                model::min_samples('a'),
                if self.model.mode() == WeaknessModel::V2 { "innerhalb von Wörtern " } else { "" },
                self.target_wpm * 0.7
            ));
```

---

### `src/main.rs`

**Analog:** lines 3-11, alphabetical module list. Add `mod coach;` between `mod claude;` and `mod corpus;`.

## Shared Patterns

### Persistence
**Source:** `src/storage.rs` lines 121-138. **Apply to:** `relief`, `speed_notice`.
```rust
    pub fn get(&self, key: &str) -> Option<String>
    pub fn set(&self, key: &str, value: impl ToString)   // upsert; errors ignored
```
`Store::memory()` (line 65) is available for round-trip tests.

### Error handling
No error types or logging for this phase's concerns: bad stored values fall back to defaults (`get_f64`, `from_setting`), and writes ignore failures. Never print or log key identities (AGENTS.md).

### One rule, one source
**Source:** `readiness` is the single input for the gate (`app.rs` 275), focus (205), status bar (891) and stats (1117). Keep all four on it, passing the current stage; hits needed runs the same pass function on a `Gate` copy.

### German UI strings
Inline literals with „…“ quotes, singular/plural chosen inline (`app.rs` line 912):
```rust
ui.label(format!("Serie {streak} {}", if streak == 1 { "Tag" } else { "Tage" }));
```

### Testable logic
Pure modules with `#[cfg(test)] mod tests`; decisions stay out of `app.rs`. Generator effects are tested as word shares with a seeded `TextGen` and a hand-built `GenCtx` (`src/textgen.rs` `context_target_raises_matching_words`, from line 683), which is the model for "share of `c` with and without relief". `TextGen::line` is test-only.

## No Analog Found

| Item | Role | Data Flow | Reason |
|------|------|-----------|--------|
| Rise-in-errors detector and cooldown (inside `coach.rs`) | service | event-driven | No windowed statistics or time-based suggestion exists; use RESEARCH Pattern 4 |
| Clickable, non-focusable banner button (inside `app.rs`) | component | request-response | No button in the practice view; use RESEARCH Pattern 5 |

## Metadata

**Analog search scope:** `src/`, `src/model.rs`
**Files read (in part or whole):** `app.rs`, `model.rs`, `stream.rs`, `session.rs`, `textgen.rs`, `storage.rs`, `claude.rs`, `main.rs`, `Cargo.toml`
**Pattern extraction date:** 2026-12-23
