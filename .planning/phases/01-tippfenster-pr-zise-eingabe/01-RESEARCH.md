# Phase 1: Tippfenster & präzise Eingabe - Research

**Researched:** 2026-12-13
**Domain:** Rust/Windows desktop app - eframe/egui 0.38 GUI, Win32 keyboard capture (Raw Input vs. UI-thread message hook), static German QWERTZ scancode table, toolchain bootstrap
**Confidence:** MEDIUM-HIGH (APIs and Windows semantics verified against crate sources and Microsoft docs; the AltGr/raw-input behaviour and A-vs-B timing are *deliberately* unmeasured - that is the spike's job)

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions

**Tippansicht & Fehler-Feedback**
- **D-01:** Der Text wird als Absatz mit 2–3 Zeilen dargestellt (kein Ticker mit festem Cursor). Der Cursor wandert innerhalb der Zeile.
- **D-02:** Am Zeilenende rutscht der Text eine Zeile nach oben. Der Cursor bleibt in Zeile 1–2, und darunter ist immer mindestens eine Zeile Vorschau sichtbar. Es wird nicht seitenweise umgeblättert.
- **D-03:** Bei einem Fehlanschlag wird das erwartete Zeichen rot, und auf der Bildschirmtastatur blinkt die tatsächlich gedrückte (falsche) Taste kurz rot. Der Cursor bleibt stehen, bis die richtige Taste kommt (FLOW-03, bereits entschieden). Backspace ist nicht nötig.
- **D-04:** Bereits getippte Zeichen werden gedimmt. Zeichen, bei denen vorher ein Fehler passiert war, bleiben dauerhaft farbig markiert (z. B. orange), damit man sieht, wo es gehakt hat.
- **D-05:** Dunkles Farbschema und große Monospace-Schrift für den Übungstext (~32–40 px). Die Schrift muss ä ö ü ß darstellen (egui default_fonts reichen laut Research).
- **D-06:** Fensteraufbau: Textbereich oben, Bildschirmtastatur unten, dazu eine dünne Statuszeile. Sie zeigt den Layout-Status (0x0407 ok?), die aktive Erfassungsquelle (A/B) und ein Diagnose-Symbol. Sonst nichts, keine Menüs vor dem Tippen (FLOW-01).

**Bildschirmtastatur**
- **D-07:** Gezeigt wird der ganze Haupttastenblock: Ziffernreihe bis Leertaste inkl. Tab, Feststell, Shift links/rechts, Enter, Backspace, Strg, Win, Alt, AltGr. Keine F-Tasten, kein Nummernblock. Die Geometrie bleibt bis Phase 8 gleich, Tasten werden nur „freigeschaltet“. ISO-Layout mit der <>-Taste links neben Y.
- **D-08:** Noch nicht freigeschaltete Tasten erscheinen in blasser/entsättigter Fingerfarbe, freigeschaltete (Phase 1: Grundreihe + Leertaste) in kräftiger Farbe.
- **D-09:** Die nächste Taste bekommt einen dicken hellen Rahmen und leuchtet in ihrer Fingerfarbe auf. Keine Animation, kein Pulsieren.
- **D-10:** Jeder echte Tastendruck (auch ein richtiger) blitzt kurz auf der Bildschirmtastatur auf. Das ist zugleich ein sichtbarer Beleg dafür, dass die Erfassung physische Tasten richtig zuordnet (Erfolgskriterium 3).
- **D-11:** Das Fingerfarben-Schema ist spiegelsymmetrisch: Der gleiche Finger hat links und rechts die gleiche Farbe (Zeigefinger, Mittelfinger, Ringfinger und kleiner Finger je eine Farbe, Daumen grau). Die Farben müssen auf dunklem Hintergrund gut unterscheidbar sein.
- **D-12:** Beschriftung: nur das Hauptzeichen (Basisebene). F und J tragen eine Markierung wie die Tastbuckel. Shift- und AltGr-Ebenen werden erst ab Phase 8 beschriftet.

**Übungstext in Phase 1 (Übergangsquelle bis Phase 3)**
- **D-13:** Der Text mischt eine kleine, handgepflegte Liste echter deutscher Wörter, die nur aus a s d f j k l ö bestehen (z. B. „das“, „als“, „lass“, „fall“, „falls“, „fass“, „da“, „ja“, „öl“; der Executor prüft jedes Wort gegen den Zeichensatz), mit kurzen Zufallsfolgen (3–6 Zeichen). So kommen alle 8 Tasten regelmäßig vor. Er steckt hinter einer einfachen Textquellen-Schnittstelle, die Phase 2/3 ersetzt.
- **D-14:** Der Text ist schon in Phase 1 endlos, weil die Quelle zufällig ist. Es gibt kein Rundenende.
- **D-15:** Die Leertaste ist von Anfang an ein freigeschaltetes, geprüftes Zeichen (Daumen) und wird wie jede Taste gestempelt und bewertet.

**Diagnose & Warnungen**
- **D-16:** Die Diagnose geht mit F12 auf und zu, außerdem per Symbol in der Statuszeile. F12 zählt nie als Übungsanschlag.
- **D-17:** Inhalt der Diagnose: erkannte Tasten und Intervall-Histogramm ohne Frame-Raster (Pflicht laut INPUT-06), dazu:
  - eine Live-Ereignisliste der letzten ~50 Rohereignisse (Scancode, Flags E0/Break, erkanntes Zeichen, Zeitstempel, Δt zum Vorgänger)
  - Erfassungsmodus (A/B), Layout-ID und Status der Feststelltaste
  - einen A/B-Vergleich: beide Quellen stempeln parallel, die Differenz wird angezeigt
  - Jitter-Kennzahlen: Min/Median/p95 der Intervalle und ein Hinweis, ob ein ~16-ms-Raster erkennbar ist
- **D-18:** Der Spike entscheidet, welche Quelle Standard wird. Die andere Quelle bleibt hinter dem `KeySource`-Trait im Code und lässt sich in der Diagnose zum Vergleich zuschalten (Fallback). Die Spike-Messwerte zu AltGr, Tottasten, Feststelltaste, Tastenwiederholung und Layoutwechsel werden schriftlich festgehalten (Erfolgskriterium 4). — **Reversibility:** costly — beide Quellen müssen wartbar bleiben, und der Trait-Vertrag (`KeyEvent`) wird von allen späteren Phasen genutzt.
- **D-19:** Bei aktiver Feststelltaste oder Nicht-Deutsch-Layout wird der Textbereich abgedunkelt, darüber steht eine große, klare Meldung (z. B. „Feststelltaste ist an“). Solange sie besteht, wird kein Anschlag gewertet. Ist das Problem behoben, geht es sofort an derselben Stelle weiter.
- **D-20:** Verliert das Fenster den Fokus, erscheint ein dezentes Overlay „Pausiert – klicke oder tippe zum Fortsetzen“. Anschläge außerhalb des eigenen Fensters werden nie erfasst (kein globaler Hook).

### Claude's Discretion
- Konkrete Farbwerte für Fingerfarben, Fehlerrot und Markierungsorange sowie Dauer des Aufblitzens.
- Exakte Schriftgröße im Bereich, Zeilenlänge, Fenster-Startgröße und Skalierung der Tastatur.
- Mischungsverhältnis Wörter : Zufallsfolgen und der genaue Inhalt der Wortliste.
- Spike-Methodik (Messaufbau, Anzahl Proben) und das Format des Spike-Berichts.
- Umgang mit Tastenwiederholung (wird laut INPUT-01 ignoriert; Erkennung über Make-ohne-Break).

### Deferred Ideas (OUT OF SCOPE)
None — discussion stayed within phase scope.

*(Out of Phase 1 per CONTEXT `<domain>`: Persistenz, Live-WPM/Genauigkeit, Pausenbereinigung (Phase 2); Schwächenmodell/Generator (Phase 3); Freischaltung (Phase 4); AltGr/Tottasten als Übungsinhalt (Phase 8 - the spike only *measures* them).)*
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| INPUT-01 | Jeder Anschlag mit präzisem Zeitstempel zum OS-Ereigniszeitpunkt (nicht pro Frame quantisiert); Wiederholung ignoriert | Source A (dedicated raw-input thread, `Instant` stamp at message retrieval) vs. Source B (UI-thread msg hook); repeat = make-without-break in a pure `Normalizer`; raster detector; spike protocol (§Spike) |
| INPUT-02 | Deutsches QWERTZ korrekt (ä ö ü ß, Y/Z, Shift L/R) | Static scancode table (§Scancode Table) verified against ReactOS `kbdgr.c`; Windows-only round-trip test with `MapVirtualKeyExW` on an explicitly loaded `00000407` HKL |
| INPUT-05 | Warnung bei Feststelltaste / Nicht-Deutsch-Layout, nichts wird gewertet | `GetKeyState(VK_CAPITAL)` low bit on the UI thread; `GetKeyboardLayout` LANGID (+ KLID via `GetKeyboardLayoutNameW`); blocking-overlay priority from UI-SPEC; normalizer drops scoring while blocked |
| INPUT-06 | Diagnose-Bildschirm: erkannte Tasten + Intervall-Histogramm ohne Frame-Raster | Pure `jitter` module in `tippen-core` (histogram 2 ms bins, min/median/p95, Rayleigh-based raster detector, A/B matcher); `egui_plot` 0.39 `BarChart` API verified |
| FLOW-01 | App öffnen und sofort tippen | `main` opens straight into typing view; no widget may take keyboard focus (strip key events in `raw_input_hook`, except F12) |
| FLOW-03 | Sofortiges richtig/falsch; Cursor bleibt bei Fehler stehen | Pure `SessionEngine` in `tippen-core`; `Observation` contract carrying physical `KeyId`s |
| FLOW-04 | QWERTZ-Bildschirmtastatur mit Fingerfarben + nächste Taste hervorgehoben | Static geometry + finger map in `tippen-core::layout`; painter API verified (`rect_filled`, `rect_stroke(.., StrokeKind)`, `text`) |
</phase_requirements>

## Summary

Phase 1 is Greenfield: there is no code and **no usable toolchain**. Two environment facts the planning documents get wrong or leave open: (1) Rust is not installed (confirmed: no `rustc`/`cargo`/`~/.cargo`), and (2) the installed "Visual Studio Build Tools 2026" (18.12, `C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools`) has **only** the `Microsoft.VisualStudio.Workload.MSBuildTools` workload - there is no `VC\` directory, no MSVC `link.exe`, and no `Windows Kits`. The `x86_64-pc-windows-msvc` target cannot link until the "Desktop development with C++" workload (`Microsoft.VisualStudio.Workload.VCTools`, which pulls the Windows 11 SDK as a recommended component) is added. Task 1 must therefore be: add the VCTools workload, then rustup. The current shell reports Administrator, so this may run unattended; otherwise it is a UAC human-action.

The API surface moved since the older research files were written. In **eframe 0.38** `App::update` is gone: you implement `fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame)` (required) and optionally `fn logic(&mut self, ctx, frame)`; panels are `egui::Panel::{top,bottom,left,right}(id).show(ui, ..)` and `egui::CentralPanel::default().show(ui, ..)`. For input capture, the winit 0.30.13 source shows that **winit already calls `RegisterRawInputDevices` for the keyboard class at event-loop creation** (target = its hidden thread window, flag `RIDEV_DEVNOTIFY`), and Microsoft documents that "only one window per raw input device class may be registered ... within a process (the window passed in the last call)". So Source A's registration (made after eframe starts) replaces winit's - harmless for egui (it does not consume `DeviceEvent::Key`), but it must happen *after* the event loop exists and must never be repeated by winit. Source A needs `RIDEV_INPUTSINK` on a message-only window (no focus ever), which makes the process receive keystrokes system-wide: every event is filtered by `RIM_INPUT`/foreground check and dropped immediately (D-20). For Source B, winit offers a cleaner hook than comctl32 subclassing: `EventLoopBuilderExtWindows::with_msg_hook`, reachable through `eframe::NativeOptions::event_loop_builder`; the hook runs on the UI thread for every peeked message *before* `TranslateMessage/DispatchMessageW` (source-verified), so it is the lowest-latency UI-thread stamp point and needs no HWND. SetWindowSubclass remains valid as a variant (Microsoft: cannot subclass across threads).

**Primary recommendation:** Build Source A (raw-input thread, `RIDEV_INPUTSINK`, drop non-foreground events at the source) as the default and Source B as `with_msg_hook` (UI thread) behind the same `KeySource` trait; run the parallel A/B spike with an automated SendInput harness (F13–F24 scancodes, safe keys) plus a manual protocol for AltGr/dead keys/Caps/repeat/layout change, and record `DECISION: A|B` in `01-SPIKE.md`. Keep every decision-bearing algorithm (normalizer, repeat/held-key logic, session engine, text wrap, jitter stats, raster detector, A/B matcher, scancode+geometry tables) in GUI-free `tippen-core` so ~90% of the phase is testable with `cargo test`.

## Project Constraints (from CLAUDE.md)

Extracted from `F:/Develop/Projects/tippen/.claude/CLAUDE.md` (authority = locked decisions):
- **Stack is fixed:** Rust (edition 2024), egui + eframe 0.38 (wgpu default), egui_plot 0.39, `windows` 0.101 for Win32, no tokio/async (threads + `std::sync::mpsc`; `crossbeam-channel` only if `select!` needed).
- **Keystroke capture:** do NOT use the GUI toolkit's keyboard events for timing; dedicated Win32 Raw Input thread + static QWERTZ scancode table as single source of truth; keep a `KeySource` trait (`RawInputSource`, `WinitFallbackSource`); layout guard (`GetKeyboardLayout` LANGID must be 0x0407).
- **Never** `GetMessageTime`/`WH_KEYBOARD_LL`/`GetAsyncKeyState` polling as timing source; never `ToUnicodeEx` on the live path (flag 0x4 only in tests).
- **No `Event::Text`/`TextEdit` for the typing field**; custom-painted view; no focusable widgets while typing.
- Workspace: `tippen-core` (keymap, model, no GUI/Win32), `tippen-input` (Win32), `tippen-app` (egui), `xtask`. `[profile.dev.package."*"] opt-level = 2`; `#![windows_subsystem = "windows"]`; tracing for file logs, **never log typed content/keys**.
- Latency constraint: keystrokes captured without perceptible delay and exactly time-stamped; offline-first.
- GSD workflow enforcement: file edits only through a GSD command (this research is produced inside `/gsd-plan-phase`).
- Lint/test tooling named in the stack: proptest 1.12.0, insta 1.49.0, egui_kittest 0.38.0, criterion 0.8.2 (optional).

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| Raw key capture + µs stamp (A) | Win32 capture thread (`tippen-input`) | — | Must not be blocked by frame work; stamps at message retrieval |
| Window-hook capture (B) | UI thread (`tippen-input`, installed via eframe hook) | — | Same thread as winit's loop; stamp before dispatch |
| Scancode → key identity, char, finger | `tippen-core::layout` (pure static tables) | `tippen-input` Windows-only test | Single source of truth for typed char, finger map, on-screen keyboard |
| Repeat / held-key / modifier / AltGr normalization | `tippen-core::normalizer` (pure state machine) | — | Needs scripted-event unit tests; source-independent |
| Scoring, cursor, error state | `tippen-core::session` (pure) | — | Deterministic, testable headlessly (FLOW-03) |
| Practice text source + line wrapping | `tippen-core::text` (pure, seeded RNG) | — | Endless, append-only; replaced in Phase 2/3 behind a trait |
| Layout/Caps/focus state | UI thread (`GetKeyState`, `GetKeyboardLayout`, egui focus) | capture thread (foreground check) | `GetKeyState` is only valid on a thread that reads key messages |
| Jitter stats, histogram, raster detector, A/B matcher | `tippen-core::jitter` (pure) | `tippen-app` diagnostics UI | Mathematical core must be unit-tested; UI only renders |
| Rendering (typing view, keyboard, overlays, diagnostics) | `tippen-app` (egui painter) | — | Immediate mode from a read-only snapshot |
| Process/exe properties (no console) | Build config (`windows_subsystem`) | PE-header test | Verified against the release `.exe` |

