//! Hierarchical first-try error estimate (AD-4): decayed Beta-Binomial counts on the levels
//! global -> finger -> key, each shrunk to its parent, plus the contexts (prev, key) and
//! (key, next), combined with the key as odds ratios. The state is a pure function of the
//! replayed positions (INV-2, AD-3): only fixed arrays and `BTreeMap`s, all math in `f64`,
//! counts updated in replay order.

use super::features::{Features, Fnv};
use super::position::Position;
use crate::keymap::{Finger, keymap};
use std::collections::BTreeMap;

/// Prior strengths per level, base rate and count decay. Chosen with `error_tree_sweep` (AD-11);
/// see the S3 plan, Design Notes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ErrorParams {
    /// global base rate the global level shrinks to
    pub prior: f64,
    pub a_global: f64,
    pub a_finger: f64,
    pub a_key: f64,
    pub a_prev: f64,
    pub a_next: f64,
    /// factor applied to an item's counts each time that item is updated (A-2)
    pub decay: f64,
}

impl ErrorParams {
    pub const DEFAULT: ErrorParams = ErrorParams {
        prior: 0.035,
        a_global: 30.0,
        a_finger: 40.0,
        a_key: 60.0,
        a_prev: 30.0,
        a_next: 100.0,
        decay: 0.98,
    };
}

impl Default for ErrorParams {
    fn default() -> Self {
        Self::DEFAULT
    }
}

const P_MIN: f64 = 1e-4;
/// finger buckets: the 9 fingers plus one for characters outside the keymap
const FINGER_BUCKETS: usize = 10;
const NO_FINGER: usize = 9;

/// Decayed Beta-Binomial counts: `n` positions, `e` of them first-try errors.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bb {
    pub n: f64,
    pub e: f64,
}

impl Bb {
    fn update(&mut self, error: bool, decay: f64) {
        self.n = self.n * decay + 1.0;
        self.e = self.e * decay + if error { 1.0 } else { 0.0 };
    }

    /// Posterior mean, shrunk to `parent` with prior strength `a`.
    fn shrink(&self, parent: f64, a: f64) -> f64 {
        (self.e + a * parent) / (self.n + a)
    }

    fn hash(&self, h: &mut Fnv) {
        h.u64(self.n.to_bits());
        h.u64(self.e.to_bits());
    }
}

/// Error estimate of one key without context.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ErrorEstimate {
    pub p_err: f64,
    /// decayed number of positions the key itself has seen
    pub n_eff: f64,
}

#[derive(Clone, Debug)]
pub struct ErrorTree {
    params: ErrorParams,
    global: Bb,
    fingers: [Bb; FINGER_BUCKETS],
    keys: BTreeMap<char, Bb>,
    prev_key: BTreeMap<(char, char), Bb>,
    key_next: BTreeMap<(char, char), Bb>,
}

impl Default for ErrorTree {
    fn default() -> Self {
        Self::new(ErrorParams::DEFAULT)
    }
}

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

fn bucket(finger: Option<Finger>) -> usize {
    finger.map_or(NO_FINGER, |f| f as usize)
}

impl ErrorTree {
    pub fn new(params: ErrorParams) -> Self {
        ErrorTree {
            params,
            global: Bb::default(),
            fingers: [Bb::default(); FINGER_BUCKETS],
            keys: BTreeMap::new(),
            prev_key: BTreeMap::new(),
            key_next: BTreeMap::new(),
        }
    }

    /// Key-level estimate (global -> finger -> key), unclamped.
    fn key_p(&self, key: char, finger: Option<Finger>) -> f64 {
        let p = &self.params;
        let p_g = self.global.shrink(p.prior, p.a_global);
        let p_f = self.fingers[bucket(finger)].shrink(p_g, p.a_finger);
        self.keys.get(&key).copied().unwrap_or_default().shrink(p_f, p.a_key)
    }

