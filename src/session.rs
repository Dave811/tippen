//! Typing state machine: turns timestamped key events into scored characters.
//! The text is an endless stream (sliding view): new words are appended just in time, typed
//! history is trimmed. Stop-on-error: the cursor only advances on the correct key.

use crate::input::KeyEvent;
use crate::keymap::{Kind, Out, keymap};
use crate::model::{Obs, PAUSE_MS};
use std::collections::HashSet;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    Pending,
    Ok,
    /// typed correctly after at least one mistake
    Corrected,
}

/// A finished word (completed by a correct Space).
#[derive(Clone, Debug, Default)]
pub struct WordDone {
    pub word: String,
    /// (previous char, expected char) for every character that was mistyped at least once
    pub errors: Vec<(Option<char>, char)>,
}

#[derive(Default)]
pub struct Feed {
    pub obs: Option<Obs>,
    /// key to flash, correct?
    pub flash: Option<(u16, bool)>,
    pub word_done: Option<WordDone>,
    /// a wrong key was pressed (the upcoming text may be re-targeted)
    pub mistake: bool,
    /// a wrong key that is just the user typing on after an unnoticed mistake (it matches the
    /// following text) - flashed, but not counted in any statistic
    #[allow(dead_code)]
    pub follow_through: bool,
    /// keystroke was ignored for scoring (modifier, Ctrl shortcut, ...)
    #[allow(dead_code)]
    pub ignored: bool,
}

pub struct Typing {
    pub text: Vec<char>,
    pub marks: Vec<Mark>,
    pub pos: usize,
    /// the current character was mistyped at least once
    pub wrong_here: bool,
    /// last wrong char at the cursor (for display)
    pub last_wrong: Option<char>,
    word_start: usize,
    word_errors: Vec<(Option<char>, char)>,
    /// after a mistake at the cursor: offsets into the following text that the next keystroke
    /// would match if the user simply typed on (1 = after a wrong letter, 2 = after a skipped one)
    follow: Vec<usize>,
    /// keystrokes typed on after the mistake (not counted)
    pub follow_count: usize,
    held: HashSet<u16>,
    dead: Option<char>,
    last_ok: Option<Instant>,
    hist: [Option<char>; 2],
    pub session_id: i64,
    pub session_start: Instant,
    pub chars: i64,
    pub errors: i64,
    pub active_ms: f64,
    pub last_activity: Option<Instant>,
    /// last counted keystrokes (true = correct char, false = mistake) for the current accuracy
    recent: std::collections::VecDeque<bool>,
}

const RECENT_WINDOW: usize = 200;

impl Typing {
    pub fn new(session_id: i64) -> Typing {
        Typing {
            text: Vec::new(),
            marks: Vec::new(),
            pos: 0,
            wrong_here: false,
            last_wrong: None,
            word_start: 0,
            word_errors: Vec::new(),
            follow: Vec::new(),
            follow_count: 0,
            held: HashSet::new(),
            dead: None,
            last_ok: None,
            hist: [None, None],
            session_id,
            session_start: Instant::now(),
            chars: 0,
            errors: 0,
            active_ms: 0.0,
            last_activity: None,
            recent: std::collections::VecDeque::new(),
        }
    }

    pub fn new_session(&mut self, id: i64) {
        self.session_id = id;
        self.session_start = Instant::now();
        self.chars = 0;
        self.errors = 0;
        self.active_ms = 0.0;
        self.last_ok = None;
    }

    /// Attach the database session created for `first`, the session's first scored keystroke
    /// (pressed at `t`). Unlike `new_session` nothing is reset: `first` is already counted and
    /// is the reference for the next keystroke's latency. The session starts at `t`.
    pub fn open_session(&mut self, id: i64, t: Instant, first: &mut Obs) {
        self.session_id = id;
        self.session_start = t;
        first.session_id = id;
        first.t_ms = 0.0;
    }

    pub fn expected(&self) -> Option<char> {
        self.text.get(self.pos).copied()
    }