## Standard Stack

### Core
| Library | Version | Purpose | Why Standard |
|---------|---------|---------|--------------|
| Rust toolchain | 1.100.1 (2026-11-25) [VERIFIED: static.rust-lang.org/dist/channel-rust-stable.toml, `[pkg.rust] version = "1.100.1 (20ddd0171 2026-11-25)"`] | Compiler | eframe 0.38 `rust_version` = `1.95` [VERIFIED: crates.io API eframe/0.38.0] |
| rustup-init | 1.29.3 (2026-11-02) [VERIFIED: ran `--version`; sha256 `38027d51...eec7db` matches published `.sha256`] | Installer | official |
| eframe / egui | 0.38.0 (2026-12-01) [VERIFIED: crates.io] | GUI | Required `App::ui` API verified in 0.38.0 `epi.rs` |
| egui_plot | 0.39.0 (2026-12-01) [VERIFIED: crates.io; `BarChart::new(name, bars)`, `Bar::new(arg, height).width().fill()`, `PlotUi::bar_chart` read in crate source] | Interval histogram | official egui org crate |
| windows | 0.101.0 (2026-11-30) [VERIFIED: crates.io; source read from the .crate] | Win32 bindings | Microsoft |
| raw-window-handle | 0.6.2 [VERIFIED: crates.io] | `HasWindowHandle` trait in scope for `CreationContext`/`Frame` (both impl it, verified in `epi.rs`) | needed only if A needs the main HWND |
| winit | 0.30.13 (2026-12-08) [VERIFIED: crates.io] | Only for `EventLoopBuilderExtWindows` trait import (Source B hook). Must be the same 0.30.x eframe uses | eframe depends on `winit ^0.30.13` |

### Supporting
| Library | Version | Purpose | When to Use |
|---------|---------|---------|-------------|
| rand | 0.10.5 [VERIFIED: crates.io] | Random text chunks | `Phase1Source` |
| rand_chacha | 0.10.0 [VERIFIED: crates.io] | Seeded RNG in tests | deterministic tests |
| tracing / tracing-subscriber | 0.1.44 / 0.3.23 [VERIFIED: crates.io] | File log + panic hook (no console!) | never log key identities |
| directories | 6.0.0 [VERIFIED: crates.io] | Log dir | `%LOCALAPPDATA%\tippen\` |
| proptest | 1.12.0 [VERIFIED: crates.io] | Normalizer / session property tests | core |
| egui_kittest | 0.38.0 [VERIFIED: crates.io] | Optional headless UI tests | `[ASSUMED]` harness API shape - check at implementation |

### Alternatives Considered
| Instead of | Could Use | Tradeoff |
|------------|-----------|----------|
| B via `with_msg_hook` | B via `SetWindowSubclass` (comctl32) | Both stamp on the UI thread. Subclass needs the HWND after creation and may sit in a chain with accesskit's subclass `[ASSUMED]`; `with_msg_hook` is set before the loop, pre-dispatch, no chain. D-18 names "Fenster-Subclass" - treat either as implementation of B (UI-SPEC already says "Fenster-Hook") |
| A: INPUTSINK message-only window | A': register with `hwndTarget` = main window, no sink, handle WM_INPUT on the UI thread | A' is no longer a dedicated thread (same quantization as B) - only useful if INPUTSINK is rejected (AV/privacy) |
| eframe default (wgpu) | `glow` feature (OpenGL) | Only if wgpu fails to initialize on this GPU `[ASSUMED OK]` |

**Installation (toolchain, Wave 0 - exact commands):**
```bash
# 1) C++ build tools for the MSVC target (VS Build Tools 18.12 is present but has ONLY the MSBuildTools workload)
"/c/Program Files (x86)/Microsoft Visual Studio/Installer/setup.exe" modify \
  --installPath "C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools" \
  --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended --passive --norestart
#   (alternative: winget id Microsoft.VisualStudio.BuildTools = 18.13.0 [VERIFIED: winget search])
#   Workload id + recommended Microsoft.VisualStudio.Component.Windows11SDK.26100 and
#   Microsoft.VisualStudio.Component.VC.Tools.x86.x64: [CITED: learn.microsoft.com/visualstudio/install/workload-component-id-vs-build-tools, VS 2026/18.0 table]
#   Needs elevation: this shell reported IsInRole(Administrator)=True at research time; otherwise a UAC human checkpoint.
# 2) Rust
curl -L https://win.rustup.rs/x86_64 -o rustup-init.exe   # verify sha256 against https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-msvc/rustup-init.exe.sha256
./rustup-init.exe -y --default-host x86_64-pc-windows-msvc --default-toolchain 1.100.1 --profile minimal -c clippy,rustfmt
# flags verified from `rustup-init --help` 1.29.3: -y, --default-host, --default-toolchain, --profile {minimal,default,complete}, -c/--component, -t/--target, --no-modify-path
# 3) Verify (new shell so PATH is picked up)
rustc -vV   # host: x86_64-pc-windows-msvc
cargo --version
```
Acceptance test for step 1: `vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath` returns the BuildTools path **and** `C:\Program Files (x86)\Windows Kits\10\Lib` exists (both absent at research time [VERIFIED: vswhere + ls]). Git for Windows ships `C:\Program Files\Git\usr\bin\link.exe` (GNU link) on PATH [VERIFIED: `where link.exe`]; rustc locates MSVC `link.exe` through the VS installation, not PATH, so this only matters if the C++ workload is missing - a misleading "link: extra operand" error means the workload step failed.

**Workspace dependency pins (versions verified on crates.io 2026-12-13):**
```toml
# Cargo.toml (workspace)
[workspace]
resolver = "3"
members = ["crates/tippen-core", "crates/tippen-input", "crates/tippen-app"]   # xtask arrives with the corpus phase

