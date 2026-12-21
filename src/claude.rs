//! Optional Claude integration: fetches natural German practice sentences that weave in the
//! learner's current weak letters/combinations. Runs on a worker thread, never blocks typing,
//! and every returned sentence is re-validated locally against the unlocked character set.
//!
//! Privacy: only the allowed character set and the weak letters/letter pairs are sent - never
//! anything the user typed. The API key lives in the Windows Credential Manager (or the
//! ANTHROPIC_API_KEY environment variable), never in the database or logs.

use serde_json::{Value, json};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

pub const DEFAULT_MODEL: &str = "claude-opus-5-5";
const API_URL: &str = "https://api.anthropic.com/v1/messages";
const API_VERSION: &str = "2026-10-21";
const CRED_TARGET: &str = "tippen/anthropic-api-key";

/// List prices in USD per million tokens (input, output), as of 2026-11-03. Thinking tokens
/// are part of `output_tokens` and billed as output. The actual bill is in the Claude Console.
pub fn price_per_mtok(model: &str) -> Option<(f64, f64)> {
    Some(match model {
        "claude-fable-5-2" | "claude-mythos-5-2" => (8.0, 40.0),
        "claude-fable-5-1" | "claude-mythos-5-1" | "claude-fable-5" => (10.0, 50.0),
        "claude-opus-5-5" => (4.0, 20.0),
        "claude-opus-5" | "claude-opus-4-8" | "claude-opus-4-7" | "claude-opus-4-6" => (5.0, 25.0),
        "claude-sonnet-5-5" | "claude-sonnet-5" => (2.0, 10.0),
        "claude-sonnet-4-6" => (3.0, 15.0),
        "claude-haiku-5-5" => (0.10, 0.50),
        "claude-haiku-4-5" => (1.0, 5.0),
        _ => return None,
    })
}

pub fn cost_usd(model: &str, input_tokens: u64, output_tokens: u64) -> Option<f64> {
    price_per_mtok(model).map(|(i, o)| (input_tokens as f64 * i + output_tokens as f64 * o) / 1_000_000.0)
}

/// "0,0123 $" / "1,25 $"
pub fn fmt_usd(x: f64) -> String {
    let s = if x != 0.0 && x.abs() < 0.10 { format!("{x:.4}") } else { format!("{x:.2}") };
    format!("{} $", s.replace('.', ","))
}

#[derive(Clone, Debug)]
pub struct Request {
    pub model: String,
    pub allowed: String,
    pub shift: bool,
    pub focus_chars: Vec<char>,
    pub focus_pairs: Vec<String>,
    pub count: usize,
}

#[derive(Debug)]
pub enum Reply {
    Ok { sentences: Vec<String>, input_tokens: u64, output_tokens: u64, model: String },
    Err(String),
}

pub struct Worker {
    tx: Sender<Request>,
    pub rx: Receiver<Reply>,
}

impl Worker {
    pub fn start(ctx: egui::Context) -> Worker {
        let (tx, req_rx) = channel::<Request>();
        let (reply_tx, rx) = channel::<Reply>();
        std::thread::Builder::new()
            .name("tippen-claude".into())
            .spawn(move || {
                while let Ok(req) = req_rx.recv() {
                    let reply = match fetch(&req) {
                        Ok(r) => r,
                        Err(e) => Reply::Err(e),
                    };
                    let _ = reply_tx.send(reply);
                    ctx.request_repaint();
                }
            })
            .expect("spawn claude thread");
        Worker { tx, rx }
    }

    pub fn send(&self, req: Request) {
        let _ = self.tx.send(req);
    }
}

// ------------------------------------------------------------------ credentials

enum Auth {
    ApiKey(String),
    Bearer(String),
}

pub fn has_stored_key() -> bool {
    read_key().is_some()
}

pub fn env_key_present() -> bool {
    std::env::var("ANTHROPIC_API_KEY").is_ok_and(|v| !v.trim().is_empty())
}

fn resolve_auth() -> Option<Auth> {
    if let Some(k) = read_key() {
        return Some(Auth::ApiKey(k));
    }
    if let Ok(k) = std::env::var("ANTHROPIC_API_KEY") {
        if !k.trim().is_empty() {
            return Some(Auth::ApiKey(k.trim().to_string()));
        }
    }
    // Browser sign-in via the `ant` CLI (`ant auth login`): short-lived token.
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("ant")
        .args(["auth", "print-credentials", "--access-token"])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .output()
        .ok()?;
    let tok = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !tok.is_empty() && !tok.contains(char::is_whitespace)).then_some(Auth::Bearer(tok))
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn store_key(key: &str) -> Result<(), String> {
    use windows::Win32::Security::Credentials::*;
    use windows::core::PWSTR;
    let mut target = wide(CRED_TARGET);
    let mut user = wide("tippen");
    let mut blob: Vec<u8> = key.trim().as_bytes().to_vec();
    let cred = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_mut_ptr()),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        UserName: PWSTR(user.as_mut_ptr()),
        ..Default::default()
    };
    let r = unsafe { CredWriteW(&cred, 0) };
    blob.iter_mut().for_each(|b| *b = 0);
    r.map_err(|e| e.to_string())
}

