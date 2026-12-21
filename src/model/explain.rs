//! Descriptive error context per key (S8) for the statistics view: how often the key's first
//! press goes wrong when typed fast vs. slow, at word start vs. inside a word, and after/before
//! which neighbours (from `ErrorTree`). Only shown in the local UI, never logged (INV-4).
//! Replay order only, `BTreeMap`, `f64` (INV-2, AD-3).

use super::PAUSE_MS;
use super::error_tree::ErrorTree;
use super::features::{Features, Fnv};
use super::position::Position;
use std::collections::BTreeMap;

/// all buckets of a key decay by this on each of its positions (≈ last 100 positions)
const DECAY: f64 = 0.99;
/// a first press faster than this multiple of the user median latency counts as fast
const FAST_FACTOR: f64 = 1.8;
const MIN_FAST: f64 = 20.0;
const MIN_SLOW: f64 = 10.0;
const MIN_WORD: f64 = 10.0;
/// minimum decayed errors of a key before it gets an explanation
const MIN_ERRORS: f64 = 0.5;
/// pair context needs this decayed count
const MIN_PAIR: f64 = 8.0;
/// below this decayed position count a missing pattern means too little data, not a spread
const MIN_SPREAD: f64 = 30.0;

/// Decayed counts: `n` positions, `e` first-try errors.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Bucket {
    n: f64,
    e: f64,
}

