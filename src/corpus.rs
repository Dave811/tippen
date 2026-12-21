//! Built-in German practice material, written for this app (no third-party corpus, no license
//! obligations). Words are in correct capitalisation; before Shift is unlocked everything is
//! offered in lower case.

pub const WORDS: &str = "
der die das und ist ich du er sie es wir ihr nicht ein eine einer einem einen mit auf für von zu den dem des
im in an am aus bei nach vor über unter durch ohne gegen um bis seit als wie wo wann was wer warum weil dass ob
oder aber denn doch noch schon auch nur sehr mehr viel wenig gut neu alt groß klein lang kurz hoch tief weit nah
ja nein bitte danke hallo heute morgen gestern immer nie oft manchmal jetzt hier dort da dann so also
haben sein werden können müssen sollen wollen dürfen mögen machen gehen kommen sehen sagen geben nehmen finden
denken wissen kennen lassen stehen liegen sitzen laufen fahren fallen halten heißen helfen lesen schreiben spielen
arbeiten lernen leben lieben suchen fragen antworten hören bringen tragen kaufen zahlen essen trinken schlafen
wohnen warten öffnen schließen beginnen enden bleiben zeigen glauben brauchen kosten rufen tanzen singen lachen
weinen bauen backen kochen waschen putzen malen zählen rechnen tippen drücken üben
Haus Hund Katze Baum Wald Feld Garten Stadt Dorf Land Welt Meer See Fluss Berg Tal Weg Straße Platz Park
Tag Nacht Woche Monat Jahr Zeit Uhr Stunde Minute Abend Mittag Sommer Winter Frühling Herbst Wetter Regen Schnee Wind
Sonne Mond Stern Himmel Licht Feuer Wasser Luft Erde Stein Sand Gras Blume Blatt Holz Glas Papier Buch Brief
Mann Frau Kind Junge Mädchen Vater Mutter Bruder Schwester Freund Freundin Leute Mensch Familie Name Kopf Hand Fuß
Auge Ohr Mund Nase Haar Herz Bein Arm Finger Taste Tisch Stuhl Bett Tür Fenster Wand Dach Küche Zimmer Bad
Schule Klasse Lehrer Frage Antwort Wort Satz Text Seite Zahl Bild Farbe Musik Lied Spiel Ball Ziel Sieg Glück
Brot Butter Käse Milch Kaffee Tee Saft Wein Bier Apfel Birne Kuchen Suppe Salz Zucker Ei Fisch Fleisch Reis
Auto Bahn Zug Bus Rad Schiff Flug Reise Ferien Urlaub Geld Preis Markt Laden Arbeit Büro Firma Plan Idee Kraft
Ruhe Freude Angst Liebe Hilfe Sache Ding Teil Art Form Mitte Ende Anfang Grund Fall Punkt Linie Kreis
schön klar warm kalt heiß nass leicht schwer schnell langsam laut leise hell dunkel früh spät stark schwach
richtig falsch wahr ganz halb leer voll frei fertig bereit sicher still süß sauer bitter frisch weich hart rund
rot blau grün gelb weiß schwarz grau braun froh müde krank gesund reich arm jung offen fremd eigen gleich
eins zwei drei vier fünf sechs sieben acht neun zehn elf zwölf hundert tausend erste letzte nächste
das fass lass fall falls als all da ja öl alle dass kaff kaffs lasse falle
see fee kaffee esel fest elf alles eis eins nein nie sie die dies diese diesem seinen eisen rein reise
tee teller rest test treffen strand sand land hand rand nadel nest nett netz rente trend still stall
";

