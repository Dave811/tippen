//! Practice-text generator: cascade sentences -> real words -> pronounceable letter sequences,
//! restricted to the unlocked character set and biased (with a cap) towards current weaknesses.

use crate::corpus;
use std::collections::{HashMap, HashSet, VecDeque};

/// Small deterministic RNG (xorshift64*), so no external crate is needed and tests can seed it.
#[derive(Clone)]
pub struct Rng(u64);
impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.max(1))
    }
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545F4914F6CDD1D)
    }
    pub fn f(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn range(&mut self, n: usize) -> usize {
        (self.next_u64() % n.max(1) as u64) as usize
    }
    pub fn pick_weighted(&mut self, w: &[f64]) -> usize {
        let sum: f64 = w.iter().sum();
        if sum <= 0.0 {
            return self.range(w.len());
        }
        let mut r = self.f() * sum;
        for (i, x) in w.iter().enumerate() {
            r -= x;
            if r <= 0.0 {
                return i;
            }
        }
        w.len() - 1
    }
}

/// One context target: `(prev, key, next, weight)`; `None` = any neighbour, `' '` = word edge.
pub type Context = (Option<char>, char, Option<char>, f64);

/// Contexts the learner fails in (from `Model::top_contexts`), weights on [0, 4].
#[derive(Clone, Debug, Default)]
pub struct Targets {
    /// the targets in model order (sorted by weight)
    pub context: Vec<Context>,
    /// lookup by key: (prev, next, weight); only read by key, never iterated as a whole
    by_key: HashMap<char, Vec<(Option<char>, Option<char>, f64)>>,
}

impl Targets {
    pub fn new(context: Vec<Context>) -> Self {
        let mut by_key: HashMap<char, Vec<(Option<char>, Option<char>, f64)>> = HashMap::new();
        for &(p, c, n, w) in &context {
            by_key.entry(c).or_default().push((p, n, w));
        }
        Targets { context, by_key }
    }

    /// Weight of key `c` between `prev` and `next`: the best matching target. A `Some`
    /// neighbour of a target must equal the actual one; a triple matching only one side
    /// counts half.
    pub fn at(&self, prev: Option<char>, c: char, next: Option<char>) -> f64 {
        let Some(es) = self.by_key.get(&c) else { return 0.0 };
        es.iter()
            .map(|&(p, n, w)| {
                let pm = p.map(|p| Some(p) == prev);
                let nm = n.map(|n| Some(n) == next);
                match (pm, nm) {
                    (Some(true), Some(true)) => w,
                    (Some(true), Some(false)) | (Some(false), Some(true)) => w * 0.5,
                    (Some(a), None) | (None, Some(a)) => if a { w } else { 0.0 },
                    (None, None) => w,
                    _ => 0.0,
                }
            })
            .fold(0.0, f64::max)
    }

    /// Targets at a word edge (key `' '`).
    fn edges(&self) -> Vec<Context> {
        self.context.iter().copied().filter(|t| t.1 == ' ').collect()
    }
}

/// What the generator needs to know about the learner.
pub struct GenCtx<'a> {
    pub allowed: &'a HashSet<char>,
    pub shift: bool,
    pub key_w: &'a HashMap<char, f64>,
    /// pair weights, only for pseudo words (contexts in `targets` score real text)
    pub bigram_w: &'a HashMap<(char, char), f64>,
    pub confusions: &'a [(char, char)],
    pub focus: Option<char>,
    pub targets: &'a Targets,
}

impl GenCtx<'_> {
    fn kw(&self, c: char) -> f64 {
        let base = self.key_w.get(&c).copied().unwrap_or(0.0);
        base + if Some(c) == self.focus { 1.5 } else { 0.0 }
    }
    /// How much a word/sentence trains current weaknesses: the strongest weak letter or
    /// context it contains plus the density of weak material (so long words are not favoured
    /// just for being long). Contexts see the token with its surrounding spaces, so word edges
    /// count.
    fn score(&self, s: &str) -> f64 {
        let cs: Vec<char> = s.chars().filter(|c| *c != ' ').collect();
        if cs.is_empty() {
            return 0.0;
        }
        let ws: Vec<f64> = cs.iter().map(|c| self.kw(*c)).collect();
        let padded: Vec<char> = std::iter::once(' ').chain(s.chars()).chain(std::iter::once(' ')).collect();
        let ctx: Vec<f64> = (0..padded.len())
            .map(|i| self.targets.at(i.checked_sub(1).map(|j| padded[j]), padded[i], padded.get(i + 1).copied()))
            .collect();
        let max = ws.iter().chain(ctx.iter()).copied().fold(0.0, f64::max);
        let density = (ws.iter().sum::<f64>() + ctx.iter().sum::<f64>()) / cs.len() as f64;
        max + density
    }
}

