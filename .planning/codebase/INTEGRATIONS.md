---
last_mapped_commit: e18fef0756c4013d40aca4f3056776377fab3bf8
last_mapped_at: 2026-12-23
---
# External Integrations

**Analysis Date:** 2026-12-23

The core app runs fully offline. The only network integration is the optional Claude API client in `src/claude.rs`; typing, text generation and the weakness model never wait on it (`AGENTS.md`).

## APIs & External Services

**Anthropic Claude Messages API (optional):**
- Purpose: generates short German practice sentences containing the learner's weak letters and letter pairs. Results are re-validated against the unlocked charset; on any error the app falls back silently to local text.
- Endpoint: `https://api.anthropic.com/v1/messages` (constant `API_URL` in `src/claude.rs`), POST, JSON body built in `src/claude.rs` `body()`
- Model listing: `https://api.anthropic.com/v1/models` is only used in the ignored test `tls_reaches_api` (`src/claude.rs`) to check TLS reachability (expects HTTP 401 without credentials)
- SDK/Client: none. Hand-written request via `ureq` 3.6 (`src/claude.rs` `agent()`, `fetch()`); no Anthropic SDK crate
- Headers sent: `content-type: application/json`, `anthropic-version: 2026-10-21` (constant `API_VERSION`), `anthropic-beta: server-side-fallback-2026-07-01`, and one of `x-api-key` or `authorization: Bearer <token>`
- Request parameters: `model` (user setting `claude_model`, default `claude-opus-5-5`), `max_tokens: 16000`, `output_config.effort: "low"`, `output_config.format` (JSON schema with a `sentences` string array), `fallbacks: "default"`. No `temperature`, `top_p` or `top_k` are sent (guarded by test `body_has_no_sampling_params`).
- Timeout: 120 s global (`timeout_global` in `agent()`); `http_status_as_error(false)`, status is checked manually
- Privacy: request carries only the unlocked charset and the weak letters/pairs (`src/claude.rs` `prompt()`); typed text is never sent
- Cost tracking: a local price table in `src/claude.rs` (`price_per_mtok`, `cost_usd`) with usage stored in the `claude_usage` SQLite table. Prices are local constants, not fetched.

**Claude authentication sources (checked in this order by `resolve_auth()` in `src/claude.rs`):**
1. Windows Credential Manager entry `tippen/anthropic-api-key` (`read_key`)
2. `ANTHROPIC_API_KEY` environment variable
3. Browser sign-in via the external `ant` CLI: runs `ant auth print-credentials --access-token` (`std::process::Command::new("ant")`, with `CREATE_NO_WINDOW` creation flag 0x0800_0000). Accepts the output as a Bearer token only if the command succeeds and the token contains no whitespace.

**External CLI:**
- `ant` (Anthropic CLI) - optional, invoked only when no key is stored or in the environment. Missing binary is handled (`.ok()?`), resulting in "no credentials".

## Data Storage

**Databases:**
- SQLite (embedded, bundled via `rusqlite` 0.44 `bundled` feature)
  - Location: `%APPDATA%\tippen\tippen.db` (via `directories::ProjectDirs` in `src/storage.rs` `Store::open`), overridable with `TIPPEN_DB`
  - Connection: local file, opened in `src/storage.rs` `Store::open` and `init`; `PRAGMA journal_mode=WAL`, `PRAGMA synchronous=NORMAL`
  - Read-only access for the eval harness: `Store::open_read_only` (test-only, `src/storage.rs`) and `src/model/eval.rs` (`TIPPEN_EVAL_DB`)
  - Client: `rusqlite` directly, no ORM
  - Tables (from `src/storage.rs`): `session`, `keystroke` (append-only; the model is rebuilt from it at startup via `store.all_obs()`), `settings` (key/value), `claude_sentence`, `claude_usage`

**File Storage:**
- Local filesystem only. The app creates the data directory with `std::fs::create_dir_all` in `src/storage.rs`. No cloud storage.

**Caching:**
- None. The weakness model is held in memory and rebuilt from SQLite at startup.

## Authentication & Identity

**Auth Provider:**
- No user accounts. Single local user.
- Claude API auth only (see above): API key in Windows Credential Manager via `windows` crate `CredWriteW` / `CredReadW` / `CredDeleteW` (`src/claude.rs` `store_key`, `read_key`, `delete_key`), or `ANTHROPIC_API_KEY`, or `ant` CLI token.
- Implementation: `store_key` writes a `CRED_TYPE_GENERIC` credential with user name `tippen`; the key is stored as the credential blob and never written to SQLite, settings or logs.

## Windows OS Integrations

These are not network services, but they are external system interfaces the app depends on:

- Raw Input (keyboard): `src/input.rs` registers `RegisterRawInputDevices` on a dedicated message-only window (`HWND_MESSAGE`, class `TippenRawInput`) and processes `WM_INPUT` via `GetRawInputData`. Uses `GetKeyboardLayout` and `GetKeyState(VK_CAPITAL)`. Timestamps use `Instant::now()` on receipt.
- Credential Manager: `windows` crate `Win32_Security_Credentials` (see above).
- Native TLS: `native-tls` with the platform verifier (`ureq::tls::RootCerts::PlatformVerifier`), so the Windows certificate store is used (works behind TLS-inspecting antivirus/proxies).
- Process spawning: `ant` CLI as described above.

## Monitoring & Observability

**Error Tracking:**
- None. No Sentry or similar SDK in `Cargo.toml`.

**Logs:**
- No logging crate in `Cargo.toml`. Errors are shown in the UI (banner in `src/app.rs`) or returned as `String` results. Logs must never contain typed text or key identities (`AGENTS.md`).

## CI/CD & Deployment

**Hosting:**
- Not applicable. Local desktop executable; no server or deployment target in the repository.

**CI Pipeline:**
- None detected (no `.github/`, no other CI configuration files in the repository root).

## Environment Configuration

**Required env vars:**
- None required. The app runs offline with no environment variables.

**Optional env vars:**
- `ANTHROPIC_API_KEY` - Claude API key fallback (`src/claude.rs`)
- `TIPPEN_DB` - SQLite file override (`src/storage.rs`); set to a scratch file when testing
- `TIPPEN_EVAL_DB` - read-only DB copy for the eval tests (`src/model.rs`, `src/model/eval.rs`)

**Secrets location:**
- Claude API key in the Windows Credential Manager under target `tippen/anthropic-api-key`, or in the `ANTHROPIC_API_KEY` environment variable, or obtained from the `ant` CLI login. No secret files are present in the repository. (`.env` files: none detected in the repository root listing.)

## Webhooks & Callbacks

**Incoming:**
- None. The app opens no listening sockets; the Raw Input window is message-only and not network-reachable.

**Outgoing:**
- Claude Messages API `POST https://api.anthropic.com/v1/messages` only, issued from a worker thread in `src/claude.rs` and only when the user triggers Claude sentence generation.

---

*Integration audit: 2026-12-23*
