//! SQLite persistence in %APPDATA%\tippen\tippen.db. The keystroke log is the ground truth;
//! the model is rebuilt from it on start.

use crate::model::Obs;
use rusqlite::{Connection, OptionalExtension, params};
use std::path::PathBuf;

pub struct Store {
    conn: Connection,
    pub path: PathBuf,
}

#[derive(Clone, Debug, Default)]
pub struct DayRow {
    pub date: String,
    pub chars: i64,
    pub errors: i64,
    pub active_ms: f64,
}

impl DayRow {
    pub fn wpm(&self) -> f64 {
        if self.active_ms < 1000.0 { 0.0 } else { self.chars as f64 / 5.0 / (self.active_ms / 60000.0) }
    }
    pub fn accuracy(&self) -> f64 {
        let t = self.chars + self.errors;
        if t == 0 { 1.0 } else { self.chars as f64 / t as f64 }
    }
}

#[derive(Clone, Debug)]
pub struct UsageRow {
    pub time: String,
    pub date: String,
    pub model: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub sentences: u32,
    pub kept: u32,
}

impl UsageRow {
    pub fn cost(&self) -> Option<f64> {
        crate::claude::cost_usd(&self.model, self.input_tokens, self.output_tokens)
    }
}

pub fn today() -> String {
    jiff::ZonedDateTime::now().date().to_string()
}