pub struct TextGen {
    words: Vec<String>,
    sentences: Vec<String>,
    /// letter-bigram counts (lower case, '^' = word start, '$' = word end)
    bigrams: HashMap<(char, char), f64>,
    rng: Rng,
    recent: VecDeque<String>,
    queue: VecDeque<String>,
    /// id of the sentence the queue holds (its rest is kept on retarget); None = word material
    queue_sentence: Option<u64>,
    /// counter for sentence ids (one per sentence fill / `inject`)
    next_sentence_id: u64,
    /// sentence id of the token `next_token` returned last, and whether more of it is queued
    last_token: (Option<u64>, bool),
    cache_key: Option<(usize, bool)>,
    cand_words: Vec<String>,
    cand_sent: Vec<String>,
    pub mode_hint: &'static str,
}

const START: char = '\u{2}';
const END: char = '\u{3}';

impl TextGen {
    pub fn new(seed: u64) -> Self {
        let mut words: Vec<String> = corpus::WORDS.split_whitespace().map(|s| s.to_string()).collect();
        words.sort();
        words.dedup();
        let sentences: Vec<String> = corpus::SENTENCES.iter().map(|s| s.to_string()).collect();
        let mut bigrams: HashMap<(char, char), f64> = HashMap::new();
        let mut feed = |w: &str| {
            let w = w.to_lowercase();
            let mut prev = START;
            for c in w.chars().filter(|c| c.is_alphabetic()) {
                *bigrams.entry((prev, c)).or_default() += 1.0;
                prev = c;
            }
            *bigrams.entry((prev, END)).or_default() += 1.0;
        };
        for w in &words {
            feed(w);
        }
        for s in &sentences {
            for w in s.split_whitespace() {
                feed(w);
            }
        }
        TextGen {
            words,
            sentences,
            bigrams,
            rng: Rng::new(seed),
            recent: VecDeque::new(),
            queue: VecDeque::new(),
            queue_sentence: None,
            next_sentence_id: 1,
            last_token: (None, false),
            cache_key: None,
            cand_words: Vec::new(),
            cand_sent: Vec::new(),
            mode_hint: "",
        }
    }

    pub fn queue_empty(&self) -> bool {
        self.queue.is_empty()
    }

    fn new_sentence_id(&mut self) -> u64 {
        let id = self.next_sentence_id;
        self.next_sentence_id += 1;
        id
    }

    /// Queue an externally generated (already validated) sentence; returns its sentence id.
    pub fn inject(&mut self, sentence: &str, hint: &'static str) -> u64 {
        for t in sentence.split_whitespace() {
            self.queue.push_back(t.to_string());
        }
        self.mode_hint = hint;
        let id = self.new_sentence_id();
        self.queue_sentence = Some(id);
        id
    }

    pub fn clear_queue(&mut self) {
        self.queue.clear();
        self.queue_sentence = None;
    }

    /// Sentence id of the queued material (None = words / nothing queued).
    pub fn queue_sentence(&self) -> Option<u64> {
        if self.queue.is_empty() { None } else { self.queue_sentence }
    }

    /// Sentence id of the token `next_token` returned last (None = not part of a sentence) and
    /// whether more tokens of that sentence are still queued.
    pub fn last_token(&self) -> (Option<u64>, bool) {
        self.last_token
    }

    fn fits(s: &str, ctx: &GenCtx) -> bool {
        s.chars().all(|c| ctx.allowed.contains(&c))
    }

    /// Adapt a sentence to the unlocked set: lower case before Shift, drop punctuation that is
    /// not unlocked yet. Returns None if letters/digits outside the set remain.
    pub fn adapt_sentence(s: &str, allowed: &HashSet<char>, shift: bool) -> Option<String> {
        let s = if shift { s.to_string() } else { s.to_lowercase() };
        let mut out = String::new();
        for c in s.chars() {
            if allowed.contains(&c) {
                out.push(c);
            } else if c.is_alphanumeric() || !matches!(c, '.' | ',' | '!' | '?' | ':' | ';' | '"' | '-' | '(' | ')') {
                return None;
            }
        }
        let out: String = out.split_whitespace().collect::<Vec<_>>().join(" ");
        (out.chars().filter(|c| c.is_alphabetic()).count() >= 10).then_some(out)
    }

    fn refresh(&mut self, ctx: &GenCtx) {
        let key = (ctx.allowed.len(), ctx.shift);
        if self.cache_key == Some(key) {
            return;
        }
        self.cache_key = Some(key);
        let mut ws: Vec<String> = self
            .words
            .iter()
            .map(|w| if ctx.shift { w.clone() } else { w.to_lowercase() })
            .filter(|w| Self::fits(w, ctx))
            .collect();
        ws.sort();
        ws.dedup();
        self.cand_words = ws;
        self.cand_sent = self.sentences.iter().filter_map(|s| Self::adapt_sentence(s, ctx.allowed, ctx.shift)).collect();
    }

