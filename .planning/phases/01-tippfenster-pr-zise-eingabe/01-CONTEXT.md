# Phase 1: Tippfenster & präzise Eingabe - Context

**Gathered:** 2026-12-13
**Status:** Ready for planning

<domain>
## Phase Boundary

Ein eigenes Rust-Fenster (eframe/egui, ohne Konsolenfenster), in dem der Nutzer sofort Grundreihen-Text (a s d f j k l ö + Leertaste) tippt. Jedes Zeichen bekommt sofort Feedback. Dazu gibt es eine deutsche QWERTZ-Bildschirmtastatur in Fingerfarben, und die nächste Taste ist hervorgehoben. Jeder Anschlag wird zum OS-Ereigniszeitpunkt gestempelt und über die statische QWERTZ-Scancode-Tabelle erkannt. Phase 1 enthält außerdem: Toolchain-Installation, den Eingabe-Spike (A: Raw-Input-Thread vs. B: Fenster-Subclass-Stempelung hinter einem `KeySource`-Trait) mit festgehaltener Entscheidung, Warnungen bei Feststelltaste/Nicht-Deutsch-Layout (dann wird nichts gewertet) und einen Diagnose-Bildschirm.

Requirements: INPUT-01, INPUT-02, INPUT-05, INPUT-06, FLOW-01, FLOW-03, FLOW-04.

Nicht in Phase 1: Persistenz, Live-WPM/Genauigkeit, Pausenbereinigung (Phase 2); Schwächenmodell/Generator (Phase 3); Freischaltung (Phase 4); AltGr/Tottasten als Übungsinhalt (Phase 8; der Spike *misst* sie aber).

</domain>

<decisions>
## Implementation Decisions

### Tippansicht & Fehler-Feedback
- **D-01:** Der Text wird als Absatz mit 2–3 Zeilen dargestellt (kein Ticker mit festem Cursor). Der Cursor wandert innerhalb der Zeile.
- **D-02:** Am Zeilenende rutscht der Text eine Zeile nach oben. Der Cursor bleibt in Zeile 1–2, und darunter ist immer mindestens eine Zeile Vorschau sichtbar. Es wird nicht seitenweise umgeblättert.
- **D-03:** Bei einem Fehlanschlag wird das erwartete Zeichen rot, und auf der Bildschirmtastatur blinkt die tatsächlich gedrückte (falsche) Taste kurz rot. Der Cursor bleibt stehen, bis die richtige Taste kommt (FLOW-03, bereits entschieden). Backspace ist nicht nötig.
- **D-04:** Bereits getippte Zeichen werden gedimmt. Zeichen, bei denen vorher ein Fehler passiert war, bleiben dauerhaft farbig markiert (z. B. orange), damit man sieht, wo es gehakt hat.
- **D-05:** Dunkles Farbschema und große Monospace-Schrift für den Übungstext (~32–40 px). Die Schrift muss ä ö ü ß darstellen (egui default_fonts reichen laut Research).
- **D-06:** Fensteraufbau: Textbereich oben, Bildschirmtastatur unten, dazu eine dünne Statuszeile. Sie zeigt den Layout-Status (0x0407 ok?), die aktive Erfassungsquelle (A/B) und ein Diagnose-Symbol. Sonst nichts, keine Menüs vor dem Tippen (FLOW-01).

### Bildschirmtastatur
- **D-07:** Gezeigt wird der ganze Haupttastenblock: Ziffernreihe bis Leertaste inkl. Tab, Feststell, Shift links/rechts, Enter, Backspace, Strg, Win, Alt, AltGr. Keine F-Tasten, kein Nummernblock. Die Geometrie bleibt bis Phase 8 gleich, Tasten werden nur „freigeschaltet“. ISO-Layout mit der <>-Taste links neben Y.
- **D-08:** Noch nicht freigeschaltete Tasten erscheinen in blasser/entsättigter Fingerfarbe, freigeschaltete (Phase 1: Grundreihe + Leertaste) in kräftiger Farbe.
- **D-09:** Die nächste Taste bekommt einen dicken hellen Rahmen und leuchtet in ihrer Fingerfarbe auf. Keine Animation, kein Pulsieren.
- **D-10:** Jeder echte Tastendruck (auch ein richtiger) blitzt kurz auf der Bildschirmtastatur auf. Das ist zugleich ein sichtbarer Beleg dafür, dass die Erfassung physische Tasten richtig zuordnet (Erfolgskriterium 3).
- **D-11:** Das Fingerfarben-Schema ist spiegelsymmetrisch: Der gleiche Finger hat links und rechts die gleiche Farbe (Zeigefinger, Mittelfinger, Ringfinger und kleiner Finger je eine Farbe, Daumen grau). Die Farben müssen auf dunklem Hintergrund gut unterscheidbar sein.
- **D-12:** Beschriftung: nur das Hauptzeichen (Basisebene). F und J tragen eine Markierung wie die Tastbuckel. Shift- und AltGr-Ebenen werden erst ab Phase 8 beschriftet.