[workspace.package]
edition = "2024"
rust-version = "1.95"

[workspace.dependencies]
eframe = "0.38"             # egui re-exported as eframe::egui; default features OK (wgpu, default_fonts, system_fonts, accesskit)
egui_plot = "0.39"
windows = { version = "0.101", features = [
  "Win32_Foundation", "Win32_Graphics_Gdi",            # RegisterClassW needs Gdi (HBRUSH) [VERIFIED: cfg in 0.101 source]
  "Win32_System_LibraryLoader", "Win32_System_Threading",
  "Win32_UI_Input", "Win32_UI_Input_KeyboardAndMouse", # RAWINPUT*, GetKeyState, GetKeyboardLayout, MapVirtualKeyExW, SendInput
  "Win32_UI_WindowsAndMessaging",                      # WM_INPUT, RI_KEY_*, HWND_MESSAGE, GetMessageW, GetForegroundWindow
  "Win32_Globalization",                               # GetLocaleInfoEx (layout display name)
  # "Win32_UI_Shell"  -> only if the SetWindowSubclass variant of B is built
] }
raw-window-handle = "0.6"
winit = { version = "0.30", default-features = false }  # trait import only; same 0.30.x as eframe
rand = "0.10"
rand_chacha = "0.10"
tracing = "0.1"
tracing-subscriber = "0.3"
directories = "6"
proptest = "1"

# root
[profile.dev.package."*"]
opt-level = 2
[profile.dev.package.tippen-input]
opt-level = 2        # capture thread timing is only meaningful with optimized code
[profile.release]
lto = "thin"
codegen-units = 1
```
`rust-toolchain.toml`: `channel = "1.100.1"`, `components = ["clippy","rustfmt"]`, `targets = ["x86_64-pc-windows-msvc"]`. First `cargo build` of eframe+wgpu is slow (several minutes) - schedule it early.

## Package Legitimacy Audit

Run via `gsd_run query package-legitimacy check --ecosystem crates ...` on 2026-12-13.

| Package | Registry | Age | Downloads | Source Repo | Verdict | Disposition |
|---------|----------|-----|-----------|-------------|---------|-------------|
| eframe | crates.io | 5 yrs | 829k/wk | github.com/emilk/egui | [OK] | Approved |
| egui_plot | crates.io | 3 yrs | 105k/wk | github.com/emilk/egui_plot | [OK] | Approved |
| windows | crates.io | 7 yrs | 10.7M/wk | github.com/microsoft/windows-rs | [OK] | Approved |
| raw-window-handle | crates.io | 7 yrs | 4.6M/wk | github.com/rust-windowing/raw-window-handle | [OK] | Approved |
| rand | crates.io | 11 yrs | 60.6M/wk | github.com/rust-random/rand | [OK] | Approved |
| rand_chacha | crates.io | 8 yrs | 37.5M/wk | github.com/rust-random/rand | [OK] | Approved |
| tracing | crates.io | 9 yrs | 26.5M/wk | github.com/tokio-rs/tracing | [OK] | Approved |
| tracing-subscriber | crates.io | 7 yrs | 18.3M/wk | github.com/tokio-rs/tracing | [OK] | Approved |
| directories | crates.io | 9 yrs | 1.6M/wk | (repo present) | [OK] | Approved |
| proptest | crates.io | — | 7.7M/wk | (repo present) | [OK] | Approved |
| egui_kittest | crates.io | — | 180k/wk | (egui repo) | [OK] | Approved |
| winit (trait import) | crates.io | — | — | github.com/rust-windowing/winit | not separately run; transitive dependency of eframe, version taken from eframe's dependency list [VERIFIED: crates.io deps] | Approved |

**Packages removed due to [SLOP] verdict:** none
**Packages flagged as suspicious [SUS]:** none
*Crates `postinstall`: crates have no postinstall; `build.rs` of wgpu/windows dependencies is standard.* Non-crate asset: **Hack-Bold.ttf** (Hack v3.003 release, `https://github.com/source-foundry/Hack/releases/download/v3.003/Hack-v3.003-ttf.zip`, `ttf/Hack-Bold.ttf` = 317,628 bytes, sha256 `5bbf531eff7f8a0c2559c9a0656718e2828a012a9b1f60b5f54006d59a4de8d4` [VERIFIED: downloaded + hashed in this session]). License MIT/Bitstream Vera per UI-SPEC provenance note; the plan must add the license text to a `NOTICE`/`assets/fonts/LICENSE`.

## Architecture Patterns

### System Architecture Diagram

```
 Physical keyboard
        │  (HID report → OS input thread)
        ▼
 ┌─────────────────────── Windows input stack ───────────────────────┐
 │  WM_INPUT (raw, make/break, no layout)        WM_KEYDOWN/UP (legacy)│
 └──────┬─────────────────────────────────────────────┬──────────────┘
        │ RIDEV_INPUTSINK, msg-only window            │ queued on UI thread's queue
        ▼                                             ▼
 [Source A thread]                              [winit message loop (UI thread)]
  GetMessageW → t=now_us() FIRST                 PeekMessageW → msg_hook(MSG)  ← [Source B] t=now_us() FIRST
  RIM_INPUT? foreground==main HWND? else DROP    then TranslateMessage/DispatchMessage → winit → egui-winit
  GetRawInputData → RawKeyEvent{A}                       │   (egui key events are STRIPPED in raw_input_hook, F12 kept)
        │ mpsc::Sender + wake (ctx.request_repaint)      │ RawKeyEvent{B} via mpsc (same process epoch clock)
        └───────────────────────┬────────────────────────┘
                                ▼
                 App::logic()  (UI thread, once per frame)
                 drain channel ─► Normalizer (per source) ─► KeyEvent{repeat?, mods, first_after_focus}
                                      │                              │
                      scoring source only ▼                          ▼ both sources
                 gate: layout 0407? caps off? focused? diag closed?   Diagnostics buffers
                      ▼ yes                                           (ring 50, intervals 1000,
                 SessionEngine.on_key ─► Observation{expected,typed,…}  A/B matcher, raster detector)
                      │ (cursor holds on error)
                      ▼
                 App::ui()  paint from snapshot: TypingView, OnScreenKeyboard (flash by scancode→KeyId),
                            overlays (priority: capture failure → focus lost → layout → caps), StatusBar, Diagnostics
```

### Recommended Project Structure
```
tippen/
├── Cargo.toml, rust-toolchain.toml, .gitignore        # target/ etc. (no .gitignore exists yet)
├── crates/
│   ├── tippen-core/            # NO windows/egui deps. #![forbid(unsafe_code)]
│   │   └── src/
│   │       ├── keymap/         # scancode.rs (table), keyid.rs, finger.rs, chars.rs (layers)
│   │       ├── layout/         # geometry.rs (rows in key units, ISO enter), unlock set
│   │       ├── event.rs        # RawKeyEvent, KeyEvent, SourceId, Observation (frozen contract)
│   │       ├── normalizer.rs   # held-set, repeat, mods, AltGr-pair, focus sync, junk filters
│   │       ├── session.rs      # TypingBuffer, CharState, on_key -> Outcome
│   │       ├── text/           # source.rs (trait TextSource), phase1.rs (word list + seqs), wrap.rs (line layout/scroll)
│   │       └── jitter.rs       # intervals, histogram, min/median/p95, raster detector, ab matcher
│   ├── tippen-input/           # cfg(windows); depends on windows + core types
│   │   └── src/ lib.rs (KeySource trait, StartCtx, clock::now_us), raw_input.rs (A), win_hook.rs (B),
│   │            sysinfo.rs (caps, layout id/name, foreground), tests/ (layout_roundtrip.rs, inject.rs #[ignore])
│   └── tippen-app/
│       ├── assets/fonts/Hack-Bold.ttf (+ LICENSE note)
│       └── src/ main.rs, app.rs, theme.rs, fonts.rs, view/{typing,keyboard,status,overlay,diagnostics}.rs
└── .planning/phases/01-.../01-SPIKE.md   # written by the spike task (decision record)
```

### Pattern 1: eframe 0.38 app skeleton (API shape verified)
```rust
// Source: egui 0.38.0 examples/hello_world + crates/eframe/src/epi.rs (read this session)
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")] // egui's own convention; see Pitfall 8

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Tippen")
            .with_inner_size([1280.0, 720.0])
            .with_min_inner_size([1024.0, 640.0]),
        event_loop_builder: Some(Box::new(|b| { /* Source B hook, see Pattern 3 */ })), // type: Box<dyn FnOnce(&mut EventLoopBuilder<eframe::UserEvent>)>
        ..Default::default()
    };
    eframe::run_native("Tippen", options, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) { /* drain key channel, run normalizer + session. No painting here */ }
    fn ui(&mut self, ui: &mut egui::Ui, _f: &mut eframe::Frame) {
        egui::Panel::bottom("status").exact_size(32.0).show(ui, |ui| { /* status bar */ });
        egui::CentralPanel::default().show(ui, |ui| { /* typing view + keyboard */ });
    }
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        // FLOW-01/UI-SPEC: no widget may see keys. Keep F12 (press AND release) so egui's key state stays consistent.
        raw.events.retain(|e| match e {
            egui::Event::Key { key, .. } => *key == egui::Key::F12,
            egui::Event::Text(_) | egui::Event::Ime(_) | egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_) => false,
            _ => true,
        });
    }
}
```
`CreationContext` and `Frame` both implement `raw_window_handle::HasWindowHandle` [VERIFIED: epi.rs L110-117, L795-802]; `cc.winit_window()` returns `Option<&Arc<winit::window::Window>>` [VERIFIED]. `egui::Panel` replaces `TopBottomPanel/SidePanel`; `show_inside` is `#[deprecated = "Renamed to show"]` [VERIFIED: panel.rs]. `InputState::focused: bool` and `Event::WindowFocused(bool)` exist [VERIFIED: egui source]; `ViewportInfo::monitor_refresh_rate` is new in 0.38 [VERIFIED: CHANGELOG] and feeds the raster detector's candidate periods.

