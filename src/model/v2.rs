//! Facade source of the self-learning model (S5): replays every `Obs` through
//! `PositionSplitter` → `FeatureState` → `ErrorTree` + `LatencyModel` and answers the weakness
//! questions on the legacy scale, so the text generator keeps its meaning. Pure function of the
//! replayed rows (INV-2): only `BTreeMap`s and sorted `Vec`s, all math in `f64`.

use super::Obs;
use super::context_lr::{self, ContextLr};
use super::error_tree::ErrorTree;
use super::explain::Explainer;
use super::features::{FeatureState, Fnv};
use super::latency::LatencyModel;
use super::position::PositionSplitter;
use std::cell::Cell;
use std::collections::{BTreeMap, HashSet};

/// Keys with fewer positions get the exploration weight and stay out of `weakest`.
const MIN_SEEN: u64 = 5;
/// Exploration weight of rarely seen keys (legacy rule).
const EXPLORE: f64 = 0.6;
/// `p_ref` uses keys whose decayed count reaches this (saturates at 1 / (1 − decay) = 50).
const REF_N_EFF: f64 = 20.0;
/// `lat_med` uses keys with this many positions (legacy `baseline`: total ≥ 8).
const REF_SEEN: u64 = 8;
/// keys need this many latencies for a speed part and for `lat_med`
const LAT_MIN_N: u64 = 5;
/// a pair needs this decayed count in one of the context maps
const PAIR_MIN_N: f64 = 8.0;

/// Reference values of the learner, computed once per state change.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Refs {
    /// median key error rate
    p_ref: f64,
    /// median word-internal key latency (ms), 0 when unknown
    lat_med: f64,
}

#[derive(Clone, Default)]
pub struct V2 {
    split: PositionSplitter,
    feat: FeatureState,
    err: ErrorTree,
    lat: LatencyModel,
    /// logistic context layer (AD-6); only learns when `ContextLr::ACTIVE`
    ctx: ContextLr,
    /// descriptive error context per key for the statistics view
    explain: Explainer,
    /// finished positions per key
    seen: BTreeMap<char, u64>,
    refs: Cell<Option<Refs>>,
}

fn median(mut v: Vec<f64>) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    Some(v[v.len() / 2])
}

impl V2 {
    pub fn observe(&mut self, o: &Obs) {
        let Some(pos) = self.split.push(o) else { return };
        // features from the first row, before the outcome is learned (same as `replay_features`)
        let f = self.feat.features(&pos.rows[0]);
        if ContextLr::ACTIVE {
            // tree estimate before it learns the position (AD-6 offset)
            let p0 = self.err.predict(&f);
            self.ctx.observe(p0, &f, pos.first_try_error);
        }
        self.err.observe(&f, &pos);
        self.lat.observe(&f, &pos);
        *self.seen.entry(pos.key).or_default() += 1;
        self.explain.observe(&f, &pos, self.feat.median_ms());
        self.feat.update(&pos);
        self.refs.set(None);
    }

    fn refs(&self) -> Refs {
        if let Some(r) = self.refs.get() {
            return r;
        }
        let keys = || self.seen.iter().filter(|(c, _)| **c != ' ');
        let p_ref = median(keys().map(|(c, _)| self.err.key(*c)).filter(|e| e.n_eff >= REF_N_EFF).map(|e| e.p_err).collect());
        let lat_med = median(
            keys()
                .filter(|(_, n)| **n >= REF_SEEN)
                .filter_map(|(c, _)| self.lat.key_latency(*c))
                .filter(|k| k.n >= LAT_MIN_N)
                .map(|k| k.ms_word)
                .collect(),
        );
        let r = Refs { p_ref: p_ref.unwrap_or(0.05), lat_med: lat_med.unwrap_or(0.0) };
        self.refs.set(Some(r));
        r
    }

    /// Finished positions of `c`.
    pub fn seen(&self, c: char) -> u64 {
        self.seen.get(&c).copied().unwrap_or(0)
    }

    /// Context-free first-try error rate of `c`.
    pub fn err_rate(&self, c: char) -> f64 {
        self.err.key(c).p_err
    }

    /// WPM equivalent of the word-internal latency of `c`.
    pub fn wpm(&self, c: char) -> Option<f64> {
        self.lat.key_latency(c).map(|k| 12000.0 / k.ms_word)
    }

