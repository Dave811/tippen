# Roadmap: Tippen

## Overview

Tippen entsteht in neun vertikalen Scheiben. Zuerst wird die riskanteste technische Frage geklärt — wie Tastenanschläge exakt zum OS-Ereigniszeitpunkt erfasst werden — und sofort in ein echtes Tippfenster mit Bildschirmtastatur gegossen. Danach bekommt die App ein Gedächtnis, dann den adaptiven Kern (Schwächen pro Taste erkennen und gezielt üben), dann die schrittweise Tastenfreischaltung. Ab Phase 4 ist Tippen täglich nutzbar; die folgenden Phasen machen den Text natürlicher (echte Wörter und Sätze), die Diagnose tiefer (Kombinationen, Verwechslungen, Rhythmus), den Fortschritt sichtbar (Statistik, Tagesziel, Blind-Modus) und den Zeichensatz vollständig (Shift, Satzzeichen, Ziffern, AltGr, Tottasten). Die optionale Claude-Anbindung kommt zuletzt und ist rein additiv — die App ist ohne sie vollständig.

Granularität "standard" (typisch 4–6 Phasen) wird bewusst auf 9 erweitert: 52 Anforderungen in 9 Kategorien, ein vorgeschalteter Eingabe-Spike als Gate und zwei getrennte Hochrisiko-Bereiche (Timing-Erfassung in Phase 1, AltGr/Tottasten in Phase 8). Jede Phase liefert eine für den Nutzer sichtbare Fähigkeit; keine ist eine reine Wartungsphase.

## Phases

**Phase Numbering:**
- Integer phases (1, 2, 3): Planned milestone work
- Decimal phases (2.1, 2.2): Urgent insertions (marked with INSERTED)

Decimal phases appear between their surrounding integers in numeric order.

- [ ] **Phase 1: Tippfenster & präzise Eingabe** - Toolchain, Eingabe-Spike und erstes tippbares Fenster mit QWERTZ-Bildschirmtastatur und exakten Zeitstempeln
- [ ] **Phase 2: Endlos tippen mit Gedächtnis** - Endloser Textfluss, Live-WPM, Pausenbereinigung und absturzsichere Persistenz
- [ ] **Phase 3: Schwächen erkennen & gezielt üben** - Schwächenmodell pro Taste, Heatmap und schwächengewichtete Buchstabenfolgen
- [ ] **Phase 4: Schrittweise Tastenfreischaltung** - Freischaltung ab Grundreihe relativ zur Ziel-WPM, Tastenvorstellung, Notausgang, Simulator-Beleg
- [ ] **Phase 5: Echte Wörter & Sätze** - Text-Kaskade aus lizenzsauberem deutschem Korpus, abwechslungsreich und kleingeschrieben vor Shift
- [ ] **Phase 6: Kombinationen, Verwechslungen & Rhythmus** - Bigramm-/Trigramm-Schwächen, Fehlerklassifikation, Rhythmus und deren Liste
- [ ] **Phase 7: Fortschritt, Tagesziel & Blind-Modus** - Verlauf, Tagesziel mit Streak, Sitzungszusammenfassung, Prognose, Ausblenden beherrschter Tasten
- [ ] **Phase 8: Voller Zeichenumfang** - Shift, Satzzeichen, Ziffern, AltGr-Zeichen und Tottasten als letzte Freischaltstufen
- [ ] **Phase 9: Claude-Übungssätze (optional)** - Optionaler Claude-API-Vorrat für natürliche Sätze mit strenger Prüfung und lokalem Fallback

## Phase Details

