//! Lookahead bookkeeping for the endless practice stream: which token sits where, which tokens
//! must come next (priority), and which sentence is still being continued. Text beyond the
//! visible window is provisional and regenerated on `retarget` - except the rest of a sentence
//! that has already started, so sentences are never torn apart.
//! Also the ledger for injected Claude sentences: a sentence only counts as used once its
//! first word has been typed.

use crate::session::Typing;
use std::collections::VecDeque;

/// One token offered to the stream.
#[derive(Clone, Debug, Default)]
pub struct Token {
    pub text: String,
    pub hint: &'static str,
    /// sentence id from the generator (None = loose word / priority token)
    pub sentence: Option<u64>,
    /// more tokens of this sentence are still queued in the generator
    pub more: bool,
}

/// A token pushed into the stream.
#[derive(Clone, Debug)]
struct Pushed {
    /// absolute start index
    start: usize,
    text: String,
    hint: &'static str,
    /// came from the priority queue (goes back there when cut)
    prio: bool,
    sentence: Option<u64>,
}

/// What `Stream::step` wants next.
#[derive(Debug)]
pub enum Step {
    /// enough text queued
    Done,
    /// push this priority token
    Priority(Token),
    /// ask the generator for a token
    Generate,
}

#[derive(Default)]
pub struct Stream {
    /// tokens that must come next: introduction of a new key, repetitions after mistakes
    priority: VecDeque<(String, &'static str)>,
    pushed: Vec<Pushed>,
    /// characters trimmed from the front of the stream so far (for absolute indices)
    abs_offset: usize,
    /// sentence whose rest is still queued in the generator (beats priority tokens)
    open: Option<u64>,
    guard: usize,
    /// repetitions of mistyped words waiting until enough words were typed: (text, hint, due)
    delayed: VecDeque<(String, &'static str, usize)>,
    /// words typed since start (clock for `delayed`)
    typed: usize,
}

/// A mistyped word comes back only after this many further typed words (A-5: an immediate
/// repetition failed 36 % of the time).
pub const REPEAT_AFTER: usize = 30;
/// At most this many delayed repetitions wait; the oldest gives way. Equal to `REPEAT_AFTER`:
/// at most one is scheduled per typed word, so a due-pending one is never dropped.
const REPEAT_CAP: usize = REPEAT_AFTER;

impl Stream {
    /// Prepend priority tokens (keeping their order) before the ones already waiting.
    pub fn push_priority_front(&mut self, toks: Vec<(String, &'static str)>) {
        for t in toks.into_iter().rev() {
            self.priority.push_front(t);
        }
    }

    pub fn priority_len(&self) -> usize {
        self.priority.len()
    }

    /// Repeat `text` once `REPEAT_AFTER` more words have been typed. A text that is already
    /// waiting (delayed or in the priority queue) is not queued twice.
    pub fn schedule_repeat(&mut self, text: String, hint: &'static str) {
        if text.is_empty() || self.delayed.iter().any(|d| d.0 == text) || self.priority.iter().any(|p| p.0 == text) {
            return;
        }
        if self.delayed.len() >= REPEAT_CAP {
            self.delayed.pop_front();
        }
        self.delayed.push_back((text, hint, self.typed + REPEAT_AFTER));
    }

    /// A word was typed: due repetitions move to the back of the priority queue.
    pub fn word_typed(&mut self) {
        self.typed += 1;
        while self.delayed.front().is_some_and(|d| d.2 <= self.typed) {
            let (text, hint, _) = self.delayed.pop_front().unwrap();
            if !self.priority.iter().any(|p| p.0 == text) {
                self.priority.push_back((text, hint));
            }
        }
    }

    #[cfg(test)]
    pub fn delayed_len(&self) -> usize {
        self.delayed.len()
    }

    /// Next thing to do while filling up to `target` upcoming characters. A started sentence
    /// is continued before any priority token, so a sentence's tokens are contiguous.
    pub fn step(&mut self, typing: &Typing, target: usize) -> Step {
        if typing.upcoming() >= target || self.guard >= 60 {
            self.guard = 0;
            return Step::Done;
        }
        self.guard += 1;
        if self.open.is_none() {
            if let Some((text, hint)) = self.priority.pop_front() {
                return Step::Priority(Token { text, hint, sentence: None, more: false });
            }
        }
        Step::Generate
    }

    /// Append a token (from `step`'s priority token or the generator) to the stream.
    pub fn push(&mut self, typing: &mut Typing, tok: Token, prio: bool) {
        if !prio {
            self.open = if tok.more { tok.sentence } else { None };
        }
        if tok.text.is_empty() {
            return;
        }
        self.pushed.push(Pushed {
            start: self.abs_offset + typing.text.len(),
            text: tok.text.clone(),
            hint: tok.hint,
            prio,
            sentence: if prio { None } else { tok.sentence },
        });
        typing.push_str(&tok.text);
        typing.push_str(" ");
    }

    /// Fill to `target` upcoming characters from `generate` (tests; the app drives `step`).
    #[cfg(test)]
    pub fn fill(&mut self, typing: &mut Typing, target: usize, mut generate: impl FnMut() -> Token) {
        loop {
            match self.step(typing, target) {
                Step::Done => break,
                Step::Priority(t) => self.push(typing, t, true),
                Step::Generate => {
                    let t = generate();
                    self.push(typing, t, false);
                }
            }
        }
    }

    /// Forget typed history older than `keep` characters; returns how many were removed.
    pub fn trim(&mut self, typing: &mut Typing, keep: usize) -> usize {
        let removed = typing.trim_history(keep);
        self.abs_offset += removed;
        let first = self.abs_offset;
        self.pushed.retain(|p| p.start + p.text.chars().count() + 1 > first);
        removed
    }

    /// Cut everything not visible yet (`view_ahead` characters after the cursor), except the
    /// rest of the sentence the last (partly) visible token belongs to. Cut priority tokens go
    /// back to the priority queue in order. Returns the sentence the generator must keep queued.
    pub fn retarget(&mut self, typing: &mut Typing, view_ahead: usize) -> Option<u64> {
        let default_end = self.abs_offset + typing.word_boundary(view_ahead);
        let started = self.pushed.iter().rev().find(|p| p.start < default_end).and_then(|p| p.sentence);
        let cut = match started {
            // tokens of one sentence are contiguous: cut at the first token after it
            Some(s) => self
                .pushed
                .iter()
                .find(|p| p.start >= default_end && p.sentence != Some(s))
                .map(|p| p.start)
                .unwrap_or(self.abs_offset + typing.text.len()),
            None => default_end,
        };
        typing.truncate_to(cut - self.abs_offset);
        let end = self.abs_offset + typing.text.len();
        let mut back: Vec<(String, &'static str)> = Vec::new();
        self.pushed.retain(|p| {
            if p.start >= end {
                if p.prio {
                    back.push((p.text.clone(), p.hint));
                }
                false
            } else {
                true
            }
        });
        self.push_priority_front(back);
        if self.open != started {
            self.open = None;
        }
        started
    }

    /// Drop everything not typed yet (manual stage change).
    pub fn clear_upcoming(&mut self, typing: &mut Typing) {
        typing.clear_upcoming();
        let end = self.abs_offset + typing.text.len();
        self.pushed.retain(|p| p.start < end);
        self.priority.clear();
        self.delayed.clear();
        self.open = None;
    }

    /// Absolute position of the cursor.
    pub fn cursor(&self, typing: &Typing) -> usize {
        self.abs_offset + typing.pos
    }

    /// Hint of the token at the cursor.
    pub fn hint_at(&self, typing: &Typing) -> Option<&'static str> {
        let cur = self.cursor(typing);
        self.pushed.iter().rev().find(|p| p.start <= cur).map(|p| p.hint)
    }

    /// Sentence of the word just completed (the last token starting before the cursor).
    pub fn sentence_before_cursor(&self, typing: &Typing) -> Option<u64> {
        let cur = self.cursor(typing);
        self.pushed.iter().rev().find(|p| p.start < cur).and_then(|p| p.sentence)
    }

    pub fn contains_sentence(&self, id: u64) -> bool {
        self.pushed.iter().any(|p| p.sentence == Some(id))
    }
}

/// Words to type between two Claude sentences.
pub const CLAUDE_EVERY: usize = 12;

/// Claude sentences in the stream that nobody has typed yet.
#[derive(Default)]
pub struct ClaudeLedger {
    /// (sentence id, DB id, original text)
    pending: Vec<(u64, i64, String)>,
    /// words typed since the last Claude sentence was started
    words_typed: usize,
}

impl ClaudeLedger {
    /// At most one unread Claude sentence in the stream, and one per `CLAUDE_EVERY` typed words.
    pub fn may_inject(&self) -> bool {
        self.pending.is_empty() && self.words_typed >= CLAUDE_EVERY
    }

    pub fn injected(&mut self, sentence: u64, db_id: i64, text: String) {
        self.pending.push((sentence, db_id, text));
    }

    /// A word was completed. Returns the DB id to delete if it started a Claude sentence.
    pub fn word_typed(&mut self, sentence: Option<u64>) -> Option<i64> {
        if let Some(i) = sentence.and_then(|s| self.pending.iter().position(|p| p.0 == s)) {
            let (_, db_id, _) = self.pending.remove(i);
            self.words_typed = 0;
            return Some(db_id);
        }
        self.words_typed += 1;
        None
    }

    /// Pending sentences that are no longer in the stream (cut unread): (DB id, text), to go
    /// back to the front of the pool in their original order.
    pub fn release(&mut self, present: impl Fn(u64) -> bool) -> Vec<(i64, String)> {
        let mut out = Vec::new();
        self.pending.retain(|(s, id, t)| {
            if present(*s) {
                true
            } else {
                out.push((*id, t.clone()));
                false
            }
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Stand-in for `TextGen` with the same queue contract: one fill at a time (a sentence or
    /// loose words), `drop(keep)` clears the queue unless it holds sentence `keep`.
    struct FakeGen {
        queue: VecDeque<String>,
        sentence: Option<u64>,
        plan: VecDeque<(Option<u64>, Vec<String>)>,
        n: usize,
    }

    impl FakeGen {
        fn new(plan: Vec<(Option<u64>, &str)>) -> Self {
            let plan = plan.into_iter().map(|(s, t)| (s, t.split_whitespace().map(String::from).collect())).collect();
            FakeGen { queue: VecDeque::new(), sentence: None, plan, n: 0 }
        }
        fn next(&mut self) -> Token {
            if self.queue.is_empty() {
                match self.plan.pop_front() {
                    Some((s, toks)) => {
                        self.sentence = s;
                        self.queue.extend(toks);
                    }
                    None => {
                        self.n += 1;
                        self.sentence = None;
                        self.queue.push_back(format!("w{}", self.n));
                    }
                }
            }
            let text = self.queue.pop_front().unwrap();
            Token { text, hint: "", sentence: self.sentence, more: self.sentence.is_some() && !self.queue.is_empty() }
        }
        fn drop(&mut self, keep: Option<u64>) {
            if keep.is_none() || self.sentence != keep {
                self.queue.clear();
                self.sentence = None;
            }
        }
    }

    fn text(t: &Typing) -> String {
        t.text.iter().collect()
    }

    const S1: &str = "s0xx s1xx s2xx s3xx s4xx s5xx s6xx s7xx";

    /// BUG-01a + BUG-01b: a sentence of 8 words, 2 visible, retarget after the first word with a
    /// repetition queued - the sentence stays complete and in order, the repetition follows it.
    #[test]
    fn started_sentence_survives_retarget() {
        let mut ty = Typing::new(1);
        let mut st = Stream::default();
        let mut g = FakeGen::new(vec![(Some(1), S1)]);
        st.fill(&mut ty, 30, || g.next());
        assert_eq!(text(&ty), "s0xx s1xx s2xx s3xx s4xx s5xx ");
        // view of 7 chars: "s0xx s1" visible -> 2 words
        assert_eq!(ty.word_boundary(7), 10);
        ty.pos = 5; // first word typed
        let keep = st.retarget(&mut ty, 7);
        assert_eq!(keep, Some(1));
        g.drop(keep);
        st.push_priority_front(vec![("rep".into(), "Wiederholung")]);
        st.fill(&mut ty, 45, || g.next());
        assert!(text(&ty).starts_with(&format!("{S1} rep w")), "{}", text(&ty));
    }

    /// BUG-01a: material after a completely pushed sentence may change, the sentence may not.
    #[test]
    fn material_after_started_sentence_is_regenerated() {
        let mut ty = Typing::new(1);
        let mut st = Stream::default();
        let mut g = FakeGen::new(vec![(Some(1), "aaa bbb ccc"), (None, "x1 x2 x3 x4")]);
        st.fill(&mut ty, 24, || g.next());
        assert_eq!(text(&ty), "aaa bbb ccc x1 x2 x3 x4 ");
        let keep = st.retarget(&mut ty, 6); // "aaa bb" visible
        assert_eq!(keep, Some(1));
        assert_eq!(text(&ty), "aaa bbb ccc ");
        g.drop(keep);
        st.fill(&mut ty, 15, || g.next());
        assert_eq!(text(&ty), "aaa bbb ccc w1 ");
    }

    /// BUG-01c: a sentence that starts beyond the view edge is dropped and regenerated.
    #[test]
    fn sentence_not_yet_visible_is_dropped() {
        let mut ty = Typing::new(1);
        let mut st = Stream::default();
        let mut g = FakeGen::new(vec![(None, "aa bb"), (Some(2), "s0 s1 s2 s3 s4 s5")]);
        st.fill(&mut ty, 15, || g.next());
        assert_eq!(text(&ty), "aa bb s0 s1 s2 ");
        let keep = st.retarget(&mut ty, 4);
        assert_eq!(keep, None);
        assert_eq!(text(&ty), "aa bb ");
        assert!(!st.contains_sentence(2));
        g.drop(keep);
        st.fill(&mut ty, 9, || g.next());
        assert_eq!(text(&ty), "aa bb w1 ");
    }

    /// Priority tokens that are cut return to the priority queue in order.
    #[test]
    fn cut_priority_tokens_return_in_order() {
        let mut ty = Typing::new(1);
        let mut st = Stream::default();
        let mut g = FakeGen::new(vec![]);
        st.push_priority_front(vec![("p1".into(), "x"), ("p2".into(), "x"), ("p3".into(), "x")]);
        st.fill(&mut ty, 9, || g.next());
        assert_eq!(text(&ty), "p1 p2 p3 ");
        assert_eq!(st.retarget(&mut ty, 2), None);
        assert_eq!(text(&ty), "p1 ");
        assert_eq!(st.priority_len(), 2);
        st.fill(&mut ty, 9, || g.next());
        assert_eq!(text(&ty), "p1 p2 p3 ");
    }

    /// BUG-02a: an injected Claude sentence cut unread goes back to the pool, DB row kept,
    /// cadence counter unaffected.
    #[test]
    fn claude_sentence_cut_unread_is_released() {
        let mut ty = Typing::new(1);
        let mut st = Stream::default();
        let mut led = ClaudeLedger::default();
        assert!(!led.may_inject());
        for _ in 0..CLAUDE_EVERY {
            led.word_typed(None);
        }
        assert!(led.may_inject());
        let mut g = FakeGen::new(vec![(None, "aa bb"), (Some(7), "cc dd ee")]);
        led.injected(7, 42, "Cc dd ee.".into());
        st.fill(&mut ty, 12, || g.next());
        assert!(st.contains_sentence(7));
        assert!(led.release(|s| st.contains_sentence(s)).is_empty());
        assert!(!led.may_inject(), "only one unread Claude sentence");
        let keep = st.retarget(&mut ty, 4);
        g.drop(keep);
        assert_eq!(led.release(|s| st.contains_sentence(s)), vec![(42, "Cc dd ee.".to_string())]);
        assert!(led.may_inject(), "cut sentence does not reset the cadence");
    }

    /// BUG-02b + BUG-02c: typing the first word consumes the sentence once and resets the
    /// cadence; the next one only after 12 typed words.
    #[test]
    fn claude_sentence_consumed_on_first_word() {
        let mut ty = Typing::new(1);
        let mut st = Stream::default();
        let mut led = ClaudeLedger::default();
        let mut g = FakeGen::new(vec![(Some(7), "cc dd ee")]);
        led.injected(7, 42, "cc dd ee".into());
        st.fill(&mut ty, 9, || g.next());
        ty.pos = 3; // "cc " typed
        assert_eq!(led.word_typed(st.sentence_before_cursor(&ty)), Some(42));
        ty.pos = 6;
        assert_eq!(led.word_typed(st.sentence_before_cursor(&ty)), None, "deleted only once");
        // many retargets without typing do not advance the cadence
        for _ in 0..20 {
            let keep = st.retarget(&mut ty, 2);
            g.drop(keep);
            st.fill(&mut ty, 20, || g.next());
        }
        assert!(!led.may_inject());
        for _ in 0..(CLAUDE_EVERY - 1) {
            assert!(!led.may_inject());
            led.word_typed(None);
        }
        assert!(led.may_inject());
    }

    /// A-5: a scheduled repetition enters the stream only after `REPEAT_AFTER` typed words,
    /// then exactly once; duplicates are not queued; `clear_upcoming` drops waiting ones.
    #[test]
    fn delayed_repetition_after_thirty_words() {
        let mut ty = Typing::new(1);
        let mut st = Stream::default();
        let mut g = FakeGen::new(vec![]);
        st.schedule_repeat("rep".into(), "Wiederholung");
        st.schedule_repeat("rep".into(), "Wiederholung");
        assert_eq!(st.delayed_len(), 1, "never twice queued");
        st.fill(&mut ty, 12, || g.next());
        for i in 0..REPEAT_AFTER {
            assert!(!text(&ty).contains("rep"), "after {i} words: {}", text(&ty));
            assert_eq!(st.priority_len(), 0);
            st.word_typed();
            let keep = st.retarget(&mut ty, 2);
            g.drop(keep);
            st.fill(&mut ty, 12, || g.next());
        }
        assert_eq!(text(&ty).matches("rep").count(), 1, "{}", text(&ty));
        assert_eq!(st.delayed_len(), 0);
        // released while still in the priority queue: scheduling again does not duplicate
        st.schedule_repeat("x".into(), "W");
        st.push_priority_front(vec![("x".into(), "W")]);
        st.schedule_repeat("x".into(), "W");
        assert_eq!(st.delayed_len(), 1);
        for _ in 0..REPEAT_AFTER {
            st.word_typed();
        }
        assert_eq!(st.priority_len(), 1, "x is already waiting in the priority queue");
        // cap and clear
        for i in 0..REPEAT_CAP + 10 {
            st.schedule_repeat(format!("w{i}"), "W");
        }
        assert_eq!(st.delayed_len(), REPEAT_CAP);
        st.clear_upcoming(&mut ty);
        assert_eq!((st.delayed_len(), st.priority_len()), (0, 0));
    }

    #[test]
    fn hint_at_cursor() {
        let mut ty = Typing::new(1);
        let mut st = Stream::default();
        st.push_priority_front(vec![("aa".into(), "eins"), ("bb".into(), "zwei")]);
        let mut g = FakeGen::new(vec![]);
        st.fill(&mut ty, 6, || g.next());
        assert_eq!(st.hint_at(&ty), Some("eins"));
        ty.pos = 3;
        assert_eq!(st.hint_at(&ty), Some("zwei"));
    }
}