    fn pseudo_word(&mut self, ctx: &GenCtx) -> String {
        let letters: Vec<char> = ctx.allowed.iter().copied().filter(|c| c.is_alphabetic() && c.is_lowercase()).collect();
        if letters.is_empty() {
            return String::new();
        }
        let len = 3 + self.rng.range(4);
        let mut w = String::new();
        let mut prev = START;
        for i in 0..len {
            let weights: Vec<f64> = letters
                .iter()
                .map(|&c| {
                    let cnt = self.bigrams.get(&(prev, c)).copied().unwrap_or(0.0);
                    let end_bonus = if i == len - 1 { self.bigrams.get(&(c, END)).copied().unwrap_or(0.0) * 0.3 } else { 0.0 };
                    let wk = ctx.kw(c) + ctx.bigram_w.get(&(prev, c)).copied().unwrap_or(0.0);
                    (cnt + end_bonus + 0.4).sqrt() * (1.0 + 2.0 * wk.min(4.0))
                })
                .collect();
            let c = letters[self.rng.pick_weighted(&weights)];
            w.push(c);
            prev = c;
        }
        w
    }

    fn pick_scored(&mut self, items: &[String], ctx: &GenCtx) -> usize {
        // 80 % weakness-weighted (softmax, capped), 20 % uniform -> every unlocked key keeps appearing.
        if self.rng.f() < 0.2 {
            return self.rng.range(items.len());
        }
        let w: Vec<f64> = items.iter().map(|s| (ctx.score(s).min(5.0) * 1.2).exp()).collect();
        self.rng.pick_weighted(&w)
    }

    fn not_recent(&self, s: &str) -> bool {
        !self.recent.iter().any(|r| r == s)
    }

    fn remember(&mut self, s: &str, window: usize) {
        self.recent.push_back(s.to_string());
        while self.recent.len() > window {
            self.recent.pop_front();
        }
    }

    fn decorate(&mut self, w: String, ctx: &GenCtx) -> String {
        // Use unlocked punctuation/digits/specials even when no sentence fits.
        let extra: Vec<char> = ctx.allowed.iter().copied().filter(|c| !c.is_alphabetic() && *c != ' ').collect();
        if extra.is_empty() || self.rng.f() > 0.22 {
            return w;
        }
        let weights: Vec<f64> = extra.iter().map(|c| 0.5 + ctx.kw(*c)).collect();
        let c = extra[self.rng.pick_weighted(&weights)];
        if c.is_ascii_digit() {
            let digits: Vec<char> = extra.iter().copied().filter(|c| c.is_ascii_digit()).collect();
            let n = 1 + self.rng.range(4);
            let mut num = String::new();
            num.push(c);
            for _ in 1..n {
                num.push(digits[self.rng.range(digits.len())]);
            }
            return num;
        }
        match c {
            '(' | '[' | '{' | '<' | '"' => {
                let close = match c {
                    '(' => ')',
                    '[' => ']',
                    '{' => '}',
                    '<' => '>',
                    _ => '"',
                };
                if ctx.allowed.contains(&close) { format!("{c}{w}{close}") } else { format!("{c}{w}") }
            }
            '-' | '_' | '/' | '\\' | '|' | '+' | '*' | '=' | '&' | '~' | '^' | '´' | '`' | '@' => {
                let other = self.cand_words.get(self.rng.range(self.cand_words.len().max(1))).cloned().unwrap_or_default();
                if other.is_empty() { format!("{w}{c}") } else { format!("{w}{c}{other}") }
            }
            '§' | '$' | '€' | '#' | '%' => {
                let n = 1 + self.rng.range(99);
                if matches!(c, '§' | '#') { format!("{c}{n}") } else { format!("{n}{c}") }
            }
            _ => format!("{w}{c}"),
        }
    }

