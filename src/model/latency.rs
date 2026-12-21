//! Word-internal key latency (S4, AD-5): `ln(latency) = μ_key + β·x`, with the global context
//! weights `β` learned online by SGD on the residual, and `μ_key` learned only from
//! `ln(latency) − β·x`. The reading pause at a word start therefore lands in `β_word_start`,
//! not on keys that often start words. Predict-then-update, plain `f64`, per-key state in a
//! `BTreeMap`, floats accumulated in replay order only (INV-1, INV-2, AD-3).

use super::features::{Features, Fnv};
use super::position::Position;
use std::collections::BTreeMap;

const LAT_MIN_MS: f64 = 20.0;
/// prediction for a key before any latency was seen (≈ 250 ms)
const LN_FALLBACK: f64 = 5.52;
/// robust per-key EWMA, same as the legacy `Stat::latency`
const KEY_ALPHA_MIN: f64 = 0.07;
const KEY_STEP: f64 = 0.7;
const GLOBAL_ALPHA: f64 = 0.01;
/// SGD on β: learning rate, L2 and residual clamp
const LR: f64 = 0.02;
const L2: f64 = 1e-4;
const RESID_CLAMP: f64 = 0.7;
/// keys with fewer latencies get no speed weakness and stay out of the median
const MIN_N: u64 = 5;

/// Word-internal latency of one key (`x = 0`).
#[derive(Clone, Debug, PartialEq)]
pub struct KeyLatency {
    pub ms_word: f64,
    pub n: u64,
}

#[derive(Clone, Debug)]
struct KeyMu {
    mu: f64,
    n: u64,
}

#[derive(Clone, Debug, Default)]
pub struct LatencyModel {
    keys: BTreeMap<char, KeyMu>,
    /// EWMA of `ln(lat) − β·x` over all keys; None before the first latency
    global: Option<f64>,
    /// weights for (word_start, after_error, tempo_z, same_finger_as_prev)
    beta: [f64; 4],
}

fn x_of(f: &Features) -> [f64; 4] {
    [f.word_start as u8 as f64, f.after_error as u8 as f64, f.tempo_z, f.same_finger_as_prev as u8 as f64]
}

fn dot(beta: &[f64; 4], x: &[f64; 4]) -> f64 {
    beta[0] * x[0] + beta[1] * x[1] + beta[2] * x[2] + beta[3] * x[3]
}

impl LatencyModel {
    /// Log latency (ms) expected for the position with features `f`.
    pub fn predict_ln(&self, f: &Features) -> f64 {
        self.mu(f.key) + dot(&self.beta, &x_of(f))
    }

    fn mu(&self, c: char) -> f64 {
        self.keys.get(&c).map(|k| k.mu).or(self.global).unwrap_or(LN_FALLBACK)
    }

    /// A position is learnable when it has a latency and no first-try error (an error
    /// position's latency includes the wrong press and the correction).
    pub fn learnable(p: &Position) -> bool {
        p.latency_ms.is_some() && !p.first_try_error
    }

    /// Learns one finished position; `f` must be computed before the outcome.
    pub fn observe(&mut self, f: &Features, p: &Position) {
        let Some(ms) = p.latency_ms else { return };
        if p.first_try_error {
            return;
        }
        let y = (ms as f64).max(LAT_MIN_MS).ln();
        let x = x_of(f);
        let bx = dot(&self.beta, &x);
        let r = y - (self.mu(p.key) + bx);
        let target = y - bx;
        match self.keys.get_mut(&p.key) {
            None => {
                self.keys.insert(p.key, KeyMu { mu: target, n: 1 });
            }
            Some(k) => {
                let alpha = (1.0 / (k.n as f64 + 1.0)).max(KEY_ALPHA_MIN);
                k.mu += alpha * (target - k.mu).clamp(-KEY_STEP, KEY_STEP);
                k.n += 1;
            }
        }
        self.global = Some(match self.global {
            None => target,
            Some(g) => g + GLOBAL_ALPHA * (target - g),
        });
        let rc = r.clamp(-RESID_CLAMP, RESID_CLAMP);
        for (b, xi) in self.beta.iter_mut().zip(x) {
            *b += LR * (rc * xi - L2 * *b);
        }
    }