    /// Key estimate combined with the known contexts as odds ratios; missing contexts are skipped.
    fn combine(&self, key: char, finger: Option<Finger>, prev: Option<char>, next: Option<char>) -> f64 {
        let p = &self.params;
        let p_k = self.key_p(key, finger);
        let l_k = logit(p_k);
        let mut l = l_k;
        if let Some(pr) = prev {
            let q = self.prev_key.get(&(pr, key)).copied().unwrap_or_default().shrink(p_k, p.a_prev);
            l += logit(q) - l_k;
        }
        if let Some(nx) = next {
            let q = self.key_next.get(&(key, nx)).copied().unwrap_or_default().shrink(p_k, p.a_next);
            l += logit(q) - l_k;
        }
        if prev.is_none() && next.is_none() {
            return clamp(p_k);
        }
        clamp(sigmoid(l))
    }

    /// Probability of a first-try error at the position with these features.
    pub fn predict(&self, f: &Features) -> f64 {
        self.combine(f.key, f.finger, f.prev, f.next)
    }

    /// Learns the outcome of a finished position on every level of its path.
    pub fn observe(&mut self, f: &Features, pos: &Position) {
        let (y, d) = (pos.first_try_error, self.params.decay);
        self.global.update(y, d);
        self.fingers[bucket(f.finger)].update(y, d);
        self.keys.entry(f.key).or_default().update(y, d);
        if let Some(pr) = f.prev {
            self.prev_key.entry((pr, f.key)).or_default().update(y, d);
        }
        if let Some(nx) = f.next {
            self.key_next.entry((f.key, nx)).or_default().update(y, d);
        }
    }

    /// Key error rate without context and the key's own decayed sample size.
    pub fn key(&self, c: char) -> ErrorEstimate {
        ErrorEstimate {
            p_err: clamp(self.key_p(c, keymap().finger_for_char(c))),
            n_eff: self.keys.get(&c).map_or(0.0, |b| b.n),
        }
    }

    /// Error rate of `c` between `prev` and `next`.
    pub fn context(&self, prev: Option<char>, c: char, next: Option<char>) -> f64 {
        self.combine(c, keymap().finger_for_char(c), prev, next)
    }

    /// Decayed position counts of the pair `(a, b)`: as `(prev, key)` and as `(key, next)`.
    pub fn pair_n(&self, a: char, b: char) -> (f64, f64) {
        let n = |m: &BTreeMap<(char, char), Bb>| m.get(&(a, b)).map_or(0.0, |x| x.n);
        (n(&self.prev_key), n(&self.key_next))
    }