    /// Weakness of `c` in [0, 4]: errors absolute and relative to the learner's median key,
    /// plus word-internal slowness relative to the median key. Rare keys get 0.6.
    pub fn key_weakness(&self, c: char) -> f64 {
        if self.seen(c) < MIN_SEEN {
            return EXPLORE;
        }
        let r = self.refs();
        let p = self.err_rate(c);
        let e = (p - 0.03).max(0.0) * 8.0 + (p - r.p_ref).max(0.0) * 12.0;
        let sp = match self.lat.key_latency(c) {
            Some(k) if k.n >= LAT_MIN_N && r.lat_med > 0.0 => (k.ms_word / r.lat_med - 1.1).max(0.0) * 2.0,
            _ => 0.0,
        };
        (e + sp).min(4.0)
    }

    /// Extra error of the pair beyond its keys: `b` after `a` and `a` before `b`, in [0, 3].
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn bigram_weakness(&self, a: char, b: char) -> f64 {
        let (n_prev, n_next) = self.err.pair_n(a, b);
        self.pair_weakness(a, b, n_prev, n_next)
    }

    fn pair_weakness(&self, a: char, b: char, n_prev: f64, n_next: f64) -> f64 {
        if n_prev < PAIR_MIN_N && n_next < PAIR_MIN_N {
            return 0.0;
        }
        let after = (self.err.context(Some(a), b, None) - self.err_rate(b)).max(0.0);
        let before = (self.err.context(None, a, Some(b)) - self.err_rate(a)).max(0.0);
        ((after + before) * 10.0).min(3.0)
    }

