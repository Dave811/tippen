# Requirements: Tippen

**Defined:** 2026-12-13
**Core Value:** Der Übungstext passt sich laufend und spürbar an die eigenen Fehler an — man tippt einfach, und die App übt automatisch genau das, was noch nicht sitzt.

## v1 Requirements

### Eingabe & Timing (INPUT)

- [ ] **INPUT-01**: Jeder Tastenanschlag wird mit einem präzisen Zeitstempel zum OS-Ereigniszeitpunkt erfasst (nicht pro Frame quantisiert); Tastenwiederholung wird ignoriert
- [ ] **INPUT-02**: Tastendrücke werden korrekt für das deutsche QWERTZ-Layout interpretiert (inkl. ä ö ü ß, Y/Z-Position, Shift links/rechts)
- [ ] **INPUT-03**: AltGr-Zeichen (@ € { } [ ] \ | ~) werden als ein Anschlag erkannt, ohne falschen Strg-Fehler
- [ ] **INPUT-04**: Tottasten (^ ´ `) werden als Zwei-Anschlag-Einheit korrekt verarbeitet (z. B. ^ + Leertaste, ´ + e)
- [ ] **INPUT-05**: Nutzer sieht eine Warnung, wenn Feststelltaste aktiv ist oder das System-Layout nicht Deutsch ist; in dem Zustand wird nichts gewertet
- [ ] **INPUT-06**: Nutzer kann einen Diagnose-Bildschirm öffnen, der erkannte Tasten und Timing-Genauigkeit (Intervall-Histogramm) anzeigt

### Tipp-Flow (FLOW)

- [ ] **FLOW-01**: Nutzer öffnet die App und kann sofort tippen — keine Lektionen, kein Menü dazwischen
- [ ] **FLOW-02**: Übungstext fließt endlos nach, ohne dass der Nutzer je auf Textgenerierung warten muss
- [ ] **FLOW-03**: Jedes Zeichen zeigt sofort richtig/falsch; bei falscher Taste bleibt der Cursor stehen, bis die richtige Taste gedrückt wird (kein Backspace nötig)
- [ ] **FLOW-04**: Bildschirmtastatur (deutsches QWERTZ) zeigt die nächste Taste hervorgehoben und alle Tasten in Fingerfarben
- [ ] **FLOW-05**: Pausen über ca. 2–3 s werden aus Geschwindigkeitswertung und aktiver Zeit herausgerechnet
- [ ] **FLOW-06**: Live-WPM und Genauigkeit werden dezent angezeigt (WPM = 5 Zeichen/Wort über aktive Zeit)
- [ ] **FLOW-07**: Blind-Modus: Die Bildschirmtastatur blendet sicher beherrschte Tasten nach und nach aus

### Freischaltung (UNLK)

- [ ] **UNLK-01**: Nutzer startet mit der Grundreihe (a s d f j k l ö); weitere Tasten werden in einer festen, deutsch-optimierten Reihenfolge freigeschaltet
- [ ] **UNLK-02**: Die nächste Taste wird automatisch freigeschaltet, sobald alle bisherigen Tasten Genauigkeits- und Geschwindigkeitsschwelle (relativ zur Ziel-WPM) mit Mindestanzahl Anschlägen erreichen
- [ ] **UNLK-03**: Eine neu freigeschaltete Taste wird einmal separat vorgestellt (Position, Finger, kurzer Einzel-Drill), danach in den normalen Flow eingemischt
- [ ] **UNLK-04**: Freigeschaltete Tasten werden nie wieder gesperrt; schwache werden nur stärker geübt
- [ ] **UNLK-05**: Nutzer sieht, welche Taste die nächste Freischaltung blockiert und was dafür noch fehlt
- [ ] **UNLK-06**: Nutzer kann die nächste Taste manuell vorzeitig freischalten (Notausgang)

### Zeichenumfang (CHAR)

- [ ] **CHAR-01**: Nach den Kleinbuchstaben inkl. ä ö ü ß wird Shift/Großschreibung als eigene Stufe freigeschaltet
- [ ] **CHAR-02**: Satzzeichen (. , ? ! : ; - usw.) werden in kleinen Gruppen freigeschaltet
- [ ] **CHAR-03**: Die Zahlenreihe wird in kleinen Gruppen freigeschaltet
- [ ] **CHAR-04**: Sonderzeichen inkl. AltGr-Zeichen und Tottasten werden als letzte Stufen freigeschaltet

### Schwächenmodell (MODEL)

- [ ] **MODEL-01**: Die App lernt pro Taste Fehlerquote und Anschlagzeit, robust gegen Ausreißer und mit Mindest-Stichprobe, bevor eine Taste als schwach gilt
- [ ] **MODEL-02**: Die App erkennt problematische Bigramme/Trigramme (langsam oder fehlerhaft über das hinaus, was die Einzeltasten erklären)
- [ ] **MODEL-03**: Die App klassifiziert Fehler (Nachbartaste, gleicher Finger andere Reihe, falsche Hand, Shift-Fehler, Buchstabendreher) und merkt sich Verwechslungspaare
- [ ] **MODEL-04**: Die App misst Rhythmus/Gleichmäßigkeit (Stocken, unregelmäßige Anschlagabstände) pro Taste/Kombination
- [ ] **MODEL-05**: Ältere Daten verlieren über die Zeit/Anschlagzahl an Gewicht, sodass Fortschritt sichtbar wird
- [ ] **MODEL-06**: Das Modell lässt sich aus dem gespeicherten Rohprotokoll jederzeit neu berechnen
- [ ] **MODEL-07**: Ein simulierter Tipper (Test) belegt: eingebaute Schwächen werden gefunden, ein fehlerfreier Tipper erzeugt keine Schwächenliste, Freischaltung blockiert nicht dauerhaft

### Übungstext (TEXT)

- [ ] **TEXT-01**: Übungstext enthält ausschließlich freigeschaltete Zeichen
- [ ] **TEXT-02**: Text-Kaskade: wenn mit den freigeschalteten Zeichen möglich echte Sätze, sonst echte deutsche Wörter, sonst Buchstabenfolgen — pro Abschnitt gemischt nach Verfügbarkeit
- [ ] **TEXT-03**: Erkannte Schwächen (Tasten, Kombinationen, Verwechslungspaare) werden gewichtet, aber gedeckelt in den Text eingebaut; alle freigeschalteten Tasten kommen weiterhin vor
- [ ] **TEXT-04**: Buchstabenfolgen werden von einem lokalen Zeichen-Modell erzeugt und wirken aussprechbar
- [ ] **TEXT-05**: Wörter und Sätze stammen aus einem lizenzrechtlich sauberen deutschen Korpus (Quellen in der App genannt)
- [ ] **TEXT-06**: Kein Wort/Satz wiederholt sich innerhalb eines kurzen Fensters; Text wirkt abwechslungsreich
- [ ] **TEXT-07**: Vor Freischaltung von Shift werden Sätze kleingeschrieben angeboten

### Statistik & Motivation (STAT)

- [ ] **STAT-01**: Nutzer stellt eine Ziel-WPM ein; Freischaltung und Bewertung richten sich danach
- [ ] **STAT-02**: Nutzer stellt ein Tagesziel in aktiven Tippminuten ein und sieht den Tagesfortschritt
- [ ] **STAT-03**: Nutzer sieht einen Streak (aufeinanderfolgende Tage mit erreichtem Ziel), nachsichtig gestaltet
- [ ] **STAT-04**: Nutzer sieht eine Tastatur-Heatmap (Geschwindigkeit, Fehler, Schwäche je Taste)
- [ ] **STAT-05**: Nutzer sieht den Verlauf von WPM und Genauigkeit über die Zeit
- [ ] **STAT-06**: Nutzer sieht eine Liste der langsamsten/fehlerreichsten Kombinationen und Verwechslungspaare
- [ ] **STAT-07**: Nutzer sieht beim Beenden einer Sitzung eine kurze Zusammenfassung (WPM, Genauigkeit, größte Schwäche, Fortschritt)
- [ ] **STAT-08**: Nutzer sieht eine Prognose, wann die Ziel-WPM voraussichtlich erreicht wird

### Persistenz (DATA)

- [ ] **DATA-01**: Lernstand, Einstellungen und Rohprotokoll bleiben über Neustarts erhalten
- [ ] **DATA-02**: Bei Absturz/Abbruch gehen höchstens die Anschläge des aktuellen Abschnitts verloren
- [ ] **DATA-03**: Nur eine Instanz der App läuft gleichzeitig

### Claude API (LLM)

- [ ] **LLM-01**: Nutzer kann optional einen Claude-API-Key hinterlegen (sicher im Windows-Anmeldeinformationsspeicher)
- [ ] **LLM-02**: Mit Key erzeugt Claude im Hintergrund natürliche Übungssätze passend zu freigeschalteten Zeichen und aktuellen Schwächen
- [ ] **LLM-03**: Jeder Claude-Satz wird geprüft (nur erlaubte Zeichen, Normalisierung); ungültige werden verworfen
- [ ] **LLM-04**: Ohne Key, ohne Internet oder bei API-Fehlern läuft die App ohne Unterbrechung mit lokalen Texten weiter

## v2 Requirements

### Erweiterungen

- **EXT-01**: Eingebettetes lokales LLM als zusätzliche Textquelle (nur wenn Korpus-Qualität nicht reicht)
- **EXT-02**: Kalender-Heatmap der Übungstage
- **EXT-03**: Datenexport (CSV/JSON)
- **EXT-04**: Fester Benchmark-Text zum Vergleich über Zeit
- **EXT-05**: Erinnerungs-Benachrichtigungen
- **EXT-06**: Schrift-/Barrierefreiheits-Optionen
- **EXT-07**: Alternativer Fehlermodus (Backspace-Korrektur nötig)

## Out of Scope

| Feature | Reason |
|---------|--------|
| Lektionen / Kursplan | Widerspricht der Kernidee "einfach tippen" |
| Test-Modi, Themes à la Speedtest-Seiten | Kein Trainer-Nutzen, lenkt ab |
| Konten, Cloud-Sync, Ranglisten | Persönliches Offline-Werkzeug |
| XP, Abzeichen, Tipp-Spiele | Gamification-Ballast; Motivation über Tagesziel/Streak |
| Tasten wieder sperren | Frustrierend; Schwächen werden stattdessen stärker geübt |
| Unbegrenzter Import eigener Texte | Untergräbt die adaptive Textsteuerung |
| Live-LLM-Generierung pro Abschnitt | Latenz; Claude füllt nur einen Vorrat |
| Andere Layouts (US, Neo, Dvorak) | Nur deutsches QWERTZ |
| Mehrere Profile | Nur ein Nutzer |
| Kamera-Fingererkennung | Finger werden indirekt aus Tasten/Timing erschlossen |
| Globaler Tastatur-Hook (WH_KEYBOARD_LL) | Datenschutz/Sicherheit; Eingabe nur im eigenen Fenster |

## Traceability

Which phases cover which requirements. Updated during roadmap creation.

| Requirement | Phase | Status |
|-------------|-------|--------|
| INPUT-01 | Phase 1 | Pending |
| INPUT-02 | Phase 1 | Pending |
| INPUT-03 | Phase 8 | Pending |
| INPUT-04 | Phase 8 | Pending |
| INPUT-05 | Phase 1 | Pending |
| INPUT-06 | Phase 1 | Pending |
| FLOW-01 | Phase 1 | Pending |
| FLOW-02 | Phase 2 | Pending |
| FLOW-03 | Phase 1 | Pending |
| FLOW-04 | Phase 1 | Pending |
| FLOW-05 | Phase 2 | Pending |
| FLOW-06 | Phase 2 | Pending |
| FLOW-07 | Phase 7 | Pending |
| UNLK-01 | Phase 4 | Pending |
| UNLK-02 | Phase 4 | Pending |
| UNLK-03 | Phase 4 | Pending |
| UNLK-04 | Phase 4 | Pending |
| UNLK-05 | Phase 4 | Pending |
| UNLK-06 | Phase 4 | Pending |
| CHAR-01 | Phase 8 | Pending |
| CHAR-02 | Phase 8 | Pending |
| CHAR-03 | Phase 8 | Pending |
| CHAR-04 | Phase 8 | Pending |
| MODEL-01 | Phase 3 | Pending |
| MODEL-02 | Phase 6 | Pending |
| MODEL-03 | Phase 6 | Pending |
| MODEL-04 | Phase 6 | Pending |
| MODEL-05 | Phase 3 | Pending |
| MODEL-06 | Phase 3 | Pending |
| MODEL-07 | Phase 4 | Pending |
| TEXT-01 | Phase 3 | Pending |
| TEXT-02 | Phase 5 | Pending |
| TEXT-03 | Phase 3 | Pending |
| TEXT-04 | Phase 3 | Pending |
| TEXT-05 | Phase 5 | Pending |
| TEXT-06 | Phase 5 | Pending |
| TEXT-07 | Phase 5 | Pending |
| STAT-01 | Phase 4 | Pending |
| STAT-02 | Phase 7 | Pending |
| STAT-03 | Phase 7 | Pending |
| STAT-04 | Phase 3 | Pending |
| STAT-05 | Phase 7 | Pending |
| STAT-06 | Phase 6 | Pending |
| STAT-07 | Phase 7 | Pending |
| STAT-08 | Phase 7 | Pending |
| DATA-01 | Phase 2 | Pending |
| DATA-02 | Phase 2 | Pending |
| DATA-03 | Phase 2 | Pending |
| LLM-01 | Phase 9 | Pending |
| LLM-02 | Phase 9 | Pending |
| LLM-03 | Phase 9 | Pending |
| LLM-04 | Phase 9 | Pending |

**Coverage:**
- v1 requirements: 52 total
- Mapped to phases: 52
- Unmapped: 0 ✓

**Cross-phase notes:**
- TEXT-03 is delivered in Phase 3 for single keys through a generic weakness-item weighting; Phase 6 feeds bigrams/trigrams and confusion pairs into the same capped mechanism.
- MODEL-03's Shift-error class is implemented and simulator-tested in Phase 6; it becomes observable in real typing once Shift unlocks in Phase 8.

---
*Requirements defined: 2026-12-13*
*Last updated: 2026-12-13 after roadmap creation (traceability filled)*