### Phase 1: Tippfenster & präzise Eingabe
**Goal**: Der Nutzer öffnet ein eigenes Rust-Fenster und tippt sofort Grundreihen-Text mit Zeichen-für-Zeichen-Feedback und Bildschirmtastatur; jeder Anschlag wird zum OS-Ereigniszeitpunkt gestempelt und als deutsches QWERTZ erkannt. Erster Schritt: Rust-Toolchain installieren (rustup, x86_64-pc-windows-msvc, MSRV 1.95) und per Eingabe-Spike entscheiden, ob ein Raw-Input-Thread (A) oder Fenster-Subclass-Stempelung (B) die Anschläge erfasst — hinter einem gemeinsamen `KeySource`-Trait.
**Mode:** mvp
**Depends on**: Nothing
**Requirements**: INPUT-01, INPUT-02, INPUT-05, INPUT-06, FLOW-01, FLOW-03, FLOW-04
**Success Criteria** (what must be TRUE):
  1. Der Nutzer startet die App ohne Konsolenfenster und kann sofort Grundreihen-Text (a s d f j k l ö) tippen — kein Menü, keine Lektion dazwischen.
  2. Jedes getippte Zeichen wird sofort als richtig oder falsch markiert; bei falscher Taste bleibt der Cursor stehen, bis die richtige Taste kommt (ohne Backspace); eine gehaltene Taste erzeugt keine zusätzlichen Anschläge.
  3. Die Bildschirmtastatur zeigt deutsches QWERTZ (Z/Y an der richtigen Stelle, ä ö ü ß, linkes/rechtes Shift) in Fingerfarben und hebt die nächste Taste hervor; physische Tastendrücke werden den richtigen Tasten zugeordnet.
  4. Ein Diagnose-Bildschirm zeigt die erkannten Tasten und ein Intervall-Histogramm ohne Frame-Raster (keine ~16-ms-Stufen); die Erfassungsentscheidung (A oder B) ist mit den Spike-Messwerten zu AltGr, Tottasten, Feststelltaste, Tastenwiederholung und Layoutwechsel festgehalten.
  5. Bei aktiver Feststelltaste oder nicht-deutschem System-Layout erscheint eine deutliche Warnung, und solange sie besteht, wird kein Anschlag gewertet.
**Plans**: TBD
**UI hint**: yes

### Phase 2: Endlos tippen mit Gedächtnis
**Goal**: Der Nutzer tippt beliebig lange ohne Unterbrechung, sieht dabei dezent Tempo und Genauigkeit, und alles Getippte (Rohprotokoll, Sitzungen, Einstellungen) übersteht Neustarts und Abstürze — ab hier sammeln sich echte Daten für spätere Auswertung an.
**Mode:** mvp
**Depends on**: Phase 1
**Requirements**: FLOW-02, FLOW-05, FLOW-06, DATA-01, DATA-02, DATA-03
**Success Criteria** (what must be TRUE):
  1. Übungstext fließt endlos nach; auch nach langem Tippen wartet der Nutzer nie auf neuen Text.
  2. Live-WPM (5 Zeichen = 1 Wort, über aktive Zeit) und Genauigkeit werden dezent angezeigt; eine Pause von mehr als ca. 2–3 s senkt die WPM nicht und zählt nicht zur aktiven Zeit.
  3. Nach Schließen und Neustart sind Einstellungen, bisherige Sitzungen und das Rohprotokoll aller Anschläge noch vorhanden.
  4. Wird die App mitten im Tippen hart beendet (z. B. per Task-Manager), fehlen nach dem Neustart höchstens die Anschläge des laufenden Abschnitts.
  5. Ein zweiter Start öffnet keine zweite Instanz; stattdessen kommt die laufende App nach vorn oder es erscheint ein Hinweis.
**Plans**: TBD

### Phase 3: Schwächen erkennen & gezielt üben
**Goal**: Die App lernt pro Taste Fehlerquote und Anschlagzeit, macht das als Tastatur-Heatmap sichtbar und baut schwache Tasten spürbar häufiger in aussprechbare Buchstabenfolgen ein — der adaptive Kern (tippen, Schwäche erkennen, gezielt üben) läuft erstmals komplett.
**Mode:** mvp
**Depends on**: Phase 2
**Requirements**: MODEL-01, MODEL-05, MODEL-06, TEXT-01, TEXT-03, TEXT-04, STAT-04
**Success Criteria** (what must be TRUE):
  1. Nach einigen Minuten Tippen zeigt eine Tastatur-Heatmap je Taste Tempo, Fehlerquote und Schwäche; eine Taste gilt erst nach einer Mindestzahl an Anschlägen als schwach, und einzelne Ausreißer (z. B. kurze Ablenkung) kippen ihre Bewertung nicht.
  2. Eine absichtlich oft verfehlte oder zögerlich getippte Taste taucht im nachfolgenden Übungstext erkennbar häufiger auf — aber gedeckelt; alle anderen freigeschalteten Tasten kommen weiterhin vor.
  3. Der Übungstext besteht aus aussprechbar wirkenden Buchstabenfolgen aus einem lokalen Zeichen-Modell und enthält ausschließlich freigeschaltete Zeichen.
  4. Wird eine ehemals schwache Taste über längere Zeit sauber getippt, verblasst ihre Schwäche in der Heatmap, weil ältere Daten an Gewicht verlieren.
  5. Das Schwächenmodell lässt sich aus dem gespeicherten Rohprotokoll neu berechnen und ergibt dieselben Werte wie zuvor.
