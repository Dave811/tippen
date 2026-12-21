//! Eval harness (AD-11): replays a keystroke log and measures how well a model predicts
//! first-try errors per position, as log-loss in nats. Test-only; prints aggregate numbers only,
//! never characters or per-key values (INV-4).

use super::context_lr::ContextLr;
use super::features::FeatureState;
use super::latency::LatencyModel;
use super::error_tree::{ErrorParams, ErrorTree};
use super::features::replay_features;
use super::position::{Position, PositionSplitter};
use super::{Model, Obs, Stat};
use std::collections::BTreeSet;

const P_MIN: f64 = 1e-4;

/// Prequential result: every position is predicted before its rows are observed.
#[derive(Debug, Default, PartialEq)]
pub struct Report {
    pub positions: usize,
    pub errors: usize,
    pub nats: f64,
}

/// Leave-one-session-out result: each session scored by a model frozen on all other sessions.
#[derive(Debug, Default, PartialEq)]
pub struct Loso {
    pub sessions: usize,
    pub positions: usize,
    pub nats: f64,
}

/// Legacy predictor: today's `Stat::err_rate` of the key, unchanged.
fn legacy_p(model: &Model, key: char) -> f64 {
    model.keys.get(&key).map_or(Stat::default().err_rate(), Stat::err_rate).clamp(P_MIN, 1.0 - P_MIN)
}

fn log_loss(p: f64, error: bool) -> f64 {
    if error { -p.ln() } else { -(1.0 - p).ln() }
}

fn score(model: &Model, pos: &Position) -> f64 {
    log_loss(legacy_p(model, pos.key), pos.first_try_error)
}

pub fn prequential_legacy(obs: &[Obs]) -> Report {
    let mut model = Model::default();
    let mut split = PositionSplitter::default();
    let mut r = Report::default();
    // Rows of the open position, not yet observed. Rows of a position that never completes are
    // still observed (in id order) so the model state equals the app's startup replay.
    let mut pending: Vec<&Obs> = Vec::new();
    for o in obs {
        if pending.first().is_some_and(|p| p.session_id != o.session_id) {
            pending.drain(..).for_each(|p| model.observe(p));
        }
        pending.push(o);
        if let Some(pos) = split.push(o) {
            r.positions += 1;
            r.errors += pos.first_try_error as usize;
            r.nats += score(&model, &pos);
            pos.rows.iter().for_each(|row| model.observe(row));
            pending.clear();
        }
    }
    r
}

pub fn loso_legacy(obs: &[Obs]) -> Loso {
    let sessions: BTreeSet<i64> = obs.iter().map(|o| o.session_id).collect();
    let mut r = Loso { sessions: sessions.len(), ..Loso::default() };
    for &held_out in &sessions {
        let mut model = Model::default();
        obs.iter().filter(|o| o.session_id != held_out).for_each(|o| model.observe(o));
        let mut split = PositionSplitter::default();
        for o in obs.iter().filter(|o| o.session_id == held_out) {
            if let Some(pos) = split.push(o) {
                r.positions += 1;
                r.nats += score(&model, &pos);
            }
        }
    }
    r
}

/// Prequential latency result: log-space squared error of legacy per-key EWMA vs `LatencyModel`.
#[derive(Debug, Default, PartialEq)]
pub struct LatReport {
    pub positions: usize,
    pub legacy_mse: f64,
    pub v2_mse: f64,
    pub word_start_factor: f64,
}

/// One replay with legacy `Model` and `LatencyModel` side by side. Scores learnable positions
/// (latency, no first-try error) whose key already has a legacy latency; both predictions are
/// made before either model learns the position.
pub fn latency_eval(obs: &[Obs]) -> LatReport {
    let mut legacy = Model::default();
    let mut lat = LatencyModel::default();
    let mut feats = FeatureState::default();
    let mut split = PositionSplitter::default();
    let (mut n, mut se_legacy, mut se_v2) = (0usize, 0.0f64, 0.0f64);
    // same pending/dangling handling as `prequential_legacy`
    let mut pending: Vec<&Obs> = Vec::new();
    for o in obs {
        if pending.first().is_some_and(|p| p.session_id != o.session_id) {
            pending.drain(..).for_each(|p| legacy.observe(p));
        }
        pending.push(o);
        if let Some(pos) = split.push(o) {
            let f = feats.features(&pos.rows[0]);
            if let (Some(ms), Some(k)) = (pos.latency_ms, legacy.keys.get(&pos.key))
                && LatencyModel::learnable(&pos)
                && k.lat_n > 0
            {
                let y = (ms as f64).max(20.0).ln();
                se_legacy += (y - k.log_lat).powi(2);
                se_v2 += (y - lat.predict_ln(&f)).powi(2);
                n += 1;
            }
            lat.observe(&f, &pos);
            feats.update(&pos);
            pos.rows.iter().for_each(|row| legacy.observe(row));
            pending.clear();
        }
    }
    let d = n.max(1) as f64;
    LatReport { positions: n, legacy_mse: se_legacy / d, v2_mse: se_v2 / d, word_start_factor: lat.word_start_factor() }
}