### Pattern 2: Source A - dedicated raw-input thread (sketch; verify with `cargo check`)
```rust
// windows 0.101 signatures verified in the .crate source:
//  RegisterRawInputDevices(&[RAWINPUTDEVICE], cbsize: u32) -> Result<()>
//  GetRawInputData(HRAWINPUT, RID_INPUT, Option<*mut c_void>, *mut u32, header_size: u32) -> u32   (u32::MAX = error)
//  RAWINPUTDEVICE { usUsagePage:u16, usUsage:u16, dwFlags:RAWINPUTDEVICE_FLAGS, hwndTarget:HWND }
//  RAWKEYBOARD { MakeCode:u16, Flags:u16, Reserved:u16, VKey:u16, Message:u32, ExtraInformation:u32 }
//  RI_KEY_MAKE=0, RI_KEY_BREAK=1, RI_KEY_E0=2, RI_KEY_E1=4 (u32 consts in UI::WindowsAndMessaging); WM_INPUT=255
unsafe extern "system" fn def_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }      // DefWindowProcW is a plain `unsafe fn`, NOT extern "system": a trampoline is required
}
fn capture_thread(tx: Sender<RawKeyEvent>, wake: Arc<dyn Fn() + Send + Sync>, main_hwnd: isize, ready: Sender<Result<(), u32>>) {
    unsafe {
        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap().into();       // From<HMODULE> for HINSTANCE exists
        let class = w!("TippenRawInput");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(def_proc), hInstance: hinst, lpszClassName: class, ..Default::default() });
        let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), class, w!(""), WINDOW_STYLE(0), 0, 0, 0, 0,
                                   Some(HWND_MESSAGE), None, Some(hinst), None).unwrap();
        let rid = [RAWINPUTDEVICE { usUsagePage: 0x01, usUsage: 0x06, dwFlags: RIDEV_INPUTSINK, hwndTarget: hwnd }];
        // Replaces winit's own keyboard registration (process-wide: "the window passed in the last call").
        RegisterRawInputDevices(&rid, size_of::<RAWINPUTDEVICE>() as u32).unwrap();
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.message == WM_INPUT {
                let t_us = now_us();                                        // FIRST statement after retrieval
                let from_foreground_app = (msg.wParam.0 & 0xff) == 0;       // RIM_INPUT; RIM_INPUTSINK == 1
                let mut raw = RAWINPUT::default();
                let mut size = size_of::<RAWINPUT>() as u32;
                let n = GetRawInputData(HRAWINPUT(msg.lParam.0 as _), RID_INPUT,
                        Some(&mut raw as *mut _ as *mut _), &mut size, size_of::<RAWINPUTHEADER>() as u32);
                if n != u32::MAX && raw.header.dwType == RIM_TYPEKEYBOARD.0
                   && from_foreground_app && GetForegroundWindow().0 as isize == main_hwnd {   // D-20: drop everything else, never log it
                    let k = raw.data.keyboard;
                    if k.MakeCode != 0xFF /*overrun*/ && k.VKey < 0xFF { /* build RawKeyEvent{ t_us, key: ScanKey{ code: (k.MakeCode & 0x7f) as u8, e0: k.Flags & 2 != 0 }, action: Flags&1 → Up, … } ; tx.send; wake() */ }
                }
            }
            DispatchMessageW(&msg);     // runs def_proc -> DefWindowProcW; Microsoft: RIM_INPUT messages must reach DefWindowProc "so the system can perform cleanup"
        }
    }
}
```
The `MakeCode == KEYBOARD_OVERRUN_MAKE_CODE || VKey >= UCHAR_MAX` filter is Microsoft's own sample [CITED: RAWKEYBOARD doc]. Shut-down: `PostMessageW(hwnd, WM_CLOSE …)`/`PostQuitMessage` from a handler, then `RIDEV_REMOVE` with `hwndTarget = NULL`. Optionally `SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST)` - measure in the spike before keeping it `[ASSUMED]`.

Why `RIDEV_INPUTSINK`: default delivery is "as long as it has the window focus" [CITED: RAWINPUTDEVICE doc]; a message-only window can never have focus, so without the sink flag it would receive nothing `[ASSUMED - spike must confirm by also trying flag 0]`. `WM_INPUT.wParam` = `RIM_INPUT` (0) "Input occurred while the application was in the foreground" / `RIM_INPUTSINK` (1) [CITED: WM_INPUT doc]. Whether "application" is judged per process or per thread queue for a separate-thread window is unverified → belt and braces: also compare `GetForegroundWindow()` with the main HWND (HWND from `cc.window_handle()` → `RawWindowHandle::Win32(h)` → `h.hwnd.get()`), and have the UI-thread normalizer ignore events while egui reports `!focused`.

### Pattern 3: Source B - UI-thread message hook (no HWND, no comctl32)
```rust
// winit 0.30.13 src/platform/windows.rs L225-249 and platform_impl/windows/event_loop.rs L405-425 (read this session):
//   fn with_msg_hook<F: FnMut(*const c_void) -> bool + 'static>(&mut self, callback: F)
//   called per PeekMessageW(PM_REMOVE) message BEFORE TranslateMessage/DispatchMessageW; return false = let winit dispatch normally.
use winit::platform::windows::EventLoopBuilderExtWindows;
options.event_loop_builder = Some(Box::new(move |b| {
    b.with_msg_hook(move |p| {
        let m = unsafe { &*(p as *const MSG) };
        match m.message {
            WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP => {
                let t_us = now_us();                                             // first thing
                let scan = ((m.lParam.0 >> 16) & 0xff) as u8;                   // lParam bits 16-23
                let ext = (m.lParam.0 >> 24) & 1 == 1;                          // bit 24
                let was_down = (m.lParam.0 >> 30) & 1 == 1;                     // bit 30 "previous key state" -> OS repeat flag
                let up = matches!(m.message, WM_KEYUP | WM_SYSKEYUP);
                // tx.send(RawKeyEvent{ source: B, t_us, key: ScanKey{code: scan, e0: ext}, action, os_repeat: Some(was_down && !up), os_time_ms: Some(m.time), vkey: m.wParam.0 as u16 })
            }
            _ => {}
        }
        false
    });
}));
```
lParam layout verified [CITED: WM_KEYDOWN doc: bits 16-23 scan code, 24 extended, 30 previous key state, "Because of the autorepeat feature, more than one WM_KEYDOWN message may be posted..."]. The hook closure is `'static`, runs on the winit thread, and may hold a `Sender`. **Why B is expected to be coarser than A (hypothesis for the spike):** winit's loop breaks out of `dispatch_peeked_messages` after a `RedrawRequested` (`interrupt_msg_dispatch`), so keys arriving during a frame render are peeked only after that frame; the key-flash animation requires `request_repaint_after(16 ms)` frames immediately after each press, i.e. exactly when the next key tends to arrive. Variant B1 (`SetWindowSubclass(hwnd, Some(proc), id, refdata)`, `DefSubclassProc`, remove in `WM_NCDESTROY`) is valid on the UI thread only [CITED: SetWindowSubclass doc: "You cannot use the subclassing helper functions to subclass a window across threads."]; winit itself does not use comctl32 subclassing (class `lpfnWndProc = public_window_callback`, [VERIFIED: window.rs L1413]).

