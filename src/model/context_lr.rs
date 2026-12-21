//! Logistic context layer (AD-6, S8): global weights on top of `logit(ErrorTree p)` as a fixed
//! offset, learned by SGD once per position. Ships only if it passes its own eval gate
//! (`eval::context_gate`); until then `ACTIVE` is false and V2 never updates it, so the weights
//! stay exactly 0. Plain `f64` math in replay order (INV-1, INV-2).

use super::features::{Features, Fnv};

const P_MIN: f64 = 1e-4;
/// SGD learning rate (AD-6 start value)
pub const LR: f64 = 0.02;
/// L2 penalty per update
pub const L2: f64 = 1e-4;
/// number of weights: word_start, word_start × left home row, tempo_z, after_error,
/// recent_errors, needs_shift
pub const N: usize = 6;
/// index of the tempo weight in `weights()`
pub const W_TEMPO: usize = 2;

fn clamp(p: f64) -> f64 {
    p.clamp(P_MIN, 1.0 - P_MIN)
}

fn logit(p: f64) -> f64 {
    let p = clamp(p);
    (p / (1.0 - p)).ln()
}

fn sigmoid(x: f64) -> f64 {
    1.0 / (1.0 + (-x).exp())
}

#[derive(Clone, Debug, PartialEq)]
pub struct ContextLr {
    w: [f64; N],
    lr: f64,
    l2: f64,
}

impl Default for ContextLr {
    fn default() -> Self {
        Self::with_rate(LR, L2)
    }
}

impl ContextLr {
    /// Gate verdict of the harness on the local DB (see the S8 plan, Implementation Notes).
    pub const ACTIVE: bool = false;

    pub fn with_rate(lr: f64, l2: f64) -> Self {
        ContextLr { w: [0.0; N], lr, l2 }
    }

    /// Feature vector of a position (no bias: the tree offset carries the base rate).
    pub fn x_of(f: &Features) -> [f64; N] {
        let b = |v: bool| if v { 1.0 } else { 0.0 };
        [
            b(f.word_start),
            b(f.word_start && f.left_hand && f.row == Some(2)),
            f.tempo_z,
            b(f.after_error),
            f.recent_errors,
            b(f.needs_shift),
        ]
    }

    fn predict_x(&self, p_tree: f64, x: &[f64; N]) -> f64 {
        let z: f64 = self.w.iter().zip(x).map(|(w, x)| w * x).sum();
        clamp(sigmoid(logit(p_tree) + z))
    }

    /// Error probability of the position: the tree estimate shifted by the context weights.
    pub fn predict(&self, p_tree: f64, f: &Features) -> f64 {
        if self.w == [0.0; N] {
            return clamp(p_tree);
        }
        self.predict_x(p_tree, &Self::x_of(f))
    }

    /// One SGD step on the log-loss after predicting with the current weights.
    pub fn observe(&mut self, p_tree: f64, f: &Features, error: bool) {
        let x = Self::x_of(f);
        let p = self.predict_x(p_tree, &x);
        let y = if error { 1.0 } else { 0.0 };
        for (w, x) in self.w.iter_mut().zip(x) {
            *w += self.lr * ((y - p) * x - self.l2 * *w);
        }
    }

    pub fn weights(&self) -> [f64; N] {
        self.w
    }

    /// Stable hash of the weights (FNV-1a 64).
    pub fn state_hash(&self) -> u64 {
        let mut h = Fnv::default();
        self.w.iter().for_each(|w| h.u64(w.to_bits()));
        h.finish()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::error_tree::ErrorTree;
    use super::super::position::{Position, tests::row};
    use super::*;
    use crate::keymap::{Finger, keymap};
    use crate::textgen::Rng;

    pub(crate) fn feats(key: char, tempo_z: f64, word_start: bool) -> Features {
        let km = keymap();
        let finger = km.finger_for_char(key);
        Features {
            key,
            prev: if word_start { Some(' ') } else { Some('x') },
            next: None,
            finger,
            left_hand: finger.is_some_and(Finger::is_left),
            row: km.key_for_char(key).map(|k| k.row),
            needs_shift: false,
            needs_altgr: false,
            word_start,
            same_finger_as_prev: false,
            tempo_z,
            after_error: false,
            recent_errors: 0.0,
        }
    }

    #[test]
    fn zero_weights_return_the_tree_estimate() {
        let lr = ContextLr::default();
        let f = Features { after_error: true, recent_errors: 2.0, needs_shift: true, ..feats('a', 2.0, true) };
        for p in [0.0, 1e-6, 0.03, 0.5, 0.97, 1.0] {
            assert_eq!(lr.predict(p, &f), clamp(p));
        }
        assert_eq!(lr.weights(), [0.0; N]);
        assert_eq!(lr.state_hash(), ContextLr::default().state_hash());
    }

    #[test]
    fn features_map_to_the_six_inputs() {
        // 'a' is on the left home row
        let f = Features { after_error: true, recent_errors: 1.8, needs_shift: true, ..feats('a', -0.5, true) };
        assert_eq!(ContextLr::x_of(&f), [1.0, 1.0, -0.5, 1.0, 1.8, 1.0]);
        // 'j' is on the right home row; inner position
        assert_eq!(ContextLr::x_of(&feats('j', 0.0, true)), [1.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(ContextLr::x_of(&feats('a', 0.0, false)), [0.0; N]);
    }

    #[test]
    fn learns_a_planted_rush_effect() {
        let mut rng = Rng::new(17);
        let mut tree = ErrorTree::default();
        let mut lr = ContextLr::default();
        let (mut tree_nats, mut ctx_nats) = (0.0f64, 0.0f64);
        let loss = |p: f64, y: bool| if y { -p.ln() } else { -(1.0 - p).ln() };
        let keys: Vec<char> = "asdfjkl".chars().collect();
        for _ in 0..8000 {
            let fast = rng.f() < 0.4;
            let tempo_z = if fast { 1.5 + 0.5 * rng.f() } else { -1.0 + 1.2 * rng.f() };
            let y = rng.f() < if fast { 0.25 } else { 0.02 };
            let f = feats(keys[rng.range(keys.len())], tempo_z, rng.f() < 0.2);
            let p0 = tree.predict(&f);
            tree_nats += loss(p0, y);
            ctx_nats += loss(lr.predict(p0, &f), y);
            lr.observe(p0, &f, y);
            let r = [row(1, f.key, true, !y, Some(200.0))];
            tree.observe(&f, &Position { rows: &r, key: f.key, first_try_error: y, latency_ms: Some(200.0) });
        }
        let w = lr.weights();
        assert!(w[W_TEMPO] > 0.0, "w_tempo {}", w[W_TEMPO]);
        assert!(w.iter().all(|w| w.is_finite()));
        assert!(ctx_nats < tree_nats, "tree+lr {ctx_nats:.1} vs tree {tree_nats:.1}");
    }

    #[test]
    fn same_updates_give_the_same_weights() {
        let run = || {
            let mut lr = ContextLr::default();
            for i in 0..200 {
                let f = feats('k', (i % 5) as f64 - 2.0, i % 3 == 0);
                lr.observe(0.05, &f, i % 7 == 0);
            }
            lr
        };
        let (a, b) = (run(), run());
        assert_eq!(a.state_hash(), b.state_hash());
        assert_ne!(a.state_hash(), ContextLr::default().state_hash());
    }
}
