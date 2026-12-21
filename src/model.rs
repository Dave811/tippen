//! Adaptive weakness model. Everything is derived from the raw keystroke log (`Obs`), so the
//! model can be rebuilt at any time by replaying the log. Decay is count based (per observation
//! of an item), which makes replays deterministic and lets old data lose weight.

#[cfg(test)]
mod eval;
// Replay unit of the self-learning model (AD-2).
pub mod position;
// Context features per position (S2); the replay and hash helpers serve tests and the harness.
#[cfg_attr(not(test), allow(dead_code))]
pub mod features;
// Word-internal key latency (S4); prediction and eval helpers serve tests and the harness.
#[cfg_attr(not(test), allow(dead_code))]
pub mod latency;
// Hierarchical error estimate (S3); `predict` serves the harness until the context layer (S8).
#[cfg_attr(not(test), allow(dead_code))]
pub mod error_tree;
// Logistic context layer (S8); prediction serves tests and the harness until it passes its gate.
#[cfg_attr(not(test), allow(dead_code))]
pub mod context_lr;
// Descriptive error context per key for the statistics view (S8).
pub mod explain;
// Facade source of the self-learning model (S5).
pub mod v2;

use crate::keymap::{Finger, keymap};
use std::collections::{HashMap, HashSet};
use v2::V2;

/// One scored keystroke - the row format of the persistent log.
#[derive(Clone, Debug)]
pub struct Obs {
    pub session_id: i64,
    /// ms since session start
    pub t_ms: f64,
    pub expected: char,
    pub typed: Option<char>,
    pub sc: u16,
    pub correct: bool,
    /// correct and no wrong press on this character before
    pub first_try: bool,
    /// time since the previous completed character (None after a pause / at start)
    pub latency_ms: Option<f32>,
    pub prev: Option<char>,
    pub prev2: Option<char>,
    pub next: Option<char>,
}

const DECAY: f64 = 0.97;
pub const PAUSE_MS: f32 = 2500.0;

#[derive(Clone, Debug, Default)]
pub struct Stat {
    pub hits: f64,
    pub miss: f64,
    pub total: u64,
    pub log_lat: f64,
    pub log_var: f64,
    pub lat_n: u64,
    /// correct first tries in a row since the last mistake
    pub streak: u32,
}

/// After this many clean hits in a row a mistake counts as fixed and is forgotten faster.
const STREAK_FIXED: u32 = 10;
const DECAY_FIXED: f64 = 0.90;

impl Stat {
    fn hit(&mut self) {
        self.streak += 1;
        self.hits = self.hits * DECAY + 1.0;
        // A clean streak is strong evidence the mistake is gone (at a 20 % error rate ten clean
        // hits in a row happen only ~10 % of the time): let old misses fade faster then.
        self.miss *= if self.streak >= STREAK_FIXED { DECAY_FIXED } else { DECAY };
        self.total += 1;
    }
    fn miss(&mut self) {
        self.streak = 0;
        self.miss = self.miss * DECAY + 1.0;
        self.hits *= DECAY;
        self.total += 1;
    }
    /// Recent mistakes that are not yet confirmed as fixed by a clean streak.
    pub fn on_probation(&self) -> bool {
        self.miss > 1.5 && self.streak < STREAK_FIXED
    }
    fn latency(&mut self, ms: f32) {
        let x = (ms.max(20.0) as f64).ln();
        if self.lat_n == 0 {
            self.log_lat = x;
            self.log_var = 0.09;
        } else {
            // Robust-ish EWMA in log space: clamp the step so single outliers cannot flip the value.
            let alpha = (1.0 / (self.lat_n as f64 + 1.0)).max(0.07);
            let d = (x - self.log_lat).clamp(-0.7, 0.7);
            self.log_lat += alpha * d;
            self.log_var = (1.0 - alpha) * (self.log_var + alpha * d * d);
        }
        self.lat_n += 1;
    }
    pub fn err_rate(&self) -> f64 {
        (self.miss + 0.05) / (self.hits + self.miss + 1.0)
    }
    pub fn lat_ms(&self) -> Option<f64> {
        (self.lat_n > 0).then(|| self.log_lat.exp())
    }
    /// WPM equivalent of the average time per character (5 chars per word).
    pub fn wpm(&self) -> Option<f64> {
        self.lat_ms().map(|ms| 12000.0 / ms)
    }
    pub fn rhythm_sd(&self) -> f64 {
        self.log_var.max(0.0).sqrt()
    }
}

/// Per completed position of a key, old gate counts keep this share (about the last 100
/// positions). Slower than the `ErrorTree` decay on purpose (AD-8).
const GATE_DECAY: f64 = 0.99;
/// z of the one-sided 80 % Wilson upper bound the unlock gate checks (AD-8).
const GATE_Z: f64 = 0.84;
/// Highest allowed upper bound of a key's first-try error rate for an unlock.
const GATE_MAX_ERR: f64 = 0.08;

/// Slow decayed first-try counts of one key, only for the unlock gate (AD-8). Rebuilt by the
/// replay like everything else (INV-2); unlike the legacy `Stat` rate a lucky clean streak
/// cannot push it down faster than the decay.
#[derive(Clone, Copy, Debug, Default)]
pub struct Gate {
    /// decayed first-try misses
    pub e: f64,
    /// decayed completed positions (n_eff)
    pub n: f64,
    /// completed positions, undecayed
    pub positions: u64,
}

impl Gate {
    fn push(&mut self, miss: bool) {
        self.n = GATE_DECAY * self.n + 1.0;
        self.e = GATE_DECAY * self.e + if miss { 1.0 } else { 0.0 };
        self.positions += 1;
    }
    /// Decayed first-try error rate (0 when empty).
    pub fn err_rate(&self) -> f64 {
        if self.n > 0.0 { self.e / self.n } else { 0.0 }
    }
    /// One-sided 80 % Wilson upper bound of the error rate.
    pub fn upper(&self) -> f64 {
        wilson_upper(self.e, self.n)
    }
}

/// One-sided Wilson upper bound (z = `GATE_Z`) of the rate `e / n`; 1.0 without data.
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

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ErrClass {
    Neighbor,
    SameFinger,
    WrongHand,
    Shift,
    Transposition,
    Other,
}

impl ErrClass {
    pub fn name(self) -> &'static str {
        match self {
            ErrClass::Neighbor => "Nachbartaste",
            ErrClass::SameFinger => "gleicher Finger, andere Reihe",
            ErrClass::WrongHand => "falsche Hand",
            ErrClass::Shift => "Shift-Fehler",
            ErrClass::Transposition => "Buchstabendreher",
            ErrClass::Other => "sonstige",
        }
    }
}