    /// Word-internal latency of `c`, None when it was never observed.
    pub fn key_latency(&self, c: char) -> Option<KeyLatency> {
        self.keys.get(&c).map(|k| KeyLatency { ms_word: k.mu.exp(), n: k.n })
    }

    /// Learned latency factor of a word start (`exp(β_word_start)`).
    pub fn word_start_factor(&self) -> f64 {
        self.beta[0].exp()
    }

    /// Speed weakness on the legacy scale, from word-internal latency:
    /// `(ms_word / median − 1.1).max(0) · 2`, median over keys ≠ ' ' with n ≥ 5.
    pub fn speed_weakness(&self, c: char) -> f64 {
        let Some(k) = self.keys.get(&c).filter(|k| k.n >= MIN_N) else { return 0.0 };
        let mut lats: Vec<f64> =
            self.keys.iter().filter(|(c, k)| **c != ' ' && k.n >= MIN_N).map(|(_, k)| k.mu.exp()).collect();
        if lats.is_empty() {
            return 0.0;
        }
        lats.sort_by(|a, b| a.total_cmp(b));
        let median = lats[lats.len() / 2];
        (k.mu.exp() / median - 1.1).max(0.0) * 2.0
    }

    /// Stable hash of the whole state (FNV-1a 64, identical across processes).
    pub fn state_hash(&self) -> u64 {
        let mut h = Fnv::default();
        h.u64(self.keys.len() as u64);
        for (c, k) in &self.keys {
            h.u64(*c as u64);
            h.u64(k.mu.to_bits());
            h.u64(k.n);
        }
        h.u64(self.global.is_some() as u64);
        h.u64(self.global.map_or(0, f64::to_bits));
        self.beta.iter().for_each(|b| h.u64(b.to_bits()));
        h.finish()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::Model;
    use super::super::features::{FeatureState, replay_features};
    use super::super::position::PositionSplitter;
    use super::super::position::tests::row;
    use super::*;
    use crate::model::Obs;
    use crate::textgen::Rng;

    const WORD_START: f64 = 1.56;

    /// Seeded synthetic typist: every key `base_ms` inside a word (`slow_b_ms` for `b`), ×1.56
    /// at a word start, small log-normal-ish noise. `b` starts ~half of all words and is rare
    /// inside words (~90 % of its positions are word starts); `e` never starts a word.
    pub(crate) fn typist_log(seed: u64, words: usize, slow_b_ms: f64) -> Vec<Obs> {
        let base_ms = 200.0;
        let inner: Vec<char> = "eeeennrrsstiaudlh".chars().collect();
        let starts: Vec<char> = "dwmsk".chars().collect();
        let mut rng = Rng::new(seed);
        let mut text = Vec::new();
        for _ in 0..words {
            text.push(if rng.f() < 0.5 { 'b' } else { starts[rng.range(starts.len())] });
            for _ in 0..2 + rng.range(4) {
                text.push(if rng.f() < 0.02 { 'b' } else { inner[rng.range(inner.len())] });
            }
            text.push(' ');
        }
        let mut log = Vec::new();
        let mut t = 0.0;
        for (i, &c) in text.iter().enumerate() {
            let prev = i.checked_sub(1).map(|j| text[j]);
            let mut ms = if c == 'b' { slow_b_ms } else { base_ms };
            if prev.is_none() || prev == Some(' ') {
                ms *= WORD_START;
            }
            // noise: sum of 3 uniforms, sd ≈ 0.05 in log space
            let z = (rng.f() + rng.f() + rng.f() - 1.5) * 2.0;
            ms *= (0.05 * z).exp();
            t += ms;
            let mut o = row(1, c, true, true, Some(ms as f32));
            o.t_ms = t;
            o.prev = prev;
            o.prev2 = i.checked_sub(2).map(|j| text[j]);
            o.next = text.get(i + 1).copied();
            log.push(o);
        }
        log
    }

    fn replay(log: &[Obs]) -> LatencyModel {
        let mut m = LatencyModel::default();
        replay_features(log, |f, p| m.observe(f, p));
        m
    }

    #[test]
    fn word_start_pause_is_not_a_key_weakness() {
        let log = typist_log(11, 3000, 200.0);
        let n_b = log.iter().filter(|o| o.expected == 'b').count();
        let b_start = log.iter().filter(|o| o.expected == 'b' && o.prev.is_none_or(|p| p == ' ')).count();
        assert!(b_start as f64 >= 0.85 * n_b as f64, "{b_start} of {n_b}");
        let m = replay(&log);
        let b = m.key_latency('b').expect("b").ms_word;
        let e = m.key_latency('e').expect("e").ms_word;
        assert!((b / e - 1.0).abs() < 0.05, "b {b:.1} e {e:.1}");
        assert_eq!(m.speed_weakness('b'), 0.0);
        let ws = m.word_start_factor();
        assert!((1.4..=1.75).contains(&ws), "word-start factor {ws}");
        // contrast: the legacy per-key EWMA books the pause on `b`
        let mut legacy = Model::default();
        log.iter().for_each(|o| legacy.observe(o));
        let lb = legacy.keys[&'b'].lat_ms().expect("b");
        let le = legacy.keys[&'e'].lat_ms().expect("e");
        assert!(lb >= 1.3 * le, "legacy b {lb:.1} e {le:.1}");
    }

    #[test]
    fn truly_slow_key_is_a_speed_weakness() {
        let m = replay(&typist_log(11, 3000, 350.0));
        assert!(m.speed_weakness('b') > 0.0);
        assert_eq!(m.speed_weakness('e'), 0.0);
    }

    #[test]
    fn replay_is_deterministic() {
        let log = typist_log(5, 500, 200.0);
        assert_eq!(replay(&log).state_hash(), replay(&log).state_hash());
        let mut changed = log.clone();
        changed[100].latency_ms = changed[100].latency_ms.map(|l| l + 50.0);
        assert_ne!(replay(&log).state_hash(), replay(&changed).state_hash());
    }

    #[test]
    fn error_and_pause_positions_are_not_learned() {
        let mut m = LatencyModel::default();
        let s = FeatureState::default();
        let rows = [
            vec![row(1, 'a', true, true, None)],
            vec![row(1, 'a', false, false, None), row(1, 'a', true, false, Some(900.0))],
            vec![row(1, 'a', true, false, Some(900.0))],
        ];
        for r in &rows {
            let mut split = PositionSplitter::default();
            let mut done = false;
            for o in r {
                if let Some(p) = split.push(o) {
                    assert!(!LatencyModel::learnable(&p));
                    m.observe(&s.features(&p.rows[0]), &p);
                    done = true;
                }
            }
            assert!(done);
        }
        assert_eq!(m.state_hash(), LatencyModel::default().state_hash());
        assert_eq!(m.key_latency('a'), None);
    }

    #[test]
    fn unknown_key_falls_back_to_the_global_mean() {
        let mut m = LatencyModel::default();
        let s = FeatureState::default();
        let mut f = s.features(&row(1, 'q', true, true, None));
        assert_eq!(m.predict_ln(&f), LN_FALLBACK);
        let mut split = PositionSplitter::default();
        let o = row(1, 'a', true, true, Some(300.0));
        let p = split.push(&o).expect("position");
        m.observe(&s.features(&o), &p);
        // `q` never seen: global mean + β·x
        f.word_start = true;
        let want = m.global.expect("global") + m.beta[0];
        assert_eq!(m.predict_ln(&f), want);
        assert_eq!(m.key_latency('q'), None);
        assert_eq!(m.speed_weakness('q'), 0.0);
    }
}