impl Store {
    pub fn open() -> rusqlite::Result<Store> {
        let dir = directories::ProjectDirs::from("", "", "tippen")
            .map(|d| d.data_dir().to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."));
        let _ = std::fs::create_dir_all(&dir);
        // TIPPEN_DB overrides the location (used for testing without touching real data).
        let path = std::env::var_os("TIPPEN_DB").map(PathBuf::from).unwrap_or_else(|| dir.join("tippen.db"));
        let conn = Connection::open(&path)?;
        Self::init(conn, path)
    }

    #[cfg(test)]
    pub fn memory() -> Store {
        Self::init(Connection::open_in_memory().unwrap(), PathBuf::new()).unwrap()
    }

    /// Opens an existing DB read-only, without creating tables or changing pragmas (evaluation
    /// tests replay a copy of real data). The DB file is not written, but SQLite may still
    /// create `-shm`/`-wal` sidecars next to a WAL-mode file.
    #[cfg(test)]
    pub fn open_read_only(path: &std::path::Path) -> rusqlite::Result<Store> {
        let conn = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        Ok(Store { conn, path: path.to_path_buf() })
    }

    fn init(conn: Connection, path: PathBuf) -> rusqlite::Result<Store> {
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA synchronous=NORMAL;
             CREATE TABLE IF NOT EXISTS session (
                id INTEGER PRIMARY KEY,
                started TEXT NOT NULL,
                local_date TEXT NOT NULL,
                chars INTEGER NOT NULL DEFAULT 0,
                errors INTEGER NOT NULL DEFAULT 0,
                active_ms REAL NOT NULL DEFAULT 0
             );
             CREATE TABLE IF NOT EXISTS keystroke (
                id INTEGER PRIMARY KEY,
                session_id INTEGER NOT NULL,
                t_ms REAL NOT NULL,
                expected TEXT NOT NULL,
                typed TEXT,
                sc INTEGER NOT NULL,
                correct INTEGER NOT NULL,
                first_try INTEGER NOT NULL,
                latency_ms REAL,
                prev TEXT,
                prev2 TEXT,
                next TEXT
             );
             CREATE INDEX IF NOT EXISTS keystroke_session ON keystroke(session_id);
             CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS claude_sentence (id INTEGER PRIMARY KEY, text TEXT NOT NULL, created TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS claude_usage (
                id INTEGER PRIMARY KEY,
                ts TEXT NOT NULL,
                local_date TEXT NOT NULL,
                model TEXT NOT NULL,
                input_tokens INTEGER NOT NULL,
                output_tokens INTEGER NOT NULL,
                sentences INTEGER NOT NULL,
                kept INTEGER NOT NULL
             );",
        )?;
        Ok(Store { conn, path })
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.conn
            .query_row("SELECT value FROM settings WHERE key=?1", params![key], |r| r.get(0))
            .optional()
            .ok()
            .flatten()
    }

    pub fn get_f64(&self, key: &str, default: f64) -> f64 {
        self.get(key).and_then(|v| v.parse().ok()).unwrap_or(default)
    }

    pub fn set(&self, key: &str, value: impl ToString) {
        let _ = self.conn.execute(
            "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, value.to_string()],
        );
    }

    pub fn add_usage(&self, model: &str, input_tokens: u64, output_tokens: u64, sentences: usize, kept: usize) -> UsageRow {
        let now = jiff::ZonedDateTime::now();
        let row = UsageRow {
            time: format!("{:02}:{:02}", now.hour(), now.minute()),
            date: today(),
            model: model.to_string(),
            input_tokens,
            output_tokens,
            sentences: sentences as u32,
            kept: kept as u32,
        };
        let _ = self.conn.execute(
            "INSERT INTO claude_usage(ts, local_date, model, input_tokens, output_tokens, sentences, kept) VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![now.to_string(), row.date, row.model, input_tokens as i64, output_tokens as i64, sentences as i64, kept as i64],
        );
        row
    }

    pub fn usage(&self) -> Vec<UsageRow> {
        let Ok(mut st) = self.conn.prepare(
            "SELECT ts, local_date, model, input_tokens, output_tokens, sentences, kept FROM claude_usage ORDER BY id",
        ) else {
            return vec![];
        };
        st.query_map([], |r| {
            let ts: String = r.get(0)?;
            let time = ts.get(11..16).unwrap_or("").to_string();
            Ok(UsageRow {
                time,
                date: r.get(1)?,
                model: r.get(2)?,
                input_tokens: r.get::<_, i64>(3)? as u64,
                output_tokens: r.get::<_, i64>(4)? as u64,
                sentences: r.get::<_, i64>(5)? as u32,
                kept: r.get::<_, i64>(6)? as u32,
            })
        })
        .map(|it| it.filter_map(|x| x.ok()).collect())
        .unwrap_or_default()
    }

    /// Cached Claude sentences (prefetched, not yet used).
    pub fn add_sentences(&self, texts: &[String]) -> Vec<(i64, String)> {
        let now = jiff::ZonedDateTime::now().to_string();
        let mut out = Vec::new();
        for t in texts {
            if self.conn.execute("INSERT INTO claude_sentence(text, created) VALUES(?1, ?2)", params![t, now]).is_ok() {
                out.push((self.conn.last_insert_rowid(), t.clone()));
            }
        }
        out
    }

    pub fn claude_sentences(&self) -> Vec<(i64, String)> {
        let Ok(mut st) = self.conn.prepare("SELECT id, text FROM claude_sentence ORDER BY id") else { return vec![] };
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map(|it| it.filter_map(|x| x.ok()).collect())
            .unwrap_or_default()
    }

    pub fn delete_sentence(&self, id: i64) {
        let _ = self.conn.execute("DELETE FROM claude_sentence WHERE id=?1", params![id]);
    }

    pub fn new_session(&self) -> i64 {
        let started = jiff::ZonedDateTime::now().to_string();
        let _ = self.conn.execute(
            "INSERT INTO session(started, local_date) VALUES(?1, ?2)",
            params![started, today()],
        );
        self.conn.last_insert_rowid()
    }

    pub fn update_session(&self, id: i64, chars: i64, errors: i64, active_ms: f64) {
        let _ = self.conn.execute(
            "UPDATE session SET chars=?2, errors=?3, active_ms=?4 WHERE id=?1",
            params![id, chars, errors, active_ms],
        );
    }

    pub fn insert_obs(&mut self, obs: &[Obs]) {
        if obs.is_empty() {
            return;
        }
        let Ok(tx) = self.conn.transaction() else { return };
        {
            let Ok(mut st) = tx.prepare_cached(
                "INSERT INTO keystroke(session_id,t_ms,expected,typed,sc,correct,first_try,latency_ms,prev,prev2,next)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            ) else {
                return;
            };
            for o in obs {
                let s = |c: Option<char>| c.map(|c| c.to_string());
                let _ = st.execute(params![
                    o.session_id,
                    o.t_ms,
                    o.expected.to_string(),
                    s(o.typed),
                    o.sc as i64,
                    o.correct,
                    o.first_try,
                    o.latency_ms.map(|x| x as f64),
                    s(o.prev),
                    s(o.prev2),
                    s(o.next),
                ]);
            }
        }
        let _ = tx.commit();
    }

    pub fn all_obs(&self) -> Vec<Obs> {
        read_obs(&self.conn)
    }

    pub fn days(&self) -> Vec<DayRow> {
        let Ok(mut st) = self.conn.prepare(
            "SELECT local_date, SUM(chars), SUM(errors), SUM(active_ms) FROM session GROUP BY local_date ORDER BY local_date",
        ) else {
            return vec![];
        };
        st.query_map([], |r| Ok(DayRow { date: r.get(0)?, chars: r.get(1)?, errors: r.get(2)?, active_ms: r.get(3)? }))
            .map(|it| it.filter_map(|x| x.ok()).collect())
            .unwrap_or_default()
    }

    /// (chars, errors, active_ms) of finished sessions, newest last.
    pub fn sessions(&self, limit: usize) -> Vec<(i64, i64, f64)> {
        let Ok(mut st) = self.conn.prepare(
            "SELECT chars, errors, active_ms FROM (SELECT * FROM session WHERE chars > 20 ORDER BY id DESC LIMIT ?1) ORDER BY id",
        ) else {
            return vec![];
        };
        st.query_map(params![limit as i64], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map(|it| it.filter_map(|x| x.ok()).collect())
            .unwrap_or_default()
    }
}

/// The only SQL -> `Obs` mapping: every keystroke row in insertion (`id`) order. Shared by
/// `Store::all_obs` and the eval harness, which reads its own read-only connection.
pub fn read_obs(conn: &Connection) -> Vec<Obs> {
    let ch = |s: Option<String>| s.and_then(|s| s.chars().next());
    let Ok(mut st) = conn.prepare(
        "SELECT session_id,t_ms,expected,typed,sc,correct,first_try,latency_ms,prev,prev2,next FROM keystroke ORDER BY id",
    ) else {
        return vec![];
    };
    st.query_map([], |r| {
        Ok(Obs {
            session_id: r.get(0)?,
            t_ms: r.get(1)?,
            expected: ch(r.get(2)?).unwrap_or(' '),
            typed: ch(r.get(3)?),
            sc: r.get::<_, i64>(4)? as u16,
            correct: r.get(5)?,
            first_try: r.get(6)?,
            latency_ms: r.get::<_, Option<f64>>(7)?.map(|x| x as f32),
            prev: ch(r.get(8)?),
            prev2: ch(r.get(9)?),
            next: ch(r.get(10)?),
        })
    })
    .map(|it| it.filter_map(|x| x.ok()).collect())
    .unwrap_or_default()
}

/// Consecutive days (ending today, or yesterday if today's goal is not met yet) on which the
/// daily goal in minutes was reached.
pub fn streak(days: &[DayRow], goal_min: f64, today: &str) -> u32 {
    let met: std::collections::HashSet<&str> =
        days.iter().filter(|d| d.active_ms / 60000.0 >= goal_min).map(|d| d.date.as_str()).collect();
    let Ok(mut d) = today.parse::<jiff::civil::Date>() else { return 0 };
    if !met.contains(d.to_string().as_str()) {
        match d.yesterday() {
            Ok(y) => d = y,
            Err(_) => return 0,
        }
    }
    let mut n = 0;
    while met.contains(d.to_string().as_str()) {
        n += 1;
        match d.yesterday() {
            Ok(y) => d = y,
            Err(_) => break,
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_streak() {
        let mut s = Store::memory();
        let id = s.new_session();
        let o = Obs {
            session_id: id,
            t_ms: 12.5,
            expected: 'ä',
            typed: Some('a'),
            sc: 0x28,
            correct: false,
            first_try: false,
            latency_ms: None,
            prev: Some('l'),
            prev2: None,
            next: Some(' '),
        };
        s.insert_obs(&[o]);
        let back = s.all_obs();
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].expected, 'ä');
        assert_eq!(back[0].typed, Some('a'));
        s.set("x", 3.5);
        assert_eq!(s.get_f64("x", 0.0), 3.5);

        let d = |date: &str, min: f64| DayRow { date: date.into(), active_ms: min * 60000.0, ..Default::default() };
        let days = vec![d("2026-12-10", 12.0), d("2026-12-11", 10.0), d("2026-12-12", 15.0), d("2026-12-13", 2.0)];
        assert_eq!(streak(&days, 10.0, "2026-12-13"), 3);
        assert_eq!(streak(&days, 10.0, "2026-12-15"), 0);
        let days2 = vec![d("2026-03-28", 10.0), d("2026-03-29", 10.0), d("2026-03-30", 10.0)];
        assert_eq!(streak(&days2, 10.0, "2026-03-30"), 3); // across DST change
    }
}