    pub fn push_str(&mut self, s: &str) {
        for c in s.chars() {
            self.text.push(c);
            self.marks.push(Mark::Pending);
        }
    }

    /// Characters still to type.
    pub fn upcoming(&self) -> usize {
        self.text.len() - self.pos
    }

    /// Index (into `text`) of the first word that starts `keep` or more characters after the
    /// cursor (words that are already partly visible end before it); `text.len()` if none.
    pub fn word_boundary(&self, keep: usize) -> usize {
        let mut j = self.pos + keep;
        while j < self.text.len() && !(j == 0 || self.text[j - 1] == ' ') {
            j += 1;
        }
        j.min(self.text.len())
    }

    /// Cut the text (and marks) at index `len`; never cuts at or before the cursor.
    pub fn truncate_to(&mut self, len: usize) {
        let len = len.max(self.pos + 1);
        if len < self.text.len() {
            self.text.truncate(len);
            self.marks.truncate(len);
        }
    }

    /// Forget typed history older than `keep` characters; returns how many were removed.
    pub fn trim_history(&mut self, keep: usize) -> usize {
        let cut = self.pos.saturating_sub(keep).min(self.word_start);
        if cut == 0 {
            return 0;
        }
        self.text.drain(..cut);
        self.marks.drain(..cut);
        self.pos -= cut;
        self.word_start -= cut;
        cut
    }

    /// Replace everything not yet typed (e.g. after a stage change). Keeps the character at the
    /// cursor if it was already mistyped.
    pub fn clear_upcoming(&mut self) {
        let keep = if self.wrong_here { self.pos + 1 } else { self.pos };
        self.text.truncate(keep.min(self.text.len()));
        self.marks.truncate(keep.min(self.marks.len()));
    }

    pub fn wpm(&self) -> f64 {
        if self.active_ms < 2000.0 { 0.0 } else { self.chars as f64 / 5.0 / (self.active_ms / 60000.0) }
    }

    /// Accuracy over the last 200 counted keystrokes - reacts immediately to improvement,
    /// unlike the session average.
    pub fn accuracy_recent(&self) -> f64 {
        if self.recent.is_empty() {
            return 1.0;
        }
        self.recent.iter().filter(|x| **x).count() as f64 / self.recent.len() as f64
    }

    fn remember(&mut self, ok: bool) {
        self.recent.push_back(ok);
        if self.recent.len() > RECENT_WINDOW {
            self.recent.pop_front();
        }
    }

    pub fn accuracy(&self) -> f64 {
        let t = self.chars + self.errors;
        if t == 0 { 1.0 } else { self.chars as f64 / t as f64 }
    }

    pub fn reset_modifiers(&mut self) {
        self.held.clear();
        self.dead = None;
        self.last_ok = None;
    }

    pub fn shift(&self) -> bool {
        self.held.contains(&0x2A) || self.held.contains(&0x36)
    }
    pub fn altgr(&self) -> bool {
        self.held.contains(&0xE038)
    }
    fn ctrl_or_alt(&self) -> bool {
        // AltGr arrives as fake LCtrl + RAlt: Ctrl only counts when AltGr is not held.
        ((self.held.contains(&0x1D) || self.held.contains(&0xE01D)) && !self.altgr()) || self.held.contains(&0x38)
    }