### Pattern 4: `KeySource` trait and the frozen event contract (put in `tippen-core`/`tippen-input`)
```rust
// tippen-core::event  - this is what Phases 2..8 consume; freeze early (ROADMAP "Datenvertrag").
pub enum SourceId { A, B }
pub enum KeyAction { Down, Up }
#[derive(Copy, Clone, Eq, PartialEq, Hash)]
pub struct ScanKey { pub code: u8, pub e0: bool }          // set-1 make code without 0x80 break bit; E1 (Pause) -> unmapped

pub struct RawKeyEvent {                                   // as produced by a source (before normalization)
    pub t_us: u64,                  // µs since process epoch (`Instant`, QPC-backed [CITED: std Instant docs]); stamped FIRST on receipt
    pub source: SourceId, pub key: ScanKey, pub action: KeyAction,
    pub os_repeat: Option<bool>,    // B only (lParam bit 30); A derives repeat in the normalizer
    pub os_time_ms: Option<u32>,    // MSG.time - DIAGNOSTICS ONLY, to show OS tick granularity
    pub vkey: u16,                  // diagnostics only
}
pub struct KeyEvent {                                      // normalizer output = long-lived contract
    pub t_us: u64, pub key: KeyId, pub scan: ScanKey, pub action: KeyAction,
    pub repeat: bool, pub mods: Mods /* shift_l, shift_r, ctrl, alt, altgr, win */, pub first_after_focus: bool,
}
// Observation (scored press) must carry PHYSICAL keys, not only chars - Phase 6 confusion classification needs them:
pub struct Observation { pub t_us: u64, pub expected: char, pub typed: Option<char>, pub expected_key: KeyId,
                         pub typed_key: KeyId, pub first_attempt: bool, pub latency_us: Option<u32>, pub first_after_focus: bool }

pub trait KeySource {                                      // in tippen-input
    fn id(&self) -> SourceId;
    fn start(&mut self, cx: StartCtx) -> Result<(), SourceError>;   // StartCtx { tx: Sender<RawKeyEvent>, wake: Arc<dyn Fn()+Send+Sync>, main_hwnd: Option<isize> }
    fn stop(&mut self);
}
```
Both sources must share ONE process-wide clock (`static EPOCH: OnceLock<Instant>`; `now_us()`), otherwise the A/B Δ is meaningless. Source B (hook) is installed before the window exists, so it is created in `main` and started trivially; source A is started inside the eframe creation closure (needs the HWND and must run after winit's registration).

### Pattern 5: Pure normalizer rules (all unit-testable with scripted events)
1. **Key identity:** `ScanKey → KeyId` via the static table; unknown → `KeyId::Unmapped(ScanKey)` (flash nothing; diagnostics row `Zeichen: ·`, `nicht gewertet`).
2. **Repeat (INPUT-01):** keep `held: HashSet<ScanKey>`. `Down` while already held → `repeat = true` (ignored everywhere: no score, no flash; diagnostics `Wiederholung (ignoriert)`). `Up` removes. For B additionally cross-check `os_repeat` and log disagreements. Clear `held` on focus loss.
3. **Junk filters:** drop `MakeCode 0xFF` (overrun), `VKey >= 0xFF` (Microsoft sample), and `E0 0x2A`/`E0 0x36` fake-shift pairs from the NumLock-on navigation cluster `[ASSUMED - confirm in spike by pressing Home/Del with NumLock on]`.
4. **Modifiers:** track Shift L/R (0x2A/0x36), Ctrl L/R (0x1D / E0 0x1D), Alt (0x38), AltGr (E0 0x38), Win (E0 0x5B/0x5C). A printable key is *scorable* only if no Ctrl/Alt/AltGr/Win is held; Shift held ⇒ shifted layer char (a capital is a wrong key in Phase 1 per UI-SPEC).
5. **AltGr fake LCtrl:** Windows legacy messages deliver AltGr as LCtrl then RAlt [CITED: QEMU/Flutter reports via web search; Unity bug for German]. Whether *raw input* contains the fake LCtrl is **unmeasured** `[ASSUMED]` (a Wine developer states RAWKEYBOARD reports RightAlt as MakeCode 0x38 + E0; the LCtrl question was not answerable from that snippet). Rule: if an `LCtrl Down` is followed by `E0 0x38 Down` within ≈5 ms, treat the LCtrl as synthetic: never an error (modifiers never are), and retract its on-screen flash. Phase 1 only needs this to avoid a spurious Strg flash; Phase 8 reuses it.
6. **Focus sync (UI-SPEC Widget 5):** on focus loss: clear held set + mods + dead-key state. On regain: snapshot keys already down via `GetAsyncKeyState` (map scancode → VK with `MapVirtualKeyExW(sc | e0<<8, MAPVK_VSC_TO_VK_EX)`); ignore every Down/Up of those until released; the first genuinely new Down is scored with `first_after_focus = true` (no Δt; excluded from jitter stats). Clicking only clears the overlay.
7. **Scoring gate (D-19):** `scoring_allowed = layout_ok && !caps_on && focused && !diagnostics_open && source_ok`. When false: events still go to diagnostics/flash, never to the session. Gate is evaluated *per event in order*; Caps state is tracked by flipping on each non-repeat CapsLock make (re-synced from `GetKeyState(VK_CAPITAL) & 1` once per frame, at focus regain and at start) so a fast "Caps then letter" sequence in one frame is not mis-scored.
8. **Never call** `ToUnicode*`/`GetKeyboardState` on the live path; characters come only from the static table.

### Pattern 6: Layout and Caps checks (UI thread only)
- `GetKeyState(VK_CAPITAL)` low bit = toggled [CITED: GetKeyState doc]; "The key status ... changes as a thread reads key messages from its message queue" → call it from the UI thread (which reads key messages), **not** from Source A's thread (its queue never sees key messages).
- Layout: `GetKeyboardLayout(0)` on the UI thread; "low word contains a Language Identifier ... high word a device handle" [CITED]; German = `0x0407`. Apps are told of changes via `WM_INPUTLANGCHANGE` [CITED]; polling at every frame/event is sufficient because every Win+Space/Alt+Shift press wakes the UI via the capture thread. Add a second check with `GetKeyboardLayoutNameW` (KLID must be `00000407`; a Neo/IBM layout installed under LANGID 0407 would pass the LANGID test) `[ASSUMED behaviour - verify on this machine; installed list at research time: only `de-DE 0407:00000407`]`. Display name: `GetLocaleInfoEx` (`Win32_Globalization`).
- The machine has a single input method installed [VERIFIED: `Get-WinUserLanguageList` → `de-DE 0407:00000407`]: to test INPUT-05 the user must add a second layout (e.g. en-US) temporarily; plan this as a manual step.

### Pattern 7: Practice text + line layout (pure core)
- `trait TextSource { fn next_chunk(&mut self) -> String }` returning `word + ' '` or `seq(3..=6) + ' '` (every chunk ends in a space; words ≤ 12 chars per UI-SPEC). Append-only; never mutate visible text. `Phase1Source { rng: ChaCha, words: &[&str], deficit: [u32; 8] }` mixes ≈1:1 words:sequences and uses per-key deficit counters so all 8 keys appear regularly; sequences avoid >2 identical letters in a row. **Word list is data validated by a test**: every char of every word ∈ `{a,s,d,f,j,k,l,ö}` (D-13). Candidates with real meaning (lowercase; nouns look odd lowercase but D-13 accepts): `das, dass, als, all, da, ja, las, lass, fass, fall, falls, öl` (+ optional `kalk`, `ass`).
- `wrap_lines(chars, columns) -> Vec<LineSpan>`: columns = `clamp(floor((window_w − 48)/cell_w), 32, 48)`; break after a space so the trailing space stays on its line; 3-line viewport; when the cursor would enter line 3 shift by one line (UI-SPEC). Re-wrap only the not-yet-typed tail on resize. Cell width = `painter.layout_no_wrap("M".into(), font, color).size().x` [VERIFIED: `Painter::layout_no_wrap` returns `Arc<Galley>`; `painter.text` uses `galley.size()`]. Draw each char at `x = col * cell_w` (per-char `painter.text`, ~150 glyphs/frame is cheap) so cursor block and glyphs align exactly.

### Anti-Patterns to Avoid
- **Using egui key events / `Event::Text` for scoring or timing** (no per-event time; Ctrl/AltGr text drop) - capture layer only.
- **`GetKeyState` from the capture thread** (stale: its queue never reads key messages).
- **Passing `DefWindowProcW` straight as `lpfnWndProc`** - it is not `extern "system"` in windows-rs; write a trampoline.
- **Registering raw input before eframe/winit starts** - winit's `EventLoop::new` registration (event_loop.rs L208) would silently replace yours.
- **Panicking inside `extern "system"` callbacks** (abort) and `static mut` (denied in edition 2024) - use `OnceLock`/atomics/`catch_unwind`.
- **Painting from `logic`** - `App::logic` may not show UI (doc comment in `epi.rs`).
- **Drawing `␣` (U+2423) or relying on font fallback for it** - see Pitfall 4.

## Scancode Table (set 1 make codes; E0 = extended) and Finger Map

Position→VK identity is **verified** from ReactOS `dll/keyboard/kbdgr/kbdgr.c` (`scancode_to_vk`, `extcode0_to_vk`; fetched this session): e.g. `0x15 → 'Z'`, `0x2C → 'Y'`, `0x0C → VK_OEM_4`, `0x0D → VK_OEM_6`, `0x1A → VK_OEM_1`, `0x1B → VK_OEM_PLUS`, `0x27 → VK_OEM_3`, `0x28 → VK_OEM_7`, `0x29 → VK_OEM_5` (`{ VK_OEM_5, 0, {WCH_DEAD, 0xb0} }`, i.e. dead `^` / `°`), `0x2B → VK_OEM_2`, `0x56 → VK_OEM_102`, `E0 0x1D → VK_RCONTROL`, `E0 0x38 → VK_RMENU`, `E0 0x5B/5C/5D → VK_LWIN/RWIN/APPS`, `{ VK_OEM_6, 0, {WCH_DEAD, WCH_DEAD} }` (dead `´` / dead `` ` ``). ReactOS is a re-implementation of KBDGR, so the mapping is also protected by the required Windows-only round-trip test (below). Shift/AltGr layer characters are from domain knowledge `[ASSUMED]` until that test passes.

| Row | Key (base / Shift / AltGr) : scancode |
|-----|----------------------------------------|
| 0 | `^`(dead)/`°` : 0x29 · `1 !` 0x02 · `2 " ²` 0x03 · `3 § ³` 0x04 · `4 $` 0x05 · `5 %` 0x06 · `6 &` 0x07 · `7 / {` 0x08 · `8 ( [` 0x09 · `9 ) ]` 0x0A · `0 = }` 0x0B · `ß ? \` 0x0C · `´`(dead)/`` ` ``(dead) 0x0D · Backspace 0x0E |
| 1 | Tab 0x0F · `q` 0x10 (AltGr `@`) · `w` 0x11 · `e` 0x12 (AltGr `€`) · `r` 0x13 · `t` 0x14 · `z` 0x15 · `u` 0x16 · `i` 0x17 · `o` 0x18 · `p` 0x19 · `ü` 0x1A · `+ * ~` 0x1B · Enter 0x1C |
| 2 | CapsLock 0x3A · `a` 0x1E · `s` 0x1F · `d` 0x20 · `f` 0x21 · `g` 0x22 · `h` 0x23 · `j` 0x24 · `k` 0x25 · `l` 0x26 · `ö` 0x27 · `ä` 0x28 · `# '` 0x2B |
| 3 | LShift 0x2A · `< > \|`(AltGr) 0x56 · `y` 0x2C · `x` 0x2D · `c` 0x2E · `v` 0x2F · `b` 0x30 · `n` 0x31 · `m` 0x32 (AltGr `µ`) · `, ;` 0x33 · `. :` 0x34 · `- _` 0x35 · RShift 0x36 |
| 4 | LCtrl 0x1D · LWin E0 0x5B · LAlt 0x38 · Space 0x39 · AltGr E0 0x38 · RWin E0 0x5C · Menü E0 0x5D · RCtrl E0 0x1D |

Notes: numpad `/` is `E0 0x35` and numpad Enter `E0 0x1C` (different keys from main `-`/Enter - the `e0` bit is part of the key identity); F12 = 0x58; F13-F24 = 0x64-0x6E, F24 = 0x76 (the "safe injection keys" for tests). Finger map (mirror-symmetric, from UI-SPEC colour table): Pinky L: `^ 1 Q A Y < Tab Caps LShift LCtrl`; Pinky R: `0 ß ´ P Ü + Ö Ä # - Enter Backspace RShift RCtrl`; Ring L `2 W S X`, R `9 O L .`; Middle L `3 E D C`, R `8 I K ,`; Index L `4 5 R T F G V B`, R `6 7 Z U H J N M`; Thumb: `Space`, Alt, Win (L/R), AltGr, Menü. Geometry rows (UI-SPEC) each sum to 15 u and the Phase-1 unlocked set is `A S D F J K L Ö Space`: encode both as unit tests (row width = 15.0, no rect overlaps, every table KeyId appears exactly once in the geometry, `Y`/`Z` swapped vs. QWERTY, `<>` immediately left of `Y`).

**Required Windows-only table test (`tippen-input/tests/layout_roundtrip.rs`):** `LoadKeyboardLayoutW("00000407", KLF_NOTELLSHELL)` → HKL; for every table entry `MapVirtualKeyExW(sc | (e0<<8), MAPVK_VSC_TO_VK_EX, hkl)` → VK, then `MapVirtualKeyExW(vk, MAPVK_VK_TO_CHAR, hkl)`: "unshifted character ... Dead keys (diacritics) are indicated by setting the top bit"; letters come back **uppercased** [CITED: MapVirtualKeyExW doc] - compare lower-cased; assert dead bit set for `^`/`´`. For Shift/AltGr layers use `ToUnicodeEx(vk, sc, keystate, buf, flags = 0x4, hkl)` (bit 2 = do not change keyboard state, Win10 1607+, per PITFALLS/Microsoft) inside the test only. This test does not touch the active layout or live dead-key state.

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| Text drawing + glyph metrics | own glyph atlas | egui `Painter::text`/`layout_no_wrap` + bundled Hack | cell width/advance come from the font; ä ö ü ß covered (verified, see Pitfall 4) |
| Charts | custom bar painting for the histogram | `egui_plot::Plot` + `BarChart` | verified API; axis labels, bounds, grid built in |
| Win32 bindings | hand-written `extern "system"` decls | `windows` 0.101 | typed flags/handles; only the wndproc/subclass trampolines are hand-written |
| Clipboard ("Messwerte kopieren") | `arboard`/Win32 clipboard | `ctx.copy_text(String)` [VERIFIED: context.rs L2014] | eframe `clipboard` feature is default |
| Keyboard layout translation | `ToUnicodeEx` on the live path | static table (+ test-only round trip) | dead-key state corruption; determinism |
| Monotonic time | `GetTickCount`, `GetMessageTime`, `SystemTime` | `std::time::Instant` (QPC on Windows [CITED: std docs]) | `MSG.time` is a coarse tick clock; keep only as a diagnostics column |
| Random text | custom PRNG | `rand` 0.10 + `rand_chacha` | seeded tests |
| Window subclass chains | manual `SetWindowLongPtr(GWLP_WNDPROC)` | `with_msg_hook` (preferred) or comctl32 `SetWindowSubclass` | hand-rolled proc swapping breaks chain removal order |
| Percentiles/histogram | external stats crate | ~40 lines in `jitter.rs` (sort + index; fixed bins) | trivial, fully testable; avoid dependency |

**Key insight:** the dangerous parts of this phase are *semantics* (what counts as a keystroke, when scoring is blocked, which source is authoritative), not APIs. Isolate them as pure functions with scripted-event tests; the Win32/egui layers stay thin.

## Runtime State Inventory

Not a rename/refactor/migration phase (Greenfield). Omitted per template. The only "state" notes: none persisted (no persistence in Phase 1; window close needs no confirmation).

## Spike Protocol (decision A vs. B) - recommended method and report format

The spike is a first-class deliverable (Success Criterion 4). Build both sources first (parallel run, D-17), then execute:

**Automated harness (`cargo run -p tippen-input --example spike_inject`, or an `#[ignore]` test):** `SendInput` with `KEYEVENTF_SCANCODE` for **F13–F24 scancodes (0x64–0x6E, 0x76)** - keys that no common application acts on `[ASSUMED harmless; also assumed to produce WM_INPUT with a NULL device handle]` - at pseudo-random intervals (log-normal, median ~180 ms, ≥1000 events), recording `t_send = now_us()` immediately before each call. Metrics per source: latency distribution `t_recv − t_send` (min/median/p95/max), and the interval histogram + raster detector on the *received* stamps. Include a load phase (request_repaint every 16 ms, as in the key-flash animation) because that is where B is expected to degrade. Must be run in the **release** build (debug egui can take tens of ms per frame).
**Manual protocol (user types, ≈200 keys + specific probes), logged via `Messwerte kopieren`:**

| Probe | What to press | Record | Why |
|-------|---------------|--------|-----|
| Repeat | hold `a` ≥ 2 s | count of Down events on A and B; repeat flags; delay/rate | INPUT-01 |
| AltGr | AltGr+Q, AltGr+E, AltGr+7, AltGr alone | exact event sequence per source: is there `0x1D` (no E0) before `E0 0x38`? flags, Δt between them, VKey/Message fields | decides A1 (fake LCtrl in raw input?) |
| Dead keys | `^`+Space, `^`+`a`, `´`+`e`, `` ` ``(Shift+´)+Space | raw events must be plain 0x29/0x0D Down/Up; no extra events; table gives `Dead` | INPUT-04 prep, no `ToUnicode` involved |
| Caps Lock | toggle on/off; type with caps on | `GetKeyState` low bit vs. our flip-tracker vs. LED; event flags | INPUT-05 |
| Layout change | add en-US, Win+Space | LANGID, KLID, `GetKeyboardLayout` timing; raw scancodes unchanged under A (layout-independent!) | proves why the guard blocks scoring |
| Focus loss | hold a key, Alt-Tab away, release, return; Win key | `RIM_INPUT` vs `RIM_INPUTSINK` wParam values seen; events delivered while unfocused (must be dropped before any buffer) | D-20, privacy |
| Rollover/junk | press ≥7 keys; Home/Del with NumLock on; Pause | overrun codes, fake shifts, E1 flags | normalizer filters |
| Priority | thread at normal vs HIGHEST | latency p95 change | keep only if it helps |
| AV/privacy | first run of the exe | any Defender/SmartScreen reaction to an `INPUTSINK` registration | A's main non-technical risk `[ASSUMED]` |
| Sticky Keys | press Shift 5× | does the prompt steal focus? | PITFALLS gap |

**Decision rule (record verbatim in the report):** choose **A** if (1) it receives foreground events reliably with the message-only window, (2) shows no 16.7 ms raster and its latency p95 is below B's under repaint load, (3) the repeat/AltGr behaviour is normalizable, and (4) no AV reaction. Choose **B** only if A fails (1) or (4), or B's measured raster/latency equals A's. Report file: `.planning/phases/01-tippfenster-pr-zise-eingabe/01-SPIKE.md` with sections: Environment (keyboard model, polling rate if known, Windows build 10.0.26300, GPU, refresh rate), Method, Results tables (the probes above), Plots/numbers (A vs B), `DECISION: A|B`, Rationale, Consequences (default source in `App::new`, fallback behaviour). The decision also becomes a row in STATE.md/PROJECT.md key decisions.

**Raster-detector heuristic (define in plan; recommended, `[ASSUMED]` thresholds - validate with synthetic tests):** for candidate periods T ∈ {16.667 ms, monitor period from `ViewportInfo::monitor_refresh_rate` (if different), 8.333 ms}, compute `R = |mean(exp(2πi·Δt/T))|` over key-down→key-down intervals (exclude intervals > 2 s, repeats, first_after_focus, pure-modifier chords). Rayleigh statistic `Z = n·R²`: flag "raster erkennbar" when `n ≥ 100` and `Z > 15` (uniform phases give E[Z]≈1; threshold is conservative for 3 tested periods). Unit tests: synthetic stamps rounded to 16.667 ms ⇒ detected; log-normal (σ≈0.3) intervals with `ChaCha` seed ⇒ not detected; n < 100 ⇒ "zu wenige Daten". Note 125 Hz keyboards quantize to 8 ms in hardware - T = 8.333 may produce a borderline reading; document, do not treat as a bug.

## Common Pitfalls

### Pitfall 1: The VS "Build Tools" install cannot link Rust
**What goes wrong:** `cargo build` fails with `link.exe not found` (or the Git GNU `link.exe` error). **Why:** only `Workload.MSBuildTools` is installed; no `VC\` tree, no Windows SDK [VERIFIED]. **Avoid:** Wave 0 adds `Microsoft.VisualStudio.Workload.VCTools --includeRecommended` first; acceptance = vswhere query + `Windows Kits\10\Lib` exists. **Warning sign:** `rustc` installs fine but the first `cargo build` of any crate dies at link.

### Pitfall 2: winit's keyboard raw-input registration vs. yours
**What goes wrong:** Source A receives nothing (or stops after a winit call). **Why:** one registered window per device class per process; winit registers keyboard+mouse at `EventLoop::new` (`DeviceEvents::default()`) and again only in `listen_device_events` [VERIFIED: event_loop.rs L208, L490; Microsoft quote above]. **Avoid:** register from the creation closure/after the loop is built; never call `listen_device_events` (eframe doesn't); assert in the spike that A's WM_INPUT arrives. **Fallback:** Source B is unaffected.

### Pitfall 3: Message-only window + sink = system-wide keystrokes inside your process
**What goes wrong:** the process receives every keystroke of every app (keylogger-shaped behaviour, AV heuristic risk, violates D-20). **Avoid:** drop at the source: `wParam==RIM_INPUT` + foreground HWND check *before* anything is queued; never log/store dropped events; no scancode logging in tracing. State this in the code comment and in the security section.

### Pitfall 4: Font glyph coverage - `␣` (U+2423) is not in Hack
**What goes wrong:** the diagnostics `Zeichen` column (UI-SPEC: "`␣` as `Space`") would show a tofu box. **Evidence:** a cmap parse of egui 0.38's `Hack-Regular.ttf` and Hack v3.003 `Hack-Bold.ttf` over `äöüßÄÖÜ^´`·µ−–„“€§°²³@{}[]\|~<>#+*-.,;:'"!?/()=&%$` found **only U+2423 missing** (every other char present). **Avoid:** draw a small open-box shape with the painter, or print the word `Space`; do not depend on `system_fonts` fallback. Hack-Bold is not shipped with egui - fetch from the Hack release (hash above) and `include_bytes!` it; register `FontFamily::Name("mono-bold".into())` via `fonts.families.insert(..)` in `FontDefinitions` and `ctx.set_fonts(fonts)` [API from the 0.38 `custom_font` example: `FontData::from_static`, `font_data.insert(name, Arc::new(..))`].

### Pitfall 5: Stale API knowledge (eframe 0.38)
`App::update` no longer exists (use `ui`, optional `logic`); `TopBottomPanel/SidePanel` → `Panel`; `Panel::show_inside` deprecated → `show`; `CentralPanel::show(ui, ..)` takes `&mut Ui`; `Painter::rect_stroke` needs `StrokeKind`, radius type `CornerRadius`. ARCHITECTURE.md still says "start of `update`". The planner must tell executors to read the 0.38 sources/`cargo doc`, not memory.

### Pitfall 6: egui steals keys via focus (Tab/Space/Enter) on the diagnostics screen
A clicked button keeps keyboard focus and Space/Enter would "click" it while the user is testing keys. **Avoid:** strip all key/text events except F12 in `raw_input_hook` (Pattern 1). Because capture is independent, nothing is lost. `[ASSUMED]` this does not affect egui's focus/`WindowFocused` handling (non-key events stay) - add a kittest or manual check.

### Pitfall 7: Held keys across focus changes
Alt-Tab/Win-key leave stuck "held" entries or deliver stray Up events → a later genuine press is misclassified as repeat or an Up scores. **Avoid:** Normalizer rule 6 + tests with scripted sequences (down, focus-loss, up-outside, regain, down).

### Pitfall 8: Console window / invisible panics
`#![windows_subsystem = "windows"]` unconditional (CLAUDE.md wording) hides stderr in debug runs; egui's examples use `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` [VERIFIED: hello_world L1]. **Recommendation:** use `cfg_attr` (GUI subsystem in release, console in dev) **plus** tracing-to-file and a panic hook writing to `%LOCALAPPDATA%\tippen\`; Success Criterion 1 is verified on the release exe by reading the PE optional-header `Subsystem` (value 2 = GUI) in an automated test. Flag to the user as a small deviation from the literal CLAUDE.md line (open question O2).

### Pitfall 9: Timing artifacts you create yourself
Debug builds, vsync-blocked frames during the key-flash animation, and doing work between `GetMessageW` and `now_us()`. **Avoid:** stamp is the first statement; capture thread does no allocation/logging per event; run all timing work in `--release`; histogram bins are 2 ms; show `MSG.time` only as a diagnostics column.

### Pitfall 10: Layout guard false negatives
LANGID 0x0407 does not guarantee QWERTZ (Neo2 etc. register under German) `[ASSUMED]`. Add the KLID check and show the hex id always (UI-SPEC does). Also: raw scancodes are layout-independent, so under a US layout the app would still "recognize" QWERTZ positions while Windows produces other characters - that is exactly why INPUT-05 must block scoring.

### Pitfall 11: AltGr / Alt side effects in a winit window
`WM_SYSKEYDOWN` goes to `DefWindowProc` in winit (event_loop.rs L1767-1771), so Alt+key may beep and F10 sets the SC_KEYMENU flag [CITED: WM_KEYDOWN remarks]. Not scoring-relevant in Phase 1; note for the spike log and Phase 8.

### Pitfall 12: Key-flash repaint loop keeps the UI thread busy
Needed by UI-SPEC (16 ms repaint during 120/250 ms flashes), but it is the scenario that degrades Source B. Keep repaint requests scoped to active flashes; verify idle CPU ≈ 0 after flashes expire.

## Code Examples

### Interval statistics (pure, `tippen-core::jitter`)
```rust
pub fn percentile(sorted_ms: &[f64], p: f64) -> f64 { // nearest-rank; sorted ascending, non-empty
    let idx = ((p * sorted_ms.len() as f64).ceil() as usize).clamp(1, sorted_ms.len()) - 1;
    sorted_ms[idx]
}
pub fn histogram_2ms(intervals_ms: &[f64]) -> [u32; 300] {   // 0..600 ms, 2 ms bins (UI-SPEC)
    let mut bins = [0u32; 300];
    for &x in intervals_ms { if (0.0..600.0).contains(&x) { bins[(x / 2.0) as usize] += 1; } }
    bins
}
```
### egui_plot bar chart (API verified in egui_plot 0.39.0 source)
```rust
use egui_plot::{Bar, BarChart, Plot};
let bars: Vec<Bar> = bins.iter().enumerate()
    .map(|(i, &n)| Bar::new(i as f64 * 2.0 + 1.0, n as f64).width(2.0).fill(egui::Color32::from_rgb(0x4F, 0xA8, 0xF0)))
    .collect();
Plot::new("intervals").height(160.0).x_axis_label("Intervall (ms)").y_axis_label("Anzahl")
    .show_grid([false, true]).allow_zoom(false).allow_drag(false).allow_scroll(false)
    .default_x_bounds(0.0, 600.0)
    .show(ui, |plot_ui| plot_ui.bar_chart(BarChart::new("Intervalle", bars)));
```
### Caps / layout probes (UI thread; windows 0.101)
```rust
let caps_on = unsafe { GetKeyState(VK_CAPITAL.0 as i32) } & 1 != 0;          // VK_CAPITAL = VIRTUAL_KEY(20)
let hkl = unsafe { GetKeyboardLayout(0) };                                    // HKL(*mut c_void)
let langid = (hkl.0 as usize & 0xFFFF) as u16;                               // 0x0407 = de-DE
```
### PE subsystem check (automatable "no console" test, `tippen-app/tests/pe_subsystem.rs`)
Read `target/release/tippen-app.exe`: `e_lfanew` at 0x3C → `PE\0\0` → optional header at +24 → `Subsystem` u16 at optional-header offset 68; assert `== 2` (IMAGE_SUBSYSTEM_WINDOWS_GUI). `[ASSUMED offsets - standard PE/COFF layout]`.

## State of the Art

| Old Approach | Current Approach | When Changed | Impact |
|--------------|------------------|--------------|--------|
| `eframe::App::update(&mut self, ctx, frame)` | `App::ui(&mut self, ui, frame)` + optional `App::logic(ctx, frame)` | egui 0.34-0.38 line [CITED: CHANGELOG "Replace App::update with fn logic and fn ui" #7775] | All sample code in older docs is wrong |
| `TopBottomPanel/SidePanel::show(ctx, ..)` | `egui::Panel::{top,bottom,left,right}(id).show(ui, ..)` | 0.38 sources | |
| `RoundingU8`/`Rounding` | `CornerRadius`, `rect_stroke(..., StrokeKind)` | 0.31+ | painter code |
| winit raw device keyboard events | winit registers keyboard raw input itself (DeviceEvent::Key, no timestamps) | 0.30 | A overrides the registration |
| winit event timestamps | still absent (PR open at STACK time) | — | capture stays external |

**Deprecated/outdated:** `GetMessageTime` for precision; `WH_KEYBOARD_LL`; `Panel::show_inside`.

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | Raw input (A) may or may not contain the AltGr fake LCtrl; handling rule (5 ms pairing) is a guess | Pattern 5, Spike | Spurious Strg flash; Phase 8 AltGr scoring design |
| A2 | A message-only window gets no WM_INPUT without `RIDEV_INPUTSINK`; `RIM_INPUT` is set for a separate-thread window while the app is foreground | Pattern 2 | A's drop-filter might drop everything (then rely on GetForegroundWindow check) |
| A3 | `SendInput` with scancodes 0x64-0x6E/0x76 (F13-F24) is harmless in the foreground app and yields WM_INPUT (NULL hDevice) | Spike | Automated harness unusable → manual protocol only |
| A4 | Shift/AltGr layer characters in the scancode table (only base layer + dead-key positions are source-verified) | Scancode Table | wrong chars for Phase 8; caught by round-trip test |
| A5 | ReactOS `kbdgr.c` position→VK equals Microsoft's KBDGR | Scancode Table | table error; caught by round-trip test |
| A6 | `SetWindowSubclass` (B1) may sit in a chain with accesskit's subclass | Alternatives | only relevant if B1 chosen |
| A7 | VCTools install needs elevation (shell was admin at research time) | Installation | extra human checkpoint |
| A8 | `GetKeyboardLayoutNameW` KLID check detects Neo-type layouts | Pattern 6 | false "ok" on exotic layouts |
| A9 | Raster-detector thresholds (n ≥ 100, Z > 15, periods set) | Spike | false positives/negatives; validated by synthetic tests |
| A10 | NumLock fake-shift (`E0 0x2A/0x36`) filtering | Pattern 5 | stray modifier events on nav keys |
| A11 | Stripping all egui key events (except F12) leaves focus/WindowFocused handling intact | Pitfall 6 | overlay logic wrong |
| A12 | Defender/SmartScreen won't flag an `INPUTSINK` registration | Spike | A unusable on this machine |
| A13 | `egui_kittest` harness API usable for UI tests | Validation | skip UI snapshot tests |
| A14 | wgpu initializes on the user's GPU | Stack | fallback to `glow` feature |
| A15 | `SetThreadPriority(HIGHEST)` helps capture latency | Pattern 2 | negligible; measured in spike |
| A16 | PE optional-header offset for Subsystem (68) | Code Examples | test bug only |

## Open Questions

1. **Which B implementation?** D-18 says "Fenster-Subclass"; this research recommends `with_msg_hook` as the implementation (same thread/stamp semantics, no HWND, no comctl32 chain). Recommendation: planner treats it as Claude's-discretion implementation of B and keeps the status-bar label `B · Fenster-Hook` (already in UI-SPEC); build B1 only if the hook proves insufficient.
2. **`windows_subsystem` unconditional vs. `cfg_attr(not(debug_assertions))`?** Recommendation `cfg_attr` + file logging + PE-header test on the release exe. Needs a one-line acknowledgement since CLAUDE.md writes the unconditional form.
3. **Which intervals feed the histogram/jitter stats?** Recommendation: consecutive non-repeat Down events of non-modifier keys, same source, interval ≤ 2 s, excluding `first_after_focus`; the A/B panel compares matched events across sources.
4. **Is a second keyboard layout acceptable to add for testing INPUT-05?** Only `de-DE` is installed; a temporary en-US layout is needed for the layout-change probe (manual user step).
5. **Retroactive retraction of the synthetic-LCtrl flash** - implement in Phase 1 or defer to Phase 8? Recommendation: implement the 5 ms pairing in the normalizer (cheap) but treat visual polish as optional if the spike shows raw input has no fake LCtrl.

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| rustup / rustc / cargo | everything | ✗ (no `~/.cargo`, `command -v` empty) | — | install (rustup-init 1.29.3 reachable, sha verified) |
| MSVC C++ build tools (`link.exe`, `VC\Tools`) | linking `x86_64-pc-windows-msvc` | ✗ (VS 18.12 BuildTools has only `Workload.MSBuildTools`; no `VC\`) | — | **add `Workload.VCTools`** (blocking) |
| Windows 11 SDK (`Windows Kits\10\Lib`) | linking user32/comctl32 import libs | ✗ | — | comes with VCTools recommended `Windows11SDK.26100` |
| winget | optional VS install path | ✓ | `Microsoft.VisualStudio.BuildTools` 18.13.0 | `setup.exe modify` |
| Admin rights in this shell | VS modify | ✓ (IsInRole(Administrator) = True) | — | UAC checkpoint |
| Network (crates.io, static.rust-lang.org, github.com) | downloads | ✓ | — | — |
| Windows build | target | ✓ | 10.0.26300 (Win 11) | — |
| Keyboard layout de-DE (0407:00000407) | INPUT-02/05 | ✓ (only layout installed) | — | add en-US temporarily for tests |
| Python 3.11, Node 26.14 | helper scripts (not required) | ✓ | — | — |
| Git | VCS | ✓ | (`link.exe` of Git is on PATH - see Pitfall 1) | — |
| Physical German keyboard | spike manual probes | assumed ✓ (user) | model unknown - record in spike report | — |
| GPU/wgpu | eframe default renderer | unknown | — | `glow` feature |

**Missing dependencies with no fallback:** MSVC C++ workload + Windows SDK (installable in Wave 0; the single hard blocker).
**Missing dependencies with fallback:** none other.

## Validation Architecture

> `workflow.nyquist_validation` is `true` in `.planning/config.json` (verified) - section required.

### Test Framework
| Property | Value |
|----------|-------|
| Framework | built-in `cargo test` (Rust 1.100.1) + proptest 1.12.0 (core); optional egui_kittest 0.38.0 |
| Config file | none yet - Wave 0 creates workspace `Cargo.toml`, `rust-toolchain.toml` |
| Quick run command | `cargo test -p tippen-core` (target < 30 s after the first build) |
| Full suite command | `cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all --check` |

### Phase Requirements → Test Map
| Req ID | Behavior | Test Type | Automated Command | File Exists? |
|--------|----------|-----------|-------------------|-------------|
| INPUT-01 | repeat = Down-while-held ignored; first_after_focus; held sync after Alt-Tab; overrun/junk dropped | unit + proptest (scripted events) | `cargo test -p tippen-core normalizer` | ❌ Wave 0 |
| INPUT-01 | stamps not frame-quantized (A) | automated hardware-in-loop (SendInput F13-F24, `#[ignore]`, release) | `cargo test -p tippen-input --release --test inject -- --ignored --nocapture` | ❌ Wave 0 |
| INPUT-01 | raster detector: synthetic quantized ⇒ detected, log-normal ⇒ not, n<100 ⇒ insufficient | unit | `cargo test -p tippen-core jitter` | ❌ Wave 0 |
| INPUT-02 | scancode table complete/unique; Y/Z swap; dead keys flagged; finger map; geometry rows = 15 u, no overlaps, unlocked set | unit | `cargo test -p tippen-core keymap layout` | ❌ Wave 0 |
| INPUT-02 | table equals live de-DE layout | Windows-only integration (loads HKL `00000407`, no injection) | `cargo test -p tippen-input --test layout_roundtrip` | ❌ Wave 0 |
| INPUT-05 | gate: caps/layout/focus/diag/source-error ⇒ no scoring, no error, cursor unchanged; resumes at same char | unit | `cargo test -p tippen-core session::gate` | ❌ Wave 0 |
| INPUT-05 | Caps/layout probes return sane values on this machine | Windows-only smoke | `cargo test -p tippen-input --test sysinfo` | ❌ Wave 0 |
| INPUT-06 | histogram bins, min/median/p95, A/B matcher on synthetic streams, ring buffer 50 | unit | `cargo test -p tippen-core jitter ab` | ❌ Wave 0 |
| INPUT-06 | diagnostics visuals (histogram, tables) | manual/optional kittest snapshot | manual (see below) | ❌ |
| FLOW-01 | app starts in typing state with cursor on char 0, no widget focus, F12 only key reaching egui | unit (state) + manual | `cargo test -p tippen-core session::start` / manual | ❌ Wave 0 |
| FLOW-03 | wrong key holds cursor, marks pending error, correct key advances + marks "corrected"; Backspace no-op; Shift+letter = wrong | unit + proptest (cursor monotonic) | `cargo test -p tippen-core session` | ❌ Wave 0 |
| FLOW-04 | next-key = key of expected char (table lookup incl. Space → thumb); every word-list char ∈ unlocked set | unit | `cargo test -p tippen-core text keymap` | ❌ Wave 0 |
| SC1 | no console window | automated PE-header check on release exe | `cargo build --release -p tippen-app && cargo test -p tippen-app --test pe_subsystem` | ❌ Wave 0 |
| text wrap | wrap/scroll invariants (cursor only in line 1-2, ≥1 preview line, trailing space on its line, columns 32–48) | unit + proptest | `cargo test -p tippen-core text::wrap` | ❌ Wave 0 |

### Manual-only (justified: needs a human on the physical keyboard / eyes)
| Behavior | Why manual | Procedure |
|----------|------------|-----------|
| Spike probes (AltGr, dead keys, Caps, repeat, layout switch, focus loss, AV reaction) | real hardware + OS shortcuts | Spike protocol table; paste `Messwerte kopieren` into `01-SPIKE.md` |
| Visual fidelity: colours, glow, flash decay, overlay priority, typed-dim/amber, 3-line scroll | rendering | `cargo run --release`, check against UI-SPEC |
| DPI 100/125/150%, min size 1024×640, monitor move | display setup | UI-SPEC backstop items |
| Held key produces no extra strokes (end-to-end) | physical key hold | hold `a` 3 s in typing view; cursor advances once |
| No keystrokes captured outside the window (D-20) | privacy check | with diagnostics open, type in Notepad: event list must stay empty |

### Sampling Rate
- **Per task commit:** `cargo test -p tippen-core` (+ `cargo check --workspace`)
- **Per wave merge:** full suite command above (+ `cargo build --release`)
- **Phase gate:** full suite green, PE-subsystem test green, `01-SPIKE.md` present with `DECISION:` line, manual checklist signed off, before `/gsd-verify-work`

### Wave 0 Gaps
- [ ] MSVC VCTools workload + Windows SDK, rustup + toolchain (blocking everything)
- [ ] Workspace skeleton: root `Cargo.toml`, `rust-toolchain.toml`, `.gitignore` (none exists), three crates, `#![forbid(unsafe_code)]` in core
- [ ] `tippen-core` test modules above (keymap/layout, normalizer, session, text, jitter)
- [ ] `tippen-input/tests/{layout_roundtrip,sysinfo}.rs`, `#[ignore]` `inject.rs`
- [ ] `tippen-app/tests/pe_subsystem.rs`
- [ ] Fetch `Hack-Bold.ttf` (hash above) + license note

## Security Domain

> `security_enforcement` is enabled in `.planning/config.json` (`security_asvs_level: 1`, `security_block_on: high`).

### Applicable ASVS Categories
| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2 Authentication | no | single local user, no accounts |
| V3 Session Management | no | — |
| V4 Access Control | no | — |
| V5 Input Validation | yes | validate every OS-provided struct: `GetRawInputData` return `== u32::MAX` check and size, bounds-checked scancode table lookup (`Option`), ignore unknown `dwType`; word list validated against charset by test |
| V6 Cryptography | no | none in Phase 1 (no secrets, no network) |
| V7/V8 Error handling / data protection | yes | never log or persist key identities/typed text; drop non-foreground events before queueing; log files contain only diagnostics-free technical messages |
| V10/V14 Config & supply chain | yes | crate legitimacy audit done; verify rustup-init sha256; verify Hack-Bold sha256; commit `Cargo.lock` |

### Known Threat Patterns for this stack
| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| Process receives system-wide keystrokes via `RIDEV_INPUTSINK` (keylogger-shaped; secret leakage from other apps) | Information disclosure | Drop at the capture thread unless `RIM_INPUT` **and** foreground HWND == own window; no buffering/logging of dropped events; unit-test the filter with a fake source; manual Notepad check |
| Antivirus/SmartScreen flags raw-input sink | Denial of service (availability) | Spike probe; fallback to B; no global hook (`WH_KEYBOARD_LL` forbidden by requirements) |
| Unsafe FFI: dangling refdata/handle, wrong struct size, panic across `extern "system"` | Tampering / DoS | `unsafe` confined to `tippen-input`; every `unsafe` block commented with invariant; no `static mut`; no panics in callbacks; stop thread via `PostMessage`+join; remove registration (`RIDEV_REMOVE`) on exit |
| Diagnostics clipboard export leaks typed content | Information disclosure | export only scancodes/flags/timings from own-window events (Phase-1 text is random drills, low sensitivity); document |
| Malicious/mismatched font or crate asset | Tampering | hash-pinned Hack-Bold; crates from crates.io with lockfile |
| DLL search-order hijack for `comctl32` (B1 only) | Elevation of privilege | avoid B1 (prefer `with_msg_hook`); if used, rely on default system DLL loading |

## Sources

### Primary (HIGH confidence)
- crates.io API (versions, `rust_version`, dependency lists, features) for eframe 0.38.0, egui, egui_plot 0.39.0, windows 0.101.0, winit 0.30.13, rand, tracing, etc. - queried 2026-12-13
- `windows` 0.101.0 crate source (downloaded .crate): `UI/Input/mod.rs` (RegisterRawInputDevices, GetRawInputData, RAWINPUT*, RAWKEYBOARD, RIDEV_*), `UI/WindowsAndMessaging/mod.rs` (RI_KEY_*, WM_*, HWND_MESSAGE, CreateWindowExW, GetMessageW, RegisterClassW cfg), `UI/Shell/mod.rs` (SetWindowSubclass, SUBCLASSPROC), `UI/Input/KeyboardAndMouse/mod.rs` (GetKeyState, GetKeyboardLayout, MapVirtualKeyExW, SendInput, KEYEVENTF_*), Cargo feature names
- winit 0.30.13 source: `platform_impl/windows/event_loop.rs` (raw-input registration L208/L490, msg_hook dispatch L405-425, WM_SETFOCUS/KILLFOCUS, WM_SYSKEYDOWN), `raw_input.rs`, `platform/windows.rs` (`with_msg_hook`)
- egui/eframe 0.38.0 sources: `crates/eframe/src/epi.rs` (App trait, NativeOptions hooks, HasWindowHandle impls), `lib.rs`, `examples/hello_world`, `examples/custom_font`, `CHANGELOG.md`; egui crate `panel.rs`, `painter.rs`, `context.rs`, `viewport.rs`; egui_plot 0.39.0 `bar_chart.rs`/`plot.rs`
- Microsoft Learn: RAWINPUTDEVICE, RegisterRawInputDevices ("Only one window per raw input device class ... within a process"), WM_INPUT, RAWKEYBOARD, WM_KEYDOWN, GetKeyState, GetKeyboardLayout, MapVirtualKeyExW, SetWindowSubclass (no cross-thread subclassing), VS Build Tools workload/component IDs (VS 2026 / 18.0 table)
- doc.rust-lang.org `std::time::Instant` (Windows = QueryPerformanceCounter)
- static.rust-lang.org stable manifest (1.100.1); rustup-init 1.29.3 `--help`, sha256
- ReactOS `dll/keyboard/kbdgr/kbdgr.c` (German scancode→VK, dead keys)
- Local probes: vswhere, `ls`, `where link.exe`, `Get-WinUserLanguageList`, winget search, admin check; Hack v3.003 download + cmap analysis

### Secondary (MEDIUM confidence)
- Web search summary on AltGr fake LControl (QEMU/Flutter/Unity/Wine threads) - confirms legacy-message behaviour, **not** raw-input behaviour
- `.planning/research/{STACK,ARCHITECTURE,PITFALLS}.md` (project-level, prior session)

### Tertiary (LOW confidence)
- None used for decisions; all unverified items are in the Assumptions Log. (Context7 MCP was not available as a callable tool in this session; crate sources and Microsoft docs were read directly instead.)

## Metadata

**Confidence breakdown:**
- Standard stack: HIGH - versions and APIs read from registry/crate sources
- Architecture (A/B design, winit coexistence): MEDIUM-HIGH - source-verified wiring; runtime behaviour (RIM_INPUT semantics, AltGr, timing delta) intentionally left to the spike
- Scancode table: HIGH for position→VK (ReactOS + MS naming), MEDIUM for shift/AltGr layers until the round-trip test runs
- Pitfalls: HIGH for toolchain/API/font findings (verified), MEDIUM for input quirks
- Validation architecture: MEDIUM - automation of raw-input via SendInput unproven here

**Research date:** 2026-12-13
**Valid until:** ~2026-12-27 for crate versions (egui/windows-rs release fast); Windows semantics stable
