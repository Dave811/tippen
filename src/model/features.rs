//! Context features per position (S2): computed from the past and the position's context only,
//! never from its outcome, so later estimators can learn from them. Replaying the same rows
//! always gives bit-identical features and state (INV-2, AD-3): all math is `f64`, floats are
//! accumulated in replay order only, and the user median comes from a fixed integer histogram.

use super::Obs;
use super::position::{Position, PositionSplitter};
use crate::keymap::{Finger, keymap};

/// Features of one position, known before its outcome.
#[derive(Clone, Debug, PartialEq)]
pub struct Features {
    pub key: char,
    pub prev: Option<char>,
    pub next: Option<char>,
    /// None for characters outside the keymap (no fake finger)
    pub finger: Option<Finger>,
    pub left_hand: bool,
    /// keyboard row (0 = number row, 2 = home row), None outside the keymap
    pub row: Option<u8>,
    pub needs_shift: bool,
    pub needs_altgr: bool,
    /// prev is None or ' '
    pub word_start: bool,
    /// both fingers known and equal
    pub same_finger_as_prev: bool,
    /// session EWMA of log latency vs. user median, clamped to [-2, 2]; positive = faster
    pub tempo_z: f64,
    /// the previous position had a first-try error
    pub after_error: bool,
    /// decayed error count, factor 0.8 per position
    pub recent_errors: f64,
}

const LAT_MIN_MS: f64 = 20.0;
const BIN_W: f64 = 0.02;
/// bins of width 0.02 covering ln 20 .. ln 2500 (pauses >= 2500 ms carry no latency); larger
/// values land in the last bin
const BINS: usize = 242;
const EWMA_ALPHA: f64 = 0.1;
const TEMPO_SCALE: f64 = 0.4;
const ERROR_DECAY: f64 = 0.8;

fn log_lat(ms: f32) -> f64 {
    (ms as f64).max(LAT_MIN_MS).ln()
}

/// Past-only state the features are computed from.
#[derive(Clone, Debug)]
pub struct FeatureState {
    session_id: Option<i64>,
    /// user-wide histogram of log latency, all sessions
    hist: [u32; BINS],
    hist_n: u64,
    /// session EWMA of log latency; None at session start and after a pause
    ewma: Option<f64>,
    after_error: bool,
    recent_errors: f64,
}

impl Default for FeatureState {
    fn default() -> Self {
        FeatureState { session_id: None, hist: [0; BINS], hist_n: 0, ewma: None, after_error: false, recent_errors: 0.0 }
    }
}

impl FeatureState {
    /// Median log latency of the user (bin centre), None before the first latency.
    fn ln_median(&self) -> Option<f64> {
        if self.hist_n == 0 {
            return None;
        }
        let half = self.hist_n.div_ceil(2);
        let mut cum = 0u64;
        for (i, &c) in self.hist.iter().enumerate() {
            cum += c as u64;
            if cum >= half {
                return Some(LAT_MIN_MS.ln() + (i as f64 + 0.5) * BIN_W);
            }
        }
        None
    }

    /// Median latency of the user in ms (bin centre), None before the first latency.
    pub fn median_ms(&self) -> Option<f64> {
        self.ln_median().map(f64::exp)
    }

    /// Features of the position that starts with `o`. Reads only `session_id`, `expected`,
    /// `prev`, `next` and the keymap, never the outcome fields.
    pub fn features(&self, o: &Obs) -> Features {
        let km = keymap();
        let key_def = km.key_for_char(o.expected);
        let finger = key_def.map(|k| k.finger);
        let first = km.strokes(o.expected).and_then(|s| s.first());
        let prev_finger = o.prev.and_then(|p| km.finger_for_char(p));
        let same_session = self.session_id == Some(o.session_id);
        let tempo_z = match (same_session.then_some(self.ewma).flatten(), self.ln_median()) {
            (Some(e), Some(m)) => ((m - e) / TEMPO_SCALE).clamp(-2.0, 2.0),
            _ => 0.0,
        };
        Features {
            key: o.expected,
            prev: o.prev,
            next: o.next,
            finger,
            left_hand: finger.is_some_and(Finger::is_left),
            row: key_def.map(|k| k.row),
            needs_shift: first.is_some_and(|s| s.shift),
            needs_altgr: first.is_some_and(|s| s.altgr),
            word_start: o.prev.is_none() || o.prev == Some(' '),
            same_finger_as_prev: finger.is_some() && finger == prev_finger,
            tempo_z,
            after_error: same_session && self.after_error,
            recent_errors: if same_session { self.recent_errors } else { 0.0 },
        }
    }