    pub fn feed(&mut self, ev: &KeyEvent) -> Feed {
        let km = keymap();
        if !ev.down {
            self.held.remove(&ev.sc);
            return Feed { ignored: true, ..Default::default() };
        }
        self.held.insert(ev.sc);
        if ev.repeat {
            return Feed { ignored: true, ..Default::default() };
        }
        let Some(key) = km.key(ev.sc) else { return Feed { ignored: true, ..Default::default() } };
        if key.kind != Kind::Char || self.ctrl_or_alt() {
            return Feed { ignored: true, ..Default::default() };
        }
        let Some(expected) = self.expected() else { return Feed { ignored: true, ..Default::default() } };
        self.last_activity = Some(ev.t);

        let out = km.output(ev.sc, self.shift(), self.altgr());
        let typed: Option<char> = match (self.dead.take(), out) {
            (Some(d), _) => Some(d), // Space completes the accent; anything else counts as the accent too
            (None, Out::Ch(c)) => Some(c),
            (None, Out::Dead(d)) => {
                // Start of a dead-key sequence that the expected character needs?
                let first = km.strokes(expected).filter(|s| s.len() > 1).map(|s| s[0]);
                if first.is_some_and(|s| s.sc == ev.sc && s.shift == self.shift()) {
                    self.dead = Some(d);
                    return Feed { flash: Some((ev.sc, true)), ..Default::default() };
                }
                Some(d)
            }
            (None, Out::None) => None,
        };
        let Some(typed) = typed else { return Feed { ignored: true, ..Default::default() } };

        let t_ms = ev.t.saturating_duration_since(self.session_start).as_secs_f64() * 1000.0;
        let next = self.text.get(self.pos + 1).copied();
        let mut obs = Obs {
            session_id: self.session_id,
            t_ms,
            expected,
            typed: Some(typed),
            sc: ev.sc,
            correct: typed == expected,
            first_try: false,
            latency_ms: None,
            prev: self.hist[1],
            prev2: self.hist[0],
            next,
        };
        if typed != expected {
            if self.wrong_here {
                // Typed on without noticing the mistake? Then this key matches the text after
                // the error position: flash it, but keep it out of the statistics.
                let matching: Vec<usize> =
                    self.follow.iter().copied().filter(|&o| self.text.get(self.pos + o) == Some(&typed)).collect();
                if !matching.is_empty() {
                    self.follow = matching.into_iter().map(|o| o + 1).collect();
                    self.follow_count += 1;
                    return Feed { flash: Some((ev.sc, false)), follow_through: true, ..Default::default() };
                }
            } else {
                self.word_errors.push((self.hist[1], expected));
            }
            // A genuine mistake: counted. Expect the user may type on from here.
            self.follow = vec![1];
            if self.text.get(self.pos + 1) == Some(&typed) {
                self.follow.push(2); // the letter was skipped
            }
            self.wrong_here = true;
            self.last_wrong = Some(typed);
            self.errors += 1;
            self.remember(false);
            return Feed { obs: Some(obs), flash: Some((ev.sc, false)), mistake: true, ..Default::default() };
        }
        obs.first_try = !self.wrong_here;
        if let Some(prev) = self.last_ok {
            let dt = ev.t.saturating_duration_since(prev).as_secs_f64() * 1000.0;
            if dt < PAUSE_MS as f64 {
                obs.latency_ms = Some(dt as f32);
                self.active_ms += dt;
            }
        }
        self.last_ok = Some(ev.t);
        self.marks[self.pos] = if self.wrong_here { Mark::Corrected } else { Mark::Ok };
        self.hist = [self.hist[1], Some(expected)];
        self.chars += 1;
        self.remember(true);
        self.pos += 1;
        self.wrong_here = false;
        self.last_wrong = None;
        self.follow.clear();
        self.follow_count = 0;
        let word_done = (expected == ' ').then(|| {
            let word: String = self.text[self.word_start..self.pos - 1].iter().collect();
            self.word_start = self.pos;
            WordDone { word, errors: std::mem::take(&mut self.word_errors) }
        });
        Feed { obs: Some(obs), flash: Some((ev.sc, true)), word_done, ..Default::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn ev(sc: u16, down: bool, t: Instant) -> KeyEvent {
        KeyEvent { sc, down, repeat: false, t }
    }

    fn press(ty: &mut Typing, sc: u16, t: Instant) -> Feed {
        let f = ty.feed(&ev(sc, true, t));
        ty.feed(&ev(sc, false, t));
        f
    }

    #[test]
    fn stop_on_error_latency_and_words() {
        let mut ty = Typing::new(1);
        ty.push_str("as df ");
        let t0 = Instant::now();
        assert!(press(&mut ty, 0x1E, t0).obs.unwrap().correct); // a
        let f = press(&mut ty, 0x20, t0 + Duration::from_millis(200)); // d instead of s
        assert!(!f.obs.unwrap().correct && f.mistake);
        assert_eq!(ty.pos, 1);
        let o = press(&mut ty, 0x1F, t0 + Duration::from_millis(500)).obs.unwrap(); // s
        assert!(o.correct && !o.first_try);
        assert_eq!(o.latency_ms.map(|x| x.round()), Some(500.0));
        assert_eq!(ty.marks[1], Mark::Corrected);
        let f = press(&mut ty, 0x39, t0 + Duration::from_millis(700));
        let w = f.word_done.unwrap();
        assert_eq!(w.word, "as");
        assert_eq!(w.errors, vec![(Some('a'), 's')]);
        assert_eq!(ty.upcoming(), 3);
        // history trimming keeps the cursor consistent
        let removed = ty.trim_history(0);
        assert_eq!(removed, 3);
        assert_eq!(ty.expected(), Some('d'));
    }

    #[test]
    fn typing_on_after_a_mistake_is_not_counted() {
        let t = Instant::now();
        // "haus": wrong letter -> h x u s, then correction a
        let mut ty = Typing::new(1);
        ty.push_str("haus ");
        press(&mut ty, 0x23, t); // h
        let f = press(&mut ty, 0x2D, t); // x instead of a -> counted
        assert!(f.obs.is_some() && f.mistake);
        let f = press(&mut ty, 0x16, t); // u (would have been next) -> not counted
        assert!(f.obs.is_none() && f.follow_through && f.flash == Some((0x16, false)));
        let f = press(&mut ty, 0x1F, t); // s -> not counted
        assert!(f.obs.is_none() && f.follow_through);
        assert_eq!((ty.errors, ty.follow_count, ty.pos), (1, 2, 1)); // cursor stays at the error
        assert!(press(&mut ty, 0x1E, t).obs.unwrap().correct); // a: continue from the error
        assert_eq!(ty.follow_count, 0);

        // skipped letter: "haus" typed as h u s -> only the first counts
        let mut ty = Typing::new(1);
        ty.push_str("haus ");
        press(&mut ty, 0x23, t);
        assert!(press(&mut ty, 0x16, t).obs.is_some()); // u instead of a
        assert!(press(&mut ty, 0x1F, t).follow_through); // s
        assert_eq!(ty.errors, 1);

        // an unrelated second wrong key is a real error
        let mut ty = Typing::new(1);
        ty.push_str("haus ");
        press(&mut ty, 0x23, t);
        press(&mut ty, 0x2D, t); // x
        let f = press(&mut ty, 0x2C, t); // y - not the following text
        assert!(f.obs.is_some() && !f.follow_through);
        assert_eq!(ty.errors, 2);
    }

    #[test]
    fn truncate_upcoming_cuts_at_word_boundary() {
        let mut ty = Typing::new(1);
        ty.push_str("ab cdef gh ij ");
        let j = ty.word_boundary(5); // "cdef" starts at 3 (< 5) and stays, "gh" starts at 8 -> cut
        assert_eq!(j, 8);
        ty.truncate_to(j);
        assert_eq!(ty.text.iter().collect::<String>(), "ab cdef ");
        let j = ty.word_boundary(3); // word starting exactly at the limit is cut
        ty.truncate_to(j);
        assert_eq!(ty.text.iter().collect::<String>(), "ab ");
        assert_eq!(ty.word_boundary(10), 3); // past the end: text length
    }

    #[test]
    fn shift_altgr_dead_keys() {
        let mut ty = Typing::new(1);
        ty.push_str("A@^ ");
        let t = Instant::now();
        ty.feed(&ev(0x2A, true, t));
        assert!(press(&mut ty, 0x1E, t).obs.unwrap().correct);
        ty.feed(&ev(0x2A, false, t));
        // AltGr: fake LCtrl then RAlt
        ty.feed(&ev(0x1D, true, t));
        ty.feed(&ev(0xE038, true, t));
        assert!(press(&mut ty, 0x10, t).obs.unwrap().correct);
        ty.feed(&ev(0xE038, false, t));
        ty.feed(&ev(0x1D, false, t));
        // Ctrl alone + key is ignored
        ty.feed(&ev(0x1D, true, t));
        assert!(press(&mut ty, 0x1E, t).ignored);
        ty.feed(&ev(0x1D, false, t));
        // ^ then space
        assert!(press(&mut ty, 0x29, t).obs.is_none());
        assert!(press(&mut ty, 0x39, t).obs.unwrap().correct);
        assert_eq!(ty.pos, 3);
    }

    /// What `App::handle_event` does: the DB session is opened only after `feed` has scored the
    /// first keystroke of a session.
    fn press_in_session(ty: &mut Typing, open: &mut bool, id: i64, sc: u16, t: Instant) -> Option<Obs> {
        let mut o = press(ty, sc, t).obs?;
        if !*open {
            ty.open_session(id, t, &mut o);
            *open = true;
        }
        Some(o)
    }

    #[test]
    fn first_keystroke_of_a_session_is_counted_and_timed() {
        let t0 = Instant::now();
        let mut ty = Typing::new(0);
        ty.push_str("asdf ");
        // Two sessions: the second one starts after `end_session`'s reset, like in the app.
        for id in [7, 8] {
            let mut open = false;
            let base = t0 + Duration::from_secs(1000 * (id as u64 - 6));
            let first = press_in_session(&mut ty, &mut open, id, 0x1E, base).unwrap(); // a
            assert_eq!((first.session_id, first.t_ms, first.latency_ms), (id, 0.0, None));
            let second = press_in_session(&mut ty, &mut open, id, 0x1F, base + Duration::from_millis(150)).unwrap(); // s
            assert_eq!(second.session_id, id);
            assert_eq!(second.latency_ms.map(|x| x.round()), Some(150.0));
            assert_eq!(second.t_ms.round(), 150.0);
            press_in_session(&mut ty, &mut open, id, 0x20, base + Duration::from_millis(300)); // d
            assert_eq!(ty.chars, 3, "session chars must equal correct keystrokes");
            assert_eq!(ty.active_ms.round(), 300.0);
            ty.new_session(0); // end_session
            ty.clear_upcoming();
            ty.push_str("asdf ");
        }
    }

    #[test]
    fn first_keystroke_of_a_session_may_be_a_mistake() {
        let t0 = Instant::now();
        let mut ty = Typing::new(0);
        ty.push_str("as ");
        let mut open = false;
        let first = press_in_session(&mut ty, &mut open, 3, 0x20, t0).unwrap(); // d instead of a
        assert!(!first.correct && first.session_id == 3);
        assert_eq!(ty.errors, 1, "a first-keystroke mistake must stay counted");
        press_in_session(&mut ty, &mut open, 3, 0x1E, t0 + Duration::from_millis(100)); // a
        let o = press_in_session(&mut ty, &mut open, 3, 0x1F, t0 + Duration::from_millis(250)).unwrap(); // s
        assert_eq!(o.latency_ms.map(|x| x.round()), Some(150.0));
        assert_eq!((ty.chars, ty.errors), (2, 1));
    }

    #[test]
    fn second_keystroke_after_a_pause_has_no_latency() {
        let t0 = Instant::now();
        let mut ty = Typing::new(0);
        ty.push_str("as ");
        let mut open = false;
        press_in_session(&mut ty, &mut open, 4, 0x1E, t0);
        let late = t0 + Duration::from_millis(PAUSE_MS as u64 + 100);
        let o = press_in_session(&mut ty, &mut open, 4, 0x1F, late).unwrap();
        assert_eq!(o.latency_ms, None);
        assert_eq!(ty.chars, 2);
    }

    #[test]
    fn repeats_ignored() {
        let mut ty = Typing::new(1);
        ty.push_str("aa");
        let t = Instant::now();
        ty.feed(&ev(0x1E, true, t));
        let f = ty.feed(&KeyEvent { sc: 0x1E, down: true, repeat: true, t });
        assert!(f.ignored);
        assert_eq!(ty.pos, 1);
    }
}