    pub fn top_bigrams(&self, n: usize) -> Vec<((char, char), f64)> {
        let mut v: Vec<_> = self
            .err
            .pairs()
            .map(|((a, b), np, nn)| ((a, b), self.pair_weakness(a, b, np, nn)))
            .filter(|(_, w)| *w > 0.05)
            .collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1));
        v.truncate(n);
        v
    }

    /// Contexts in which a key fails more often than on its own: `(prev, key, next, weight)`
    /// with weight in [0, 4] (excess error over the key × 10). Pairs from both context maps
    /// with enough data, plus triples that combine a key's kept prev- and next-contexts. Only
    /// characters in `allowed` (incl. `' '` at word edges); sorted by weight, at most `n`.
    /// Deterministic: iterates only the sorted pair maps and `BTreeMap`s (AD-3).
    pub fn top_contexts(&self, allowed: &HashSet<char>, n: usize) -> Vec<(Option<char>, char, Option<char>, f64)> {
        let excess = |p: Option<char>, c: char, nx: Option<char>| {
            ((self.err.context(p, c, nx) - self.err_rate(c)).max(0.0) * 10.0).min(4.0)
        };
        let mut v = Vec::new();
        let mut prevs: BTreeMap<char, Vec<char>> = BTreeMap::new();
        let mut nexts: BTreeMap<char, Vec<char>> = BTreeMap::new();
        for ((a, b), n_prev, n_next) in self.err.pairs() {
            if !allowed.contains(&a) || !allowed.contains(&b) {
                continue;
            }
            if n_prev >= PAIR_MIN_N {
                let w = excess(Some(a), b, None);
                if w > 0.05 {
                    v.push((Some(a), b, None, w));
                    prevs.entry(b).or_default().push(a);
                }
            }
            if n_next >= PAIR_MIN_N {
                let w = excess(None, a, Some(b));
                if w > 0.05 {
                    v.push((None, a, Some(b), w));
                    nexts.entry(a).or_default().push(b);
                }
            }
        }
        for (&c, ps) in &prevs {
            let Some(ns) = nexts.get(&c) else { continue };
            for &p in ps {
                for &nx in ns {
                    let w = excess(Some(p), c, Some(nx));
                    if w > 0.05 {
                        v.push((Some(p), c, Some(nx), w));
                    }
                }
            }
        }
        // stable: ties keep the deterministic insertion order
        v.sort_by(|a, b| b.3.total_cmp(&a.3));
        v.truncate(n);
        v
    }

    /// Weakest characters among `allowed` (same contract as legacy `Model::weakest`).
    pub fn weakest(&self, allowed: &HashSet<char>, n: usize) -> Vec<(char, f64)> {
        let mut cs: Vec<char> = allowed.iter().copied().filter(|c| *c != ' ' && self.seen(*c) >= MIN_SEEN).collect();
        cs.sort_unstable();
        let mut v: Vec<_> = cs.into_iter().map(|c| (c, self.key_weakness(c))).filter(|(_, w)| *w > 0.05).collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1));
        v.truncate(n);
        v
    }

    /// One German sentence on the error context of `c` for the statistics view; `None` for
    /// rarely seen keys and keys without first-try errors.
    pub fn explain(&self, c: char) -> Option<String> {
        if self.seen(c) < MIN_SEEN {
            return None;
        }
        let mut s = self.explain.explain(c, &self.err)?;
        if ContextLr::ACTIVE && self.ctx.weights()[context_lr::W_TEMPO] > 0.1 {
            s.push_str(" Insgesamt steigt die Fehlerquote bei hohem Tempo.");
        }
        Some(s)
    }

    /// Stable hash of the whole V2 state (FNV-1a 64).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn state_hash(&self) -> u64 {
        let mut h = Fnv::default();
        h.u64(self.feat.state_hash());
        h.u64(self.err.state_hash());
        h.u64(self.lat.state_hash());
        h.u64(self.ctx.state_hash());
        h.u64(self.explain.state_hash());
        h.u64(self.seen.len() as u64);
        for (c, n) in &self.seen {
            h.u64(*c as u64);
            h.u64(*n);
        }
        h.finish()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::position::tests::row;
    use super::*;
    use crate::textgen::Rng;

    fn replay(log: &[Obs]) -> V2 {
        let mut m = V2::default();
        log.iter().for_each(|o| m.observe(o));
        m
    }

    /// Seeded log over "asdfjklö": `k` after `l` is mistyped ~half the time, `k` elsewhere and
    /// every other key ~2 %. Words of 3–6 letters, so pairs and word starts occur.
    pub(crate) fn context_log(seed: u64, words: usize) -> Vec<Obs> {
        let letters: Vec<char> = "asdfjklö".chars().collect();
        let mut rng = Rng::new(seed);
        let mut text = Vec::new();
        for _ in 0..words {
            for _ in 0..3 + rng.range(4) {
                text.push(letters[rng.range(letters.len())]);
            }
            text.push(' ');
        }
        let mut log = Vec::new();
        let mut t = 0.0;
        for (i, &c) in text.iter().enumerate() {
            let prev = i.checked_sub(1).map(|j| text[j]);
            let p = if c == 'k' && prev == Some('l') { 0.5 } else { 0.02 };
            let wrong = rng.f() < p;
            let ctx = |mut o: Obs, t: f64| {
                o.t_ms = t;
                o.prev = prev;
                o.prev2 = i.checked_sub(2).map(|j| text[j]);
                o.next = text.get(i + 1).copied();
                o
            };
            if wrong {
                t += 150.0;
                log.push(ctx(row(1, c, false, false, None), t));
            }
            let ms = 180.0 + 60.0 * rng.f();
            t += ms;
            log.push(ctx(row(1, c, true, !wrong, Some(ms as f32)), t));
        }
        log
    }

    #[test]
    fn rare_key_gets_exploration_weight_and_is_not_weakest() {
        let mut log = Vec::new();
        for _ in 0..4 {
            log.push(row(1, 'q', false, false, None));
            log.push(row(1, 'q', true, false, Some(300.0)));
        }
        for _ in 0..50 {
            log.push(row(1, 'a', true, true, Some(200.0)));
        }
        let m = replay(&log);
        assert_eq!(m.seen('q'), 4);
        assert_eq!(m.key_weakness('q'), 0.6);
        assert_eq!(m.key_weakness('z'), 0.6, "unseen key");
        let allowed: HashSet<char> = "aqz".chars().collect();
        assert!(m.weakest(&allowed, 10).iter().all(|(c, _)| *c != 'q' && *c != 'z'));
    }

    #[test]
    fn context_pair_is_a_top_bigram() {
        let m = replay(&context_log(3, 1500));
        let top = m.top_bigrams(5);
        assert!(top.iter().any(|(p, _)| *p == ('l', 'k')), "top {} pairs miss the planted one", top.len());
        assert_eq!(top[0].0, ('l', 'k'));
        assert!(top.iter().all(|(_, w)| w.is_finite() && (0.0..=3.0).contains(w)));
        assert_eq!(m.bigram_weakness('l', 'k'), top[0].1);
        // an unseen pair has no weakness
        assert_eq!(m.bigram_weakness('q', 'k'), 0.0);
    }

    #[test]
    fn planted_context_is_the_top_context() {
        let log = context_log(3, 1500);
        let m = replay(&log);
        let allowed: HashSet<char> = "asdfjklö ".chars().collect();
        let top = m.top_contexts(&allowed, 40);
        // the planted context leads; a triple refining it (e.g. `l k ␣`) may rank first
        assert_eq!((top[0].0, top[0].1), (Some('l'), 'k'), "{} contexts", top.len());
        let first_pair = top.iter().find(|t| t.0.is_none() || t.2.is_none()).unwrap();
        assert_eq!((first_pair.0, first_pair.1, first_pair.2), (Some('l'), 'k', None));
        assert!(top.len() <= 40);
        assert!(top.iter().all(|t| t.3.is_finite() && t.3 > 0.05 && t.3 <= 4.0));
        assert!(top.windows(2).all(|w| w[0].3 >= w[1].3), "sorted by weight");
        // deterministic: a second replay gives the same list
        assert_eq!(top, replay(&log).top_contexts(&allowed, 40));
        // a locked character never appears
        let no_l: HashSet<char> = "asdfjkö ".chars().collect();
        let t = m.top_contexts(&no_l, 40);
        assert!(t.iter().all(|(p, c, nx, _)| *c != 'l' && *p != Some('l') && *nx != Some('l')));
    }

    #[test]
    fn same_log_gives_the_same_state_and_answers() {
        let log = context_log(9, 600);
        let (a, b) = (replay(&log), replay(&log));
        assert_eq!(a.state_hash(), b.state_hash());
        let allowed: HashSet<char> = "asdfjklö ".chars().collect();
        assert_eq!(a.weakest(&allowed, 8), b.weakest(&allowed, 8));
        assert_eq!(a.top_bigrams(40), b.top_bigrams(40));
        let mut changed = log.clone();
        changed[50].first_try = !changed[50].first_try;
        assert_ne!(a.state_hash(), replay(&changed).state_hash());
    }

    #[test]
    fn explanations_are_deterministic_and_need_data() {
        let log = context_log(3, 1500);
        let (a, b) = (replay(&log), replay(&log));
        assert_eq!(a.state_hash(), b.state_hash());
        let s = a.explain('k').expect("k has errors");
        assert!(s.contains("nach „l“"), "{s}");
        assert_eq!(Some(s), b.explain('k'));
        for c in "asdfjklö".chars() {
            assert_eq!(a.explain(c), b.explain(c));
        }
        // unseen and rarely seen keys have no explanation
        assert_eq!(a.explain('q'), None);
        let mut few = Vec::new();
        for _ in 0..4 {
            few.push(row(1, 'q', false, false, None));
            few.push(row(1, 'q', true, false, Some(300.0)));
        }
        assert_eq!(replay(&few).explain('q'), None);
    }

    #[test]
    fn inactive_context_layer_stays_zero() {
        let m = replay(&context_log(6, 800));
        if !ContextLr::ACTIVE {
            assert_eq!(m.ctx.weights(), [0.0; context_lr::N]);
            assert_eq!(m.ctx.state_hash(), ContextLr::default().state_hash());
            assert!(!m.explain('k').unwrap_or_default().contains("Insgesamt"));
        }
    }

    #[test]
    fn cached_refs_follow_new_observations() {
        let log = context_log(4, 400);
        let mut m = replay(&log[..log.len() / 2]);
        let _ = m.key_weakness('a');
        assert!(m.refs.get().is_some(), "query fills the cache");
        log[log.len() / 2..].iter().for_each(|o| m.observe(o));
        // equal to a fresh replay of the full log: no stale reference values
        let fresh = replay(&log);
        for c in "asdfjklö".chars() {
            assert_eq!(m.key_weakness(c), fresh.key_weakness(c), "key {}", c as u32);
        }
        assert_eq!(m.refs.get(), fresh.refs.get());
        // a row that completes no position keeps the cache
        m.observe(&row(1, 'a', false, false, None));
        assert!(m.refs.get().is_some());
        m.observe(&row(1, 'a', true, false, Some(300.0)));
        assert!(m.refs.get().is_none());
    }

    #[test]
    fn weaknesses_stay_on_the_legacy_scale() {
        let m = replay(&context_log(5, 800));
        for c in "asdfjklö qz".chars() {
            let w = m.key_weakness(c);
            assert!(w.is_finite() && (0.0..=4.0).contains(&w), "{w}");
        }
        let allowed: HashSet<char> = "asdfjklö".chars().collect();
        assert_eq!(m.weakest(&allowed, 1)[0].0, 'k');
    }
}