    /// Learns the outcome of a finished position.
    pub fn update(&mut self, p: &Position) {
        let session = p.rows[p.rows.len() - 1].session_id;
        if self.session_id != Some(session) {
            self.session_id = Some(session);
            self.ewma = None;
            self.after_error = false;
            self.recent_errors = 0.0;
        }
        match p.latency_ms {
            // A first-try error's latency is mostly correction time, which would make `tempo_z`
            // collinear with `after_error`: it leaves tempo and the user median untouched.
            Some(_) if p.first_try_error => {}
            Some(ms) => {
                let x = log_lat(ms);
                let bin = ((x - LAT_MIN_MS.ln()) / BIN_W).floor().clamp(0.0, (BINS - 1) as f64) as usize;
                self.hist[bin] += 1;
                self.hist_n += 1;
                self.ewma = Some(match self.ewma {
                    None => x,
                    Some(e) => e + EWMA_ALPHA * (x - e),
                });
            }
            // a pause resets the session tempo; the user median is kept
            None => self.ewma = None,
        }
        self.recent_errors = ERROR_DECAY * self.recent_errors + if p.first_try_error { 1.0 } else { 0.0 };
        self.after_error = p.first_try_error;
    }

    /// Stable hash of the whole state (FNV-1a 64, identical across processes).
    pub fn state_hash(&self) -> u64 {
        let mut h = Fnv::default();
        h.opt_u64(self.session_id.map(|s| s as u64));
        self.hist.iter().for_each(|&c| h.u64(c as u64));
        h.u64(self.hist_n);
        h.opt_u64(self.ewma.map(f64::to_bits));
        h.u64(self.after_error as u64);
        h.u64(self.recent_errors.to_bits());
        h.finish()
    }
}

/// Replays rows in order: for each finished position, computes its features from its first
/// row (before the outcome), calls `f`, then learns the outcome. Returns the final state.
pub fn replay_features(obs: &[Obs], mut f: impl FnMut(&Features, &Position)) -> FeatureState {
    let mut state = FeatureState::default();
    let mut split = PositionSplitter::default();
    for o in obs {
        if let Some(pos) = split.push(o) {
            let feats = state.features(&pos.rows[0]);
            f(&feats, &pos);
            state.update(&pos);
        }
    }
    state
}

/// Stable hash of one feature vector (FNV-1a 64).
pub fn features_hash(x: &Features) -> u64 {
    let mut h = Fnv::default();
    h.u64(x.key as u64);
    h.opt_u64(x.prev.map(|c| c as u64));
    h.opt_u64(x.next.map(|c| c as u64));
    h.opt_u64(x.finger.map(|f| f as u64));
    h.u64(x.left_hand as u64);
    h.opt_u64(x.row.map(u64::from));
    h.u64(x.needs_shift as u64);
    h.u64(x.needs_altgr as u64);
    h.u64(x.word_start as u64);
    h.u64(x.same_finger_as_prev as u64);
    h.u64(x.tempo_z.to_bits());
    h.u64(x.after_error as u64);
    h.u64(x.recent_errors.to_bits());
    h.finish()
}

/// FNV-1a 64 over little-endian bytes; unlike `DefaultHasher` it is stable across processes.
pub struct Fnv(u64);

impl Default for Fnv {
    fn default() -> Self {
        Fnv(0xcbf2_9ce4_8422_2325)
    }
}