/// v2 prequential: `ErrorTree` predicts each position from its features, then learns it.
pub fn prequential_v2(obs: &[Obs], params: &ErrorParams) -> Report {
    let mut tree = ErrorTree::new(*params);
    let mut r = Report::default();
    replay_features(obs, |f, pos| {
        r.positions += 1;
        r.errors += pos.first_try_error as usize;
        r.nats += log_loss(tree.predict(f), pos.first_try_error);
        tree.observe(f, pos);
    });
    r
}

/// v2 leave-one-session-out: per session (ascending), a fresh tree learns every other session
/// and scores the held-out positions frozen.
pub fn loso_v2(obs: &[Obs], params: &ErrorParams) -> Loso {
    let sessions: BTreeSet<i64> = obs.iter().map(|o| o.session_id).collect();
    let mut r = Loso { sessions: sessions.len(), ..Loso::default() };
    for &held_out in &sessions {
        let mut tree = ErrorTree::new(*params);
        let train: Vec<Obs> = obs.iter().filter(|o| o.session_id != held_out).cloned().collect();
        replay_features(&train, |f, pos| tree.observe(f, pos));
        let test: Vec<Obs> = obs.iter().filter(|o| o.session_id == held_out).cloned().collect();
        replay_features(&test, |f, pos| {
            r.positions += 1;
            r.nats += log_loss(tree.predict(f), pos.first_try_error);
        });
    }
    r
}

/// Tree + context layer prequential (AD-6): the tree predicts `p0`, the layer turns it into the
/// scored probability, then both learn the position (`ErrorParams::DEFAULT` tree).
pub fn prequential_ctx(obs: &[Obs], lr: f64, l2: f64) -> Report {
    let mut tree = ErrorTree::new(ErrorParams::DEFAULT);
    let mut ctx = ContextLr::with_rate(lr, l2);
    let mut r = Report::default();
    replay_features(obs, |f, pos| {
        let p0 = tree.predict(f);
        r.positions += 1;
        r.errors += pos.first_try_error as usize;
        r.nats += log_loss(ctx.predict(p0, f), pos.first_try_error);
        ctx.observe(p0, f, pos.first_try_error);
        tree.observe(f, pos);
    });
    r
}

/// Tree + context layer leave-one-session-out: both learn every other session, then score the
/// held-out positions frozen.
pub fn loso_ctx(obs: &[Obs]) -> Loso {
    let sessions: BTreeSet<i64> = obs.iter().map(|o| o.session_id).collect();
    let mut r = Loso { sessions: sessions.len(), ..Loso::default() };
    for &held_out in &sessions {
        let mut tree = ErrorTree::new(ErrorParams::DEFAULT);
        let mut ctx = ContextLr::default();
        let train: Vec<Obs> = obs.iter().filter(|o| o.session_id != held_out).cloned().collect();
        replay_features(&train, |f, pos| {
            ctx.observe(tree.predict(f), f, pos.first_try_error);
            tree.observe(f, pos);
        });
        let test: Vec<Obs> = obs.iter().filter(|o| o.session_id == held_out).cloned().collect();
        replay_features(&test, |f, pos| {
            r.positions += 1;
            r.nats += log_loss(ctx.predict(tree.predict(f), f), pos.first_try_error);
        });
    }
    r
}

/// Gate of the context layer (fixed before measuring, S8 plan): prequential gain of at least
/// max(5 nats, 0.5 %) over the tree, and no LOSO loss.
pub fn context_gate(tree_pre: f64, ctx_pre: f64, tree_loso: f64, ctx_loso: f64) -> bool {
    ctx_pre <= tree_pre - (0.005 * tree_pre).max(5.0) && ctx_loso <= tree_loso
}