pub fn classify(expected: char, typed: char, next: Option<char>) -> ErrClass {
    if expected != typed && expected.to_lowercase().eq(typed.to_lowercase()) {
        return ErrClass::Shift;
    }
    if Some(typed) == next {
        return ErrClass::Transposition;
    }
    let km = keymap();
    let (Some(a), Some(b)) = (km.key_for_char(expected), km.key_for_char(typed)) else {
        return ErrClass::Other;
    };
    let fa: Finger = a.finger;
    let fb: Finger = b.finger;
    let ca = a.x + a.w / 2.0 + a.row as f32 * 0.25;
    let cb = b.x + b.w / 2.0 + b.row as f32 * 0.25;
    let dr = (a.row as i32 - b.row as i32).abs();
    if a.row == b.row && (ca - cb).abs() <= 1.05 {
        return ErrClass::Neighbor;
    }
    if fa == fb && dr >= 1 {
        return ErrClass::SameFinger;
    }
    if fa != Finger::Thumb && fb != Finger::Thumb && fa.is_left() != fb.is_left() {
        return ErrClass::WrongHand;
    }
    if dr <= 1 && (ca - cb).abs() <= 1.3 {
        return ErrClass::Neighbor;
    }
    ErrClass::Other
}

/// Which model answers the weakness facade (settings key `weakness_model`). Both always learn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WeaknessModel {
    /// `ErrorTree` + `LatencyModel` (S3, S4)
    #[default]
    V2,
    /// the decayed `Stat` counters (fallback until S9)
    Legacy,
}

impl WeaknessModel {
    /// `"legacy"` selects the fallback; anything else, or no value, the new model.
    pub fn from_setting(v: Option<&str>) -> WeaknessModel {
        match v {
            Some("legacy") => WeaknessModel::Legacy,
            _ => WeaknessModel::V2,
        }
    }

    pub fn as_setting(self) -> &'static str {
        match self {
            WeaknessModel::V2 => "v2",
            WeaknessModel::Legacy => "legacy",
        }
    }
}

#[derive(Default, Clone)]
pub struct Model {
    pub keys: HashMap<char, Stat>,
    pub bigrams: HashMap<(char, char), Stat>,
    pub trigrams: HashMap<(char, char, char), Stat>,
    pub confusions: HashMap<(char, char), f64>,
    pub classes: HashMap<ErrClass, u64>,
    /// Per key: slow decayed first-try counts of completed positions (gates stage unlocks).
    pub gate: HashMap<char, Gate>,
    pub total: u64,
    /// the self-learning model, fed with every row next to the legacy counters
    v2: V2,
    mode: WeaknessModel,
}

impl Model {
    pub fn mode(&self) -> WeaknessModel {
        self.mode
    }

    /// Switches the facade; no replay needed because both models always observe.
    pub fn set_mode(&mut self, mode: WeaknessModel) {
        self.mode = mode;
    }

    pub fn observe(&mut self, o: &Obs) {
        self.v2.observe(o);
        self.legacy_observe(o);
    }

    fn legacy_observe(&mut self, o: &Obs) {
        self.total += 1;
        let c = o.expected;
        if !o.correct {
            self.keys.entry(c).or_default().miss();
            if let Some(p) = o.prev {
                self.bigrams.entry((p, c)).or_default().miss();
                if let Some(pp) = o.prev2 {
                    self.trigrams.entry((pp, p, c)).or_default().miss();
                }
            }
            if let Some(t) = o.typed {
                for v in self.confusions.values_mut() {
                    *v *= 0.999;
                }
                *self.confusions.entry((c, t)).or_default() += 1.0;
                *self.classes.entry(classify(c, t, o.next)).or_default() += 1;
            }
            return;
        }
        // The correct press completes the position; any wrong press before it makes it a miss.
        self.gate.entry(c).or_default().push(!o.first_try);
        if o.first_try {
            self.keys.entry(c).or_default().hit();
            if let Some(p) = o.prev {
                self.bigrams.entry((p, c)).or_default().hit();
                if let Some(pp) = o.prev2 {
                    self.trigrams.entry((pp, p, c)).or_default().hit();
                }
            }
            if let Some(l) = o.latency_ms {
                self.keys.entry(c).or_default().latency(l);
                if let Some(p) = o.prev {
                    self.bigrams.entry((p, c)).or_default().latency(l);
                    if let Some(pp) = o.prev2 {
                        self.trigrams.entry((pp, p, c)).or_default().latency(l);
                    }
                }
            }
        }
    }

    /// Weakness of a single character in [0, 3]. Unknown/rarely seen characters get a moderate
    /// exploration weight so they keep appearing until there is enough data.
    /// The learner's own average: mean error rate and median key latency (ms) over keys with
    /// enough data. Weakness is measured against this, so a slow beginner still gets their
    /// *relatively* weak keys trained instead of everything looking equally weak.
    pub fn baseline(&self) -> (f64, f64) {
        let ks: Vec<&Stat> = self.keys.iter().filter(|(c, s)| **c != ' ' && s.total >= 8).map(|(_, s)| s).collect();
        if ks.is_empty() {
            return (0.05, 0.0);
        }
        let err = ks.iter().map(|s| s.err_rate()).sum::<f64>() / ks.len() as f64;
        let mut lats: Vec<f64> = ks.iter().filter(|s| s.lat_n >= 5).filter_map(|s| s.lat_ms()).collect();
        lats.sort_by(|a, b| a.total_cmp(b));
        let lat = if lats.is_empty() { 0.0 } else { lats[lats.len() / 2] };
        (err, lat)
    }

    /// Weakness of a character in [0, 4], from the model selected by `mode`
    /// (`V2::key_weakness` or `legacy_key_weakness`). Rarely seen characters get 0.6.
    pub fn key_weakness(&self, c: char, target_wpm: f64) -> f64 {
        match self.mode {
            WeaknessModel::V2 => self.v2.key_weakness(c),
            WeaknessModel::Legacy => self.legacy_key_weakness(c, target_wpm),
        }
    }

    /// Extra weakness of a bigram beyond what its keys explain.
    // facade for single pairs; the app reads pairs through `top_bigrams`
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn bigram_weakness(&self, a: char, b: char) -> f64 {
        match self.mode {
            WeaknessModel::V2 => self.v2.bigram_weakness(a, b),
            WeaknessModel::Legacy => self.legacy_bigram_weakness(a, b),
        }
    }

    /// The new model has no trigram level (deferred in the design), so it reports none.
    // facade for single pairs; the app reads pairs through `top_bigrams`
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn trigram_weakness(&self, a: char, b: char, c: char) -> f64 {
        match self.mode {
            WeaknessModel::V2 => 0.0,
            WeaknessModel::Legacy => self.legacy_trigram_weakness(a, b, c),
        }
    }

