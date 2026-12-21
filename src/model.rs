//! Adaptive weakness model. Everything is derived from the raw keystroke log (`Obs`), so the
//! model can be rebuilt at any time by replaying the log. Decay is count based (per observation
//! of an item), which makes replays deterministic and lets old data lose weight.

#[cfg(test)]
mod eval;
// Replay unit of the next model (AD-2); production use starts with the feature story (S2).
#[cfg_attr(not(test), allow(dead_code))]
pub mod position;
// Context features per position (S2); production use starts with the estimator stories.
#[cfg_attr(not(test), allow(dead_code))]
pub mod features;
// Word-internal key latency (S4); production use starts with the facade switch (S5).
#[cfg_attr(not(test), allow(dead_code))]
pub mod latency;
#[cfg_attr(not(test), allow(dead_code))]
pub mod error_tree;

use crate::keymap::{Finger, keymap};
use std::collections::{HashMap, HashSet};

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

/// How many of a key's most recent character positions the unlock check looks at.
const RECENT_WINDOW: u32 = 100;

/// First-try outcomes of a key's last `RECENT_WINDOW` character positions (bit set = miss).
/// Unlike the decayed `Stat` rate this cannot be pushed down by a lucky clean streak.
#[derive(Clone, Copy, Debug, Default)]
pub struct Recent {
    bits: u128,
    n: u32,
}

impl Recent {
    fn push(&mut self, miss: bool) {
        let mask = (1u128 << RECENT_WINDOW) - 1;
        self.bits = ((self.bits << 1) | miss as u128) & mask;
        self.n = (self.n + 1).min(RECENT_WINDOW);
    }
    /// Share of positions in the window that needed a correction (0 when empty).
    pub fn err_rate(&self) -> f64 {
        if self.n == 0 { 0.0 } else { self.bits.count_ones() as f64 / self.n as f64 }
    }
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

#[derive(Default, Clone)]
pub struct Model {
    pub keys: HashMap<char, Stat>,
    pub bigrams: HashMap<(char, char), Stat>,
    pub trigrams: HashMap<(char, char, char), Stat>,
    pub confusions: HashMap<(char, char), f64>,
    pub classes: HashMap<ErrClass, u64>,
    /// Per key: first-try outcome of each recent completed position (gates stage unlocks).
    pub recent: HashMap<char, Recent>,
    pub total: u64,
}

impl Model {
    pub fn observe(&mut self, o: &Obs) {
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
        self.recent.entry(c).or_default().push(!o.first_try);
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

    /// Weakness of a character in [0, 4]: mistakes weigh most (absolute and relative to the
    /// learner's own average), then being slower than one's own median key, then uneven rhythm.
    /// Rarely seen characters get a moderate exploration weight.
    pub fn key_weakness(&self, c: char, _target_wpm: f64) -> f64 {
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
    pub fn bigram_weakness(&self, a: char, b: char) -> f64 {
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

    pub fn trigram_weakness(&self, a: char, b: char, c: char) -> f64 {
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

    pub fn top_bigrams(&self, n: usize) -> Vec<((char, char), f64)> {
        let mut v: Vec<_> = self
            .bigrams
            .keys()
            .map(|&(a, b)| ((a, b), self.bigram_weakness(a, b)))
            .filter(|(_, w)| *w > 0.05)
            .collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1));
        v.truncate(n);
        v
    }

    pub fn top_trigrams(&self, n: usize) -> Vec<((char, char, char), f64)> {
        let mut v: Vec<_> = self
            .trigrams
            .keys()
            .map(|&(a, b, c)| ((a, b, c), self.trigram_weakness(a, b, c)))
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

    /// Weakest characters among `allowed`.
    pub fn weakest(&self, allowed: &HashSet<char>, target: f64, n: usize) -> Vec<(char, f64)> {
        let mut v: Vec<_> = allowed
            .iter()
            .filter(|c| **c != ' ')
            .filter(|c| self.keys.get(c).is_some_and(|s| s.total >= 5))
            .map(|&c| (c, self.key_weakness(c, target)))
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
    let s = model.keys.get(&c).cloned().unwrap_or_default();
    let need = min_samples(c);
    if s.total < need {
        return Err(format!("{}/{} Anschläge", s.total, need));
    }
    // Errors over the last positions, not the streak-boosted decayed rate (bug 2).
    let e = model.recent.get(&c).map_or(0.0, Recent::err_rate);
    if e > 0.08 {
        return Err(format!("Fehler {:.0} % der letzten {} (max. 8 %)", e * 100.0, RECENT_WINDOW));
    }
    let need_wpm = target * 0.7;
    match s.wpm() {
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
            let w = model.key_weakness(c, target) + if model.keys.get(&c).is_none_or(|s| s.total < min_samples(c)) { 5.0 } else { 0.0 };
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

    /// Simulated typists: a flawless one produces no weaknesses, a planted weakness is found.
    #[test]
    fn simulated_typist() {
        let target = 25.0;
        let mut perfect = Model::default();
        let mut flawed = Model::default();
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
        assert!(weak.contains(&'k') && weak.contains(&'ö'), "{weak:?}");
        assert!(readiness(&perfect, 1, target).ready);
        assert!(!readiness(&flawed, 1, target).ready);
        assert_eq!(flawed.top_confusions(1)[0].0, ('k', 'd'));
    }

    #[test]
    fn recovery_fades_weakness() {
        let mut m = Model::default();
        for _ in 0..30 {
            m.observe(&obs('a', false, 's', 0.0));
            m.observe(&obs('a', true, 'a', 250.0));
        }
        let before = m.key_weakness('a', 25.0);
        for _ in 0..200 {
            m.observe(&obs('a', true, 'a', 250.0));
        }
        assert!(m.key_weakness('a', 25.0) < before * 0.2);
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