#[cfg(test)]
mod tests {
    use super::super::features::{Fnv, features_hash, replay_features};
    use super::super::position::tests::row;
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn empty_log_scores_nothing() {
        assert_eq!(prequential_legacy(&[]), Report::default());
        assert_eq!(loso_legacy(&[]), Loso::default());
    }

    #[test]
    fn prediction_comes_before_the_update() {
        // unknown key: Stat::default().err_rate() = 0.05; after one hit: 0.05 / 2 = 0.025
        let log = [row(1, 'a', true, true, Some(200.0)), row(1, 'a', true, true, Some(200.0))];
        let r = prequential_legacy(&log);
        assert_eq!((r.positions, r.errors), (2, 0));
        assert!(close(r.nats, -(0.95f64).ln() - (0.975f64).ln()), "{}", r.nats);
    }

    #[test]
    fn wrong_press_is_scored_as_one_error_position() {
        let log = [row(1, 'x', false, false, None), row(1, 'x', true, false, Some(400.0))];
        let r = prequential_legacy(&log);
        assert_eq!((r.positions, r.errors), (1, 1));
        // the miss is not observed before the prediction
        assert!(close(r.nats, -(0.05f64).ln()), "{}", r.nats);
    }

    #[test]
    fn dangling_misses_are_observed_but_not_scored() {
        // the miss of session 1 never completes; the model still learns it (like the app replay)
        let log = [row(1, 'a', false, false, None), row(2, 'a', true, true, Some(200.0))];
        let r = prequential_legacy(&log);
        assert_eq!((r.positions, r.errors), (1, 0));
        // after one miss: (1 + 0.05) / (0 + 1 + 1) = 0.525
        assert!(close(r.nats, -(1.0 - 0.525f64).ln()), "{}", r.nats);
    }

    #[test]
    fn latency_gate_on_synthetic_word_start_pauses() {
        let log = super::super::latency::tests::typist_log(3, 2000, 200.0);
        let r = latency_eval(&log);
        assert!(r.positions > 5000, "{}", r.positions);
        assert!(r.v2_mse < r.legacy_mse, "v2 {} legacy {}", r.v2_mse, r.legacy_mse);
        assert!((1.4..=1.75).contains(&r.word_start_factor), "{}", r.word_start_factor);
        assert_eq!(latency_eval(&[]), LatReport { word_start_factor: 1.0, ..LatReport::default() });
    }

    #[test]
    fn latency_eval_skips_errors_pauses_and_unknown_keys() {
        let log = [
            row(1, 'a', true, true, Some(200.0)), // legacy has no latency yet: not scored
            row(1, 'a', true, true, Some(200.0)), // scored
            row(1, 'a', false, false, None),      // first-try error: not scored
            row(1, 'a', true, false, Some(900.0)),
            row(1, 'a', true, true, None),        // pause: not scored
            row(1, 'a', false, false, None),      // dangling miss, discarded on session change
            row(2, 'a', true, true, Some(200.0)), // scored
        ];
        let r = latency_eval(&log);
        assert_eq!(r.positions, 2);
        assert!(r.legacy_mse < 1e-12, "{}", r.legacy_mse);
    }

    #[test]
    fn loso_scores_each_session_with_a_frozen_model_of_the_others() {
        let log = [
            row(1, 'a', true, true, Some(200.0)),
            row(2, 'a', true, true, Some(200.0)),
            row(2, 'a', true, true, Some(200.0)),
        ];
        let r = loso_legacy(&log);
        assert_eq!((r.sessions, r.positions), (2, 3));
        // session 1 held out: two hits -> hits = 0.97 + 1 = 1.97, p = 0.05 / 2.97
        // session 2 held out: one hit -> p = 0.025, frozen for both positions
        let want = -(1.0 - 0.05 / 2.97f64).ln() - 2.0 * (0.975f64).ln();
        assert!(close(r.nats, want), "{} vs {want}", r.nats);
    }

    #[test]
    fn v2_predicts_before_the_update() {
        let p = ErrorParams::DEFAULT;
        let log = [row(1, 'a', false, false, None), row(1, 'a', true, false, Some(400.0)), row(1, 'a', true, true, Some(200.0))];
        let r = prequential_v2(&log, &p);
        assert_eq!((r.positions, r.errors), (2, 1));
        // first position: empty tree -> prior; second: tree after exactly one error (no context)
        let mut tree = ErrorTree::new(p);
        replay_features(&log[..2], |f, pos| tree.observe(f, pos));
        let after_one = tree.key('a').p_err;
        assert!(after_one > p.prior);
        let want = -p.prior.ln() - (1.0 - after_one).ln();
        assert!(close(r.nats, want), "{} vs {want}", r.nats);
    }