**Plans**: TBD
**UI hint**: yes

### Phase 4: Schrittweise Tastenfreischaltung
**Goal**: Ausgehend von der Grundreihe schaltet die App alle Kleinbuchstaben inkl. ä ö ü ß in fester, deutsch-optimierter Reihenfolge automatisch frei, sobald das bisher Gelernte gemessen an der eingestellten Ziel-WPM sicher sitzt, und stellt jede neue Taste einmal vor; ein simulierter Tipper belegt, dass Schwächenmodell und Freischaltung zuverlässig arbeiten.
**Mode:** mvp
**Depends on**: Phase 3
**Requirements**: UNLK-01, UNLK-02, UNLK-03, UNLK-04, UNLK-05, UNLK-06, STAT-01, MODEL-07
**Success Criteria** (what must be TRUE):
  1. Der Nutzer startet mit a s d f j k l ö und stellt eine Ziel-WPM ein; sobald alle bisherigen Tasten die Genauigkeits- und Tempo-Schwelle (relativ zur Ziel-WPM) mit Mindestanzahl Anschlägen erreichen, wird automatisch die nächste Taste der festen Reihenfolge freigeschaltet.
  2. Eine neu freigeschaltete Taste wird einmal separat vorgestellt (Position auf der Bildschirmtastatur, zuständiger Finger, kurzer Einzel-Drill) und danach in den normalen Flow eingemischt.
  3. Der Nutzer sieht jederzeit, welche Taste die nächste Freischaltung blockiert und was ihr noch fehlt, und kann die nächste Taste per Notausgang manuell vorzeitig freischalten.
  4. Einmal freigeschaltete Tasten bleiben freigeschaltet, auch wenn sie später schwächeln — sie werden dann nur häufiger geübt.
  5. Ein automatisierter Test mit simuliertem Tipper belegt: eingebaute Schwächen werden gefunden, ein fehlerfreier Tipper erzeugt keine Schwächenliste, und die Freischaltung kommt voran, ohne dauerhaft an einer Taste hängen zu bleiben.
**Plans**: TBD
**UI hint**: yes

### Phase 5: Echte Wörter & Sätze
**Goal**: Sobald die freigeschalteten Zeichen es erlauben, tippt der Nutzer echte deutsche Wörter und — vor Shift kleingeschriebene — Sätze aus einem lizenzrechtlich sauberen, offline mitgelieferten Korpus statt reiner Buchstabenfolgen; der Text bleibt abwechslungsreich und schwächengewichtet.
**Mode:** mvp
**Depends on**: Phase 4
**Requirements**: TEXT-02, TEXT-05, TEXT-06, TEXT-07
**Success Criteria** (what must be TRUE):
  1. Mit wenigen freigeschalteten Tasten erscheinen Buchstabenfolgen, mit mehr Tasten echte deutsche Wörter und, sobald genug Zeichen frei sind, zusammenhängende Sätze — pro Abschnitt nach Verfügbarkeit gemischt, weiterhin nur aus freigeschalteten Zeichen und mit Vorrang für aktuelle Schwächen.
  2. Solange Shift nicht freigeschaltet ist, werden Sätze konsequent kleingeschrieben angeboten.
  3. Innerhalb eines kurzen Fensters wiederholt sich kein Wort und kein Satz; der Text wirkt abwechslungsreich.
  4. Die App nennt die verwendeten Korpus-Quellen samt Lizenz, und Wörter wie Sätze stehen ohne Internet zur Verfügung.
**Plans**: TBD

### Phase 6: Kombinationen, Verwechslungen & Rhythmus
**Goal**: Die Diagnose geht über Einzeltasten hinaus: Die App erkennt problematische Bigramme/Trigramme, ordnet Fehler Verwechslungsmustern zu, misst den Anschlagrhythmus — und übt diese Schwächen gezielt im Text mit.
**Mode:** mvp
**Depends on**: Phase 5
**Requirements**: MODEL-02, MODEL-03, MODEL-04, STAT-06
**Success Criteria** (what must be TRUE):
  1. Eine Kombination wie "ei", "sch" oder "ck", die langsamer oder fehlerhafter getippt wird, als ihre Einzeltasten erklären, wird als problematisch erkannt und erscheint daraufhin gehäuft (gedeckelt) im Übungstext.
  2. Fehler werden als Nachbartaste, gleicher Finger/andere Reihe, falsche Hand, Shift-Fehler oder Buchstabendreher eingeordnet; häufige Verwechslungspaare (z. B. d/k) werden gemerkt und im Text gezielt gegenübergestellt.
  3. Stocken und unregelmäßige Anschlagabstände werden pro Taste und Kombination gemessen und fließen in die Schwächenbewertung ein.
  4. Der Nutzer sieht eine Liste der langsamsten bzw. fehlerreichsten Kombinationen und seiner häufigsten Verwechslungspaare.
  5. Der simulierte Tipper findet eingebaute Kombinations-, Verwechslungs- und Rhythmusschwächen, während ein fehlerfreier Tipper keine solchen Treffer erzeugt.