    pub fn top_bigrams(&self, n: usize) -> Vec<((char, char), f64)> {
        match self.mode {
            WeaknessModel::V2 => self.v2.top_bigrams(n),
            WeaknessModel::Legacy => self.legacy_top_bigrams(n),
        }
    }

    /// Contexts `(prev, key, next, weight)` the text generator should practise, only over
    /// `allowed` characters. Legacy has no context level: its pair weaknesses become
    /// `(Some(a), b, None)`.
    pub fn top_contexts(&self, allowed: &HashSet<char>, n: usize) -> Vec<(Option<char>, char, Option<char>, f64)> {
        match self.mode {
            WeaknessModel::V2 => self.v2.top_contexts(allowed, n),
            WeaknessModel::Legacy => self
                .legacy_top_bigrams(usize::MAX)
                .into_iter()
                .filter(|((a, b), _)| allowed.contains(a) && allowed.contains(b))
                .take(n)
                .map(|((a, b), w)| (Some(a), b, None, w.min(4.0)))
                .collect(),
        }
    }

    pub fn top_trigrams(&self, n: usize) -> Vec<((char, char, char), f64)> {
        match self.mode {
            WeaknessModel::V2 => Vec::new(),
            WeaknessModel::Legacy => self.legacy_top_trigrams(n),
        }
    }

    /// Weakest characters among `allowed`.
    pub fn weakest(&self, allowed: &HashSet<char>, target: f64, n: usize) -> Vec<(char, f64)> {
        match self.mode {
            WeaknessModel::V2 => self.v2.weakest(allowed, n),
            WeaknessModel::Legacy => self.legacy_weakest(allowed, target, n),
        }
    }

    /// How often `c` was practised (finished positions in V2, scored rows in legacy).
    pub fn key_seen(&self, c: char) -> u64 {
        match self.mode {
            WeaknessModel::V2 => self.v2.seen(c),
            WeaknessModel::Legacy => self.keys.get(&c).map_or(0, |s| s.total),
        }
    }

    /// First-try error rate of `c` for display.
    pub fn key_err_rate(&self, c: char) -> f64 {
        match self.mode {
            WeaknessModel::V2 => self.v2.err_rate(c),
            WeaknessModel::Legacy => self.keys.get(&c).map_or(0.0, Stat::err_rate),
        }
    }

    /// Speed of `c` in WPM for display (word-internal in V2).
    pub fn key_wpm(&self, c: char) -> Option<f64> {
        match self.mode {
            WeaknessModel::V2 => self.v2.wpm(c),
            WeaknessModel::Legacy => self.keys.get(&c).and_then(Stat::wpm),
        }
    }

    /// Error context of `c` as one German sentence for the statistics view. Mode-independent:
    /// only V2 keeps contexts. `None` when `c` is rarely seen or has no first-try errors.
    pub fn context_explanation(&self, c: char) -> Option<String> {
        self.v2.explain(c)
    }

    /// Legacy weakness in [0, 4]: mistakes weigh most (absolute and relative to the learner's
    /// own average), then being slower than one's own median key, then uneven rhythm.
    /// Rarely seen characters get a moderate exploration weight.
    fn legacy_key_weakness(&self, c: char, _target_wpm: f64) -> f64 {
        let Some(s) = self.keys.get(&c) else { return 0.6 };
        if s.total < 5 {
            return 0.6;
        }
        let (base_err, base_lat) = self.baseline();
        let er = s.err_rate();
        let e = (er - 0.03).max(0.0) * 8.0 + (er - base_err).max(0.0) * 12.0;
        let sp = match s.lat_ms() {
            Some(l) if base_lat > 0.0 && s.lat_n >= 5 => (l / base_lat - 1.1).max(0.0) * 2.0,
            _ => 0.0,
        };
        let r = if s.lat_n >= 12 { (s.rhythm_sd() - 0.35).max(0.0) * 1.5 } else { 0.0 };
        // Keep practising a key with recent mistakes until a clean streak confirms the fix -
        // otherwise it disappears from the text as soon as its error rate dips, and the
        // confirmation takes ever longer the more keys are unlocked.
        let probation = if s.on_probation() { 0.8 } else { 0.0 };
        (e + sp + r + probation).min(4.0)
    }

    /// Extra weakness of a bigram beyond what its second key explains.
    fn legacy_bigram_weakness(&self, a: char, b: char) -> f64 {
        let (Some(bs), Some(ks)) = (self.bigrams.get(&(a, b)), self.keys.get(&b)) else { return 0.0 };
        if bs.total < 8 {
            return 0.0;
        }
        let e = (bs.err_rate() - ks.err_rate() - 0.03).max(0.0) * 10.0;
        let sp = match (bs.lat_ms(), ks.lat_ms()) {
            (Some(x), Some(y)) if bs.lat_n >= 6 => (x / y - 1.15).max(0.0) * 2.0,
            _ => 0.0,
        };
        let r = if bs.lat_n >= 8 { (bs.rhythm_sd() - ks.rhythm_sd() - 0.1).max(0.0) * 1.5 } else { 0.0 };
        (e + sp + r).min(3.0)
    }

    fn legacy_trigram_weakness(&self, a: char, b: char, c: char) -> f64 {
        let (Some(t), Some(bs)) = (self.trigrams.get(&(a, b, c)), self.bigrams.get(&(b, c))) else { return 0.0 };
        if t.total < 8 || t.lat_n < 6 {
            return 0.0;
        }
        let e = (t.err_rate() - bs.err_rate() - 0.03).max(0.0) * 10.0;
        let sp = match (t.lat_ms(), bs.lat_ms()) {
            (Some(x), Some(y)) => (x / y - 1.2).max(0.0) * 2.0,
            _ => 0.0,
        };
        (e + sp).min(3.0)
    }

    fn legacy_top_bigrams(&self, n: usize) -> Vec<((char, char), f64)> {
        let mut v: Vec<_> = self
            .bigrams
            .keys()
            .map(|&(a, b)| ((a, b), self.legacy_bigram_weakness(a, b)))
            .filter(|(_, w)| *w > 0.05)
            .collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1));
        v.truncate(n);
        v
    }

    fn legacy_top_trigrams(&self, n: usize) -> Vec<((char, char, char), f64)> {
        let mut v: Vec<_> = self
            .trigrams
            .keys()
            .map(|&(a, b, c)| ((a, b, c), self.legacy_trigram_weakness(a, b, c)))
            .filter(|(_, w)| *w > 0.05)
            .collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1));
        v.truncate(n);
        v
    }

    pub fn top_confusions(&self, n: usize) -> Vec<((char, char), f64)> {
        let mut v: Vec<_> = self.confusions.iter().filter(|(_, c)| **c >= 2.0).map(|(k, c)| (*k, *c)).collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1));
        v.truncate(n);
        v
    }

    fn legacy_weakest(&self, allowed: &HashSet<char>, target: f64, n: usize) -> Vec<(char, f64)> {
        let mut v: Vec<_> = allowed
            .iter()
            .filter(|c| **c != ' ')
            .filter(|c| self.keys.get(c).is_some_and(|s| s.total >= 5))
            .map(|&c| (c, self.legacy_key_weakness(c, target)))
            .filter(|(_, w)| *w > 0.05)
            .collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1));
        v.truncate(n);
        v
    }
}