impl Bucket {
    fn decay(&mut self) {
        self.n *= DECAY;
        self.e *= DECAY;
    }
    fn add(&mut self, error: bool) {
        self.n += 1.0;
        self.e += if error { 1.0 } else { 0.0 };
    }
    fn rate(&self) -> f64 {
        if self.n > 0.0 { self.e / self.n } else { 0.0 }
    }
    fn hash(&self, h: &mut Fnv) {
        h.u64(self.n.to_bits());
        h.u64(self.e.to_bits());
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct KeyBuckets {
    fast: Bucket,
    slow: Bucket,
    start: Bucket,
    inner: Bucket,
}

#[derive(Clone, Debug, Default)]
pub struct Explainer {
    /// session and `t_ms` of the previous position's correct press
    last: Option<(i64, f64)>,
    keys: BTreeMap<char, KeyBuckets>,
}

/// `r` and `q` stand out against `base`: at least `factor` × and `diff` above it.
fn stands_out(r: f64, base: f64, factor: f64, diff: f64) -> bool {
    r >= factor * base && r - base >= diff
}

fn pct(r: f64) -> String {
    format!("{:.0} %", r * 100.0)
}

/// `„e“ und „d“` or `„e“`
fn chars(cs: &[(char, f64)]) -> String {
    cs.iter().map(|(c, _)| format!("„{c}“")).collect::<Vec<_>>().join(" und ")
}

/// Top 2 neighbours by context error rate (ties by char).
fn top2(mut v: Vec<(char, f64)>) -> Vec<(char, f64)> {
    v.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    v.truncate(2);
    v
}

impl Explainer {
    /// Learns a finished position; `f` are its features, `median_ms` the user median latency
    /// before this position.
    pub fn observe(&mut self, f: &Features, pos: &Position, median_ms: Option<f64>) {
        let first = &pos.rows[0];
        let dt = match self.last {
            Some((s, t)) if s == first.session_id => Some(first.t_ms - t),
            _ => None,
        }
        .filter(|dt| *dt > 0.0 && *dt < PAUSE_MS as f64);
        let y = pos.first_try_error;
        let k = self.keys.entry(pos.key).or_default();
        for b in [&mut k.fast, &mut k.slow, &mut k.start, &mut k.inner] {
            b.decay();
        }
        if let (Some(dt), Some(m)) = (dt, median_ms) {
            if dt < FAST_FACTOR * m { k.fast.add(y) } else { k.slow.add(y) }
        }
        if f.word_start { k.start.add(y) } else { k.inner.add(y) }
        let last = &pos.rows[pos.rows.len() - 1];
        self.last = Some((last.session_id, last.t_ms));
    }

    /// One German sentence on where the first-try errors of `c` happen, `None` without errors.
    /// The caller checks that `c` was seen often enough.
    pub fn explain(&self, c: char, tree: &ErrorTree) -> Option<String> {
        let k = self.keys.get(&c)?;
        if k.start.e + k.inner.e < MIN_ERRORS {
            return None;
        }
        let mut clauses = Vec::new();
        let (rf, rs) = (k.fast.rate(), k.slow.rate());
        if k.fast.n >= MIN_FAST && k.slow.n >= MIN_SLOW {
            if stands_out(rf, rs, 2.0, 0.03) {
                clauses.push(format!("bei schnellem Tippen ({} statt {})", pct(rf), pct(rs)));
            } else if stands_out(rs, rf, 2.0, 0.03) {
                clauses.push(format!("bei zögerndem Tippen ({} statt {})", pct(rs), pct(rf)));
            }
        }
        if k.start.n >= MIN_WORD && k.inner.n >= MIN_WORD && stands_out(k.start.rate(), k.inner.rate(), 2.0, 0.03) {
            clauses.push("am Wortanfang".to_string());
        }
        let p_key = tree.key(c).p_err;
        let (mut prev, mut next) = (Vec::new(), Vec::new());
        for ((a, b), n_prev, n_next) in tree.pairs() {
            if b == c && a != ' ' && n_prev >= MIN_PAIR {
                let q = tree.context(Some(a), c, None);
                if stands_out(q, p_key, 1.5, 0.02) {
                    prev.push((a, q));
                }
            }
            if a == c && b != ' ' && n_next >= MIN_PAIR {
                let q = tree.context(None, c, Some(b));
                if stands_out(q, p_key, 1.5, 0.02) {
                    next.push((b, q));
                }
            }
        }
        let (prev, next) = (top2(prev), top2(next));
        if !prev.is_empty() {
            clauses.push(format!("nach {}", chars(&prev)));
        }
        if !next.is_empty() {
            clauses.push(format!("vor {}", chars(&next)));
        }
        Some(if clauses.is_empty() && k.start.n + k.inner.n < MIN_SPREAD {
            format!("„{c}“: noch kein klares Muster – zu wenige Übungen.")
        } else if clauses.is_empty() {
            format!("„{c}“: kein klares Muster – die Fehler verteilen sich über alle Kontexte.")
        } else {
            format!("„{c}“: Fehler vor allem {}.", clauses.join(", "))
        })
    }

    /// Stable hash of the state (FNV-1a 64 in `BTreeMap` order).
    pub fn state_hash(&self) -> u64 {
        let mut h = Fnv::default();
        match self.last {
            None => h.u64(0),
            Some((s, t)) => {
                h.u64(1);
                h.u64(s as u64);
                h.u64(t.to_bits());
            }
        }
        h.u64(self.keys.len() as u64);
        for (c, k) in &self.keys {
            h.u64(*c as u64);
            for b in [&k.fast, &k.slow, &k.start, &k.inner] {
                b.hash(&mut h);
            }
        }
        h.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::super::Obs;
    use super::super::features::FeatureState;
    use super::super::position::PositionSplitter;
    use super::super::position::tests::row;
    use super::super::v2::tests::context_log;
    use super::*;
    use crate::textgen::Rng;

    /// Replays like V2: features, tree, explainer, then the feature state.
    fn replay(log: &[Obs]) -> (Explainer, ErrorTree) {
        let mut ex = Explainer::default();
        let mut tree = ErrorTree::default();
        let mut st = FeatureState::default();
        let mut split = PositionSplitter::default();
        for o in log {
            if let Some(pos) = split.push(o) {
                let f = st.features(&pos.rows[0]);
                tree.observe(&f, &pos);
                ex.observe(&f, &pos, st.median_ms());
                st.update(&pos);
            }
        }
        (ex, tree)
    }

    /// `k` wrong 30 % on fast first presses, 2 % on slow ones; every other key 2 %. Inner
    /// letters and neighbours are random, so only tempo separates the error rates.
    fn rush_log(seed: u64, words: usize) -> Vec<Obs> {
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
            let fast = rng.f() < 0.6;
            let dt = if fast { 150.0 + 100.0 * rng.f() } else { 700.0 + 300.0 * rng.f() };
            let p = if c == 'k' && fast { 0.3 } else { 0.02 };
            let wrong = rng.f() < p;
            let ctx = |mut o: Obs, t: f64| {
                o.t_ms = t;
                o.prev = i.checked_sub(1).map(|j| text[j]);
                o.next = text.get(i + 1).copied();
                o
            };
            t += dt;
            if wrong {
                log.push(ctx(row(1, c, false, false, None), t));
                t += 200.0;
                log.push(ctx(row(1, c, true, false, Some((dt + 200.0) as f32)), t));
            } else {
                log.push(ctx(row(1, c, true, true, Some(dt as f32)), t));
            }
        }
        log
    }

    #[test]
    fn rush_errors_are_explained_by_tempo() {
        let (ex, tree) = replay(&rush_log(5, 1500));
        let s = ex.explain('k', &tree).expect("k has errors");
        assert!(s.starts_with("„k“: Fehler vor allem "), "{s}");
        assert!(s.contains("bei schnellem Tippen ("), "{s}");
        assert!(!s.contains("zögerndem"), "{s}");
    }

    #[test]
    fn context_errors_are_explained_by_the_neighbour() {
        let (ex, tree) = replay(&context_log(3, 1500));
        let s = ex.explain('k', &tree).expect("k has errors");
        assert!(s.contains("nach „l“"), "{s}");
        assert!(s.ends_with('.'), "{s}");
    }

    #[test]
    fn no_errors_or_unseen_gives_none() {
        let log: Vec<Obs> = (0..50).map(|i| {
            let mut o = row(1, 'a', true, true, Some(200.0));
            o.t_ms = 200.0 * i as f64;
            o
        }).collect();
        let (ex, tree) = replay(&log);
        assert_eq!(ex.explain('a', &tree), None);
        assert_eq!(ex.explain('z', &tree), None);
    }

    #[test]
    fn scattered_errors_have_no_clear_pattern() {
        // one key, no neighbours, constant tempo: errors but no clause qualifies
        let mut log = Vec::new();
        let mut t = 0.0;
        for i in 0..60 {
            t += 200.0;
            if i % 10 == 0 {
                log.push(Obs { t_ms: t, ..row(1, 'a', false, false, None) });
                t += 200.0;
                log.push(Obs { t_ms: t, ..row(1, 'a', true, false, Some(400.0)) });
            } else {
                log.push(Obs { t_ms: t, ..row(1, 'a', true, true, Some(200.0)) });
            }
        }
        let (ex, tree) = replay(&log);
        assert_eq!(
            ex.explain('a', &tree).as_deref(),
            Some("„a“: kein klares Muster – die Fehler verteilen sich über alle Kontexte.")
        );
    }

    #[test]
    fn few_positions_say_too_little_data() {
        // 5 positions, one error: no clause can qualify, and no spread can be claimed
        let mut log = vec![
            Obs { t_ms: 200.0, ..row(1, 'a', false, false, None) },
            Obs { t_ms: 400.0, ..row(1, 'a', true, false, Some(400.0)) },
        ];
        for i in 0..4 {
            log.push(Obs { t_ms: 600.0 + 200.0 * i as f64, ..row(1, 'a', true, true, Some(200.0)) });
        }
        let (ex, tree) = replay(&log);
        assert_eq!(ex.explain('a', &tree).as_deref(), Some("„a“: noch kein klares Muster – zu wenige Übungen."));
    }

    #[test]
    fn pauses_and_new_sessions_skip_the_tempo_bucket() {
        let mut log = Vec::new();
        for (s, t) in [(1, 100.0), (1, 300.0), (1, 3300.0), (2, 3500.0), (2, 3400.0)] {
            log.push(Obs { t_ms: t, ..row(s, 'a', true, true, Some(200.0)) });
        }
        let (ex, _) = replay(&log);
        let k = ex.keys[&'a'];
        // 100: no predecessor; 300: fast (median 200 from the first position); 3300: pause;
        // 3500: new session; 3400: not after its predecessor
        assert_eq!(k.slow.n, 0.0);
        assert!((k.fast.n - DECAY.powi(3)).abs() < 1e-12, "{}", k.fast.n);
        assert_eq!(k.fast.e, 0.0);
    }

    #[test]
    fn same_log_gives_the_same_state_and_text() {
        let log = rush_log(8, 600);
        let (a, ta) = replay(&log);
        let (b, tb) = replay(&log);
        assert_eq!(a.state_hash(), b.state_hash());
        assert_eq!(a.explain('k', &ta), b.explain('k', &tb));
        assert_ne!(a.state_hash(), Explainer::default().state_hash());
    }
}
