---
phase: "1"
slug: "tippfenster-pr-zise-eingabe"
# status lifecycle: draft (seeded by plan-phase) → validated (set by validate-phase §6)
# audit-milestone §5.5 distinguishes NOT-VALIDATED (draft) from PARTIAL (validated + nyquist_compliant: false) (#2117)
status: draft
nyquist_compliant: false
wave_0_complete: false
created: "2026-12-13"
---

# Phase 1 — Validation Strategy

> Per-phase validation contract for feedback sampling during execution. Source: `01-RESEARCH.md` §Validation Architecture.

---

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | built-in `cargo test` (Rust 1.100.1) + proptest 1.12.0 (tippen-core); optional egui_kittest 0.38.0 |
| **Config file** | none — Wave 0 creates workspace `Cargo.toml`, `rust-toolchain.toml` |
| **Quick run command** | `cargo test -p tippen-core` |
| **Full suite command** | `cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all --check` |
| **Estimated runtime** | ~30 seconds (after first build; first build several minutes) |

---

## Sampling Rate

- **After every task commit:** Run `cargo test -p tippen-core` (+ `cargo check --workspace`)
- **After every plan wave:** Run the full suite command (+ `cargo build --release`)
- **Before `/gsd-verify-work`:** Full suite green, PE-subsystem test green, `01-SPIKE.md` present with a `DECISION:` line, manual checklist signed off
- **Max feedback latency:** 30 seconds (core tests)

---

## Per-Task Verification Map

Filled by the planner/executor per task. Requirement → test map from research:

| Req | Behavior | Test Type | Automated Command | File Exists | Status |
|-----|----------|-----------|-------------------|-------------|--------|
| INPUT-01 | repeat ignored; first_after_focus; held-key sync; junk dropped | unit + proptest | `cargo test -p tippen-core normalizer` | ❌ W0 | ⬜ pending |
| INPUT-01 | stamps not frame-quantized (source A) | hardware-in-loop, `#[ignore]` | `cargo test -p tippen-input --release --test inject -- --ignored --nocapture` | ❌ W0 | ⬜ pending |
| INPUT-01 | raster detector (quantized ⇒ detected, log-normal ⇒ not, n<100 ⇒ insufficient) | unit | `cargo test -p tippen-core jitter` | ❌ W0 | ⬜ pending |
| INPUT-02 | scancode table complete/unique, Y/Z, dead keys, finger map, geometry 15 u | unit | `cargo test -p tippen-core keymap` | ❌ W0 | ⬜ pending |
| INPUT-02 | table equals live de-DE layout (HKL 00000407) | Windows integration | `cargo test -p tippen-input --test layout_roundtrip` | ❌ W0 | ⬜ pending |
| INPUT-05 | gate (caps/layout/focus/diag/source-error) ⇒ no scoring, cursor unchanged | unit | `cargo test -p tippen-core gate` | ❌ W0 | ⬜ pending |
| INPUT-05 | caps/layout probes sane on this machine | Windows smoke | `cargo test -p tippen-input --test sysinfo` | ❌ W0 | ⬜ pending |
| INPUT-06 | histogram bins, min/median/p95, A/B matcher, ring buffer 50 | unit | `cargo test -p tippen-core jitter` | ❌ W0 | ⬜ pending |
| FLOW-01 | starts in typing state, cursor on char 0 | unit + manual | `cargo test -p tippen-core session` | ❌ W0 | ⬜ pending |
| FLOW-03 | wrong key holds cursor, correct key advances + "corrected"; Backspace no-op | unit + proptest | `cargo test -p tippen-core session` | ❌ W0 | ⬜ pending |
| FLOW-04 | next-key lookup; word list ⊆ unlocked set | unit | `cargo test -p tippen-core text` | ❌ W0 | ⬜ pending |
| SC1 | no console window (PE subsystem = GUI) | automated | `cargo build --release -p tippen-app && cargo test -p tippen-app --test pe_subsystem` | ❌ W0 | ⬜ pending |
| wrap | cursor only line 1–2, ≥1 preview line, columns 32–48 | unit + proptest | `cargo test -p tippen-core wrap` | ❌ W0 | ⬜ pending |

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky*

---

## Wave 0 Requirements

- [ ] MSVC VCTools workload + Windows SDK, rustup + toolchain 1.100.1 (blocks everything)
- [ ] Workspace skeleton: root `Cargo.toml`, `rust-toolchain.toml`, `.gitignore`, crates `tippen-core` / `tippen-input` / `tippen-app`, `#![forbid(unsafe_code)]` in core
- [ ] `tippen-core` test modules (keymap, normalizer, session/gate, text/wrap, jitter)
- [ ] `tippen-input/tests/{layout_roundtrip,sysinfo}.rs`, `#[ignore]` `inject.rs`
- [ ] `tippen-app/tests/pe_subsystem.rs`
- [ ] Fetch `Hack-Bold.ttf` (sha256 from RESEARCH) + license note

---

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| Spike probes (AltGr, dead keys, Caps, repeat, layout switch, focus loss, AV) | INPUT-01/06, SC4 | real hardware + OS shortcuts | Spike protocol; paste "Messwerte kopieren" output into `01-SPIKE.md` |
| Visual fidelity (colours, flash decay, overlay priority, dim/amber, 3-line scroll) | FLOW-03/04 | rendering | `cargo run --release`, compare with UI-SPEC |
| DPI 100/125/150 %, min size 1024×640 | UI-SPEC backstop | display setup | resize / change scaling, nothing clipped |
| Held key produces no extra strokes end-to-end | INPUT-01 | physical key hold | hold `a` 3 s; cursor advances once |
| No keystrokes captured outside the window | D-20 | privacy | diagnostics open, type in Notepad: event list stays empty |
| Non-German layout warning | INPUT-05 | needs temporary en-US layout | add en-US, switch, overlay appears, nothing scored |

---

## Validation Sign-Off

- [ ] All tasks have `<automated>` verify or Wave 0 dependencies
- [ ] Sampling continuity: no 3 consecutive tasks without automated verify
- [ ] Wave 0 covers all MISSING references
- [ ] No watch-mode flags
- [ ] Feedback latency < 30s
- [ ] `nyquist_compliant: true` set in frontmatter

**Approval:** pending