pub const SENTENCES: &[&str] = &[
    "Der Hund läuft schnell über die Wiese.",
    "Die Katze schläft auf dem warmen Sofa.",
    "Heute scheint die Sonne den ganzen Tag.",
    "Wir trinken am Morgen gern einen Kaffee.",
    "Das Kind spielt mit einem roten Ball.",
    "Im Garten wachsen viele bunte Blumen.",
    "Mein Bruder fährt jeden Tag mit dem Rad zur Arbeit.",
    "Die Kinder lachen und singen ein Lied.",
    "Am Abend lesen wir zusammen ein Buch.",
    "Der Zug kommt heute leider etwas später.",
    "Sie kocht eine heiße Suppe mit Gemüse.",
    "Im Winter liegt oft Schnee auf den Bergen.",
    "Er schreibt seiner Mutter einen langen Brief.",
    "Das Wasser im See ist klar und kalt.",
    "Wir gehen am Sonntag im Wald spazieren.",
    "Die Straße ist nach dem Regen noch nass.",
    "Ich lerne jeden Tag ein paar neue Wörter.",
    "Der Lehrer stellt der Klasse eine Frage.",
    "Auf dem Tisch steht ein Glas mit Milch.",
    "Die Vögel singen schon früh am Morgen.",
    "Meine Schwester wohnt in einer kleinen Stadt.",
    "Der Wind weht kräftig über das Feld.",
    "Wir backen heute einen Kuchen mit Äpfeln.",
    "Das alte Haus hat ein rotes Dach.",
    "Er wartet geduldig auf den nächsten Bus.",
    "Die Blätter fallen im Herbst von den Bäumen.",
    "Sie hört gern Musik, wenn sie arbeitet.",
    "Der Fluss fließt ruhig durch das Tal.",
    "Ich öffne das Fenster und lasse frische Luft herein.",
    "Wir haben im Sommer Urlaub am Meer gemacht.",
    "Das Licht im Zimmer ist hell und warm.",
    "Der Mann trägt einen schweren Koffer.",
    "Die Frau kauft Brot, Butter und Käse.",
    "Nach der Arbeit gehen wir gemeinsam essen.",
    "Der Himmel ist heute grau und voller Wolken.",
    "Ein kleiner Junge füttert die Enten am See.",
    "Das Spiel beginnt in einer halben Stunde.",
    "Sie schreibt eine Nachricht an ihre Freundin.",
    "Der Bäcker backt jeden Morgen frische Brötchen.",
    "Wir fahren mit dem Zug in die große Stadt.",
    "Im Park sitzen viele Leute auf den Bänken.",
    "Er hat seinen Schlüssel wieder nicht gefunden.",
    "Die Uhr an der Wand geht etwas vor.",
    "Ich brauche noch ein wenig Zeit zum Nachdenken.",
    "Das Mädchen malt ein Bild von ihrem Hund.",
    "Der Kaffee ist heiß, also trink langsam.",
    "Am Fluss steht eine alte Mühle aus Holz.",
    "Wir treffen uns morgen um zehn Uhr am Platz.",
    "Die Sterne leuchten hell in der klaren Nacht.",
    "Er spielt jeden Abend eine Stunde Klavier.",
    "Sie lernt fleißig für die nächste Prüfung.",
    "Der Garten braucht dringend etwas Wasser.",
    "Die Kinder bauen eine Burg aus Sand.",
    "Ich habe heute keine Lust auf Fernsehen.",
    "Das Essen schmeckt wirklich sehr gut.",
    "Der Weg zum Gipfel ist steil und lang.",
    "Meine Eltern wohnen auf dem Land.",
    "Wir müssen noch schnell einkaufen gehen.",
    "Die Tür ist offen, komm einfach herein.",
    "Er liest die Zeitung beim Frühstück.",
    "Im Frühling blühen die Bäume im Garten.",
    "Sie fährt mit dem Auto zur Arbeit.",
    "Das Wetter soll morgen besser werden.",
    "Die Firma sucht einen neuen Mitarbeiter.",
    "Er hat seiner Frau Blumen mitgebracht.",
    "Die Suppe ist noch zu heiß zum Essen.",
    "Wir sehen uns nächste Woche wieder.",
    "Der kleine Hund bellt laut am Zaun.",
    "Ich trinke lieber Tee als Kaffee.",
    "Sie tanzt gern zu lauter Musik.",
    "Der Schnee schmilzt in der warmen Sonne.",
    "Das Buch liegt auf dem Tisch neben der Lampe.",
    "Er fragt den Mann nach dem Weg zum Bahnhof.",
    "Wir zählen die Tage bis zu den Ferien.",
    "Die Äpfel am Baum sind schon reif.",
    "Sie hat heute einen freien Tag.",
    "Das Meer ist ruhig und glänzt in der Sonne.",
    "Ich lese gern spannende Geschichten.",
    "Der Fisch schwimmt schnell davon.",
    "Er übt jeden Tag zehn Minuten tippen.",
    "Mit der Zeit werden die Finger schneller.",
    "Wer blind tippt, schaut nicht auf die Tasten.",
    "Die Grundreihe ist der Ausgangspunkt für alle Finger.",
    "Kleine Fehler sind beim Lernen ganz normal.",
    "Ruhig und gleichmäßig tippen ist besser als hektisch.",
    "Wie spät ist es eigentlich schon?",
    "Kommst du heute Abend mit ins Kino?",
    "Was machst du am Wochenende?",
    "Hast du den Schlüssel gesehen?",
    "Das ist ja eine tolle Idee!",
    "Vorsicht, die Straße ist glatt!",
    "Er sagte: \"Ich komme gleich.\"",
    "Wir brauchen Mehl, Zucker, Eier und Milch.",
    "Der Termin ist am 12. März um 9 Uhr.",
    "Das Paket wiegt 3 kg und kostet 7 Euro.",
    "Im Jahr 2024 waren wir 14 Tage in Italien.",
    "Die Rechnung beträgt 45,80 Euro.",
    "Bitte ruf mich zwischen 8 und 10 Uhr an.",
    "Unser Zug fährt um 16:45 Uhr von Gleis 3.",
    "Sie wohnt in der Gartenstraße 27.",
    "Der Raum ist 5 Meter lang und 4 Meter breit.",
    "Das Konzert beginnt pünktlich um 20 Uhr.",
    "Der Preis ist um 10 % gesunken.",
    "Schreib mir an info@beispiel.de eine Nachricht.",
    "Die Formel lautet a + b = c.",
    "Er hat (fast) alles richtig gemacht.",
    "Bitte nicht stören - ich arbeite!",
    "Erst lesen, dann tippen; so geht es leichter.",
    "Gut gemacht: weiter so!",
    "Die Größe ist 3 x 4 Meter.",
    "Das kostet nur 5 € pro Stück.",
    "Ein Haus, ein Baum, ein Garten.",
    "Heute ist ein schöner Tag zum Üben.",
    "Jeder Fehler zeigt, was noch geübt werden muss.",
    "Langsam und richtig ist schneller als schnell und falsch.",
];