    #[test]
    fn v2_counts_the_same_positions_as_legacy() {
        let log = [
            row(1, 'a', true, true, Some(200.0)),
            row(1, 'b', false, false, None),
            row(1, 'b', true, false, Some(300.0)),
            row(1, 'c', false, false, None),
            row(2, 'a', true, false, Some(200.0)),
            row(2, 'c', true, true, Some(200.0)),
        ];
        let (l, v) = (prequential_legacy(&log), prequential_v2(&log, &ErrorParams::DEFAULT));
        assert_eq!((v.positions, v.errors), (l.positions, l.errors));
        assert_eq!((v.positions, v.errors), (4, 2));
        let (ll, lv) = (loso_legacy(&log), loso_v2(&log, &ErrorParams::DEFAULT));
        assert_eq!((lv.sessions, lv.positions), (ll.sessions, ll.positions));
        assert!(lv.nats > 0.0);
    }

    #[test]
    fn v2_loso_scores_with_a_frozen_tree_of_the_others() {
        let p = ErrorParams::DEFAULT;
        let log = [
            row(1, 'a', false, false, None),
            row(1, 'a', true, false, Some(300.0)),
            row(2, 'a', true, true, Some(200.0)),
            row(2, 'a', true, true, Some(200.0)),
        ];
        let r = loso_v2(&log, &p);
        assert_eq!((r.sessions, r.positions), (2, 3));
        // session 1 held out: tree of session 2 (two hits); session 2 held out: tree of one error
        let tree_of = |rows: &[Obs]| {
            let mut t = ErrorTree::new(p);
            replay_features(rows, |f, pos| t.observe(f, pos));
            t
        };
        let (t2, t1) = (tree_of(&log[2..]), tree_of(&log[..2]));
        let p2 = t2.key('a').p_err;
        let p1 = t1.key('a').p_err;
        let want = -p2.ln() - 2.0 * (1.0 - p1).ln();
        assert!(close(r.nats, want), "{} vs {want}", r.nats);
    }

    #[test]
    fn context_layer_without_learning_equals_the_tree() {
        let log = super::super::v2::tests::context_log(2, 400);
        let tree = prequential_v2(&log, &ErrorParams::DEFAULT);
        let frozen = prequential_ctx(&log, 0.0, 0.0);
        assert_eq!(frozen, tree);
        let ctx = prequential_ctx(&log, super::super::context_lr::LR, super::super::context_lr::L2);
        assert_eq!((ctx.positions, ctx.errors), (tree.positions, tree.errors));
        assert!(ctx.nats.is_finite() && ctx.nats > 0.0);
        let (tl, cl) = (loso_v2(&log, &ErrorParams::DEFAULT), loso_ctx(&log));
        assert_eq!((cl.sessions, cl.positions), (tl.sessions, tl.positions));
        assert!(cl.nats.is_finite() && cl.nats > 0.0);
        assert_eq!(loso_ctx(&[]), Loso::default());
    }

    #[test]
    fn context_gate_needs_a_real_gain_and_no_loso_loss() {
        // 0.5 % of 1500 = 7.5 nats
        assert!(context_gate(1500.0, 1492.5, 900.0, 900.0));
        assert!(!context_gate(1500.0, 1493.0, 900.0, 800.0));
        assert!(!context_gate(1500.0, 1400.0, 900.0, 900.1));
        // small totals: at least 5 nats
        assert!(!context_gate(100.0, 96.0, 50.0, 40.0));
        assert!(context_gate(100.0, 95.0, 50.0, 40.0));
    }

    /// Rows of the eval DB, or None when no path is given (the harness then skips).
    /// Panics with a path-free message when the file cannot be opened read-only.
    fn load_eval_db(path: Option<&std::ffi::OsStr>) -> Option<Vec<Obs>> {
        let path = path?;
        let conn = rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            // path-free message: the rusqlite error text would repeat the path
            .unwrap_or_else(|e| {
                panic!("TIPPEN_EVAL_DB: cannot open the database read-only (missing file?): {:?}", e.sqlite_error_code())
            });
        let obs = crate::storage::read_obs(&conn);
        assert!(!obs.is_empty(), "TIPPEN_EVAL_DB: no keystroke rows");
        Some(obs)
    }