// ---------------------------------------------------------------- unlock stages

pub enum Stage {
    Chars(&'static str),
    Shift,
}

pub const STAGES: &[Stage] = &[
    Stage::Chars("asdfjklö "),
    Stage::Chars("e"),
    Stage::Chars("n"),
    Stage::Chars("i"),
    Stage::Chars("r"),
    Stage::Chars("t"),
    Stage::Chars("h"),
    Stage::Chars("u"),
    Stage::Chars("g"),
    Stage::Chars("c"),
    Stage::Chars("m"),
    Stage::Chars("o"),
    Stage::Chars("b"),
    Stage::Chars("w"),
    Stage::Chars("z"),
    Stage::Chars("p"),
    Stage::Chars("v"),
    Stage::Chars("ü"),
    Stage::Chars("ä"),
    Stage::Chars("ß"),
    Stage::Chars("y"),
    Stage::Chars("x"),
    Stage::Chars("q"),
    Stage::Shift,
    Stage::Chars(".,"),
    Stage::Chars("-?!"),
    Stage::Chars(":;\""),
    Stage::Chars("12345"),
    Stage::Chars("67890"),
    Stage::Chars("()/&%"),
    Stage::Chars("$§=+*#'_<>"),
    Stage::Chars("@€~|"),
    Stage::Chars("\\{}[]"),
    Stage::Chars("^´`"),
];

pub fn stage_label(i: usize) -> String {
    match &STAGES[i] {
        Stage::Chars(s) => s.trim().chars().map(|c| c.to_string()).collect::<Vec<_>>().join(" "),
        Stage::Shift => "Großschreibung (Shift)".into(),
    }
}

/// Characters (incl. upper case if Shift is unlocked) allowed with `n_stages` unlocked.
pub fn allowed_chars(n_stages: usize) -> (HashSet<char>, bool) {
    let mut set = HashSet::new();
    let mut shift = false;
    for st in STAGES.iter().take(n_stages) {
        match st {
            Stage::Chars(s) => set.extend(s.chars()),
            Stage::Shift => shift = true,
        }
    }
    if shift {
        // 'ß' uppercases to "SS" - only keep single-char uppercase forms.
        let upper: Vec<char> = set
            .iter()
            .filter(|c| c.is_alphabetic())
            .filter_map(|c| {
                let u: Vec<char> = c.to_uppercase().collect();
                (u.len() == 1).then(|| u[0])
            })
            .collect();
        set.extend(upper);
    }
    (set, shift)
}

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
    // Upper bound of the slow decayed rate, so a lucky clean run cannot open the gate (AD-8).
    let b = g.upper();
    if b > GATE_MAX_ERR {
        return Err(format!(
            "Fehler bis {:.0} % (gemessen {:.0} %, max. {:.0} %)",
            b * 100.0,
            g.err_rate() * 100.0,
            GATE_MAX_ERR * 100.0
        ));
    }
    let need_wpm = target * 0.7;
    match model.key_wpm(c) {
        Some(w) if w >= need_wpm => Ok(()),
        Some(w) => Err(format!("Tempo {:.0} von {:.0} WPM", w, need_wpm)),
        None => Err("noch kein Tempo gemessen".into()),
    }
}

