# Tippen — adaptiver 10-Finger-Trainer

## What This Is

Eine Rust-Desktop-App (Windows, ein Nutzer), die das Zehnfingersystem auf deutschem QWERTZ "schlau" beibringt: Es gibt keine Lektionen, man tippt einfach. Ein lokales adaptives Modell erkennt nach und nach die persönlichen Schwächen (falsche Tasten, langsame Tasten, Problem-Kombinationen, unrunder Rhythmus) und erzeugt gezielt Übungstext, der genau diese Schwächen trainiert. Nur neu freigeschaltete Tasten werden einmal separat vorgestellt.

## Core Value

Der Übungstext passt sich laufend und spürbar an die eigenen Fehler an — man tippt einfach, und die App übt automatisch genau das, was noch nicht sitzt.

## Requirements

### Validated

(None yet — ship to validate)

### Active

- [ ] Desktop-GUI-Fenster in Rust (kein Terminal), mit Bildschirmtastatur (deutsches QWERTZ) und Finger-Zuordnung/Farben
- [ ] Endloser Tipp-Flow ohne Lektionen: App öffnen, sofort tippen, Text fließt nach
- [ ] Schrittweise Tastenfreischaltung: Start mit Grundreihe (asdf jklö), weitere Tasten werden automatisch freigeschaltet, sobald die bisherigen sicher sitzen
- [ ] Neu freigeschaltete Taste wird kurz einzeln vorgestellt (Position, zuständiger Finger), danach normal in den Flow eingemischt
- [ ] Zeichenumfang am Ende vollständig: Kleinbuchstaben, ä ö ü ß, Großschreibung (Shift), Satzzeichen, Zahlen und Sonderzeichen — alles nacheinander freigeschaltet
- [ ] Fehlererkennung pro Taste: falsche Taste, inkl. Muster (Nachbartaste, Hand-/Fingerverwechslung)
- [ ] Erkennung langsamer/zögerlicher Tasten anhand der Anschlagzeiten, auch wenn korrekt
- [ ] Erkennung problematischer Bigramme/Trigramme (z. B. "ei", "sch", "ck")
- [ ] Erkennung von Rhythmus-/Gleichmäßigkeitsproblemen (Stocken, unregelmäßiger Anschlag)
- [ ] Gezieltes Üben: erkannte Schwächen werden stärker gewichtet in den generierten Übungstext eingebaut
- [ ] Text-Kaskade: wenn mit den freigeschalteten Tasten möglich → zusammenhängende Sätze/Texte; sonst → echte deutsche Wörter; sonst → Buchstabenfolgen
- [ ] Lokale Textgenerierung durch ein eigenes/kleines Modell (Art per Recherche bestimmen), offline lauffähig
- [ ] Optionale Claude-API-Anbindung für natürlichere Übungstexte (API-Key; App funktioniert auch ohne)
- [ ] Einstellbare Ziel-Geschwindigkeit (WPM); Freischaltung und Bewertung orientieren sich am Ziel
- [ ] Tagesziel (z. B. Minuten pro Tag) mit Streak
- [ ] Fortschritt sichtbar: Statistiken, Heatmap der Tasten, Verlauf von WPM/Genauigkeit
- [ ] Lernstand wird lokal persistiert (über Neustarts hinweg)

### Out of Scope

- Klassische Lektionen/Kursplan — widerspricht der Grundidee ("einfach tippen")
- Mehrere Profile / Mehrbenutzer — nur ein Nutzer
- Andere Tastaturlayouts (US, Dvorak, Neo …) — nur deutsches QWERTZ für v1
- Web-/Mobile-Version — Desktop (Windows) only
- Online-Konten, Cloud-Sync, Ranglisten — persönliches Werkzeug, lokal
- Kamera-basierte Fingererkennung — Finger werden nur indirekt aus Tastendruck und Timing erschlossen

## Context

- Nutzer: der Entwickler selbst, lernt das Zehnfingersystem.
- Sprache von UI und Übungstexten: Deutsch.
- Die Software kann Finger nicht sehen: alle Diagnosen basieren auf Tastendrücken, Fehleingaben und Zeitstempeln. Falsche Taste + bekanntes Finger-Mapping erlaubt Rückschluss auf Fingerverwechslung.
- "KI-gestützt" heißt hier zweistufig: (1) ein lokales adaptives Modell (Statistik/ML) der Schwächen pro Taste/N-Gramm/Rhythmus, das die Textauswahl steuert; (2) ein Textgenerator, lokal (kleines eigenes Modell — z. B. N-Gramm/Markov auf deutschem Korpus oder eingebettetes Mini-LLM; die Recherche entscheidet) und optional Claude API.
- Inspiration im Genre: adaptive Trainer mit Tasten-Freischaltung; eigenes Design, keine Nachbildung eines bestimmten Produkts.
- Erfolg = blind tippen können (hohe Genauigkeit), eingestellte Ziel-WPM erreichen, sichtbarer Fortschritt, und es macht Spaß, die App täglich zu öffnen.

## Constraints

- **Tech stack**: Rust — Wunsch des Nutzers
- **Plattform**: Windows-Desktop mit eigener GUI — Hauptrechner des Nutzers
- **Offline-first**: Kernfunktion muss ohne Internet und ohne API-Key laufen — Claude API ist nur ein optionales Extra
- **Layout**: Deutsches QWERTZ inkl. Umlaute und ß — Zielsprache Deutsch
- **Latenz**: Tastenanschläge müssen ohne spürbare Verzögerung erfasst und exakt zeitgestempelt werden — Timing ist Grundlage der Diagnose

## Key Decisions

| Decision | Rationale | Outcome |
|----------|-----------|---------|
| Keine Lektionen, nur adaptiver Endlos-Flow | Kernidee des Nutzers | — Pending |
| Schrittweise Tastenfreischaltung ab Grundreihe | Neue Buchstaben sollen separat eingeführt werden | — Pending |
| Text-Kaskade Sätze → Wörter → Buchstabenfolgen | Immer so natürlich wie mit freigeschalteten Tasten möglich | — Pending |
| Desktop-GUI statt TUI | Bildschirmtastatur, Fingerfarben, Grafiken | — Pending |
| Lokales Modell + optional Claude API | Offline nutzbar, bessere Texte optional | — Pending |
| Art des lokalen Textmodells per Recherche | Nutzer: "was am besten passt" | — Pending |
| Tagesziel mit Streak als Sitzungsmodell | Motivation zum täglichen Üben | — Pending |
| Ziel-WPM einstellbar | Nutzer will Ziel selbst festlegen | — Pending |

## Evolution

This document evolves at phase transitions and milestone boundaries.

**After each phase transition** (via `/gsd-transition`):
1. Requirements invalidated? → Move to Out of Scope with reason
2. Requirements validated? → Move to Validated with phase reference
3. New requirements emerged? → Add to Active
4. Decisions to log? → Add to Key Decisions
5. "What This Is" still accurate? → Update if drifted

**After each milestone** (via `/gsd-complete-milestone`):
1. Full review of all sections
2. Core Value check — still the right priority?
3. Audit Out of Scope — reasons still valid?
4. Update Context with current state

---
*Last updated: 2026-12-13 after initialization*
