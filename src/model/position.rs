//! Replay unit of the weakness model (AD-2): one target character with every press from the
//! first attempt until the correct one. The model learns one first-try outcome per position.

use super::Obs;

/// One target character: all rows from the first press until the correct press.
pub struct Position<'a> {
    /// len >= 1, the last row is the correct one
    pub rows: &'a [Obs],
    /// `rows.last().expected`
    pub key: char,
    /// `rows.len() > 1 || !rows.last().first_try`
    pub first_try_error: bool,
    /// latency of the correct row (None after a pause)
    pub latency_ms: Option<f32>,
}

/// Buffers rows until a correct row arrives. Wrong presses that never got their correct press
/// (app closed mid-position) are discarded when the next session starts; at the end of a
/// replay the caller simply stops pushing.
#[derive(Clone, Default)]
pub struct PositionSplitter {
    buf: Vec<Obs>,
    /// the buffer holds a finished position that was already handed out
    done: bool,
}

impl PositionSplitter {
    pub fn push(&mut self, o: &Obs) -> Option<Position<'_>> {
        if self.done || self.buf.first().is_some_and(|b| b.session_id != o.session_id) {
            self.buf.clear();
            self.done = false;
        }
        self.buf.push(o.clone());
        if !o.correct {
            return None;
        }
        self.done = true;
        let last = &self.buf[self.buf.len() - 1];
        Some(Position {
            key: last.expected,
            first_try_error: self.buf.len() > 1 || !last.first_try,
            latency_ms: last.latency_ms,
            rows: &self.buf,
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn row(session_id: i64, expected: char, correct: bool, first_try: bool, latency_ms: Option<f32>) -> Obs {
        Obs {
            session_id,
            t_ms: 0.0,
            expected,
            typed: Some(if correct { expected } else { '#' }),
            sc: 0,
            correct,
            first_try,
            latency_ms,
            prev: None,
            prev2: None,
            next: None,
        }
    }

    #[test]
    fn clean_hit_is_one_row_position() {
        let mut s = PositionSplitter::default();
        let p = s.push(&row(1, 'a', true, true, Some(180.0))).expect("position");
        assert_eq!(p.rows.len(), 1);
        assert_eq!(p.key, 'a');
        assert!(!p.first_try_error);
        assert_eq!(p.latency_ms, Some(180.0));
    }

    #[test]
    fn wrong_then_correct_is_one_error_position() {
        let mut s = PositionSplitter::default();
        assert!(s.push(&row(1, 'x', false, false, None)).is_none());
        let p = s.push(&row(1, 'x', true, false, Some(420.0))).expect("position");
        assert_eq!(p.rows.len(), 2);
        assert!(p.first_try_error);
        assert_eq!(p.key, 'x');
        // latency comes from the correct row, not the wrong press
        assert_eq!(p.latency_ms, Some(420.0));
        // the next push starts a fresh position
        let q = s.push(&row(1, 'y', true, true, None)).expect("position");
        assert_eq!(q.rows.len(), 1);
        assert!(!q.first_try_error);
        assert_eq!(q.latency_ms, None);
    }

    #[test]
    fn correct_row_flagged_not_first_try_is_an_error() {
        let mut s = PositionSplitter::default();
        let p = s.push(&row(1, 'x', true, false, None)).expect("position");
        assert_eq!(p.rows.len(), 1);
        assert!(p.first_try_error);
    }

    #[test]
    fn dangling_misses_are_discarded_on_session_change() {
        let mut s = PositionSplitter::default();
        assert!(s.push(&row(1, 'x', false, false, None)).is_none());
        assert!(s.push(&row(1, 'x', false, false, None)).is_none());
        let p = s.push(&row(2, 'a', true, true, Some(200.0))).expect("position");
        assert_eq!(p.rows.len(), 1);
        assert_eq!(p.rows[0].session_id, 2);
        assert!(!p.first_try_error);
    }
}