    /// Candidate-word pairs that differ only in one `a` ↔ `b` (e.g. "um"/"im"), in
    /// candidate order. `cand_words` is sorted, so partners are found by binary search.
    fn minimal_pairs(&self, a: char, b: char) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for w in &self.cand_words {
            let cs: Vec<char> = w.chars().collect();
            for i in 0..cs.len() {
                if cs[i] != a {
                    continue;
                }
                let mut v = cs.clone();
                v[i] = b;
                let partner: String = v.into_iter().collect();
                if self.cand_words.binary_search(&partner).is_ok() {
                    out.push((w.clone(), partner));
                }
            }
        }
        out
    }

    /// Two candidate words around a weak word-edge context: the first ends with the target's
    /// `prev`, the second starts with its `next` (where given). None when no word fits.
    fn edge_pair(&mut self, edges: &[Context], ctx: &GenCtx) -> Option<(String, String)> {
        let ws: Vec<f64> = edges.iter().map(|t| t.3).collect();
        let (prev, _, next, _) = edges[self.rng.pick_weighted(&ws)];
        let firsts: Vec<String> =
            self.cand_words.iter().filter(|w| prev.is_none_or(|p| w.ends_with(p))).cloned().collect();
        let seconds: Vec<String> =
            self.cand_words.iter().filter(|w| next.is_none_or(|n| w.starts_with(n))).cloned().collect();
        if firsts.is_empty() || seconds.is_empty() {
            return None;
        }
        let x = firsts[self.pick_scored(&firsts, ctx)].clone();
        let y = seconds[self.pick_scored(&seconds, ctx)].clone();
        Some((x, y))
    }

    fn fill_queue(&mut self, ctx: &GenCtx) {
        self.refresh(ctx);
        let n_words = self.cand_words.len();
        let n_sent = self.cand_sent.len();
        // Confusion-pair drill: a real minimal pair (um/im) if one exists, else put the two keys
        // next to each other.
        if !ctx.confusions.is_empty() && self.rng.f() < 0.12 {
            let (a, b) = ctx.confusions[self.rng.range(ctx.confusions.len())];
            if ctx.allowed.contains(&a) && ctx.allowed.contains(&b) && a.is_alphabetic() && b.is_alphabetic() {
                let pairs = self.minimal_pairs(a, b);
                if !pairs.is_empty() {
                    let (x, y) = pairs[self.rng.range(pairs.len())].clone();
                    let (x, y) = if self.rng.f() < 0.5 { (x, y) } else { (y, x) };
                    let window = (n_words / 3).clamp(3, 40);
                    self.remember(&x, window);
                    self.remember(&y, window);
                    self.queue.push_back(x);
                    self.queue.push_back(y);
                    self.mode_hint = "Kontrastwörter";
                    self.queue_sentence = None;
                    return;
                }
                let both: Vec<String> =
                    self.cand_words.iter().filter(|w| w.contains(a) && w.contains(b)).cloned().collect();
                if !both.is_empty() {
                    let w = both[self.rng.range(both.len())].clone();
                    self.queue.push_back(w);
                } else {
                    self.queue.push_back(format!("{a}{b}{a}"));
                    self.queue.push_back(format!("{b}{a}{b}"));
                }
                self.mode_hint = "Verwechslungen";
                self.queue_sentence = None;
                return;
            }
        }
        // Word-edge drill: two words whose boundary is a weak context (e.g. "das␣" or "s␣d").
        let edges = ctx.targets.edges();
        if !edges.is_empty() && self.rng.f() < 0.12 {
            if let Some((x, y)) = self.edge_pair(&edges, ctx) {
                let window = (n_words / 3).clamp(3, 40);
                self.remember(&x, window);
                self.remember(&y, window);
                self.queue.push_back(x);
                self.queue.push_back(y);
                self.mode_hint = "Wortgrenzen";
                self.queue_sentence = None;
                return;
            }
        }
        if n_sent >= 6 && self.rng.f() < 0.45 {
            for _ in 0..6 {
                let i = self.pick_scored(&self.cand_sent.clone(), ctx);
                let s = self.cand_sent[i].clone();
                if self.not_recent(&s) {
                    self.remember(&s, 60);
                    for t in s.split_whitespace() {
                        self.queue.push_back(t.to_string());
                    }
                    self.mode_hint = "Sätze";
                    self.queue_sentence = Some(self.new_sentence_id());
                    return;
                }
            }
        }
        self.queue_sentence = None;
        let pseudo_share = if n_words < 15 { 0.75 } else if n_words < 60 { 0.35 } else { 0.15 };
        // Only two words at a time, so the weights are fresh for almost every word.
        for _ in 0..2 {
            let w = if n_words == 0 || self.rng.f() < pseudo_share {
                self.mode_hint = if n_words < 15 { "Buchstabenfolgen" } else { "Wörter" };
                self.pseudo_word(ctx)
            } else {
                self.mode_hint = "Wörter";
                let words = self.cand_words.clone();
                let mut pick = words[self.pick_scored(&words, ctx)].clone();
                for _ in 0..5 {
                    if self.not_recent(&pick) {
                        break;
                    }
                    pick = words[self.pick_scored(&words, ctx)].clone();
                }
                pick
            };
            if w.is_empty() {
                continue;
            }
            let window = (n_words / 3).clamp(3, 40);
            self.remember(&w, window);
            let w = self.decorate(w, ctx);
            self.queue.push_back(w);
        }
    }

    /// Next token for the sliding stream (a word, number, or part of a sentence), generated
    /// with the current weights.
    pub fn next_token(&mut self, ctx: &GenCtx) -> String {
        for _ in 0..4 {
            if self.queue.is_empty() {
                self.fill_queue(ctx);
            }
            if let Some(t) = self.queue.pop_front() {
                if !t.is_empty() {
                    let more = self.queue_sentence.is_some() && !self.queue.is_empty();
                    self.last_token = (self.queue_sentence, more);
                    return t;
                }
            }
        }
        self.last_token = (None, false);
        ctx.allowed.iter().find(|c| c.is_alphabetic()).map(|c| c.to_string()).unwrap_or_default()
    }

    /// Forget queued material so the next token is chosen with the very latest weights (called
    /// on every retarget) - unless the queue holds the rest of sentence `keep`, which has
    /// already started in the stream and must stay complete.
    pub fn drop_words(&mut self, keep: Option<u64>) {
        if keep.is_none() || self.queue_sentence != keep {
            self.clear_queue();
        }
    }

    /// Targeted practice after a word with mistakes: for each mistyped spot (max. 2) a word
    /// containing the same letter pair (or at least the letter), falling back to a short drill.
    /// The word itself is not repeated here; the app schedules it delayed (`Stream::schedule_repeat`).
    pub fn repair_words(&mut self, ctx: &GenCtx, word: &str, errors: &[(Option<char>, char)]) -> Vec<String> {
        self.refresh(ctx);
        let mut out = Vec::new();
        let fits = |w: &str| w.chars().all(|c| ctx.allowed.contains(&c));
        let mut seen: Vec<(Option<char>, char)> = Vec::new();
        for &(prev, c) in errors {
            if seen.contains(&(prev, c)) || seen.len() >= 2 || c == ' ' {
                continue;
            }
            seen.push((prev, c));
            let pair = prev.filter(|p| p.is_alphabetic()).map(|p| format!("{p}{c}"));
            let pick = |pattern: &str, g: &mut TextGen| -> Option<String> {
                let cands: Vec<String> =
                    g.cand_words.iter().filter(|w| w.contains(pattern) && w.as_str() != word).cloned().collect();
                if cands.is_empty() {
                    return None;
                }
                let i = g.pick_scored(&cands, ctx);
                Some(cands[i].clone())
            };
            let w = pair
                .as_deref()
                .and_then(|p| pick(p, self))
                .or_else(|| pick(&c.to_string(), self))
                .unwrap_or_else(|| match pair {
                    Some(p) => format!("{p}{p}"),
                    None => format!("{c}{c}{c}"),
                });
            if fits(&w) {
                out.push(w);
            }
        }
        out
    }

    /// Next practice line, at most `width` characters, always ending with a space (tests).
    #[cfg(test)]
    pub fn line(&mut self, ctx: &GenCtx, width: usize) -> String {
        // Word/letter material is regenerated per line with the current weights; only a
        // sentence that did not fit is continued.
        if self.queue_sentence.is_none() {
            self.queue.clear();
        }
        let mut line = String::new();
        loop {
            if self.queue.is_empty() {
                self.fill_queue(ctx);
                if self.queue.is_empty() {
                    break;
                }
            }
            let tok = self.queue.front().unwrap().clone();
            let len = line.chars().count() + tok.chars().count() + 1;
            if !line.is_empty() && len > width {
                break;
            }
            self.queue.pop_front();
            line.push_str(&tok);
            line.push(' ');
            if line.chars().count() >= width {
                break;
            }
        }
        line
    }

    /// Introduction drill for a newly unlocked character.
    pub fn intro_line(&mut self, c: char, ctx: &GenCtx) -> String {
        let mut toks: Vec<String> = vec![format!("{c}{c}{c}")];
        let home: Vec<char> = "fjdksla".chars().filter(|h| ctx.allowed.contains(h)).collect();
        for _ in 0..4 {
            let h = home[self.rng.range(home.len().max(1)).min(home.len().saturating_sub(1))];
            toks.push(if self.rng.f() < 0.5 { format!("{h}{c}{h}") } else { format!("{c}{h}{c}") });
        }
        self.refresh(ctx);
        let with: Vec<String> = self.cand_words.iter().filter(|w| w.contains(c)).cloned().collect();
        for _ in 0..3 {
            if with.is_empty() {
                break;
            }
            toks.push(with[self.rng.range(with.len())].clone());
        }
        let mut s = toks.join(" ");
        s.push(' ');
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{STAGES, allowed_chars};

    #[test]
    fn only_allowed_chars_at_every_stage() {
        let kw = HashMap::new();
        let bw = HashMap::new();
        let tg = Targets::default();
        for n in 1..=STAGES.len() {
            let (allowed, shift) = allowed_chars(n);
            let ctx = GenCtx { allowed: &allowed, shift, key_w: &kw, bigram_w: &bw, confusions: &[], focus: None, targets: &tg };
            let mut g = TextGen::new(42 + n as u64);
            for _ in 0..40 {
                let l = g.line(&ctx, 44);
                assert!(!l.trim().is_empty());
                for c in l.chars() {
                    assert!(allowed.contains(&c), "stage {n}: '{c}' in {l:?}");
                }
            }
        }
    }

    #[test]
    fn drop_words_keeps_only_the_started_sentence() {
        let (allowed, shift) = allowed_chars(8);
        let kw = HashMap::new();
        let bw = HashMap::new();
        let tg = Targets::default();
        let ctx = GenCtx { allowed: &allowed, shift, key_w: &kw, bigram_w: &bw, confusions: &[], focus: None, targets: &tg };
        let mut g = TextGen::new(5);
        let id = g.inject("das fass da", "test");
        assert_eq!(g.next_token(&ctx), "das");
        assert_eq!(g.last_token(), (Some(id), true));
        // the started sentence stays queued
        g.drop_words(Some(id));
        assert_eq!(g.queue_sentence(), Some(id));
        assert_eq!(g.next_token(&ctx), "fass");
        // a different sentence (or none) to keep: the rest is dropped
        g.drop_words(Some(id + 1));
        assert!(g.queue_empty());
        let id2 = g.inject("das fass da", "test");
        assert_ne!(id, id2);
        g.drop_words(None);
        assert!(g.queue_empty() && g.queue_sentence().is_none());
        // last token of a sentence: nothing more queued
        let id3 = g.inject("da", "test");
        assert_eq!(g.next_token(&ctx), "da");
        assert_eq!(g.last_token(), (Some(id3), false));
    }

    #[test]
    fn repair_words_target_the_mistake() {
        let (allowed, shift) = allowed_chars(8); // up to h
        let kw = HashMap::new();
        let bw = HashMap::new();
        let tg = Targets::default();
        let ctx = GenCtx { allowed: &allowed, shift, key_w: &kw, bigram_w: &bw, confusions: &[], focus: None, targets: &tg };
        let mut g = TextGen::new(3);
        let r = g.repair_words(&ctx, "fest", &[(Some('e'), 's')]);
        // the word itself is repeated later (delayed), not here
        assert!(r.len() == 1 && r[0].contains("es") && r[0] != "fest", "{r:?}");
        for w in &r {
            assert!(w.chars().all(|c| allowed.contains(&c)));
        }
    }

    fn ctx_with<'a>(
        allowed: &'a HashSet<char>,
        shift: bool,
        kw: &'a HashMap<char, f64>,
        bw: &'a HashMap<(char, char), f64>,
        confusions: &'a [(char, char)],
        tg: &'a Targets,
    ) -> GenCtx<'a> {
        GenCtx { allowed, shift, key_w: kw, bigram_w: bw, confusions, focus: None, targets: tg }
    }

    /// AC: a context target (e, u, i) with weight 3 at stage 8 raises the share of words with
    /// `eu` or `ui` at least 1.5×.
    #[test]
    fn context_target_raises_matching_words() {
        let (allowed, shift) = allowed_chars(8);
        let (kw, bw) = (HashMap::new(), HashMap::new());
        let share = |tg: &Targets| {
            let ctx = ctx_with(&allowed, shift, &kw, &bw, &[], tg);
            let mut g = TextGen::new(17);
            let text: String = (0..300).map(|_| g.line(&ctx, 44)).collect();
            let words: Vec<&str> = text.split_whitespace().collect();
            words.iter().filter(|w| w.contains("eu") || w.contains("ui")).count() as f64 / words.len() as f64
        };
        let base = share(&Targets::default());
        let boosted = share(&Targets::new(vec![(Some('e'), 'u', Some('i'), 3.0)]));
        eprintln!("eu/ui-Anteil {base:.3} -> {boosted:.3}");
        assert!(base > 0.0 && boosted >= base * 1.5, "{base:.3} -> {boosted:.3}");
    }

    #[test]
    fn context_matching_and_word_edges() {
        let t = Targets::new(vec![(Some('e'), 'u', Some('i'), 3.0), (Some('s'), ' ', None, 2.0), (None, 'a', Some('n'), 1.0)]);
        assert_eq!(t.at(Some('e'), 'u', Some('i')), 3.0);
        assert_eq!(t.at(Some('e'), 'u', Some('x')), 1.5, "triple matching one side counts half");
        assert_eq!(t.at(Some('x'), 'u', Some('i')), 1.5);
        assert_eq!(t.at(Some('x'), 'u', None), 0.0);
        assert_eq!(t.at(Some('s'), ' ', None), 2.0);
        assert_eq!(t.at(Some('s'), ' ', Some('d')), 2.0);
        assert_eq!(t.at(Some('d'), ' ', Some('s')), 0.0);
        assert_eq!(t.at(None, 'a', Some('n')), 1.0);
        assert_eq!(t.at(Some('d'), 'a', Some('s')), 0.0);
        // scoring pads the token with spaces: a word ending in `s` gains from (s, ' ', None)
        let (allowed, shift) = allowed_chars(8);
        let (kw, bw) = (HashMap::new(), HashMap::new());
        let tg = Targets::new(vec![(Some('s'), ' ', None, 2.0)]);
        let ctx = ctx_with(&allowed, shift, &kw, &bw, &[], &tg);
        assert!(ctx.score("das") > 2.0, "{}", ctx.score("das"));
        assert_eq!(ctx.score("dann"), 0.0);
        let empty = Targets::default();
        assert_eq!(ctx_with(&allowed, shift, &kw, &bw, &[], &empty).score("das"), 0.0);
    }

    /// AC: the confusion (u, i) is drilled with a real minimal pair when one exists.
    #[test]
    fn confusion_drill_offers_minimal_pairs() {
        let (allowed, shift) = allowed_chars(STAGES.len());
        let (kw, bw, tg) = (HashMap::new(), HashMap::new(), Targets::default());
        let conf = [('u', 'i')];
        let ctx = ctx_with(&allowed, shift, &kw, &bw, &conf, &tg);
        let mut g = TextGen::new(23);
        g.refresh(&ctx);
        let pairs = g.minimal_pairs('u', 'i');
        assert!(pairs.contains(&("um".to_string(), "im".to_string())), "{pairs:?}");
        let mut drills = 0;
        for _ in 0..400 {
            g.clear_queue();
            g.fill_queue(&ctx);
            if g.mode_hint != "Kontrastwörter" {
                assert_ne!(g.mode_hint, "Verwechslungen", "a pair exists, so no fallback drill");
                continue;
            }
            drills += 1;
            let q: Vec<Vec<char>> = g.queue.iter().map(|w| w.chars().collect()).collect();
            assert_eq!(q.len(), 2);
            assert_eq!(q[0].len(), q[1].len());
            let diff: Vec<(char, char)> = q[0].iter().zip(&q[1]).filter(|(x, y)| x != y).map(|(x, y)| (*x, *y)).collect();
            assert!(diff == [('u', 'i')] || diff == [('i', 'u')], "{:?}", g.queue);
        }
        assert!(drills > 10, "{drills}");
    }

    /// Without a minimal pair the old confusion drill runs.
    #[test]
    fn confusion_drill_without_pair_falls_back() {
        let (allowed, shift) = allowed_chars(1);
        let (kw, bw, tg) = (HashMap::new(), HashMap::new(), Targets::default());
        let conf = [('ö', 'j')];
        let ctx = ctx_with(&allowed, shift, &kw, &bw, &conf, &tg);
        let mut g = TextGen::new(29);
        g.refresh(&ctx);
        assert!(g.minimal_pairs('ö', 'j').is_empty());
        let mut seen = false;
        for _ in 0..200 {
            g.clear_queue();
            g.fill_queue(&ctx);
            assert_ne!(g.mode_hint, "Kontrastwörter");
            seen |= g.mode_hint == "Verwechslungen";
        }
        assert!(seen);
    }

    /// A word-edge target gets a word-pair drill across the boundary.
    #[test]
    fn word_edge_drill_spans_the_boundary() {
        let (allowed, shift) = allowed_chars(8);
        let (kw, bw) = (HashMap::new(), HashMap::new());
        let tg = Targets::new(vec![(Some('s'), ' ', Some('d'), 2.0)]);
        let ctx = ctx_with(&allowed, shift, &kw, &bw, &[], &tg);
        let mut g = TextGen::new(31);
        let mut drills = 0;
        for _ in 0..300 {
            g.clear_queue();
            g.fill_queue(&ctx);
            if g.mode_hint == "Wortgrenzen" {
                drills += 1;
                assert_eq!(g.queue.len(), 2);
                assert!(g.queue[0].ends_with('s') && g.queue[1].starts_with('d'), "{:?}", g.queue);
            }
        }
        assert!(drills > 10, "{drills}");
        // no edge target: no edge drill
        let empty = Targets::default();
        let ctx = ctx_with(&allowed, shift, &kw, &bw, &[], &empty);
        for _ in 0..200 {
            g.clear_queue();
            g.fill_queue(&ctx);
            assert_ne!(g.mode_hint, "Wortgrenzen");
        }
    }

    #[test]
    fn weakness_raises_frequency() {
        let (allowed, shift) = allowed_chars(6);
        let bw = HashMap::new();
        let tg = Targets::default();
        let count = |kw: &HashMap<char, f64>| {
            let ctx = GenCtx { allowed: &allowed, shift, key_w: kw, bigram_w: &bw, confusions: &[], focus: None, targets: &tg };
            let mut g = TextGen::new(7);
            let text: String = (0..200).map(|_| g.line(&ctx, 44)).collect();
            let k = text.chars().filter(|c| *c == 'k').count() as f64;
            (k / text.len() as f64, text.chars().filter(|c| *c == 'a').count())
        };
        let (base, _) = count(&HashMap::new());
        let mut kw = HashMap::new();
        kw.insert('k', 2.5);
        let (boosted, a_count) = count(&kw);
        assert!(boosted > base * 1.3, "{base} -> {boosted}");
        assert!(boosted < 0.5, "capped");
        assert!(a_count > 0, "other keys still appear");
    }

    /// End-to-end: a slow beginner (10 WPM on every key) who mistypes every third 'k'.
    /// The generated text must contain clearly more 'k' than for the same typist without errors.
    #[test]
    fn mistyped_letter_is_practised_more() {
        use crate::model::{Model, Obs};
        let stage = 6; // asdfjklö + e n i r t
        let (allowed, shift) = allowed_chars(stage);
        let build = |with_errors: bool| {
            let mut m = Model::default();
            let letters: Vec<char> = "asdfjklöenirt".chars().collect();
            for i in 0..1300 {
                let c = letters[i % letters.len()];
                if with_errors && c == 'k' && (i / letters.len()) % 3 == 0 {
                    m.observe(&Obs { session_id: 1, t_ms: 0.0, expected: 'k', typed: Some('l'), sc: 0, correct: false, first_try: false, latency_ms: None, prev: None, prev2: None, next: None });
                }
                m.observe(&Obs { session_id: 1, t_ms: 0.0, expected: c, typed: Some(c), sc: 0, correct: true, first_try: !(with_errors && c == 'k' && (i / letters.len()) % 3 == 0), latency_ms: Some(1200.0), prev: None, prev2: None, next: None });
            }
            m
        };
        let share = |m: &Model| {
            let kw: HashMap<char, f64> = allowed.iter().map(|&c| (c, m.key_weakness(c, 30.0))).collect();
            let bw = HashMap::new();
            let tg = Targets::default();
            let ctx = GenCtx { allowed: &allowed, shift, key_w: &kw, bigram_w: &bw, confusions: &[], focus: None, targets: &tg };
            let mut g = TextGen::new(11);
            let text: String = (0..400).map(|_| g.line(&ctx, 44)).collect();
            let letters = text.chars().filter(|c| c.is_alphabetic()).count() as f64;
            text.chars().filter(|c| *c == 'k').count() as f64 / letters
        };
        let base = share(&build(false));
        let weak = share(&build(true));
        eprintln!("k-Anteil ohne Fehler {:.3}, mit Fehlern {:.3} (x{:.2})", base, weak, weak / base);
        assert!(weak > base * 1.8, "k-Anteil {base:.3} -> {weak:.3}");
    }

    /// Diagnostic simulation (run with --ignored --nocapture): a learner mistypes 'k' 20 % of
    /// the time, then fixes it (2 % like every other key). How many keystrokes until the app
    /// notices - with few vs. many unlocked keys?
    #[test]
    #[ignore]
    fn recovery_time_by_stage() {
        use crate::model::{Model, Obs};
        for stage in [1usize, 8, 16, 23] {
          let mut sum = 0usize;
          for seed in 0..8u64 {
            let (allowed, shift) = allowed_chars(stage);
            let mut m = Model::default();
            let mut g = TextGen::new(5 + seed);
            let mut rng = Rng::new(9 + seed * 7);
            let mut fixed_at = None;
            let mut keystrokes = 0usize;
            let mut k_seen_after = 0usize;
            let mut result = None;
            'outer: for _round in 0..4000 {
                let kw: HashMap<char, f64> = allowed.iter().map(|&c| (c, m.key_weakness(c, 30.0))).collect();
                let bw = HashMap::new();
                let tg = Targets::default();
                let ctx = GenCtx { allowed: &allowed, shift, key_w: &kw, bigram_w: &bw, confusions: &[], focus: None, targets: &tg };
                let tok = g.next_token(&ctx);
                for c in tok.chars().chain(std::iter::once(' ')) {
                    keystrokes += 1;
                    if fixed_at.is_none() && keystrokes >= 3000 {
                        fixed_at = Some(keystrokes);
                    }
                    let p = if c == 'k' && fixed_at.is_none() { 0.20 } else { 0.02 };
                    let wrong = rng.f() < p;
                    let o = |correct: bool| Obs { session_id: 1, t_ms: 0.0, expected: c, typed: Some(c), sc: 0, correct, first_try: !wrong, latency_ms: Some(300.0), prev: None, prev2: None, next: None };
                    if wrong {
                        m.observe(&o(false));
                    }
                    m.observe(&o(true));
                    if let Some(f) = fixed_at {
                        if c == 'k' {
                            k_seen_after += 1;
                        }
                        if m.key_weakness('k', 30.0) < 0.3 && m.keys[&'k'].err_rate() < 0.06 {
                            result = Some((keystrokes - f, k_seen_after));
                            break 'outer;
                        }
                    }
                }
            }
            let (ks, _kseen) = result.unwrap_or((20000, k_seen_after));
            sum += ks;
          }
          eprintln!("Stufe {stage:2} ({:2} Zeichen): erkannt nach Ø {} Anschlägen", allowed_chars(stage).0.len(), sum / 8);
        }
    }
}