impl Fnv {
    pub fn u64(&mut self, v: u64) {
        for b in v.to_le_bytes() {
            self.0 ^= b as u64;
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    fn opt_u64(&mut self, v: Option<u64>) {
        match v {
            None => self.u64(0),
            Some(v) => {
                self.u64(1);
                self.u64(v);
            }
        }
    }
    pub fn finish(&self) -> u64 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::super::position::tests::row;
    use super::*;
    use crate::textgen::Rng;

    fn ctx(mut o: Obs, prev: Option<char>, next: Option<char>) -> Obs {
        o.prev = prev;
        o.next = next;
        o
    }

    fn hit(session: i64, c: char, lat: Option<f32>) -> Obs {
        row(session, c, true, true, lat)
    }

    /// Feeds one finished position (`rows`) and returns the features of its first row.
    fn step(s: &mut FeatureState, rows: &[Obs]) -> Features {
        let f = s.features(&rows[0]);
        let mut split = PositionSplitter::default();
        let mut done = false;
        for r in rows {
            if let Some(p) = split.push(r) {
                s.update(&p);
                done = true;
            }
        }
        assert!(done, "rows must end with a correct row");
        f
    }

    /// Seeded synthetic log: several sessions, wrong presses, pauses, dangling misses.
    fn synthetic_log(seed: u64) -> Vec<Obs> {
        let chars: Vec<char> = "abcdefghijklmnopqrstuvwxyzäöüßABC@ ,.-€\u{263a}".chars().collect();
        let mut rng = Rng::new(seed);
        let mut log = Vec::new();
        for session in 1..=4 {
            let text: Vec<char> = (0..300).map(|_| chars[rng.range(chars.len())]).collect();
            let mut t = 0.0;
            for (i, &c) in text.iter().enumerate() {
                let prev = i.checked_sub(1).map(|j| text[j]);
                let next = text.get(i + 1).copied();
                let misses = if rng.f() < 0.08 { 1 + rng.range(2) } else { 0 };
                for _ in 0..misses {
                    t += 150.0;
                    let mut o = ctx(row(session, c, false, false, None), prev, next);
                    o.t_ms = t;
                    log.push(o);
                }
                let lat = if rng.f() < 0.05 { None } else { Some(80.0 + 500.0 * rng.f() as f32) };
                t += lat.unwrap_or(3000.0) as f64;
                let mut o = ctx(row(session, c, true, misses == 0, lat), prev, next);
                o.t_ms = t;
                log.push(o);
            }
            // app closed mid-position
            log.push(row(session, 'x', false, false, None));
        }
        log
    }

    fn replay_hashes(log: &[Obs]) -> (u64, u64, usize) {
        let mut seq = Fnv::default();
        let mut n = 0;
        let st = replay_features(log, |f, _| {
            seq.u64(features_hash(f));
            n += 1;
        });
        (st.state_hash(), seq.finish(), n)
    }

    #[test]
    fn two_replays_are_identical() {
        let log = synthetic_log(7);
        let a = replay_hashes(&log);
        let b = replay_hashes(&log);
        assert_eq!(a, b);
        assert_eq!(a.2, 4 * 300);
        // feature vectors themselves are equal, not just their hashes
        let mut fa = Vec::new();
        replay_features(&log, |f, _| fa.push(f.clone()));
        let mut fb = Vec::new();
        replay_features(&log, |f, _| fb.push(f.clone()));
        assert_eq!(fa, fb);
        assert!(fa.iter().any(|f| f.tempo_z != 0.0), "synthetic log exercises tempo");
        assert!(fa.iter().any(|f| f.after_error), "synthetic log exercises errors");
    }

    #[test]
    fn changing_one_row_changes_the_hash() {
        let log = synthetic_log(7);
        let base = replay_hashes(&log);
        let (i, _) =
            log.iter().enumerate().filter(|(_, o)| o.correct && o.first_try && o.latency_ms.is_some()).nth(5).expect("latency row");
        let mut changed = log.clone();
        changed[i].latency_ms = Some(changed[i].latency_ms.unwrap_or(0.0) + 300.0);
        let c = replay_hashes(&changed);
        assert_ne!(base.0, c.0);
        assert_ne!(base.1, c.1);
    }

    #[test]
    fn word_start() {
        let s = FeatureState::default();
        assert!(s.features(&ctx(hit(1, 'a', None), None, None)).word_start);
        assert!(s.features(&ctx(hit(1, 'a', None), Some(' '), None)).word_start);
        assert!(!s.features(&ctx(hit(1, 'a', None), Some('b'), None)).word_start);
    }

    #[test]
    fn keymap_features() {
        let s = FeatureState::default();
        let a = s.features(&hit(1, 'A', None));
        assert_eq!(a.finger, Some(Finger::LPinky));
        assert!(a.left_hand);
        assert_eq!(a.row, Some(2));
        assert!(a.needs_shift && !a.needs_altgr);
        let at = s.features(&hit(1, '@', None));
        assert!(at.needs_altgr && !at.needs_shift);
        let f = s.features(&ctx(hit(1, 'f', None), Some('r'), None));
        assert!(f.same_finger_as_prev);
        assert!(!f.needs_shift);
        let j = s.features(&ctx(hit(1, 'j', None), Some('f'), None));
        assert!(!j.same_finger_as_prev);
        assert!(!j.left_hand);
    }

    #[test]
    fn char_outside_the_keymap_has_no_finger() {
        let s = FeatureState::default();
        let f = s.features(&ctx(hit(1, '\u{263a}', None), Some('\u{263a}'), None));
        assert_eq!(f.finger, None);
        assert_eq!(f.row, None);
        assert!(!f.left_hand && !f.needs_shift && !f.needs_altgr);
        assert!(!f.same_finger_as_prev, "unknown fingers are never equal");
    }

    #[test]
    fn errors_decay() {
        let mut s = FeatureState::default();
        let f0 = step(&mut s, &[row(1, 'a', false, false, None), row(1, 'a', true, false, Some(300.0))]);
        assert!(!f0.after_error);
        assert_eq!(f0.recent_errors, 0.0);
        let f1 = step(&mut s, &[hit(1, 'b', Some(200.0))]);
        assert!(f1.after_error);
        assert_eq!(f1.recent_errors, 1.0);
        let f2 = step(&mut s, &[hit(1, 'c', Some(200.0))]);
        assert!(!f2.after_error);
        assert_eq!(f2.recent_errors, 0.8);
        let f3 = step(&mut s, &[hit(1, 'd', Some(200.0))]);
        assert!((f3.recent_errors - 0.64).abs() < 1e-12, "{}", f3.recent_errors);
    }

    #[test]
    fn pause_and_new_session_reset_tempo() {
        let mut s = FeatureState::default();
        for _ in 0..20 {
            step(&mut s, &[hit(1, 'a', Some(300.0))]);
        }
        // faster than usual -> positive tempo
        for _ in 0..10 {
            step(&mut s, &[hit(1, 'a', Some(120.0))]);
        }
        let fast = s.features(&hit(1, 'a', None));
        assert!(fast.tempo_z > 0.0, "{}", fast.tempo_z);
        // pause row: tempo 0 until a new latency
        step(&mut s, &[hit(1, 'a', None)]);
        assert_eq!(s.features(&hit(1, 'a', None)).tempo_z, 0.0);
        step(&mut s, &[hit(1, 'a', Some(120.0))]);
        assert!(s.features(&hit(1, 'a', None)).tempo_z > 0.0);
        // an error, then a new session: tempo and errors reset, median kept
        step(&mut s, &[row(1, 'a', false, false, None), row(1, 'a', true, false, Some(120.0))]);
        let same = s.features(&hit(1, 'a', None));
        assert!(same.after_error && same.recent_errors > 0.0 && same.tempo_z > 0.0);
        let other = s.features(&hit(2, 'a', None));
        assert_eq!((other.tempo_z, other.after_error, other.recent_errors), (0.0, false, 0.0));
        let median = s.ln_median();
        step(&mut s, &[hit(2, 'a', Some(300.0))]);
        let f = s.features(&hit(2, 'a', None));
        assert!(!f.after_error && f.recent_errors == 0.0);
        assert!(median.is_some() && s.ln_median() == median, "user median survives the session change");
    }

    #[test]
    fn error_positions_do_not_feed_tempo() {
        let run = |err_lat: Option<f32>| {
            let mut s = FeatureState::default();
            for _ in 0..10 {
                step(&mut s, &[hit(1, 'a', Some(200.0))]);
            }
            let before = (s.ewma, s.ln_median(), s.hist_n);
            step(&mut s, &[row(1, 'a', false, false, None), row(1, 'a', true, false, err_lat)]);
            step(&mut s, &[row(1, 'b', true, false, err_lat)]);
            assert_eq!((s.ewma, s.ln_median(), s.hist_n), before, "error latency {err_lat:?}");
            s.state_hash()
        };
        // a slow correction and a fast one leave the same state
        assert_eq!(run(Some(2000.0)), run(Some(90.0)));
    }

    #[test]
    fn pause_before_a_correction_still_resets_tempo() {
        let mut s = FeatureState::default();
        for _ in 0..10 {
            step(&mut s, &[hit(1, 'a', Some(200.0))]);
        }
        let n = s.hist_n;
        step(&mut s, &[row(1, 'a', false, false, None), row(1, 'a', true, false, None)]);
        assert_eq!(s.ewma, None);
        assert_eq!(s.hist_n, n);
    }

    #[test]
    fn histogram_covers_latencies_below_the_pause() {
        // BINS must grow with PAUSE_MS, or slower latencies pile up in the last bin
        let last = ((log_lat(super::super::PAUSE_MS) - LAT_MIN_MS.ln()) / BIN_W).floor() as usize;
        assert!(last < BINS, "BINS {BINS} too small for PAUSE_MS (needs {})", last + 1);
    }

    #[test]
    fn features_ignore_the_outcome() {
        let s = FeatureState::default();
        let a = s.features(&row(1, 'a', true, true, Some(100.0)));
        let b = s.features(&row(1, 'a', false, false, None));
        assert_eq!(a, b);
    }
}