**Plans**: TBD
**UI hint**: yes

### Phase 7: Fortschritt, Tagesziel & Blind-Modus
**Goal**: Der Nutzer sieht seinen Fortschritt über die Zeit, verfolgt ein Tagesziel mit nachsichtigem Streak, bekommt nach jeder Sitzung eine Zusammenfassung und eine Prognose zur Ziel-WPM — und lernt blind zu tippen, weil die Bildschirmtastatur beherrschte Tasten ausblendet.
**Mode:** mvp
**Depends on**: Phase 4
**Requirements**: STAT-02, STAT-03, STAT-05, STAT-07, STAT-08, FLOW-07
**Success Criteria** (what must be TRUE):
  1. Der Nutzer stellt ein Tagesziel in aktiven Tippminuten ein und sieht den heutigen Fortschritt dorthin; ein Streak zählt aufeinanderfolgende Tage mit erreichtem Ziel und verzeiht einzelne Aussetzer nach einer klar angezeigten Regel.
  2. Ein Verlaufsdiagramm zeigt WPM und Genauigkeit über Tage und Wochen.
  3. Beim Beenden einer Sitzung erscheint eine kurze Zusammenfassung mit WPM, Genauigkeit, größter Schwäche und Fortschritt.
  4. Die App zeigt eine Prognose, wann die Ziel-WPM voraussichtlich erreicht wird — oder dass dafür noch zu wenige Daten vorliegen.
  5. Im Blind-Modus blendet die Bildschirmtastatur sicher beherrschte Tasten nach und nach aus.
**Plans**: TBD
**UI hint**: yes

### Phase 8: Voller Zeichenumfang
**Goal**: Nach den Kleinbuchstaben schaltet die App Großschreibung, Satzzeichen, Ziffern und zuletzt Sonderzeichen inkl. AltGr-Zeichen und Tottasten frei — jeweils korrekt erfasst, vorgestellt und in den Übungstext eingebaut, bis der deutsche Zeichensatz vollständig trainiert wird.
**Mode:** mvp
**Depends on**: Phase 5, Phase 6
**Requirements**: CHAR-01, CHAR-02, CHAR-03, CHAR-04, INPUT-03, INPUT-04
**Success Criteria** (what must be TRUE):
  1. Sitzen alle Kleinbuchstaben inkl. ä ö ü ß, wird Shift als eigene Stufe freigeschaltet und vorgestellt; danach erscheinen großgeschriebene Wörter und Sätze, die Bildschirmtastatur zeigt die zu drückende Shift-Seite, und vergessenes oder falsches Shift wird als Shift-Fehler gewertet.
  2. Satzzeichen (. , ? ! : ; - usw.) und danach die Zahlenreihe werden in kleinen Gruppen freigeschaltet, vorgestellt und im Text verwendet (Sätze mit Satzzeichen, Ziffern im Text).
  3. AltGr-Zeichen (@ € { } [ ] \ | ~) werden als je ein Anschlag erkannt, ohne dass ein falscher Strg-Fehler gezählt wird.
  4. Tottasten (^, ´ und Gravis) werden als Zwei-Anschlag-Einheit korrekt verarbeitet (z. B. ^ + Leertaste ergibt ^, ´ + e ergibt é) und bilden zusammen mit den AltGr-Zeichen die letzten Freischaltstufen.
**Plans**: TBD
**UI hint**: yes

