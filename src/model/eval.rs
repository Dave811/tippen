//! Eval harness (AD-11): replays a keystroke log and measures how well a model predicts
//! first-try errors per position, as log-loss in nats. Test-only; prints aggregate numbers only,
//! never characters or per-key values (INV-4).

use super::features::FeatureState;
use super::latency::LatencyModel;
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
    }
}