    #[test]
    fn harness_skips_without_a_path() {
        assert!(load_eval_db(None).is_none());
    }

    #[test]
    fn missing_eval_db_fails_without_creating_it() {
        let path = std::env::temp_dir().join("tippen-eval-missing-7f3a.db");
        let _ = std::fs::remove_file(&path);
        let res = std::panic::catch_unwind(|| load_eval_db(Some(path.as_os_str())));
        assert!(res.is_err());
        assert!(!path.exists());
    }

    /// AD-11 gate on a local DB copy: `TIPPEN_EVAL_DB=<copy> cargo test prequential_vs_legacy
    /// -- --ignored --nocapture`. Opens the file read-only and prints aggregate numbers only.
    #[test]
    #[ignore]
    fn prequential_vs_legacy() {
        let Some(obs) = load_eval_db(std::env::var_os("TIPPEN_EVAL_DB").as_deref()) else {
            println!("prequential_vs_legacy: TIPPEN_EVAL_DB not set, skipped");
            return;
        };
        let pre = prequential_legacy(&obs);
        let loso = loso_legacy(&obs);
        // sanity: both replays split the log into the same positions
        assert!(pre.positions > 0 && pre.positions == loso.positions, "position counts disagree");
        println!("rows: {}", obs.len());
        println!("positions: {}, first-try errors: {}", pre.positions, pre.errors);
        println!(
            "legacy prequential: {:.1} nats ({:.4} per position)",
            pre.nats,
            pre.nats / pre.positions.max(1) as f64
        );
        println!(
            "legacy leave-one-session-out: {:.1} nats over {} sessions, {} positions ({:.4} per position)",
            loso.nats,
            loso.sessions,
            loso.positions,
            loso.nats / loso.positions.max(1) as f64
        );
        let v2 = prequential_v2(&obs, &ErrorParams::DEFAULT);
        let v2_loso = loso_v2(&obs, &ErrorParams::DEFAULT);
        assert!(
            v2.positions == pre.positions && v2.errors == pre.errors && v2_loso.positions == loso.positions,
            "v2 split the log differently"
        );
        println!(
            "v2 prequential: {:.1} nats ({:.4} per position), ratio to legacy {:.3}",
            v2.nats,
            v2.nats / v2.positions.max(1) as f64,
            v2.nats / pre.nats
        );
        println!(
            "v2 leave-one-session-out: {:.1} nats ({:.4} per position), ratio to legacy {:.3}",
            v2_loso.nats,
            v2_loso.nats / v2_loso.positions.max(1) as f64,
            v2_loso.nats / loso.nats
        );
        assert!(
            v2.nats <= 0.95 * pre.nats,
            "gate failed: v2 prequential {:.1} nats > 0.95 x legacy {:.1} nats",
            v2.nats,
            pre.nats
        );
        assert!(
            v2_loso.nats <= loso.nats,
            "gate failed: v2 leave-one-session-out {:.1} nats > legacy {:.1} nats",
            v2_loso.nats,
            loso.nats
        );
        // INV-2: two feature replays of the same rows are bit-identical
        let replay = || {
            let mut seq = Fnv::default();
            let (mut n, mut word_start) = (0usize, 0usize);
            let state = replay_features(&obs, |f, _| {
                seq.u64(features_hash(f));
                n += 1;
                word_start += f.word_start as usize;
            });
            (state.state_hash(), seq.finish(), n, word_start)
        };
        let (a, b) = (replay(), replay());
        assert_eq!(a, b, "feature replays differ");
        assert_eq!(a.2, pre.positions, "feature replay split the log differently");
        println!("features: {} positions, {} word-start, deterministic", a.2, a.3);
        let lat = latency_eval(&obs);
        println!(
            "latency (log-ms MSE): legacy {:.4}, v2 {:.4} over {} positions; word-start factor {:.3}",
            lat.legacy_mse, lat.v2_mse, lat.positions, lat.word_start_factor
        );
        assert!(lat.v2_mse < lat.legacy_mse, "latency model does not beat the legacy EWMA");
        // S8: context layer on top of the tree, gate fixed before measuring
        use super::super::context_lr::{L2, LR};
        let ctx = prequential_ctx(&obs, LR, L2);
        let ctx_loso = loso_ctx(&obs);
        assert!(ctx.positions == v2.positions && ctx_loso.positions == v2_loso.positions, "context layer split the log differently");
        let gate = context_gate(v2.nats, ctx.nats, v2_loso.nats, ctx_loso.nats);
        println!(
            "context layer prequential: tree {:.1} nats, tree+lr {:.1} nats, gain {:.1} nats (needed {:.1})",
            v2.nats,
            ctx.nats,
            v2.nats - ctx.nats,
            (0.005 * v2.nats).max(5.0)
        );
        println!(
            "context layer leave-one-session-out: tree {:.1} nats, tree+lr {:.1} nats, gain {:.1} nats",
            v2_loso.nats,
            ctx_loso.nats,
            v2_loso.nats - ctx_loso.nats
        );
        for lr in [0.005, 0.05] {
            let r = prequential_ctx(&obs, lr, L2);
            println!("context layer prequential gain at lr {lr}: {:.1} nats (information only)", v2.nats - r.nats);
        }
        println!("context layer gate: {}, ACTIVE = {}", if gate { "pass" } else { "fail" }, ContextLr::ACTIVE);
        if ContextLr::ACTIVE {
            assert!(gate, "context layer is ACTIVE but fails its gate");
        } else {
            println!("context layer: inactive, weights stay 0");
        }
    }