### Phase 9: Claude-Übungssätze (optional)
**Goal**: Mit hinterlegtem API-Key füllt Claude im Hintergrund einen Vorrat natürlicher, schwächengerechter Übungssätze, die streng geprüft werden; ohne Key, ohne Netz oder bei Fehlern läuft die App unverändert mit lokalen Texten weiter.
**Mode:** mvp
**Depends on**: Phase 8
**Requirements**: LLM-01, LLM-02, LLM-03, LLM-04
**Success Criteria** (what must be TRUE):
  1. Der Nutzer kann in den Einstellungen einen Claude-API-Key hinterlegen und wieder entfernen; der Key liegt im Windows-Anmeldeinformationsspeicher, nicht in einer Datei.
  2. Mit Key erscheinen im Flow natürliche Übungssätze, die nur freigeschaltete Zeichen nutzen und aktuelle Schwächen (Tasten, Kombinationen, Verwechslungspaare) aufgreifen; sie werden im Hintergrund vorab erzeugt, der Tippfluss wartet nie darauf.
  3. Claude-Sätze mit nicht erlaubten Zeichen oder ungültigem Format werden nach Normalisierung verworfen und nie angezeigt.
  4. Ohne Key, ohne Internet oder bei API-Fehlern (Timeout, Ablehnung, Limit) tippt der Nutzer ohne Unterbrechung mit lokalen Texten weiter; ein Status zeigt, ob Claude gerade Sätze liefert.
**Plans**: TBD
**UI hint**: yes

## Planungshinweise

- **Spike/Recherche nötig:** Phase 1 (Eingabe-Spike: Raw Input vs. Fenster-Subclass; AltGr mit/ohne Fake-LCtrl, Tottasten, Feststelltaste, Wiederholung, Layout 0x0407 — Entscheidung vor dem Weiterbau), Phase 3 (statistisches Design: Log-EWMA, Beta-Posterior, Shrinkage, zählbasierter Decay — Konstanten sind Hypothesen), Phase 5 (Leipzig-Lizenz CC BY vs. CC BY-NC klären, Mindestwortschatz je Freischaltstufe, Markov-Qualität bei kleinem Alphabet), Phase 8 (AltGr- und Tottasten-Verhalten automatisiert per `SendInput` prüfen), Phase 9 (Request-Format, aktuelle Modell-IDs und API-Version am Tag der Umsetzung prüfen; Modell-ID in die Konfiguration).
- **Standardmuster, keine Recherche:** Phase 2 (SQLite WAL, Migrationen, Single-Instance), Phase 4 (Schwellen per Simulator tunen), Phase 7 (Diagramme, Streak).
- **Datenvertrag früh einfrieren:** Das `Observation`-Format aus Phase 1/2 ist die Grundlage des Rohprotokolls; spätere Änderungen entwerten gespeicherte Daten.
- **Anforderungen über Phasengrenzen:** TEXT-03 wird in Phase 3 für Einzeltasten geliefert, die Gewichtung ist generisch über Schwächen-Items angelegt; Phase 6 speist Kombinationen und Verwechslungspaare in denselben gedeckelten Mechanismus ein. MODEL-03 klassifiziert Shift-Fehler ab Phase 6 (per Simulator geprüft), real beobachtbar ab Phase 8. Der simulierte Tipper darf bereits in Phase 3 entstehen; MODEL-07 gilt mit der Freischaltungsprüfung in Phase 4 als erfüllt.
- **Reihenfolge 7 vor 8:** Fortschritt und Tagesziel nützen ab dem ersten Übungstag; der volle Zeichensatz wird erst nach Wochen Übung gebraucht und trägt das höchste Eingaberisiko.
- **Phase 9** ist rein additiv (`SentenceProvider`-Trait und Validator aus Phase 5); Kandidat für `/gsd-ai-integration-phase`.

## Progress

**Execution Order:**
Phases execute in numeric order: 1 → 2 → 3 → 4 → 5 → 6 → 7 → 8 → 9

| Phase | Plans Complete | Status | Completed |
|-------|----------------|--------|-----------|
| 1. Tippfenster & präzise Eingabe | 0/0 | Not started | - |
| 2. Endlos tippen mit Gedächtnis | 0/0 | Not started | - |
| 3. Schwächen erkennen & gezielt üben | 0/0 | Not started | - |
| 4. Schrittweise Tastenfreischaltung | 0/0 | Not started | - |
| 5. Echte Wörter & Sätze | 0/0 | Not started | - |
| 6. Kombinationen, Verwechslungen & Rhythmus | 0/0 | Not started | - |
| 7. Fortschritt, Tagesziel & Blind-Modus | 0/0 | Not started | - |
| 8. Voller Zeichenumfang | 0/0 | Not started | - |
| 9. Claude-Übungssätze (optional) | 0/0 | Not started | - |