### Übungstext in Phase 1 (Übergangsquelle bis Phase 3)
- **D-13:** Der Text mischt eine kleine, handgepflegte Liste echter deutscher Wörter, die nur aus a s d f j k l ö bestehen (z. B. „das“, „als“, „lass“, „fall“, „falls“, „fass“, „da“, „ja“, „öl“; der Executor prüft jedes Wort gegen den Zeichensatz), mit kurzen Zufallsfolgen (3–6 Zeichen). So kommen alle 8 Tasten regelmäßig vor. Er steckt hinter einer einfachen Textquellen-Schnittstelle, die Phase 2/3 ersetzt.
- **D-14:** Der Text ist schon in Phase 1 endlos, weil die Quelle zufällig ist. Es gibt kein Rundenende.
- **D-15:** Die Leertaste ist von Anfang an ein freigeschaltetes, geprüftes Zeichen (Daumen) und wird wie jede Taste gestempelt und bewertet.

### Diagnose & Warnungen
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

</decisions>

<canonical_refs>
## Canonical References

**Downstream agents MUST read these before planning or implementing.**

### Projekt & Anforderungen
- `.planning/PROJECT.md` — Vision, Constraints (Rust, Windows, Offline, QWERTZ, Latenz)
- `.planning/REQUIREMENTS.md` — INPUT-01/02/05/06, FLOW-01/03/04 (Phase-1-Umfang)
- `.planning/ROADMAP.md` §Phase 1 — Ziel, Erfolgskriterien, Spike A vs. B; §Planungshinweise (Observation-Vertrag früh einfrieren)
- `.planning/STATE.md` — Blocker: Toolchain nicht installiert; offene Spike-Fragen

### Research
- `.planning/research/STACK.md` — Versionen (eframe 0.38, windows 0.101, MSRV 1.95), Raw-Input-Design, statische Scancode-Tabelle, „What NOT to use“
- `.planning/research/ARCHITECTURE.md` — SessionEngine/`Observation`/`KeyEvent`-Verträge, Crate-Aufteilung (`tippen-core`, `tippen-input`, `tippen-app`), Fehlerbehandlung „Cursor bleibt stehen“
- `.planning/research/PITFALLS.md` — Eingabe-Fallstricke (AltGr Fake-LCtrl, Tottasten, Wiederholung, Layout)
- `.planning/research/FEATURES.md` — Feature-Kontext Tippansicht/Bildschirmtastatur
- `.planning/research/SUMMARY.md` — Zusammenfassung der Research-Entscheidungen
- `.claude/CLAUDE.md` — Tech-Stack-Vorgaben (für alle Agents verbindlich)

</canonical_refs>

<code_context>
## Existing Code Insights

### Reusable Assets
- Keine. Es gibt noch keinen Code (Greenfield), nur Planungsdokumente.

### Established Patterns
- Noch keine. Vorgegeben durch Research: Cargo-Workspace mit GUI-freiem `tippen-core` (Keymap, Session-Engine, testbar), `tippen-input` (Win32) und `tippen-app` (egui). Threads + Channels, kein async.

### Integration Points
- Der `KeySource`-Trait und das `KeyEvent`/`Observation`-Format aus dieser Phase sind der Datenvertrag für Phase 2 (Rohprotokoll in SQLite) und alle späteren Phasen und müssen deshalb früh stabil sein.
- Die Textquelle aus D-13 ist eine Zwischenlösung und wird in Phase 2/3 durch den Generator ersetzt. Die Schnittstelle sollte das vorsehen.
- Die Tastatur-Geometrie und die Fingertabelle (aus der statischen QWERTZ-Tabelle) werden in Phase 3 (Heatmap), Phase 4 (Freischaltung/Vorstellung) und Phase 7 (Blind-Modus) wiederverwendet.

</code_context>

<specifics>
## Specific Ideas

- Das Aufblitzen jeder gedrückten Taste ist ausdrücklich auch als sichtbarer Erfassungsbeleg gedacht.
- Die Statuszeile soll ohne Diagnose zeigen, ob die Erfassung richtig läuft (Layout ok, Quelle A/B).
- Der A/B-Vergleich bleibt dauerhaft als Diagnose-Werkzeug erhalten, nicht nur während des Spikes.

</specifics>

<deferred>
## Deferred Ideas

None — discussion stayed within phase scope.

</deferred>

---

*Phase: 01-tippfenster-pr-zise-eingabe*
*Context gathered: 2026-12-13*
