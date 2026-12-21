use crate::claude;
use crate::input::{self, Capture, KeyEvent};
use crate::keymap::{Finger, Kind, Out, keymap};
use crate::model::{self, Model, Obs, STAGES, Stage, WeaknessModel};
use crate::session::{Mark, Typing};
use crate::storage::{self, DayRow, Store};
use crate::stream::{ClaudeLedger, Step, Stream, Token};
use crate::textgen::{GenCtx, Targets, TextGen};
use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Stroke, StrokeKind, Vec2, pos2, vec2};
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

/// Visible characters ahead of the caret in the sliding view (about three words); the last
/// `FADE_AHEAD` of them fade out so the band looks endless.
const VIEW_AHEAD: usize = 22;
const FADE_AHEAD: f32 = 8.0;
/// Visible typed characters behind the caret (fading out).
const VIEW_BEHIND: f32 = 14.0;
/// Invisible text kept ready behind the right edge, so nothing ever pops up. It is provisional:
/// regenerated after every mistake and every finished word.
const BUFFER_AHEAD: usize = 16;

const BG: Color32 = Color32::from_rgb(0x14, 0x16, 0x1C);
const BG2: Color32 = Color32::from_rgb(0x1E, 0x22, 0x2B);
const BG3: Color32 = Color32::from_rgb(0x2A, 0x30, 0x3C);
const ACCENT: Color32 = Color32::from_rgb(0xF2, 0xF5, 0xFA);
const MUTED: Color32 = Color32::from_rgb(0x8A, 0x93, 0xA3);
const DIM: Color32 = Color32::from_rgb(0x4E, 0x55, 0x63);
const ERR: Color32 = Color32::from_rgb(0xFF, 0x52, 0x52);
const AMBER: Color32 = Color32::from_rgb(0xF5, 0x9E, 0x0B);
const GOOD: Color32 = Color32::from_rgb(0x3C, 0xCB, 0x9B);