/// Can the next stage be unlocked? Checks every unlocked character (Space excluded; upper case
/// letters are judged together with their lower case key).
pub fn readiness(model: &Model, n_stages: usize, target: f64) -> Readiness {
    let mut worst: Option<(char, String, f64)> = None;
    let mut chars: Vec<char> = Vec::new();
    for st in STAGES.iter().take(n_stages) {
        if let Stage::Chars(s) = st {
            chars.extend(s.chars().filter(|c| *c != ' '));
        }
    }
    for c in chars {
        if let Err(msg) = char_ready(model, c, target) {
            let under = model.gate.get(&c).is_none_or(|g| g.n < min_samples(c) as f64);
            let w = model.key_weakness(c, target) + if under { 5.0 } else { 0.0 };
            if worst.as_ref().is_none_or(|(_, _, ww)| w > *ww) {
                worst = Some((c, msg, w));
            }
        }
    }
    Readiness { ready: worst.is_none(), blocker: worst.map(|(c, m, _)| (c, m)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obs(c: char, correct: bool, typed: char, lat: f32) -> Obs {
        Obs {
            session_id: 1,
            t_ms: 0.0,
            expected: c,
            typed: Some(typed),
            sc: 0,
            correct,
            first_try: correct,
            latency_ms: Some(lat),
            prev: None,
            prev2: None,
            next: None,
        }
    }

    const MODES: [WeaknessModel; 2] = [WeaknessModel::V2, WeaknessModel::Legacy];

    fn model_in(mode: WeaknessModel) -> Model {
        let mut m = Model::default();
        m.set_mode(mode);
        m
    }

    /// Simulated typists: a flawless one produces no weaknesses, a planted weakness is found.
    /// Runs in both modes.
    #[test]
    fn simulated_typist() {
        for mode in MODES {
            simulated_typist_in(mode);
        }
    }

    fn simulated_typist_in(mode: WeaknessModel) {
        let target = 25.0;
        let mut perfect = model_in(mode);
        let mut flawed = model_in(mode);
        let chars = "asdfjklö";
        for i in 0..2000 {
            let c = chars.chars().nth(i % 8).unwrap();
            perfect.observe(&obs(c, true, c, 250.0));
            if c == 'k' && i % 3 == 0 {
                flawed.observe(&obs('k', false, 'd', 0.0));
            }
            let lat = if c == 'ö' { 900.0 } else { 250.0 };
            flawed.observe(&obs(c, true, c, lat));
        }
        let allowed: HashSet<char> = chars.chars().collect();
        assert!(perfect.weakest(&allowed, target, 10).is_empty());
        let weak: Vec<char> = flawed.weakest(&allowed, target, 2).into_iter().map(|x| x.0).collect();
        assert!(weak.contains(&'k') && weak.contains(&'ö'), "{mode:?}: {weak:?}");
        assert!(readiness(&perfect, 1, target).ready);
        assert!(!readiness(&flawed, 1, target).ready);
        assert_eq!(flawed.top_confusions(1)[0].0, ('k', 'd'));
    }

    #[test]
    fn recovery_fades_weakness() {
        for mode in MODES {
            recovery_fades_weakness_in(mode);
        }
    }

    fn recovery_fades_weakness_in(mode: WeaknessModel) {
        let mut m = model_in(mode);
        for _ in 0..30 {
            m.observe(&obs('a', false, 's', 0.0));
            m.observe(&obs('a', true, 'a', 250.0));
        }
        let before = m.key_weakness('a', 25.0);
        for _ in 0..200 {
            m.observe(&obs('a', true, 'a', 250.0));
        }
        let after = m.key_weakness('a', 25.0);
        assert!(before > 1.0 && after < before * 0.2, "{mode:?}: {before} -> {after}");
    }

    #[test]
    fn weakness_model_setting() {
        assert_eq!(Model::default().mode(), WeaknessModel::V2);
        assert_eq!(WeaknessModel::default(), WeaknessModel::V2);
        assert_eq!(WeaknessModel::from_setting(Some("legacy")), WeaknessModel::Legacy);
        assert_eq!(WeaknessModel::from_setting(Some("v2")), WeaknessModel::V2);
        assert_eq!(WeaknessModel::from_setting(None), WeaknessModel::V2);
        assert_eq!(WeaknessModel::from_setting(Some("xyz")), WeaknessModel::V2);
        for m in MODES {
            assert_eq!(WeaknessModel::from_setting(Some(m.as_setting())), m);
        }
    }

    /// Every facade answer of a model, for comparing two models. Floats are rounded to 1e-9 and
    /// lists sorted by key, because legacy `baseline` sums in `HashMap` order (last-bit noise
    /// between two instances, AD-3) and legacy `weakest` orders ties by `HashSet` order.
    fn answers(m: &Model) -> String {
        let r = |x: f64| format!("{x:.9}");
        let (allowed, _) = allowed_chars(STAGES.len());
        let mut cs: Vec<char> = allowed.iter().copied().collect();
        cs.sort_unstable();
        let keys: Vec<_> = cs
            .iter()
            .map(|&c| (c, r(m.key_weakness(c, 30.0)), m.key_seen(c), r(m.key_err_rate(c)), m.key_wpm(c).map(r)))
            .collect();
        let mut weak: Vec<_> = m.weakest(&allowed, 30.0, 1000).into_iter().map(|(c, w)| (c, r(w))).collect();
        weak.sort();
        let mut pairs: Vec<_> =
            m.top_bigrams(100_000).into_iter().map(|((a, b), w)| ((a, b), r(w), r(m.bigram_weakness(a, b)))).collect();
        pairs.sort();
        let mut tri: Vec<_> = m
            .top_trigrams(100_000)
            .into_iter()
            .map(|((a, b, c), w)| ((a, b, c), r(w), r(m.trigram_weakness(a, b, c))))
            .collect();
        tri.sort();
        let mut conf: Vec<_> = m.top_confusions(1000).into_iter().map(|(k, n)| (k, r(n))).collect();
        conf.sort();
        format!("{keys:?}|{weak:?}|{pairs:?}|{tri:?}|{conf:?}|{}", readiness(m, 1, 30.0).ready)
    }

    #[test]
    fn switching_modes_needs_no_replay() {
        let log = v2::tests::context_log(21, 700);
        let mut m = Model::default();
        let mut legacy_only = model_in(WeaknessModel::Legacy);
        for o in &log {
            m.observe(o);
            legacy_only.observe(o);
        }
        let v2_before = answers(&m);
        m.set_mode(WeaknessModel::Legacy);
        assert_eq!(m.mode(), WeaknessModel::Legacy);
        let legacy = answers(&m);
        assert_eq!(legacy, answers(&legacy_only));
        assert_ne!(legacy, v2_before, "the modes must answer differently on this log");
        m.set_mode(WeaknessModel::V2);
        assert_eq!(answers(&m), v2_before);
    }

    /// `Model::observe` feeds the V2 part exactly like a standalone `V2` (same state hash) and
    /// still counts every row in the legacy `total`.
    #[test]
    fn model_feeds_v2_and_legacy_alike() {
        let log = v2::tests::context_log(8, 300);
        let mut m = Model::default();
        log.iter().for_each(|o| m.observe(o));
        let mut v2_only = V2::default();
        log.iter().for_each(|o| v2_only.observe(o));
        assert_eq!(m.v2.state_hash(), v2_only.state_hash());
        assert_eq!(m.total, log.len() as u64);
    }

    /// AD-5 through the facade: `b` mostly starts words; the reading pause is no key weakness in
    /// V2, while legacy books it on `b`.
    #[test]
    fn word_start_pause_is_no_weakness_in_v2() {
        let log = latency::tests::typist_log(11, 3000, 200.0);
        let mut m = Model::default();
        log.iter().for_each(|o| m.observe(o));
        let (b, e) = (m.key_weakness('b', 30.0), m.key_weakness('e', 30.0));
        assert!(b <= e + 0.05, "v2 b {b:.3} e {e:.3}");
        m.set_mode(WeaknessModel::Legacy);
        let (lb, le) = (m.key_weakness('b', 30.0), m.key_weakness('e', 30.0));
        assert!(lb > le, "legacy b {lb:.3} e {le:.3}");
    }

    #[test]
    fn context_pair_shows_in_v2_without_trigrams() {
        let log = v2::tests::context_log(3, 1500);
        let mut m = Model::default();
        log.iter().for_each(|o| m.observe(o));
        assert!(m.top_bigrams(40).iter().any(|(p, _)| *p == ('l', 'k')));
        assert!(m.top_trigrams(5).is_empty());
        assert_eq!(m.trigram_weakness('l', 'l', 'k'), 0.0);
        assert!(m.bigram_weakness('l', 'k') > 0.05);
    }

    /// `top_contexts` follows the mode: V2 contexts, or legacy pairs as `(Some(a), b, None)`;
    /// locked characters are filtered in both.
    #[test]
    fn top_contexts_follow_the_mode() {
        let log = v2::tests::context_log(3, 1500);
        let mut m = Model::default();
        log.iter().for_each(|o| m.observe(o));
        let allowed: HashSet<char> = "asdfjklö ".chars().collect();
        let v = m.top_contexts(&allowed, 40);
        assert_eq!((v[0].0, v[0].1), (Some('l'), 'k'));
        assert!(v.iter().any(|t| (t.0, t.1, t.2) == (Some('l'), 'k', None)));
        m.set_mode(WeaknessModel::Legacy);
        let l = m.top_contexts(&allowed, 40);
        let mut expect: Vec<_> = m.top_bigrams(usize::MAX).into_iter().map(|((a, b), w)| (Some(a), b, None, w)).collect();
        expect.truncate(40);
        let key = |v: &[(Option<char>, char, Option<char>, f64)]| {
            let mut k: Vec<_> = v.iter().map(|t| (t.0, t.1, t.2, format!("{:.9}", t.3))).collect();
            k.sort();
            k
        };
        assert_eq!(key(&l), key(&expect));
        assert!(l.iter().all(|t| t.2.is_none() && t.0.is_some()));
        let no_l: HashSet<char> = "asdfjkö ".chars().collect();
        for mode in MODES {
            m.set_mode(mode);
            assert!(m.top_contexts(&no_l, 40).iter().all(|(p, c, nx, _)| *c != 'l' && *p != Some('l') && *nx != Some('l')));
        }
    }

    #[test]
    fn same_log_gives_the_same_v2_answers() {
        let log = v2::tests::context_log(13, 500);
        let replay = || {
            let mut m = Model::default();
            log.iter().for_each(|o| m.observe(o));
            m
        };
        let (a, b) = (replay(), replay());
        assert_eq!(a.v2.state_hash(), b.v2.state_hash());
        assert_eq!(answers(&a), answers(&b));
    }

    /// Seeded synthetic log of `rows` rows: several sessions, words over the full lower-case
    /// alphabet, ~3 % wrong presses, latencies with occasional pauses.
    fn synthetic_rows(rows: usize) -> Vec<Obs> {
        let letters: Vec<char> = "abcdefghijklmnopqrstuvwxyzäöüß".chars().collect();
        let mut rng = crate::textgen::Rng::new(0x5eed_0005);
        let mut log = Vec::with_capacity(rows + 8);
        let mut text: Vec<char> = Vec::new();
        let (mut i, mut session, mut t) = (0usize, 1i64, 0.0f64);
        while log.len() < rows {
            if i + 2 >= text.len() {
                text.clear();
                for _ in 0..200 {
                    for _ in 0..2 + rng.range(6) {
                        text.push(letters[rng.range(letters.len())]);
                    }
                    text.push(' ');
                }
                i = 0;
                session += 1;
                t = 0.0;
            }
            let c = text[i];
            let prev = i.checked_sub(1).map(|j| text[j]);
            let prev2 = i.checked_sub(2).map(|j| text[j]);
            let next = text.get(i + 1).copied();
            let wrong = rng.f() < 0.03;
            let mut o = Obs {
                session_id: session,
                t_ms: t,
                expected: c,
                typed: Some(c),
                sc: 0,
                correct: true,
                first_try: !wrong,
                latency_ms: None,
                prev,
                prev2,
                next,
            };
            if wrong {
                t += 150.0;
                log.push(Obs { correct: false, typed: Some(letters[rng.range(letters.len())]), t_ms: t, ..o.clone() });
            }
            let lat = if rng.f() < 0.01 { None } else { Some(120.0 + 300.0 * rng.f() as f32) };
            t += lat.unwrap_or(3000.0) as f64;
            o.t_ms = t;
            o.latency_ms = lat;
            log.push(o);
            i += 1;
        }
        log
    }

    /// AD-7/AD-9: `cargo test --release replay_cost -- --ignored --nocapture`. Replays 1 000 000
    /// synthetic rows into the full `Model` (legacy and V2). Prints numbers only.
    #[test]
    #[ignore]
    fn replay_cost() {
        let log = synthetic_rows(1_000_000);
        let start = std::time::Instant::now();
        let mut m = Model::default();
        for o in &log {
            m.observe(o);
        }
        let total = start.elapsed().as_secs_f64();
        let per_row_us = total * 1e6 / log.len() as f64;
        // a query after the replay must not dominate either
        let q = std::time::Instant::now();
        let (allowed, _) = allowed_chars(STAGES.len());
        let w = m.weakest(&allowed, 30.0, 10).len() + m.top_bigrams(40).len();
        let query_ms = q.elapsed().as_secs_f64() * 1e3;
        println!("rows: {}", log.len());
        println!("replay: {total:.3} s, mean observe {per_row_us:.3} us, first query {query_ms:.3} ms ({w} entries)");
        if cfg!(debug_assertions) {
            println!("debug build: limits are checked in release only (cargo test --release)");
            return;
        }
        assert!(total < 1.0, "replay {total:.3} s >= 1 s");
        assert!(per_row_us < 10.0, "mean observe {per_row_us:.3} us >= 10 us");
    }

    /// Spearman rank correlation with average ranks for ties.
    fn spearman(x: &[f64], y: &[f64]) -> f64 {
        fn ranks(v: &[f64]) -> Vec<f64> {
            let mut idx: Vec<usize> = (0..v.len()).collect();
            idx.sort_by(|&a, &b| v[a].total_cmp(&v[b]));
            let mut r = vec![0.0; v.len()];
            let mut i = 0;
            while i < idx.len() {
                let mut j = i;
                while j + 1 < idx.len() && v[idx[j + 1]] == v[idx[i]] {
                    j += 1;
                }
                let avg = (i + j) as f64 / 2.0 + 1.0;
                idx[i..=j].iter().for_each(|&k| r[k] = avg);
                i = j + 1;
            }
            r
        }
        let (rx, ry) = (ranks(x), ranks(y));
        let n = x.len() as f64;
        let (mx, my) = (rx.iter().sum::<f64>() / n, ry.iter().sum::<f64>() / n);
        let cov: f64 = rx.iter().zip(&ry).map(|(a, b)| (a - mx) * (b - my)).sum();
        let sx: f64 = rx.iter().map(|a| (a - mx).powi(2)).sum::<f64>().sqrt();
        let sy: f64 = ry.iter().map(|b| (b - my).powi(2)).sum::<f64>().sqrt();
        if sx == 0.0 || sy == 0.0 { 0.0 } else { cov / (sx * sy) }
    }

    #[test]
    fn spearman_basics() {
        assert!((spearman(&[1.0, 2.0, 3.0], &[10.0, 20.0, 30.0]) - 1.0).abs() < 1e-12);
        assert!((spearman(&[1.0, 2.0, 3.0], &[3.0, 2.0, 1.0]) + 1.0).abs() < 1e-12);
        assert_eq!(spearman(&[1.0, 1.0], &[1.0, 2.0]), 0.0);
    }

    /// Beyond-criteria check on real data: `TIPPEN_EVAL_DB=<copy> cargo test facade_on_real_db
    /// -- --ignored --nocapture`. Opens the DB read-only; prints labels, counts and numbers only.
    #[test]
    #[ignore]
    fn facade_on_real_db() {
        let Some(path) = std::env::var_os("TIPPEN_EVAL_DB") else {
            println!("facade_on_real_db: TIPPEN_EVAL_DB not set, skipped");
            return;
        };
        let store = crate::storage::Store::open_read_only(std::path::Path::new(&path))
            .unwrap_or_else(|e| panic!("TIPPEN_EVAL_DB: cannot open read-only: {:?}", e.sqlite_error_code()));
        let obs = store.all_obs();
        assert!(!obs.is_empty(), "no keystroke rows");
        let replay = || {
            let start = std::time::Instant::now();
            let mut m = Model::default();
            obs.iter().for_each(|o| m.observe(o));
            (m, start.elapsed().as_secs_f64())
        };
        let (mut m, secs) = replay();
        let (m2, _) = replay();
        let (allowed, _) = allowed_chars(STAGES.len());
        let mut cs: Vec<char> = allowed.iter().copied().collect();
        cs.sort_unstable();
        // INV-2: same V2 state and answers
        assert_eq!(m.v2.state_hash(), m2.v2.state_hash(), "v2 replays differ");
        // no Debug of the values on failure: they hold real-DB characters (INV-4)
        assert!(m.weakest(&allowed, 30.0, 20) == m2.weakest(&allowed, 30.0, 20), "weakest differs");
        assert!(m.top_bigrams(40) == m2.top_bigrams(40), "top_bigrams differs");
        let v2_w: Vec<f64> = cs.iter().map(|&c| m.key_weakness(c, 30.0)).collect();
        let bad = v2_w.iter().filter(|w| !w.is_finite() || !(0.0..=4.0).contains(*w)).count();
        assert_eq!(bad, 0, "{bad} v2 weaknesses outside [0, 4]");
        let v2_seen: Vec<u64> = cs.iter().map(|&c| m.key_seen(c)).collect();
        let v2_top: Vec<char> = m.weakest(&allowed, 30.0, 5).into_iter().map(|x| x.0).collect();
        let v2_pairs = m.top_bigrams(40).len();
        let v2_tri = m.top_trigrams(40).len();
        m.set_mode(WeaknessModel::Legacy);
        let legacy_w: Vec<f64> = cs.iter().map(|&c| m.key_weakness(c, 30.0)).collect();
        let legacy_top: Vec<char> = m.weakest(&allowed, 30.0, 5).into_iter().map(|x| x.0).collect();
        let legacy_pairs = m.top_bigrams(40).len();
        let legacy_tri = m.top_trigrams(40).len();
        let both: Vec<usize> = (0..cs.len()).filter(|&i| cs[i] != ' ' && v2_seen[i] >= 5).collect();
        let x: Vec<f64> = both.iter().map(|&i| legacy_w[i]).collect();
        let y: Vec<f64> = both.iter().map(|&i| v2_w[i]).collect();
        let overlap = v2_top.iter().filter(|c| legacy_top.contains(c)).count();
        println!("rows: {}, replay {:.3} s", obs.len(), secs);
        println!(
            "practised keys (seen >= 5) with weakness > 0.5: v2 {}, legacy {} of {}",
            y.iter().filter(|w| **w > 0.5).count(),
            x.iter().filter(|w| **w > 0.5).count(),
            both.len()
        );
        println!("spearman legacy vs v2 over {} keys (seen >= 5): {:.3}", both.len(), spearman(&x, &y));
        println!("top-5 overlap: {overlap} of {}", v2_top.len().min(legacy_top.len()));
        println!("top_bigrams(40) length: v2 {v2_pairs}, legacy {legacy_pairs}; top_trigrams(40): v2 {v2_tri}, legacy {legacy_tri}");
    }

    /// BUG-01/02: a key that stays at ~12 % first-try errors must never unlock the next stage,
    /// even though clean streaks of 10+ hits happen often at that rate. Every block of 25
    /// positions holds exactly 3 misses (12 %) at seeded random places, so every window of
    /// the last 100 positions holds at least 9 misses (> 8 %).
    #[test]
    fn unlock_gate_holds_at_12_percent() {
        let mut rng = crate::textgen::Rng::new(0x5eed_0002);
        let mut m = Model::default();
        let mut longest_streak = 0;
        let mut streak = 0;
        for block in 0..40 {
            let mut misses = [false; 25];
            let mut placed = 0;
            while placed < 3 {
                let i = rng.range(25);
                if !misses[i] {
                    misses[i] = true;
                    placed += 1;
                }
            }
            for (i, &miss) in misses.iter().enumerate() {
                if miss {
                    m.observe(&obs('u', false, 'i', 0.0));
                    let mut fix = obs('u', true, 'u', 250.0);
                    fix.first_try = false;
                    m.observe(&fix);
                    streak = 0;
                } else {
                    m.observe(&obs('u', true, 'u', 250.0));
                    streak += 1;
                    longest_streak = longest_streak.max(streak);
                }
                if block * 25 + i >= 100 {
                    let r = char_ready(&m, 'u', 0.0);
                    assert!(r.is_err(), "u ready at position {}", block * 25 + i);
                }
            }
        }
        assert!(longest_streak >= STREAK_FIXED, "sequence must contain clean streaks");
    }

    /// BUG-02 on real data: replays a keystroke DB (opened read-only) given by TIPPEN_EVAL_DB;
    /// skipped when the variable is unset. Target 0 WPM, so only the error rate can block.
    #[test]
    fn replay_real_db_u_not_ready() {
        let Some(path) = std::env::var_os("TIPPEN_EVAL_DB") else { return };
        let store = crate::storage::Store::open_read_only(std::path::Path::new(&path)).expect("open eval db");
        let mut m = Model::default();
        for o in store.all_obs() {
            m.observe(&o);
        }
        let r = char_ready(&m, 'u', 0.0);
        assert!(r.as_ref().is_err_and(|msg| msg.starts_with("Fehler")), "{r:?}");
    }

    /// Feeds `n` completed positions of `c`; each is a first-try miss with probability `p_miss`
    /// (seeded iid). Calls `check` after every position with its index.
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

    #[test]
    fn wilson_bound_values() {
        let b = wilson_upper(12.0, 100.0);
        assert!((b - 0.150).abs() <= 0.005, "{b}");
        let b = wilson_upper(0.03 * 50.0, 50.0);
        assert!((b - 0.058).abs() <= 0.005, "{b}");
        assert_eq!(wilson_upper(0.0, 0.0), 1.0);
        assert_eq!(Gate::default().upper(), 1.0);
    }

    /// INV-2 / AD-8: iid misses at 12 % never pass the gate once n_eff is large, although the
    /// decayed rate itself sometimes dips to 8 % or below. The bound is a probability, not a
    /// guarantee: over many seeds a 12 % key still passes at ~0.2 % of its positions (the bug-2
    /// window rule: ~15 %), so the strict run uses one fixed seed and the rate is checked apart.
    #[test]
    fn u_at_12_percent_blocks() {
        for mode in MODES {
            let mut m = model_in(mode);
            let mut low_rate = 0;
            iid_positions(&mut m, 'u', 2000, 0.12, 0x5eed_0007, |m, i| {
                if i >= 150 {
                    let r = char_ready(m, 'u', 0.0);
                    assert!(r.as_ref().is_err_and(|msg| msg.starts_with("Fehler")), "position {i}: {r:?}");
                    low_rate += (m.gate[&'u'].err_rate() <= 0.08) as usize;
                }
            });
            assert_eq!(m.gate[&'u'].positions, 2000);
            assert!(low_rate > 0, "the decayed rate must dip to 8 % somewhere for the test to mean anything");
        }
        // across seeds: positions after the first 150 at which a 12 % key passes the error part
        let (mut passed, mut checked) = (0, 0);
        for seed in 1..=20 {
            let mut m = Model::default();
            iid_positions(&mut m, 'u', 2000, 0.12, seed, |m, i| {
                if i >= 150 {
                    checked += 1;
                    passed += (m.gate[&'u'].upper() <= GATE_MAX_ERR) as usize;
                }
            });
        }
        assert!(passed * 100 < checked, "12 % key passed at {passed} of {checked} positions");
    }

    #[test]
    fn gate_opens_at_3_percent() {
        for mode in MODES {
            let mut m = model_in(mode);
            iid_positions(&mut m, 'a', 300, 0.03, 0x5eed_0003, |_, _| {});
            assert_eq!(char_ready(&m, 'a', 0.0), Ok(()));
        }
    }

    #[test]
    fn gate_needs_samples() {
        for mode in MODES {
            let mut m = model_in(mode);
            iid_positions(&mut m, 'a', 10, 0.0, 1, |_, _| {});
            let r = char_ready(&m, 'a', 0.0);
            assert!(r.as_ref().is_err_and(|msg| msg.contains("Anschläge")), "{r:?}");
            assert!(char_ready(&model_in(mode), 'a', 0.0).is_err_and(|msg| msg.contains("Anschläge")));
        }
    }

    /// The gate counts are fed in both modes; only the speed part follows the facade.
    #[test]
    fn gate_error_part_ignores_mode() {
        let mut bad = Model::default();
        iid_positions(&mut bad, 'u', 400, 0.12, 0x5eed_0012, |_, _| {});
        let v2 = char_ready(&bad, 'u', 0.0);
        assert!(v2.as_ref().is_err_and(|msg| msg.starts_with("Fehler")), "{v2:?}");
        bad.set_mode(WeaknessModel::Legacy);
        assert_eq!(char_ready(&bad, 'u', 0.0), v2);

        let mut good = Model::default();
        iid_positions(&mut good, 'a', 300, 0.0, 1, |_, _| {});
        let target = 100.0;
        for mode in MODES {
            good.set_mode(mode);
            let w = good.key_wpm('a').expect("speed measured");
            assert_eq!(char_ready(&good, 'a', target), Err(format!("Tempo {:.0} von {:.0} WPM", w, target * 0.7)));
            assert_eq!(char_ready(&good, 'a', 0.0), Ok(()));
        }
        assert_eq!(good.key_wpm('a'), good.keys[&'a'].wpm(), "legacy speed is the legacy `Stat::wpm`");
    }

    /// Beyond-criteria check on real data: `TIPPEN_EVAL_DB=<copy> cargo test gate_on_real_db
    /// -- --ignored --nocapture`. Counts how many completed positions of the probe key pass the
    /// error part under the old window rule (bug 2: last 100 positions, <= 8 %) and under the
    /// new bound. Prints counts only (INV-4).
    #[test]
    #[ignore]
    fn gate_on_real_db() {
        let Some(path) = std::env::var_os("TIPPEN_EVAL_DB") else {
            println!("gate_on_real_db: TIPPEN_EVAL_DB not set, skipped");
            return;
        };
        let store = crate::storage::Store::open_read_only(std::path::Path::new(&path))
            .unwrap_or_else(|e| panic!("TIPPEN_EVAL_DB: cannot open read-only: {:?}", e.sqlite_error_code()));
        let probe = 'u';
        let mut m = Model::default();
        let mut window: std::collections::VecDeque<bool> = std::collections::VecDeque::new();
        let (mut positions, mut old_pass, mut new_pass, mut both_sampled) = (0u64, 0u64, 0u64, 0u64);
        for o in store.all_obs() {
            m.observe(&o);
            if o.expected != probe || !o.correct {
                continue;
            }
            positions += 1;
            window.push_back(!o.first_try);
            if window.len() > 100 {
                window.pop_front();
            }
            let total = m.keys.get(&probe).map_or(0, |s| s.total);
            let g = m.gate[&probe];
            if total < min_samples(probe) || g.n < min_samples(probe) as f64 {
                continue;
            }
            both_sampled += 1;
            let old_rate = window.iter().filter(|x| **x).count() as f64 / window.len() as f64;
            old_pass += (old_rate <= 0.08) as u64;
            new_pass += (g.upper() <= GATE_MAX_ERR) as u64;
        }
        println!("probe positions: {positions}, with enough samples: {both_sampled}");
        println!("error part passes: old window rule {old_pass}, new upper bound {new_pass}");
        let g = m.gate[&probe];
        println!("end: n_eff {:.1}, decayed rate {:.1} %, bound {:.1} %", g.n, g.err_rate() * 100.0, g.upper() * 100.0);
        assert_eq!(g.positions, positions);
    }

    #[test]
    fn classification() {
        assert_eq!(classify('a', 'A', None), ErrClass::Shift);
        assert_eq!(classify('f', 'g', None), ErrClass::Neighbor);
        assert_eq!(classify('d', 'k', None), ErrClass::WrongHand);
        assert_eq!(classify('d', 'e', None), ErrClass::SameFinger);
        assert_eq!(classify('e', 'i', Some('i')), ErrClass::Transposition);
    }

    #[test]
    fn stages_cover_all_chars() {
        let (set, shift) = allowed_chars(STAGES.len());
        assert!(shift);
        for c in "abcdefghijklmnopqrstuvwxyzäöüß ABCÄÖÜ.,-?!:;\"0123456789@€^".chars() {
            assert!(set.contains(&c), "missing {c}");
            assert!(keymap().strokes(c).is_some(), "no strokes for {c}");
        }
    }
}