pub fn delete_key() {
    use windows::Win32::Security::Credentials::*;
    let target = wide(CRED_TARGET);
    let _ = unsafe { CredDeleteW(windows::core::PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None) };
}

fn read_key() -> Option<String> {
    use windows::Win32::Security::Credentials::*;
    let target = wide(CRED_TARGET);
    let mut p: *mut CREDENTIALW = std::ptr::null_mut();
    unsafe {
        CredReadW(windows::core::PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None, &mut p).ok()?;
        let c = &*p;
        let bytes = std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec();
        CredFree(p as *const _);
        String::from_utf8(bytes).ok().filter(|s| !s.is_empty())
    }
}

// ------------------------------------------------------------------ request

fn prompt(req: &Request) -> String {
    let mut chars: Vec<char> = req.allowed.chars().filter(|c| *c != ' ').collect();
    chars.sort();
    let charset: String = chars.into_iter().collect();
    let focus_c: String = req.focus_chars.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(", ");
    let focus_p = req.focus_pairs.join(", ");
    format!(
        "Schreibe {n} kurze, natürliche deutsche Übungssätze für ein Zehnfinger-Tipptraining.\n\
         \n\
         Harte Regeln:\n\
         - Verwende AUSSCHLIESSLICH diese Zeichen plus Leerzeichen: {charset}\n\
         - Jedes andere Zeichen ist verboten – auch Ziffern, Anführungszeichen, Bindestriche oder Satzzeichen, die nicht in der Liste stehen.\n\
         {case}\
         - Aktuelle deutsche Rechtschreibung, grammatisch korrekt, alltagsnah und abwechslungsreich.\n\
         - 4 bis 12 Wörter pro Satz, keine Namen von realen Personen, keine Wiederholungen.\n\
         \n\
         Übungsschwerpunkt (möglichst oft, aber natürlich einbauen):\n\
         - Buchstaben: {fc}\n\
         - Buchstabenfolgen: {fp}\n\
         \n\
         Falls mit so wenigen Buchstaben kaum echte Sätze möglich sind, schreibe stattdessen kurze Folgen echter deutscher Wörter.",
        n = req.count,
        case = if req.shift {
            ""
        } else {
            "- Schreibe alles klein (Großbuchstaben sind noch nicht freigeschaltet).\n"
        },
        fc = if focus_c.is_empty() { "keine besonderen".to_string() } else { focus_c },
        fp = if focus_p.is_empty() { "keine besonderen".to_string() } else { focus_p },
    )
}

fn body(req: &Request) -> Value {
    json!({
        "model": req.model,
        "max_tokens": 16000,
        // Simple, short generation: low effort keeps it fast and cheap (thinking can't be
        // disabled on current models; effort is the control).
        "output_config": {
            "effort": "low",
            "format": {
                "type": "json_schema",
                "schema": {
                    "type": "object",
                    "properties": {
                        "sentences": { "type": "array", "items": { "type": "string" } }
                    },
                    "required": ["sentences"],
                    "additionalProperties": false
                }
            }
        },
        // If a safety classifier declines, let the API retry on a suitable fallback model.
        "fallbacks": "default",
        "messages": [{ "role": "user", "content": prompt(req) }]
    })
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(120)))
        .http_status_as_error(false)
        // Windows TLS (SChannel) with the Windows certificate store - also works behind
        // antivirus/proxy HTTPS inspection whose root certificate is installed in Windows.
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into()
}

fn fetch(req: &Request) -> Result<Reply, String> {
    let auth = resolve_auth().ok_or("Kein API-Schlüssel (Einstellungen) und keine Anmeldung über `ant auth login`")?;
    let mut r = agent()
        .post(API_URL)
        .header("content-type", "application/json")
        .header("anthropic-version", API_VERSION)
        .header("anthropic-beta", "server-side-fallback-2026-07-01");
    r = match &auth {
        Auth::ApiKey(k) => r.header("x-api-key", k),
        Auth::Bearer(t) => r.header("authorization", format!("Bearer {t}")),
    };
    let mut resp = r.send_json(body(req)).map_err(|e| format!("Verbindung fehlgeschlagen: {e}"))?;
    let status = resp.status().as_u16();
    let v: Value = resp.body_mut().read_json().map_err(|e| format!("Ungültige Antwort (HTTP {status}): {e}"))?;
    if status != 200 {
        let msg = v["error"]["message"].as_str().unwrap_or("unbekannter Fehler");
        return Err(format!("HTTP {status}: {msg}"));
    }
    parse(&v)
}

