# Anforderungen: Einstieg für Anfänger und Texte nach Interesse

Stand 2026-12-23. Eingabe für `/gsd-new-project`. Die App selbst existiert bereits; hier steht nur, was neu dazukommen soll.

## Wünsche des Nutzers

1. **KI fragt nach Interessen:** Am Anfang stellt die KI Fragen, welche Themen den Nutzer interessieren.
2. **Texte zum Thema:** Dazu bietet sie passende Texte an, informativ oder in einer anderen Art, die der Nutzer möchte.
3. **Mehr KI bei der Textauswahl** insgesamt.
4. **Neuer Buchstabe → gezielt üben → Texte:** Kommt ein neuer Buchstabe, wird er zuerst gezielt geübt. Klappt das, wechselt die App zu Texten.

## Rückmeldung eines Testers (Anfängersicht)

- Die Grundreihe wird schnell eintönig und frustrierend; aus Langeweile steigen die Fehler wieder.
- Echte Sätze, die Wissen vermitteln (z. B. richtig am PC sitzen), lenken den Blick weg von den Händen.
- Fordern, nicht überfordern: nicht zu lange an einer Taste hängen bleiben, zwischendurch etwas anderes üben oder Pause machen.
- Wörter bevorzugen, in denen der zu übende Buchstabe oft vorkommt (gibt es im Kern schon).

## Befund im heutigen Code

- Stufe 1 hat nur 13 passende Wörter; rund 75 % des normalen Übungstexts sind Buchstabenfolgen (`textgen.rs`, `fill_queue`).
- Eingebaute Sätze kommen erst ab Stufe 11 (`m`), weil mindestens 6 passen müssen.
- Eine einzige Taste blockiert den Aufstieg (`model::readiness`) und wird ab Stufe 2 zusätzlich verstärkt geübt.
- Die Anzeige sagt „max. 8 %“ Fehler, geprüft wird die obere Schranke: real nötig sind etwa 3 % (20 Anschläge) bis 6 % (100 Anschläge). Dazu 70 % der Ziel-WPM.
- Claude liefert heute nur einzelne Übungssätze, höchstens alle 12 Wörter einen, ohne Thema (`claude.rs`, `ClaudeLedger`).
- Eine neue Taste wird nur kurz vorgestellt (`announce_stage`); eine eigene Übungsphase mit Wechselkriterium gibt es nicht.

## Vorschläge (noch nicht entschieden)

- Stufen 1 bis 5 nur nach Genauigkeit freischalten, Tempo erst danach.
- Blockiert eine Taste zu lange, sie eine Weile normal statt verstärkt üben; bei deutlich steigender Fehlerquote eine Pause vorschlagen.
- Kurze eingebaute Sätze und Wortgruppen ab etwa Stufe 5, später kleine Wissenstexte zu Haltung, Ergonomie und Tipptechnik (offline, in `corpus.rs`).

## Geprüft: Umstieg von Rust auf Rattle

Der Nutzer möchte einen Wechsel zu Rattle (Rust-ähnliche Sprache mit Beweisen, von Anthropic, 2026-12-17) in Betracht ziehen. Entscheidung offen. Empfehlung vom 2026-12-23: vorerst bei Rust bleiben.

- Das offizielle Repo (<https://github.com/anthropics/rattle>) ist eine nicht gepflegte Forschungsvorschau mit bekannten Lücken, nicht für den produktiven Einsatz, nur x86-64 Linux ohne glibc und ohne Paketregister. Tippen läuft nur unter Windows.
- Ein unabhängiges Freiwilligenprojekt (<https://rattle-foundation.github.io/>) bietet seit 2026-12-22 eine Windows-Vorschau an. Die beschriebenen Maschinencode-Beweise gelten für Linux-Programme.
- Tippen hängt an egui/eframe, SQLite, ureq und der Windows-API. Ersatz dafür in Rattle ist nicht bekannt; ein Umstieg hieße, viel davon neu zu bauen.
- Den neuen Anforderungen hilft der Wechsel nicht.
- Wieder prüfen, wenn Windows offiziell und stabil unterstützt wird. Erster Kandidat wäre dann der reine Rechenkern (`src/model/`), nicht die Oberfläche.

## Offene Fragen

- **Datenschutzregel:** `AGENTS.md` erlaubt in Claude-Anfragen nur Zeichensatz und schwache Buchstaben/Paare. Für Themen müssten auch die Interessen des Nutzers gesendet werden. Die Regel muss dafür bewusst erweitert werden; getippter Text bleibt lokal.
- **Ohne API-Schlüssel:** Die App muss offline voll nutzbar bleiben. Was sieht der Nutzer dann statt der KI-Fragen (z. B. feste Themenauswahl mit eingebauten Texten)?
- **Wenige Buchstaben:** In den ersten Stufen sind Texte zu einem Thema kaum möglich. Ab welcher Stufe beginnen sie?
- **Antworten eingeben:** Anfänger können noch nicht alle Tasten blind. Auswahl per Maus oder freie Eingabe?
- **Wechselkriterium:** Wann gilt „das klappt“ für einen neuen Buchstaben?
- **Richtigkeit:** Informative KI-Texte können Fehler enthalten. Wie wird das gekennzeichnet?
