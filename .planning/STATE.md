---
gsd_state_version: "1.0"
current_phase: 1
current_phase_name: Tippfenster & präzise Eingabe
status: planning
stopped_at: Phase 1 context gathered
last_updated: "2026-12-13T12:59:25.341Z"
last_activity: 2026-12-13
last_activity_desc: Roadmap erstellt (9 Phasen, 52/52 Anforderungen zugeordnet)
state_head: 6717ea094f24eb31d79354ae31583bf557e9f893
progress:
  total_phases: 9
  completed_phases: 0
  total_plans: 0
  completed_plans: 0
  percent: 0
---

# Project State

## Project Reference

See: .planning/PROJECT.md (updated 2026-12-13)

**Core value:** Der Übungstext passt sich laufend und spürbar an die eigenen Fehler an — man tippt einfach, und die App übt automatisch genau das, was noch nicht sitzt.
**Current focus:** Phase 1 — Tippfenster & präzise Eingabe

## Current Position

Phase: 1 of 9 (Tippfenster & präzise Eingabe)
Plan: 0 of TBD in current phase
Status: Ready to plan
Last activity: 2026-12-13 — Roadmap erstellt (9 Phasen, 52/52 Anforderungen zugeordnet)

Progress: [░░░░░░░░░░] 0%

## Performance Metrics

**Velocity:**
- Total plans completed: 0
- Average duration: -
- Total execution time: 0.0 hours

**By Phase:**

| Phase | Plans | Total | Avg/Plan |
|-------|-------|-------|----------|
| - | - | - | - |

**Recent Trend:**
- Last 5 plans: -
- Trend: -

*Updated after each plan completion*

## Accumulated Context

### Decisions

Decisions are logged in PROJECT.md Key Decisions table.
Recent decisions affecting current work:

- [Roadmap]: 9 vertikale MVP-Phasen; Granularität "standard" bewusst überschritten (52 Anforderungen, Spike-Gate, zwei Hochrisiko-Eingabebereiche)
- [Roadmap]: Eingabe-Spike (Raw-Input-Thread A vs. Fenster-Subclass B, hinter `KeySource`-Trait) ist Teil von Phase 1 und Gate für alles Weitere
- [Roadmap]: Fortschritt/Tagesziel (Phase 7) vor vollem Zeichenumfang (Phase 8); AltGr/Tottasten bewusst spät
- [Roadmap]: Claude API als letzte Phase (9), rein additiv; App ist ohne sie vollständig

### Pending Todos

None yet.

### Blockers/Concerns

- [Phase 1]: Rust-Toolchain nicht installiert (rustup, x86_64-pc-windows-msvc, MSRV 1.95 für eframe 0.38); VS Build Tools 2026 vorhanden
- [Phase 1]: Erfassungsmechanismus offen — Spike muss AltGr (Fake-LCtrl?), Tottasten, Feststelltaste, Wiederholung und Layout-Check (0x0407) klären
- [Phase 3/4]: Modell- und Schwellenkonstanten sind Hypothesen — per simuliertem Tipper validieren
- [Phase 5]: Leipzig-Korpus-Lizenz widersprüchlich (CC BY vs. CC BY-NC); Tatoeba (CC BY 2.0 FR) verifiziert
- [Phase 9]: Claude-Modell-IDs und API-Version am Tag der Umsetzung neu prüfen

## Deferred Items

Items acknowledged and deferred at milestone close, most recent first:

| Category | Item | Status | Deferred At | Milestone |
|----------|------|--------|-------------|-----------|
| *(none)* | | | | |

## Session Continuity

Last session: 2026-12-13T12:59:25.288Z
Stopped at: Phase 1 context gathered
Resume file: F:/Develop/Projects/tippen/.planning/phases/01-tippfenster-pr-zise-eingabe/01-CONTEXT.md