    /// Every pair seen in either context map, in sorted order, with its decayed counts as
    /// `(prev, key)` and as `(key, next)` (0 where the pair is missing). Read-only.
    pub fn pairs(&self) -> impl Iterator<Item = ((char, char), f64, f64)> + '_ {
        use std::cmp::Ordering;
        let mut a = self.prev_key.iter().peekable();
        let mut b = self.key_next.iter().peekable();
        std::iter::from_fn(move || {
            let ord = match (a.peek(), b.peek()) {
                (None, None) => return None,
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (Some((ka, _)), Some((kb, _))) => ka.cmp(kb),
            };
            Some(match ord {
                Ordering::Less => {
                    let (k, x) = a.next()?;
                    (*k, x.n, 0.0)
                }
                Ordering::Greater => {
                    let (k, y) = b.next()?;
                    (*k, 0.0, y.n)
                }
                Ordering::Equal => {
                    let (k, x) = a.next()?;
                    let (_, y) = b.next()?;
                    (*k, x.n, y.n)
                }
            })
        })
    }

    /// Stable hash of all counts (FNV-1a 64 in `BTreeMap` order).
    pub fn state_hash(&self) -> u64 {
        let mut h = Fnv::default();
        self.global.hash(&mut h);
        self.fingers.iter().for_each(|b| b.hash(&mut h));
        h.u64(self.keys.len() as u64);
        for (k, b) in &self.keys {
            h.u64(*k as u64);
            b.hash(&mut h);
        }
        for map in [&self.prev_key, &self.key_next] {
            h.u64(map.len() as u64);
            for ((a, b), bb) in map {
                h.u64(*a as u64);
                h.u64(*b as u64);
                bb.hash(&mut h);
            }
        }
        h.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::super::Obs;
    use super::super::features::replay_features;
    use super::super::position::tests::row;
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-12
    }

    fn feats(key: char, prev: Option<char>, next: Option<char>) -> Features {
        let finger = keymap().finger_for_char(key);
        Features {
            key,
            prev,
            next,
            finger,
            left_hand: finger.is_some_and(Finger::is_left),
            row: None,
            needs_shift: false,
            needs_altgr: false,
            word_start: prev.is_none() || prev == Some(' '),
            same_finger_as_prev: false,
            tempo_z: 0.0,
            after_error: false,
            recent_errors: 0.0,
        }
    }

    /// Observes one position of `f.key` with the given outcome.
    fn learn(t: &mut ErrorTree, f: &Features, error: bool) {
        let r = [row(1, f.key, true, !error, Some(200.0))];
        let pos = Position { rows: &r, key: f.key, first_try_error: error, latency_ms: Some(200.0) };
        t.observe(f, &pos);
    }

    #[test]
    fn empty_tree_predicts_the_prior() {
        let t = ErrorTree::default();
        let prior = ErrorParams::DEFAULT.prior;
        assert!(close(t.predict(&feats('a', None, None)), prior));
        assert!(close(t.predict(&feats('a', Some('s'), Some('d'))), prior));
        assert_eq!(t.key('a').n_eff, 0.0);
        assert!(close(t.key('a').p_err, prior));
        assert!(close(t.context(Some('x'), 'a', None), prior));
    }

    #[test]
    fn erring_key_is_shrunk_toward_its_finger() {
        // 'f' and 'g' share the left index finger
        let km = keymap();
        assert_eq!(km.finger_for_char('f'), km.finger_for_char('g'));
        let mut t = ErrorTree::default();
        for i in 0..40 {
            learn(&mut t, &feats('f', None, None), i % 2 == 0);
            learn(&mut t, &feats('g', None, None), false);
        }
        let p = &ErrorParams::DEFAULT;
        let finger = t.fingers[bucket(km.finger_for_char('f'))];
        let p_g = t.global.shrink(p.prior, p.a_global);
        let p_f = finger.shrink(p_g, p.a_finger);
        let (pf, pg) = (t.key('f').p_err, t.key('g').p_err);
        assert!(pf > p_f && p_f > pg && pg > 0.0, "{pf} {p_f} {pg}");
        // the sibling with no errors is still above its raw rate of 0 (pulled toward the finger)
        assert!(pg > P_MIN);
    }

    #[test]
    fn missing_context_is_skipped_and_not_updated() {
        let mut t = ErrorTree::default();
        learn(&mut t, &feats('a', None, None), true);
        assert!(t.prev_key.is_empty() && t.key_next.is_empty());
        let p_k = t.key('a').p_err;
        assert!(close(t.predict(&feats('a', None, None)), p_k));
        // only prev known: next level contributes nothing
        learn(&mut t, &feats('a', Some('s'), None), true);
        assert_eq!(t.prev_key.len(), 1);
        assert!(t.key_next.is_empty());
        let p_k = t.key('a').p_err;
        let q = t.prev_key[&('s', 'a')].shrink(p_k, ErrorParams::DEFAULT.a_prev);
        assert!(close(t.predict(&feats('a', Some('s'), None)), q));
        // a context the tree has never seen equals the key value
        assert!(close(t.predict(&feats('a', None, Some('q'))), p_k));
    }

    #[test]
    fn one_context_error_moves_only_a_little() {
        let mut t = ErrorTree::default();
        for _ in 0..50 {
            learn(&mut t, &feats('a', None, None), false);
        }
        learn(&mut t, &feats('a', Some('s'), None), true);
        let p_k = t.key('a').p_err;
        let p_c = t.context(Some('s'), 'a', None);
        assert!(p_c > p_k, "{p_c} {p_k}");
        // one error against a prior of strength 30 adds less than 1/31
        assert!(p_c - p_k < 1.0 / 31.0, "{p_c} {p_k}");
    }

    #[test]
    fn counts_decay_per_update_of_the_item() {
        let mut t = ErrorTree::default();
        let d = ErrorParams::DEFAULT.decay;
        let ys = [true, false, true, true, false];
        let (mut n, mut e) = (0.0f64, 0.0f64);
        for &y in &ys {
            learn(&mut t, &feats('a', Some('s'), Some('d')), y);
            n = n * d + 1.0;
            e = e * d + if y { 1.0 } else { 0.0 };
        }
        for b in [t.global, t.keys[&'a'], t.prev_key[&('s', 'a')], t.key_next[&('a', 'd')]] {
            assert_eq!(b, Bb { n, e });
        }
        assert_eq!(t.key('a').n_eff, n);
        // another key does not decay 'a'
        learn(&mut t, &feats('b', None, None), false);
        assert_eq!(t.keys[&'a'], Bb { n, e });
    }

    #[test]
    fn pairs_merge_both_context_maps_in_order() {
        let mut t = ErrorTree::default();
        learn(&mut t, &feats('b', Some('a'), Some('c')), false); // (a,b) prev, (b,c) next
        learn(&mut t, &feats('a', None, Some('b')), true); // (a,b) next
        let got: Vec<_> = t.pairs().collect();
        assert_eq!(got, vec![(('a', 'b'), 1.0, 1.0), (('b', 'c'), 0.0, 1.0)]);
        assert_eq!(t.pair_n('a', 'b'), (1.0, 1.0));
        assert_eq!(t.pair_n('b', 'c'), (0.0, 1.0));
        assert_eq!(t.pair_n('c', 'a'), (0.0, 0.0));
    }

    #[test]
    fn char_outside_the_keymap_uses_the_no_finger_bucket() {
        let c = '\u{2603}';
        assert!(keymap().finger_for_char(c).is_none());
        let mut t = ErrorTree::default();
        let f = feats(c, Some('a'), Some('b'));
        assert!(f.finger.is_none());
        learn(&mut t, &f, true);
        assert_eq!(t.fingers[NO_FINGER].n, 1.0);
        let p = t.predict(&f);
        assert!(p > 0.0 && p < 1.0);
        assert!(close(t.key(c).p_err, t.key_p(c, None)));
    }

    fn synthetic_log(flip: Option<usize>) -> Vec<Obs> {
        let text: Vec<char> = "das ist ein kleiner test über äpfel und öl".chars().collect();
        let mut log = Vec::new();
        for s in 1..=3 {
            for (i, &c) in text.iter().enumerate() {
                let k = log.len();
                let mut o = row(s, c, true, k % 7 != 3, Some(150.0 + (k % 11) as f32 * 10.0));
                if flip == Some(k) {
                    o.first_try = !o.first_try;
                }
                o.prev = i.checked_sub(1).map(|j| text[j]);
                o.next = text.get(i + 1).copied();
                log.push(o);
            }
        }
        log
    }

    fn replay_hash(obs: &[Obs]) -> u64 {
        let mut t = ErrorTree::default();
        replay_features(obs, |f, p| t.observe(f, p));
        t.state_hash()
    }

    #[test]
    fn two_replays_give_the_same_state_hash() {
        let log = synthetic_log(None);
        assert_eq!(replay_hash(&log), replay_hash(&log));
        assert_ne!(replay_hash(&log), replay_hash(&synthetic_log(Some(20))));
        assert_ne!(replay_hash(&log), ErrorTree::default().state_hash());
    }
}