    /// Parameter sweep for `ErrorTree` (AD-11): `TIPPEN_EVAL_DB=<copy> cargo test
    /// error_tree_sweep -- --ignored --nocapture`. Varies one parameter at a time around
    /// `ErrorParams::DEFAULT`; prints parameter values and nats only.
    #[test]
    #[ignore]
    fn error_tree_sweep() {
        let Some(obs) = load_eval_db(std::env::var_os("TIPPEN_EVAL_DB").as_deref()) else {
            println!("error_tree_sweep: TIPPEN_EVAL_DB not set, skipped");
            return;
        };
        let legacy = prequential_legacy(&obs);
        let legacy_loso = loso_legacy(&obs);
        println!("legacy: prequential {:.1}, loso {:.1}", legacy.nats, legacy_loso.nats);
        let d = ErrorParams::DEFAULT;
        type Set = fn(&mut ErrorParams, f64);
        let axes: [(&str, Set, &[f64]); 7] = [
            ("prior", |p, v| p.prior = v, &[0.02, 0.035, 0.05, 0.08]),
            ("a_global", |p, v| p.a_global = v, &[5.0, 30.0, 100.0]),
            ("a_finger", |p, v| p.a_finger = v, &[5.0, 10.0, 20.0, 40.0, 80.0, 160.0]),
            ("a_key", |p, v| p.a_key = v, &[3.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 240.0]),
            ("a_prev", |p, v| p.a_prev = v, &[10.0, 20.0, 30.0, 50.0, 100.0, 200.0]),
            ("a_next", |p, v| p.a_next = v, &[30.0, 50.0, 100.0, 200.0, 400.0, 1000.0]),
            ("decay", |p, v| p.decay = v, &[0.95, 0.97, 0.98, 0.99, 0.995, 1.0]),
        ];
        let show = |label: &str, p: &ErrorParams| {
            let (pre, loso) = (prequential_v2(&obs, p), loso_v2(&obs, p));
            println!(
                "{label:<16} prior {:.3} a {:>4}/{:>4}/{:>4}/{:>5}/{:>6} decay {:.3}: prequential {:.1} ({:.3}), loso {:.1} ({:.3})",
                p.prior,
                p.a_global,
                p.a_finger,
                p.a_key,
                p.a_prev,
                p.a_next,
                p.decay,
                pre.nats,
                pre.nats / legacy.nats,
                loso.nats,
                loso.nats / legacy_loso.nats
            );
        };
        show("default", &d);
        // joint variations of the strongest axes (finger, key, decay)
        for (a_finger, a_key, decay) in [
            (20.0, 30.0, 0.98),
            (40.0, 30.0, 0.98),
            (40.0, 60.0, 0.98),
            (80.0, 60.0, 0.98),
            (20.0, 30.0, 0.99),
            (40.0, 30.0, 0.99),
            (40.0, 60.0, 0.99),
            (20.0, 15.0, 0.99),
        ] {
            let p = ErrorParams { a_finger, a_key, decay, ..d };
            show("joint", &p);
        }
        for (name, set, values) in axes {
            for &v in values {
                let mut p = d;
                set(&mut p, v);
                show(&format!("{name}={v}"), &p);
            }
        }
    }
}