fn finger_color(f: Finger) -> Color32 {
    match f {
        Finger::LPinky | Finger::RPinky => Color32::from_rgb(0xB4, 0x8C, 0xF2),
        Finger::LRing | Finger::RRing => Color32::from_rgb(0x3C, 0xCB, 0x9B),
        Finger::LMiddle | Finger::RMiddle => Color32::from_rgb(0xF2, 0xD0, 0x4A),
        Finger::LIndex | Finger::RIndex => Color32::from_rgb(0x4F, 0xA8, 0xF0),
        Finger::Thumb => Color32::from_rgb(0x8A, 0x93, 0xA3),
    }
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

#[derive(PartialEq, Clone, Copy)]
enum View {
    Practice,
    Stats,
    Settings,
}

struct DiagEvent {
    sc: u16,
    down: bool,
    repeat: bool,
    dt_ms: f64,
}

pub struct App {
    store: Store,
    model: Model,
    gen_: TextGen,
    typing: Typing,
    capture: Capture,
    stage: usize,
    target_wpm: f64,
    goal_min: f64,
    view: View,
    diag: bool,
    flashes: HashMap<u16, (Instant, bool)>,
    pending: Vec<Obs>,
    banner: Option<(String, Instant)>,
    diag_events: VecDeque<DiagEvent>,
    last_event_t: Option<Instant>,
    intervals: VecDeque<f32>,
    lags: VecDeque<f32>,
    days: Vec<DayRow>,
    sessions: Vec<(i64, i64, f64)>,
    /// animated stream position (in characters) for the sliding view
    scroll: f32,
    /// lookahead bookkeeping: priority tokens, pushed tokens, started sentence
    stream: Stream,
    stream_hint: &'static str,
    caps: bool,
    layout_ok: bool,
    hkl: u32,
    focused: bool,
    blocked_prev: bool,
    last_check: Instant,
    session_started_in_db: bool,
    // Claude (optional)
    claude: claude::Worker,
    claude_enabled: bool,
    claude_model: String,
    claude_pool: Vec<(i64, String)>,
    claude_inflight: bool,
    claude_next_try: Instant,
    claude_last_tick: Instant,
    claude_status: String,
    usage: Vec<storage::UsageRow>,
    claude_budget: f64,
    /// injected Claude sentences not typed yet, cadence in typed words
    claude_ledger: ClaudeLedger,
    key_input: String,
    key_status: String,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> App {
        let ctx = &cc.egui_ctx;
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG;
        visuals.window_fill = BG2;
        visuals.extreme_bg_color = Color32::from_rgb(0x10, 0x12, 0x17);
        visuals.override_text_color = Some(Color32::from_rgb(0xD8, 0xDD, 0xE6));
        ctx.set_visuals(visuals);
        ctx.global_style_mut(|s| {
            s.text_styles.insert(egui::TextStyle::Body, FontId::proportional(15.0));
            s.text_styles.insert(egui::TextStyle::Button, FontId::proportional(15.0));
            s.text_styles.insert(egui::TextStyle::Heading, FontId::proportional(22.0));
            s.spacing.button_padding = vec2(10.0, 5.0);
        });

        let store = Store::open().expect("Datenbank konnte nicht geöffnet werden");
        let mut model = Model::default();
        for o in store.all_obs() {
            model.observe(&o);
        }
        model.set_mode(WeaknessModel::from_setting(store.get("weakness_model").as_deref()));
        let stage = (store.get_f64("stage", 1.0) as usize).clamp(1, STAGES.len());
        let target_wpm = store.get_f64("target_wpm", 30.0);
        let goal_min = store.get_f64("goal_min", 10.0);
        let capture = input::start(ctx.clone());
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
        let days = store.days();
        let sessions = store.sessions(200);
        let claude_enabled = store.get("claude_enabled").as_deref() == Some("1");
        let claude_model = store.get("claude_model").unwrap_or_else(|| claude::DEFAULT_MODEL.to_string());
        let claude_pool = store.claude_sentences();
        let usage = store.usage();
        let claude_budget = store.get_f64("claude_budget", 2.0);
        let mut app = App {
            typing: Typing::new(0),
            store,
            model,
            gen_: TextGen::new(seed),
            capture,
            stage,
            target_wpm,
            goal_min,
            view: View::Practice,
            diag: false,
            flashes: HashMap::new(),
            pending: Vec::new(),
            banner: None,
            diag_events: VecDeque::new(),
            last_event_t: None,
            intervals: VecDeque::new(),
            lags: VecDeque::new(),
            days,
            sessions,
            scroll: 0.0,
            stream: Stream::default(),
            stream_hint: "",
            caps: false,
            layout_ok: true,
            hkl: 0,
            focused: true,
            blocked_prev: false,
            last_check: Instant::now() - Duration::from_secs(1),
            session_started_in_db: false,
            claude: claude::Worker::start(ctx.clone()),
            claude_enabled,
            claude_model,
            claude_pool,
            claude_inflight: false,
            claude_next_try: Instant::now(),
            claude_last_tick: Instant::now() - Duration::from_secs(10),
            claude_status: String::new(),
            usage,
            claude_budget,
            claude_ledger: ClaudeLedger::default(),
            key_input: String::new(),
            key_status: key_status(),
        };
        app.ensure_lookahead();
        app
    }

    fn allowed(&self) -> (HashSet<char>, bool) {
        model::allowed_chars(self.stage)
    }

    /// Run `f` with a generator context built from the current model state.
    fn with_ctx<R>(&mut self, f: impl FnOnce(&mut TextGen, &GenCtx) -> R) -> R {
        let (allowed, shift) = self.allowed();
        let key_w: HashMap<char, f64> = allowed.iter().map(|&c| (c, self.model.key_weakness(c, self.target_wpm))).collect();
        let bigram_w: HashMap<(char, char), f64> = self.model.top_bigrams(40).into_iter().collect();
        let confusions: Vec<(char, char)> = self.model.top_confusions(6).into_iter().map(|x| x.0).collect();
        // Focus on the key that blocks the next stage, so the blocker is the one drilled.
        let focus = if self.stage > 1 {
            model::readiness(&self.model, self.stage, self.target_wpm).blocker.map(|(c, _)| c)
        } else {
            None
        };
        let targets = Targets::new(self.model.top_contexts(&allowed, 40));
        let ctx = GenCtx { allowed: &allowed, shift, key_w: &key_w, bigram_w: &bigram_w, confusions: &confusions, focus, targets: &targets };
        f(&mut self.gen_, &ctx)
    }

    /// Next generated token, with the weights as of right now.
    fn gen_token(&mut self) -> Token {
        // Every 12 typed words a sentence from the Claude cache, if enabled. It stays in the
        // database until its first word is typed (see `ClaudeLedger`).
        if self.claude_enabled && self.gen_.queue_empty() && self.claude_ledger.may_inject() {
            let (allowed, shift) = self.allowed();
            if let Some(i) = self.claude_pool.iter().position(|(_, t)| TextGen::adapt_sentence(t, &allowed, shift).is_some()) {
                let (id, text) = self.claude_pool.remove(i);
                let adapted = TextGen::adapt_sentence(&text, &allowed, shift).unwrap_or_default();
                let sentence = self.gen_.inject(&adapted, "Claude-Sätze");
                self.claude_ledger.injected(sentence, id, text);
            }
        }
        let text = self.with_ctx(|g, ctx| g.next_token(ctx));
        let (sentence, more) = self.gen_.last_token();
        Token { text, hint: self.gen_.mode_hint, sentence, more }
    }

    /// Sliding view: the band always extends past the right edge, so new words glide in
    /// instead of popping up. Text beyond the visible window is provisional (see `retarget`).
    fn ensure_lookahead(&mut self) {
        loop {
            match self.stream.step(&self.typing, VIEW_AHEAD + BUFFER_AHEAD) {
                Step::Done => break,
                Step::Priority(t) => self.stream.push(&mut self.typing, t, true),
                Step::Generate => {
                    let t = self.gen_token();
                    self.stream.push(&mut self.typing, t, false);
                }
            }
        }
        let removed = self.stream.trim(&mut self.typing, 60);
        self.scroll -= removed as f32;
        // status: what kind of text is at the cursor
        if let Some(h) = self.stream.hint_at(&self.typing) {
            self.stream_hint = h;
        }
    }

    /// Regenerate everything that is not visible yet with the current weights, except the rest
    /// of a sentence that has already started. Priority tokens (new-key introduction,
    /// repetitions) that were cut go back into the queue.
    fn retarget(&mut self) {
        let keep = self.stream.retarget(&mut self.typing, VIEW_AHEAD);
        self.gen_.drop_words(keep);
        self.release_claude();
    }

    /// Claude sentences that fell out of the stream unread go back to the front of the pool.
    fn release_claude(&mut self) {
        let (stream, gen_) = (&self.stream, &self.gen_);
        let back = self.claude_ledger.release(|s| stream.contains_sentence(s) || gen_.queue_sentence() == Some(s));
        for p in back.into_iter().rev() {
            self.claude_pool.insert(0, p);
        }
    }

    fn try_unlock(&mut self) {
        if self.stage >= STAGES.len() {
            return;
        }
        if !model::readiness(&self.model, self.stage, self.target_wpm).ready {
            return;
        }
        self.stage += 1;
        self.store.set("stage", self.stage);
        self.announce_stage();
    }

    fn announce_stage(&mut self) {
        let label = model::stage_label(self.stage - 1);
        let km = keymap();
        let detail = match &STAGES[self.stage - 1] {
            Stage::Chars(s) => s
                .chars()
                .filter(|c| *c != ' ')
                .map(|c| {
                    let f = km.finger_for_char(c).map(|f| f.name()).unwrap_or("");
                    let shift = km.strokes(c).is_some_and(|s| s[0].shift);
                    let altgr = km.strokes(c).is_some_and(|s| s[0].altgr);
                    let m = if altgr { " + AltGr" } else if shift { " + Shift (andere Hand)" } else { "" };
                    format!("{c}: {f}{m}")
                })
                .collect::<Vec<_>>()
                .join("   "),
            Stage::Shift => "Großbuchstaben: Shift immer mit der anderen Hand drücken".into(),
        };
        self.banner = Some((format!("Neu freigeschaltet: {label}   —   {detail}"), Instant::now()));
        // Introduction drills come right after the visible text (or after the rest of a
        // sentence that has already started).
        let mut toks = Vec::new();
        if let Stage::Chars(s) = &STAGES[self.stage - 1] {
            for c in s.chars().filter(|c| *c != ' ') {
                let line = self.with_ctx(|g, ctx| g.intro_line(c, ctx));
                toks.extend(line.split_whitespace().map(|t| (t.to_string(), "Neue Taste")));
            }
        }
        self.retarget();
        self.stream.push_priority_front(toks);
        self.ensure_lookahead();
    }

    fn set_stage(&mut self, n: usize) {
        self.stage = n.clamp(1, STAGES.len());
        self.store.set("stage", self.stage);
        self.regenerate_upcoming();
    }

    /// Switches the weakness model; the choice persists, the text not typed yet is regenerated.
    fn set_weakness_model(&mut self, mode: WeaknessModel) {
        self.model.set_mode(mode);
        self.store.set("weakness_model", mode.as_setting());
        self.regenerate_upcoming();
    }

    /// Drops all text not typed yet and generates it anew with the current state.
    fn regenerate_upcoming(&mut self) {
        self.gen_.clear_queue();
        self.stream.clear_upcoming(&mut self.typing);
        // Everything not typed is gone, including a half-typed first word of a Claude sentence:
        // all unread Claude sentences go back to the pool.
        for p in self.claude_ledger.release(|_| false).into_iter().rev() {
            self.claude_pool.insert(0, p);
        }
        self.ensure_lookahead();
    }

    fn flush(&mut self) {
        if !self.pending.is_empty() {
            let p = std::mem::take(&mut self.pending);
            self.store.insert_obs(&p);
        }
        if self.session_started_in_db {
            self.store.update_session(self.typing.session_id, self.typing.chars, self.typing.errors, self.typing.active_ms);
        }
    }

    fn end_session(&mut self) {
        self.flush();
        self.session_started_in_db = false;
        self.typing.new_session(0);
        self.days = self.store.days();
        self.sessions = self.store.sessions(200);
    }

    fn handle_event(&mut self, ev: KeyEvent) {
        let now = Instant::now();
        self.lags.push_back(now.saturating_duration_since(ev.t).as_secs_f32() * 1000.0);
        if self.lags.len() > 500 {
            self.lags.pop_front();
        }
        let dt = self.last_event_t.map(|p| ev.t.saturating_duration_since(p).as_secs_f64() * 1000.0).unwrap_or(0.0);
        if ev.down && !ev.repeat {
            if let Some(p) = self.last_event_t {
                let d = ev.t.saturating_duration_since(p).as_secs_f32() * 1000.0;
                if d < 2000.0 {
                    self.intervals.push_back(d);
                    if self.intervals.len() > 1000 {
                        self.intervals.pop_front();
                    }
                }
            }
            self.last_event_t = Some(ev.t);
        }
        // In the settings view (API-key field) nothing is recorded, not even scancodes.
        if self.view != View::Settings {
            self.diag_events.push_back(DiagEvent { sc: ev.sc, down: ev.down, repeat: ev.repeat, dt_ms: dt });
        }
        if self.diag_events.len() > 40 {
            self.diag_events.pop_front();
        }

        let blocked = self.caps || !self.layout_ok || !self.focused || self.view != View::Practice;
        if blocked {
            if !ev.down {
                self.typing.feed(&ev);
            }
            return;
        }
        // Idle > 5 min -> new session.
        if let Some(last) = self.typing.last_activity {
            if ev.t.saturating_duration_since(last) > Duration::from_secs(300) && self.typing.chars > 0 {
                self.end_session();
            }
        }
        let f = self.typing.feed(&ev);
        if let Some((sc, ok)) = f.flash {
            self.flashes.insert(sc, (now, ok));
        }
        if let Some(mut o) = f.obs {
            if !self.session_started_in_db {
                let id = self.store.new_session();
                // `feed` already scored this keystroke: attach the id without resetting counters.
                self.typing.open_session(id, ev.t, &mut o);
                self.session_started_in_db = true;
            }
            self.model.observe(&o);
            self.pending.push(o);
        }
        if f.mistake {
            // The not-yet-visible words are chosen again with the new error already counted.
            self.retarget();
        }
        if let Some(w) = f.word_done {
            // A typed word counts for the Claude cadence; the first word of a Claude sentence
            // uses it up (only now is it removed from the database).
            let sentence = self.stream.sentence_before_cursor(&self.typing);
            if let Some(id) = self.claude_ledger.word_typed(sentence) {
                self.store.delete_sentence(id);
            }
            self.retarget();
            self.stream.word_typed();
            if !w.errors.is_empty() {
                // The word itself comes back only after `REPEAT_AFTER` more words (A-5).
                let (allowed, _) = self.allowed();
                if w.word.chars().count() <= 14 && w.word.chars().all(|c| allowed.contains(&c)) {
                    self.stream.schedule_repeat(w.word.clone(), "Wiederholung");
                }
                if self.stream.priority_len() < 6 {
                    // Targeted practice now: words with the same letter pair.
                    let rep = self.with_ctx(|g, ctx| g.repair_words(ctx, &w.word, &w.errors));
                    self.stream.push_priority_front(rep.into_iter().map(|t| (t, "Wiederholung")).collect());
                }
            }
            self.flush();
            self.try_unlock();
        }
        self.ensure_lookahead();
    }

    fn today_minutes(&self) -> f64 {
        let today = storage::today();
        let stored = self.days.iter().find(|d| d.date == today).map(|d| d.active_ms).unwrap_or(0.0);
        let cur = if self.session_started_in_db { self.typing.active_ms } else { 0.0 };
        (stored + cur) / 60000.0
    }

    fn claude_tick(&mut self) {
        while let Ok(reply) = self.claude.rx.try_recv() {
            self.claude_inflight = false;
            match reply {
                claude::Reply::Ok { sentences, input_tokens, output_tokens, model } => {
                    let (allowed, shift) = self.allowed();
                    let total = sentences.len();
                    // Never trust the output: keep only sentences that fit the unlocked keys.
                    let valid: Vec<String> = sentences
                        .into_iter()
                        .filter(|s| TextGen::adapt_sentence(s, &allowed, shift).is_some())
                        .collect();
                    let added = self.store.add_sentences(&valid);
                    self.claude_pool.extend(added);
                    let row = self.store.add_usage(&model, input_tokens, output_tokens, total, valid.len());
                    self.usage.push(row);
                    self.claude_status = format!("{} von {} Sätzen übernommen ({model})", valid.len(), total);
                    // Nothing usable (e.g. too few unlocked letters): don't retry too eagerly.
                    let wait = if valid.is_empty() { 600 } else { 20 };
                    self.claude_next_try = Instant::now() + Duration::from_secs(wait);
                }
                claude::Reply::Err(e) => {
                    self.claude_status = format!("Fehler: {e}");
                    self.claude_next_try = Instant::now() + Duration::from_secs(300);
                }
            }
        }
        if !self.claude_enabled || self.claude_inflight || Instant::now() < self.claude_next_try {
            return;
        }
        if self.claude_last_tick.elapsed() < Duration::from_secs(2) {
            return;
        }
        self.claude_last_tick = Instant::now();
        let (allowed, shift) = self.allowed();
        let usable = self.claude_pool.iter().filter(|(_, t)| TextGen::adapt_sentence(t, &allowed, shift).is_some()).count();
        if usable >= 10 {
            return;
        }
        if self.month_cost() >= self.claude_budget {
            self.claude_status = format!("Monatslimit von {} erreicht – keine weiteren Anfragen", claude::fmt_usd(self.claude_budget));
            self.claude_next_try = Instant::now() + Duration::from_secs(600);
            return;
        }
        let focus_chars: Vec<char> = self.model.weakest(&allowed, self.target_wpm, 5).into_iter().map(|x| x.0).collect();
        let focus_pairs: Vec<String> = self
            .model
            .top_bigrams(6)
            .into_iter()
            .filter(|((a, b), _)| a.is_alphabetic() && b.is_alphabetic())
            .map(|((a, b), _)| format!("{a}{b}"))
            .collect();
        let mut allowed_s: Vec<char> = allowed.iter().copied().collect();
        allowed_s.sort();
        self.claude.send(claude::Request {
            model: self.claude_model.trim().to_string(),
            allowed: allowed_s.into_iter().collect(),
            shift,
            focus_chars,
            focus_pairs,
            count: 20,
        });
        self.claude_inflight = true;
        self.claude_status = "Erzeuge neue Sätze …".into();
    }

    fn month_cost(&self) -> f64 {
        let month = &storage::today()[..7];
        self.usage.iter().filter(|u| u.date.starts_with(month)).filter_map(|u| u.cost()).sum()
    }

    fn cost_view(&self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.strong("Claude-Kosten");
        if self.usage.is_empty() {
            ui.label(egui::RichText::new("Noch keine Claude-Anfragen.").color(MUTED));
            return;
        }
        let today = storage::today();
        let month = &today[..7];
        let sum = |f: &dyn Fn(&storage::UsageRow) -> bool| {
            let rows: Vec<&storage::UsageRow> = self.usage.iter().filter(|u| f(u)).collect();
            let cost: f64 = rows.iter().filter_map(|u| u.cost()).sum();
            let tin: u64 = rows.iter().map(|u| u.input_tokens).sum();
            let tout: u64 = rows.iter().map(|u| u.output_tokens).sum();
            let kept: u32 = rows.iter().map(|u| u.kept).sum();
            (rows.len(), cost, tin, tout, kept)
        };
        let rows = [
            ("Heute", sum(&|u| u.date == today)),
            ("Dieser Monat", sum(&|u| u.date.starts_with(month))),
            ("Gesamt", sum(&|_| true)),
        ];
        egui::Grid::new("cost").num_columns(6).spacing([24.0, 6.0]).striped(true).show(ui, |ui| {
            for h in ["", "Kosten", "Anfragen", "Tokens ein / aus", "Sätze übernommen", "pro Satz"] {
                ui.label(egui::RichText::new(h).color(MUTED));
            }
            ui.end_row();
            for (name, (n, cost, tin, tout, kept)) in rows {
                ui.label(name);
                ui.strong(claude::fmt_usd(cost));
                ui.label(n.to_string());
                ui.label(format!("{tin} / {tout}"));
                ui.label(kept.to_string());
                ui.label(if kept > 0 { claude::fmt_usd(cost / kept as f64) } else { "–".into() });
                ui.end_row();
            }
        });
        let pct = if self.claude_budget > 0.0 { self.month_cost() / self.claude_budget } else { 1.0 };
        ui.add_space(4.0);
        ui.add(
            egui::ProgressBar::new(pct.clamp(0.0, 1.0) as f32)
                .desired_width(420.0)
                .text(format!("Monatslimit: {} von {}", claude::fmt_usd(self.month_cost()), claude::fmt_usd(self.claude_budget))),
        );

        // Cost per day, last 30 days with usage.
        let mut by_day: Vec<(String, f64)> = Vec::new();
        for u in &self.usage {
            let c = u.cost().unwrap_or(0.0);
            match by_day.last_mut() {
                Some((d, v)) if *d == u.date => *v += c,
                _ => by_day.push((u.date.clone(), c)),
            }
        }
        let start = by_day.len().saturating_sub(30);
        let days = &by_day[start..];
        let bars: Vec<egui_plot::Bar> =
            days.iter().enumerate().map(|(i, (d, c))| egui_plot::Bar::new(i as f64, *c).width(0.7).name(d)).collect();
        ui.add_space(6.0);
        ui.label("Kosten pro Tag ($)");
        egui_plot::Plot::new("costplot").height(140.0).include_y(0.0).allow_drag(false).allow_zoom(false).allow_scroll(false).show(ui, |p| {
            p.bar_chart(egui_plot::BarChart::new("Kosten", bars).color(AMBER));
        });

        ui.add_space(6.0);
        ui.label("Letzte Anfragen");
        egui::Grid::new("costrows").num_columns(6).spacing([20.0, 4.0]).striped(true).show(ui, |ui| {
            for h in ["Zeit", "Modell", "Tokens ein / aus", "Sätze", "Kosten", ""] {
                ui.label(egui::RichText::new(h).color(MUTED));
            }
            ui.end_row();
            for u in self.usage.iter().rev().take(10) {
                ui.label(format!("{} {}", &u.date[5..], u.time));
                ui.monospace(&u.model);
                ui.label(format!("{} / {}", u.input_tokens, u.output_tokens));
                ui.label(format!("{} von {}", u.kept, u.sentences));
                ui.label(u.cost().map(claude::fmt_usd).unwrap_or_else(|| "Preis unbekannt".into()));
                ui.label("");
                ui.end_row();
            }
        });
        let unknown = self.usage.iter().any(|u| u.cost().is_none());
        ui.label(
            egui::RichText::new(format!(
                "Schätzung nach Listenpreisen (Stand 2026-11-03), Denk-Tokens sind in „aus“ enthalten.{} Die verbindliche Abrechnung steht in der Claude Console.",
                if unknown { " Anfragen mit unbekanntem Modellpreis sind nicht mitgezählt." } else { "" }
            ))
            .color(MUTED),
        );
    }

    fn claude_settings(&mut self, ui: &mut egui::Ui) {
        ui.add_space(18.0);
        ui.heading("Claude (optional)");
        ui.add_space(6.0);
        if ui.checkbox(&mut self.claude_enabled, "Natürliche Übungssätze von Claude einstreuen").changed() {
            self.store.set("claude_enabled", if self.claude_enabled { "1" } else { "0" });
            self.claude_next_try = Instant::now();
        }
        ui.add_space(6.0);
        egui::Grid::new("claude").num_columns(2).spacing([20.0, 10.0]).show(ui, |ui| {
            ui.label("Modell");
            ui.horizontal(|ui| {
                if ui.add(egui::TextEdit::singleline(&mut self.claude_model).desired_width(220.0)).changed() {
                    self.store.set("claude_model", self.claude_model.trim());
                }
                if ui.small_button("Standard").clicked() {
                    self.claude_model = claude::DEFAULT_MODEL.into();
                    self.store.set("claude_model", claude::DEFAULT_MODEL);
                }
            });
            ui.end_row();
            ui.label("API-Schlüssel");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.key_input).password(true).hint_text("sk-ant-…").desired_width(220.0));
                if ui.button("Im Windows-Tresor speichern").clicked() && !self.key_input.trim().is_empty() {
                    match claude::store_key(&self.key_input) {
                        Ok(()) => {
                            self.key_input.clear();
                            self.claude_next_try = Instant::now();
                        }
                        Err(e) => self.claude_status = format!("Speichern fehlgeschlagen: {e}"),
                    }
                    self.key_status = key_status();
                }
                if ui.button("Entfernen").clicked() {
                    claude::delete_key();
                    self.key_status = key_status();
                }
            });
            ui.end_row();
            ui.label("");
            ui.label(egui::RichText::new(&self.key_status).color(MUTED));
            ui.end_row();
            ui.label("Status");
            let (allowed, shift) = self.allowed();
            let usable = self.claude_pool.iter().filter(|(_, t)| TextGen::adapt_sentence(t, &allowed, shift).is_some()).count();
            ui.label(format!(
                "{} · {} Sätze vorrätig",
                if self.claude_status.is_empty() { "bereit" } else { &self.claude_status },
                usable,
            ));
            ui.end_row();
            ui.label("Monatslimit");
            ui.horizontal(|ui| {
                if ui
                    .add(egui::DragValue::new(&mut self.claude_budget).range(0.0..=100.0).speed(0.05).max_decimals(2).suffix(" $"))
                    .changed()
                {
                    self.store.set("claude_budget", self.claude_budget);
                    self.claude_next_try = Instant::now();
                }
                ui.label(
                    egui::RichText::new(format!(
                        "diesen Monat {} verbraucht · Details unter Statistik",
                        claude::fmt_usd(self.month_cost())
                    ))
                    .color(MUTED),
                );
            });
            ui.end_row();
        });
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(
                "Gesendet werden nur die freigeschalteten Zeichen und deine schwachen Buchstaben/Buchstabenfolgen – nie, was du tippst. \
                 Sätze werden im Hintergrund auf Vorrat geholt (je 20), lokal geprüft und offline zwischengespeichert; ohne Internet \
                 läuft alles wie bisher. Der Schlüssel liegt in der Windows-Anmeldeinformationsverwaltung, nicht in der Datenbank.",
            )
            .color(MUTED),
        );
    }

    // ------------------------------------------------------------------ drawing

    fn draw_text(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let painter = ui.painter_at(rect);
        let font = FontId::monospace(36.0);
        let cw = painter.layout_no_wrap("M".into(), font.clone(), ACCENT).size().x;
        let row_h = 60.0;

        // Smoothly slide towards the cursor position.
        let target = self.typing.pos as f32;
        let dt = ui.input(|i| i.stable_dt).clamp(0.001, 0.05);
        self.scroll += (target - self.scroll) * (1.0 - (-dt * 20.0).exp());
        if (target - self.scroll).abs() > 0.01 {
            ui.ctx().request_repaint();
        } else {
            self.scroll = target;
        }

        // The band is centred: VIEW_BEHIND typed chars on the left, VIEW_AHEAD on the right.
        let caret_x = rect.center().x - (VIEW_AHEAD as f32 - VIEW_BEHIND) / 2.0 * cw;
        let y = rect.top() + 24.0;
        let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
        let pos = self.typing.pos;
        let wrong = self.typing.wrong_here;

        // caret guide line
        painter.line_segment(
            [pos2(caret_x, y - 6.0), pos2(caret_x, y + row_h - 2.0)],
            Stroke::new(1.0, mix(BG3, BG, 0.3)),
        );
        for (i, &c) in self.typing.text.iter().enumerate() {
            let d = i as f32 - self.scroll; // distance from the caret in characters
            if d < -VIEW_BEHIND - 1.0 || d > VIEW_AHEAD as f32 {
                continue;
            }
            let x = caret_x + d * cw;
            let cell = Rect::from_min_size(pos2(x, y), vec2(cw, row_h - 8.0));
            let mut color = match self.typing.marks[i] {
                Mark::Ok => MUTED,
                Mark::Corrected => AMBER,
                Mark::Pending => ACCENT,
            };
            if d < 0.0 {
                // typed text fades out to the left
                let t = smooth((-d / VIEW_BEHIND).clamp(0.0, 1.0));
                color = mix(color, BG, 0.25 + 0.75 * t);
            }
            let fade_start = VIEW_AHEAD as f32 - FADE_AHEAD;
            if d > fade_start {
                // upcoming text fades in from the right edge - the band looks endless
                let t = smooth(((d - fade_start) / FADE_AHEAD).clamp(0.0, 1.0));
                color = mix(color, BG, t);
            }
            if i == pos {
                let bg = if wrong { mix(ERR, BG, 0.75) } else { BG3 };
                painter.rect_filled(cell.expand2(vec2(1.0, 0.0)), 4.0, bg);
                painter.line_segment(
                    [pos2(cell.left() + 2.0, cell.bottom() - 2.0), pos2(cell.right() - 2.0, cell.bottom() - 2.0)],
                    Stroke::new(3.0, if wrong { ERR } else { ACCENT }),
                );
                if wrong {
                    color = ERR;
                }
            }
            if c == ' ' {
                if i == pos || self.typing.marks[i] == Mark::Corrected {
                    painter.circle_filled(cell.center(), 2.5, color);
                }
            } else {
                painter.text(cell.center(), Align2::CENTER_CENTER, c, font.clone(), color);
            }
        }
        // Wrong key hint
        if let (true, Some(w)) = (self.typing.wrong_here, self.typing.last_wrong) {
            let exp = self.typing.expected().unwrap_or(' ');
            let show = |c: char| if c == ' ' { "Leertaste".to_string() } else { format!("„{c}“") };
            let finger = keymap().finger_for_char(exp).map(|f| f.name()).unwrap_or("");
            painter.text(
                pos2(caret_x, y + row_h + 8.0),
                Align2::CENTER_TOP,
                if self.typing.follow_count > 0 {
                    format!(
                        "{} getippt – erwartet {} ({finger}) · {} weitergetippt, nicht gewertet – hier weitermachen",
                        show(w),
                        show(exp),
                        self.typing.follow_count
                    )
                } else {
                    format!("{} getippt – erwartet {} ({finger})", show(w), show(exp))
                },
                FontId::proportional(16.0),
                ERR,
            );
        }
    }

    fn draw_keyboard(&self, ui: &mut egui::Ui, rect: Rect, heat: bool) {
        let km = keymap();
        let painter = ui.painter_at(rect);
        let u = ((rect.width() - 20.0) / 15.0).min((rect.height() - 10.0) / 5.0).min(58.0);
        let gap = (u * 0.08).max(3.0);
        let kb_w = 15.0 * u;
        let origin = pos2(rect.center().x - kb_w / 2.0, rect.top() + (rect.height() - 5.0 * u) / 2.0);
        let (allowed, shift_ok) = self.allowed();
        let now = Instant::now();

        // Which keys does the next character need?
        let mut next_keys: HashSet<u16> = HashSet::new();
        if !heat {
            if let Some(exp) = self.typing.expected() {
                if let Some(strokes) = km.strokes(exp) {
                    let s = strokes[0];
                    next_keys.insert(s.sc);
                    if s.shift {
                        let left = km.key(s.sc).map(|k| k.finger.is_left()).unwrap_or(false);
                        next_keys.insert(if left { 0x36 } else { 0x2A });
                    }
                    if s.altgr {
                        next_keys.insert(0xE038);
                    }
                    if strokes.len() > 1 {
                        next_keys.insert(0x39);
                    }
                }
            }
        }
        let any_altgr = allowed.iter().any(|c| km.strokes(*c).is_some_and(|s| s[0].altgr));

        for (idx, key) in km.keys.iter().enumerate() {
            let x = origin.x + key.x * u;
            let y = origin.y + key.row as f32 * u;
            let mut r = Rect::from_min_size(pos2(x + gap / 2.0, y + gap / 2.0), vec2(key.w * u - gap, u - gap));
            // ISO Enter: the second-row piece is extended upward to join the first-row piece.
            let is_enter_lower = key.sc == 0x1C && key.row == 2;
            if is_enter_lower {
                r.min.y -= gap + 1.0;
            }
            let base_char = match key.base {
                Out::Ch(c) | Out::Dead(c) => Some(c),
                Out::None => None,
            };
            let unlocked = match key.kind {
                Kind::Char => base_char.is_some_and(|c| allowed.contains(&c))
                    || [key.shift, key.altgr].iter().any(|o| matches!(o, Out::Ch(c) | Out::Dead(c) if allowed.contains(c))),
                Kind::LShift | Kind::RShift => shift_ok,
                Kind::AltGr => any_altgr,
                _ => false,
            };
            let fc = finger_color(key.finger);
            let mut fill = if heat {
                match base_char {
                    Some(c) if self.model.key_seen(c) >= 10 => {
                        let w = (self.model.key_weakness(c, self.target_wpm) / 2.0).clamp(0.0, 1.0) as f32;
                        if w < 0.5 { mix(GOOD, Color32::from_rgb(0xF2, 0xD0, 0x4A), w * 2.0) } else { mix(Color32::from_rgb(0xF2, 0xD0, 0x4A), ERR, (w - 0.5) * 2.0) }
                    }
                    _ => BG2,
                }
            } else if unlocked {
                mix(fc, BG, 0.35)
            } else if matches!(key.kind, Kind::Char | Kind::LShift | Kind::RShift | Kind::AltGr) {
                mix(fc, BG, 0.85)
            } else {
                BG2
            };
            let is_next = next_keys.contains(&key.sc);
            if is_next {
                fill = mix(fc, ACCENT, 0.25);
            }
            if let Some((t, ok)) = self.flashes.get(&key.sc) {
                let age = now.saturating_duration_since(*t).as_secs_f32();
                let dur = if *ok { 0.12 } else { 0.35 };
                if age < dur {
                    let k = 1.0 - age / dur;
                    fill = mix(fill, if *ok { ACCENT } else { ERR }, 0.75 * k);
                }
            }
            painter.rect_filled(r, CornerRadius::same(6), fill);
            if is_next {
                painter.rect_stroke(r, CornerRadius::same(6), Stroke::new(3.0, ACCENT), StrokeKind::Outside);
            }
            if is_enter_lower {
                continue;
            }
            let bright = (fill.r() as u32 + fill.g() as u32 + fill.b() as u32) > 330;
            let text_col = if bright { Color32::from_rgb(0x14, 0x16, 0x1C) } else { mix(ACCENT, fill, 0.35) };
            let label_size = if key.label.chars().count() > 1 { u * 0.24 } else { u * 0.40 };
            painter.text(r.center(), Align2::CENTER_CENTER, key.label, FontId::proportional(label_size), text_col);
            if key.sc == 0x21 || key.sc == 0x24 {
                let c = r.center() + vec2(0.0, u * 0.30);
                painter.line_segment([c - vec2(u * 0.12, 0.0), c + vec2(u * 0.12, 0.0)], Stroke::new(2.5, text_col));
            }
            let _ = idx;
        }
    }

    fn status_bar(&self, ui: &mut egui::Ui) {
        let rd = model::readiness(&self.model, self.stage, self.target_wpm);
        let today_min = self.today_minutes();
        let streak = storage::streak(&self.days, self.goal_min, &storage::today())
            + if today_min >= self.goal_min && !self.days.iter().any(|d| d.date == storage::today() && d.active_ms / 60000.0 >= self.goal_min) {
                1
            } else {
                0
            };
        ui.horizontal(|ui| {
            let t = &self.typing;
            let sep = |ui: &mut egui::Ui| {
                ui.label(egui::RichText::new("·").color(DIM));
            };
            ui.label(format!("Tempo {:.0} WPM", t.wpm()));
            sep(ui);
            ui.label(format!("Genauigkeit {:.1} %", t.accuracy_recent() * 100.0))
                .on_hover_text(format!(
                    "Über die letzten 200 Anschläge. Ganze Sitzung: {:.1} %",
                    t.accuracy() * 100.0
                ));
            sep(ui);
            let goal_col = if today_min >= self.goal_min { GOOD } else { MUTED };
            ui.label(egui::RichText::new(format!("Heute {:.1} / {:.0} min", today_min, self.goal_min)).color(goal_col));
            sep(ui);
            ui.label(format!("Serie {streak} {}", if streak == 1 { "Tag" } else { "Tage" }));
            sep(ui);
            ui.label(format!("Stufe {}/{}", self.stage, STAGES.len()));
            if !self.stream_hint.is_empty() {
                sep(ui);
                ui.label(egui::RichText::new(self.stream_hint).color(MUTED));
            }
            let (allowed, _) = self.allowed();
            let focus: Vec<String> = self
                .model
                .weakest(&allowed, self.target_wpm, 3)
                .into_iter()
                .filter(|(_, w)| *w >= 0.5)
                .map(|(c, _)| format!("„{c}“"))
                .collect();
            if !focus.is_empty() {
                sep(ui);
                ui.label(egui::RichText::new(format!("Übt gezielt: {}", focus.join(" "))).color(AMBER));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.stage >= STAGES.len() {
                    ui.label(egui::RichText::new("Alle Tasten freigeschaltet").color(GOOD));
                } else if let Some((c, why)) = rd.blocker {
                    let c = if c == ' ' { "Leertaste".to_string() } else { c.to_string() };
                    ui.label(
                        egui::RichText::new(format!("Nächste Taste ({}) nach: „{c}“ {why}", model::stage_label(self.stage)))
                            .color(MUTED),
                    );
                } else {
                    ui.label(egui::RichText::new("Bereit für die nächste Taste – Zeile beenden").color(GOOD));
                }
            });
        });
    }

    fn overlay(&self, ctx: &egui::Context, rect: Rect) {
        let msg = if !self.capture.ok {
            Some((
                "Tastatur-Erfassung nicht verfügbar".to_string(),
                self.capture.error.clone().unwrap_or_default(),
            ))
        } else if !self.layout_ok {
            Some((
                "Tastaturlayout ist nicht Deutsch (QWERTZ)".to_string(),
                format!("Bitte mit Win+Leertaste auf „Deutsch“ umschalten. Aktuell: {:08X}. Es wird nichts gewertet.", self.hkl),
            ))
        } else if self.caps {
            Some(("Feststelltaste ist aktiv".to_string(), "Bitte die Feststelltaste ausschalten. Bis dahin wird nichts gewertet.".to_string()))
        } else if !self.focused {
            Some(("Pausiert".to_string(), "Klicke in das Fenster, um weiterzutippen.".to_string()))
        } else {
            None
        };
        let Some((title, body)) = msg else { return };
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("overlay")));
        painter.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(0x14, 0x16, 0x1C, 215));
        let box_r = Rect::from_center_size(rect.center(), vec2(620.0, 130.0));
        painter.rect_filled(box_r, 10.0, BG2);
        painter.rect_stroke(box_r, 10.0, Stroke::new(1.5, if title == "Pausiert" { MUTED } else { AMBER }), StrokeKind::Inside);
        painter.text(box_r.center() - vec2(0.0, 22.0), Align2::CENTER_CENTER, title, FontId::proportional(26.0), ACCENT);
        painter.text(box_r.center() + vec2(0.0, 24.0), Align2::CENTER_CENTER, body, FontId::proportional(15.0), MUTED);
    }

    fn practice(&mut self, ui: &mut egui::Ui) {
        let full = ui.available_rect_before_wrap();
        ui.allocate_rect(full, egui::Sense::hover());
        let mut y = full.top() + 8.0;
        if let Some((text, t)) = &self.banner {
            if t.elapsed() < Duration::from_secs(12) {
                let r = Rect::from_min_size(pos2(full.left() + 20.0, y), vec2(full.width() - 40.0, 34.0));
                ui.painter().rect_filled(r, 6.0, mix(GOOD, BG, 0.75));
                ui.painter().text(r.center(), Align2::CENTER_CENTER, text, FontId::proportional(16.0), ACCENT);
                ui.ctx().request_repaint_after(Duration::from_millis(500));
            }
        }
        y += 40.0;
        let text_h = 60.0 * 2.0 + 60.0;
        let text_rect = Rect::from_min_size(pos2(full.left(), y), vec2(full.width(), text_h));
        self.draw_text(ui, text_rect);
        let kb_rect = Rect::from_min_max(pos2(full.left(), text_rect.bottom()), full.max);
        self.draw_keyboard(ui, kb_rect, false);
    }

    fn stats(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.add_space(8.0);
            ui.heading("Statistik");
            ui.add_space(6.0);
            let total: i64 = self.days.iter().map(|d| d.chars).sum();
            let mins: f64 = self.days.iter().map(|d| d.active_ms).sum::<f64>() / 60000.0;
            ui.label(format!(
                "Insgesamt {} Zeichen in {:.0} Minuten · {} Übungstage · Stufe {}/{} · Zielgeschwindigkeit {:.0} WPM",
                total,
                mins,
                self.days.len(),
                self.stage,
                STAGES.len(),
                self.target_wpm
            ));
            ui.add_space(10.0);

            let w = (ui.available_width() - 20.0) / 2.0;
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label("Tempo je Sitzung (WPM)");
                    let pts: Vec<[f64; 2]> = self
                        .sessions
                        .iter()
                        .enumerate()
                        .filter(|(_, s)| s.2 > 2000.0)
                        .map(|(i, s)| [i as f64 + 1.0, s.0 as f64 / 5.0 / (s.2 / 60000.0)])
                        .collect();
                    let target = self.target_wpm;
                    let n = pts.len().max(2) as f64;
                    egui_plot::Plot::new("wpm").width(w).height(200.0).include_y(0.0).allow_drag(false).allow_zoom(false).allow_scroll(false).show(ui, |p| {
                        p.line(egui_plot::Line::new("WPM", pts).color(Color32::from_rgb(0x4F, 0xA8, 0xF0)).width(2.0));
                        p.line(egui_plot::Line::new("Ziel", vec![[1.0, target], [n, target]]).color(DIM));
                    });
                });
                ui.vertical(|ui| {
                    ui.label("Genauigkeit je Sitzung (%)");
                    let pts: Vec<[f64; 2]> = self
                        .sessions
                        .iter()
                        .enumerate()
                        .map(|(i, s)| [i as f64 + 1.0, 100.0 * s.0 as f64 / (s.0 + s.1).max(1) as f64])
                        .collect();
                    egui_plot::Plot::new("acc").width(w).height(200.0).include_y(80.0).include_y(100.0).allow_drag(false).allow_zoom(false).allow_scroll(false).show(ui, |p| {
                        p.line(egui_plot::Line::new("Genauigkeit", pts).color(GOOD).width(2.0));
                    });
                });
            });

            ui.add_space(6.0);
            let recent: Vec<String> = self
                .days
                .iter()
                .rev()
                .take(7)
                .map(|d| format!("{}: {:.0} WPM, {:.1} %, {:.0} min", &d.date[5..], d.wpm(), d.accuracy() * 100.0, d.active_ms / 60000.0))
                .collect();
            if !recent.is_empty() {
                ui.label(egui::RichText::new(format!("Letzte Tage – {}", recent.join("  ·  "))).color(MUTED));
            }
            ui.add_space(14.0);
            ui.label("Schwächen-Karte (grün = sitzt, rot = üben)");
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 300.0), egui::Sense::hover());
            self.draw_keyboard(ui, r, true);

            ui.add_space(10.0);
            let (allowed, _) = self.allowed();
            ui.columns(3, |cols| {
                cols[0].strong("Schwächste Tasten");
                for (c, wk) in self.model.weakest(&allowed, self.target_wpm, 10) {
                    cols[0].label(format!(
                        "„{}“  Fehler {:.0} %  ·  {:.0} WPM  ·  Schwäche {:.2}",
                        c,
                        self.model.key_err_rate(c) * 100.0,
                        self.model.key_wpm(c).unwrap_or(0.0),
                        wk
                    ));
                }
                cols[1].strong("Problem-Kombinationen");
                for ((a, b), wk) in self.model.top_bigrams(8) {
                    cols[1].label(format!("„{a}{b}“  Schwäche {wk:.2}").replace(' ', "\u{00A0}").replace("\u{00A0}\u{00A0}", "  "));
                }
                for ((a, b, c), wk) in self.model.top_trigrams(5) {
                    cols[1].label(format!("„{a}{b}{c}“  Schwäche {wk:.2}"));
                }
                cols[2].strong("Verwechslungen");
                for ((e, t), n) in self.model.top_confusions(8) {
                    cols[2].label(format!("„{t}“ statt „{e}“  ({n:.0}×)"));
                }
                cols[2].add_space(8.0);
                cols[2].strong("Fehlerarten");
                let mut cl: Vec<_> = self.model.classes.iter().collect();
                cl.sort_by(|a, b| b.1.cmp(a.1));
                for (k, n) in cl {
                    cols[2].label(format!("{}: {n}", k.name()));
                }
            });

            // error context of the weakest key (only here, never during practice)
            if let Some(text) =
                self.model.weakest(&allowed, self.target_wpm, 1).first().and_then(|(c, _)| self.model.context_explanation(*c))
            {
                ui.add_space(10.0);
                ui.strong("Fehlerkontext");
                ui.label(text);
            }

            ui.add_space(10.0);
            self.cost_view(ui);

            ui.add_space(10.0);
            ui.strong("Freischaltung");
            ui.label(format!(
                "Eine neue Taste kommt hinzu, wenn jedes bisherige Zeichen mindestens {} Anschläge hat, die obere Schranke seiner Fehlerquote über etwa die letzten 100 Male höchstens 8 % beträgt und es {}mindestens {:.0} WPM (70 % des Ziels) erreicht.",
                model::min_samples('a'),
                if self.model.mode() == WeaknessModel::V2 { "innerhalb von Wörtern " } else { "" },
                self.target_wpm * 0.7
            ));
            let rd = model::readiness(&self.model, self.stage, self.target_wpm);
            if let Some((c, why)) = rd.blocker {
                ui.label(format!("Woran es gerade hängt: „{c}“ – {why}"));
            }
        });
    }

    fn settings(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.heading("Einstellungen");
        ui.add_space(10.0);
        egui::Grid::new("settings").num_columns(2).spacing([20.0, 14.0]).show(ui, |ui| {
            ui.label("Zielgeschwindigkeit");
            if ui.add(egui::Slider::new(&mut self.target_wpm, 10.0..=100.0).suffix(" WPM").step_by(1.0)).changed() {
                self.store.set("target_wpm", self.target_wpm);
            }
            ui.end_row();
            ui.label("Tagesziel");
            if ui.add(egui::Slider::new(&mut self.goal_min, 1.0..=60.0).suffix(" min").step_by(1.0)).changed() {
                self.store.set("goal_min", self.goal_min);
            }
            ui.end_row();
            ui.label("Freigeschaltete Stufen");
            let mut st = self.stage;
            ui.horizontal(|ui| {
                if ui.add(egui::Slider::new(&mut st, 1..=STAGES.len())).changed() {
                    self.set_stage(st);
                }
                ui.label(egui::RichText::new(format!("zuletzt: {}", model::stage_label(self.stage - 1))).color(MUTED));
            });
            ui.end_row();
            ui.label("Schwächenmodell");
            let mut mode = self.model.mode();
            ui.horizontal(|ui| {
                ui.selectable_value(&mut mode, WeaknessModel::V2, "neu (lernend)");
                ui.selectable_value(&mut mode, WeaknessModel::Legacy, "alt");
            });
            if mode != self.model.mode() {
                self.set_weakness_model(mode);
            }
            ui.end_row();
            ui.label("Daten");
            ui.label(egui::RichText::new(self.store.path.display().to_string()).color(MUTED));
            ui.end_row();
        });
        ui.add_space(14.0);
        ui.label(
            egui::RichText::new(
                "Wer schon einige Tasten blind beherrscht, kann hier Stufen überspringen. Die Erfassung wertet nur Anschläge, \
                 während dieses Fenster aktiv ist; getippter Inhalt verlässt den Rechner nie.",
            )
            .color(MUTED),
        );
        self.claude_settings(ui);
    }

    fn diagnostics(&mut self, ctx: &egui::Context) {
        let mut open = self.diag;
        egui::Window::new("Diagnose (F12)").open(&mut open).default_width(520.0).show(ctx, |ui| {
            ui.label(format!(
                "Erfassung: {}   ·   Layout {:08X} {}   ·   Feststelltaste {}",
                if self.capture.ok { "Raw Input aktiv" } else { "FEHLER" },
                self.hkl,
                if self.layout_ok { "(Deutsch)" } else { "(nicht Deutsch!)" },
                if self.caps { "AN" } else { "aus" }
            ));
            let mut lags: Vec<f32> = self.lags.iter().copied().collect();
            lags.sort_by(|a, b| a.total_cmp(b));
            if !lags.is_empty() {
                let p = |q: f32| lags[((lags.len() - 1) as f32 * q) as usize];
                ui.label(format!(
                    "Verzögerung Erfassung→Auswertung: min {:.2} ms · Median {:.2} ms · p95 {:.2} ms ({} Ereignisse)",
                    p(0.0),
                    p(0.5),
                    p(0.95),
                    lags.len()
                ));
                ui.label(egui::RichText::new("Zeitstempel werden im Erfassungs-Thread gesetzt – diese Verzögerung verfälscht die Messung nicht.").color(MUTED));
            }
            ui.add_space(6.0);
            ui.label("Abstände zwischen Anschlägen (ms)");
            let mut bins = vec![0u32; 20];
            for &d in &self.intervals {
                bins[((d / 50.0) as usize).min(19)] += 1;
            }
            let bars: Vec<egui_plot::Bar> = bins.iter().enumerate().map(|(i, &n)| egui_plot::Bar::new(i as f64 * 50.0 + 25.0, n as f64).width(45.0)).collect();
            egui_plot::Plot::new("hist").height(140.0).allow_drag(false).allow_zoom(false).allow_scroll(false).show(ui, |p| {
                p.bar_chart(egui_plot::BarChart::new("Abstände", bars).color(Color32::from_rgb(0x4F, 0xA8, 0xF0)));
            });
            ui.add_space(6.0);
            ui.label("Letzte Ereignisse");
            egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                egui::Grid::new("ev").striped(true).show(ui, |ui| {
                    for e in self.diag_events.iter().rev() {
                        let label = keymap().key(e.sc).map(|k| if k.label.is_empty() { "Leertaste" } else { k.label }).unwrap_or("?");
                        ui.monospace(format!("{:04X}", e.sc));
                        ui.label(label);
                        ui.label(if e.down { if e.repeat { "Wiederh." } else { "runter" } } else { "hoch" });
                        ui.monospace(format!("+{:.1} ms", e.dt_ms));
                        ui.end_row();
                    }
                });
            });
        });
        self.diag = open;
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // System state checks (cheap, 4x per second).
        if self.last_check.elapsed() > Duration::from_millis(250) {
            self.last_check = Instant::now();
            self.caps = input::caps_lock_on();
            let (ok, hkl) = input::german_layout();
            self.layout_ok = ok;
            self.hkl = hkl;
            ctx.request_repaint_after(Duration::from_millis(300));
        }
        self.focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        let blocked = self.caps || !self.layout_ok || !self.focused;
        if blocked && !self.blocked_prev {
            self.typing.reset_modifiers();
        }
        self.blocked_prev = blocked;
        if ctx.input(|i| i.key_pressed(egui::Key::F12)) {
            self.diag = !self.diag;
        }

        while let Ok(ev) = self.capture.rx.try_recv() {
            self.handle_event(ev);
        }
        self.claude_tick();
        if self.flashes.values().any(|(t, _)| t.elapsed() < Duration::from_millis(400)) {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        self.flashes.retain(|_, (t, _)| t.elapsed() < Duration::from_secs(1));

        egui::Panel::top("top").exact_size(46.0).frame(egui::Frame::new().fill(BG2).inner_margin(egui::Margin::symmetric(14, 8))).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Tippen").size(20.0).strong().color(ACCENT));
                ui.add_space(16.0);
                let prev = self.view;
                ui.selectable_value(&mut self.view, View::Practice, "Üben");
                ui.selectable_value(&mut self.view, View::Stats, "Statistik");
                ui.selectable_value(&mut self.view, View::Settings, "Einstellungen");
                if prev != self.view {
                    self.typing.reset_modifiers();
                    if self.view == View::Stats {
                        self.flush();
                        self.days = self.store.days();
                        self.sessions = self.store.sessions(200);
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.selectable_label(self.diag, "Diagnose (F12)").clicked() {
                        self.diag = !self.diag;
                    }
                });
            });
        });
        egui::Panel::bottom("status").exact_size(34.0).frame(egui::Frame::new().fill(BG2).inner_margin(egui::Margin::symmetric(14, 7))).show(ui, |ui| {
            self.status_bar(ui);
        });
        egui::CentralPanel::default().frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin::symmetric(16, 8))).show(ui, |ui| match self.view {
            View::Practice => self.practice(ui),
            View::Stats => self.stats(ui),
            View::Settings => self.settings(ui),
        });
        if self.diag {
            self.diagnostics(&ctx);
        }
        if self.view == View::Practice {
            self.overlay(&ctx, ctx.content_rect());
        }
    }

    fn on_exit(&mut self) {
        self.flush();
    }
}

#[allow(dead_code)]
fn _unused(_: Pos2, _: Vec2) {}

fn key_status() -> String {
    if claude::has_stored_key() {
        "Schlüssel ist im Windows-Tresor gespeichert.".into()
    } else if claude::env_key_present() {
        "Kein gespeicherter Schlüssel – ANTHROPIC_API_KEY aus der Umgebung wird verwendet.".into()
    } else {
        "Kein Schlüssel. Alternativ einmal `ant auth login` im Terminal ausführen (Browser-Anmeldung).".into()
    }
}