fn parse(v: &Value) -> Result<Reply, String> {
    match v["stop_reason"].as_str() {
        Some("refusal") => return Err("Anfrage wurde abgelehnt (refusal)".into()),
        Some("max_tokens") => return Err("Antwort abgeschnitten (max_tokens)".into()),
        _ => {}
    }
    let text: String = v["content"]
        .as_array()
        .map(|a| a.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect())
        .unwrap_or_default();
    let parsed: Value = serde_json::from_str(&text).map_err(|e| format!("JSON nicht lesbar: {e}"))?;
    let sentences = parsed["sentences"]
        .as_array()
        .map(|a| a.iter().filter_map(|s| s.as_str().map(normalize)).filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    Ok(Reply::Ok {
        sentences,
        input_tokens: v["usage"]["input_tokens"].as_u64().unwrap_or(0),
        output_tokens: v["usage"]["output_tokens"].as_u64().unwrap_or(0),
        model: v["model"].as_str().unwrap_or("").to_string(),
    })
}

/// Map typographic variants onto keys that exist on the keyboard and collapse whitespace.
/// Decomposed umlauts (a + U+0308) are recomposed.
pub fn normalize(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        let c = match c {
            '„' | '“' | '”' | '«' | '»' => '"',
            '‚' | '‘' | '’' => '\'',
            '–' | '—' | '‑' => '-',
            '\u{00A0}' | '\t' | '\n' => ' ',
            '…' => {
                out.push_str("...");
                continue;
            }
            c => c,
        };
        if chars.peek() == Some(&'\u{0308}') {
            chars.next();
            let composed = match c {
                'a' => 'ä',
                'o' => 'ö',
                'u' => 'ü',
                'A' => 'Ä',
                'O' => 'Ö',
                'U' => 'Ü',
                other => other,
            };
            out.push(composed);
            continue;
        }
        out.push(c);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_and_parse() {
        assert_eq!(normalize("„Hallo“ – sagte\u{00A0}er"), "\"Hallo\" - sagte er");
        assert_eq!(normalize("scho\u{0308}n"), "schön");
        let v = json!({
            "stop_reason": "end_turn",
            "model": "claude-opus-5-5",
            "content": [{"type": "thinking", "thinking": ""}, {"type": "text", "text": "{\"sentences\": [\"das ist gut\", \" \"]}"}],
            "usage": {"input_tokens": 10, "output_tokens": 20}
        });
        match parse(&v).unwrap() {
            Reply::Ok { sentences, output_tokens, .. } => {
                assert_eq!(sentences, vec!["das ist gut"]);
                assert_eq!(output_tokens, 20);
            }
            Reply::Err(e) => panic!("{e}"),
        }
        let refusal = json!({"stop_reason": "refusal", "content": []});
        assert!(parse(&refusal).is_err());
    }

    /// Network check (no credentials, free): TLS must work and the API must answer 401.
    #[test]
    #[ignore]
    fn tls_reaches_api() {
        let resp = agent()
            .get("https://api.anthropic.com/v1/models")
            .header("anthropic-version", API_VERSION)
            .call()
            .expect("TLS/Verbindung");
        assert_eq!(resp.status().as_u16(), 401);
    }

    #[test]
    fn pricing() {
        let c = cost_usd("claude-opus-5-5", 1_000_000, 100_000).unwrap();
        assert!((c - 6.0).abs() < 1e-9);
        assert!(cost_usd("claude-unknown", 1, 1).is_none());
        assert_eq!(fmt_usd(0.0123), "0,0123 $");
        assert_eq!(fmt_usd(1.254), "1,25 $");
    }

    #[test]
    fn body_has_no_sampling_params() {
        let req = Request {
            model: DEFAULT_MODEL.into(),
            allowed: "asdfjklö ".into(),
            shift: false,
            focus_chars: vec!['k'],
            focus_pairs: vec!["sk".into()],
            count: 20,
        };
        let b = body(&req);
        assert!(b.get("temperature").is_none() && b.get("top_p").is_none());
        assert!(prompt(&req).contains("adfjklsö") || prompt(&req).contains("adfjkls"));
    }
}
