# WTF Keeper – World of Warcraft Retail-Konfigurations-Toolkit

[简体中文](README.md) · **Englisch** · [繁體中文](README.zh-TW.md) · [Русский](README.ru.md) · [Deutsch](README.de.md) · [Français](README.fr.md) · [日本語](README.ja.md) · [한국어](README.ko.md)

WTF Keeper ist eine portable, in Rust geschriebene Offline-Windows-Anwendung. Es prüft, sichert, bereinigt, synchronisiert und berichtet über die WTF-Konfiguration `_retail_`. Die ausführbare Datei ist eigenständig; Es werden keine Daten hochgeladen oder die Registrierung geändert.

## Beginnen Sie hier

1. Schließen Sie World of Warcraft und CurseForge oder jeden anderen Add-on-Manager, der WTF-Dateien schreiben kann.
2. Führen Sie `WTFKeeper-i18n.exe` aus dem Ordner `dist` aus.
3. Bestätigen Sie den Ordner `_retail_` und das Sicherungsstammverzeichnis. Das Standard-Backup-Root ist `%LOCALAPPDATA%\WTFKeeper\Backups`; Das Tool lehnt den Spielordner, seine übergeordneten Ordner und den EXE-Ordner/Vorfahren des Tools ab.
4. Wählen Sie in der Auswahl oben rechts die Sprache der Benutzeroberfläche: Vereinfachtes Chinesisch, Traditionelles Chinesisch, Englisch, Russisch, Deutsch, Französisch, Japanisch oder Koreanisch.
5. Der Scan ist schreibgeschützt. Es wird nichts gelöscht, verknüpft oder überschrieben, bis Sie Elemente markieren, die Aktionstaste drücken und ein zweites Mal bestätigen.
6. Verwenden Sie **Sichern und Wiederherstellen**, um einzelne Elemente wiederherzustellen. Bei jedem Schreibvorgang wird zunächst ein Snapshot mit Zeitstempel erstellt.

> Schließen Sie das Spiel, bevor Sie schreiben. Echte externe Dateiänderungen werden erkannt; Das Tool klickt nie für Sie auf „Bestätigen“.

## Hauptseiten

| Seite | Zweck |
|---|---|
| A – Zeichen | Überwachen Sie die gespeicherten Variablen pro Charakter, erkennen Sie verdächtige veraltete Charakterordner, sichern Sie den gesamten Charakterordner und stellen Sie ihn wieder her. |
| P – Installierte Plugins | Liste installierter Plugin-Projekte mit lokalisiertem Inhaltsverzeichnistyp/-beschreibung, CurseForge-Link und Plattformeinträgen für Newbie Box, Black Box Workshop und NetEase DD. Markieren Sie Projekte, um nur die ausgewählten zu exportieren. |
| S – Rollensynchronisierung | Semantische Konfigurationssynchronisierung von einem Quellzeichen zu vielen Zielen. Dies ist kein Link und keine Rohkopie. |
| F – Vollständige Sicherung | Erstellen Sie eine ZIP-Datei mit `Interface/`, `WTF/`, `Fonts/` und einem vor der Komprimierung erstellten PDF-Inventar. Wiederherstellen eines ausgewählten Archivs mit Überprüfung. |
| B – Rest-SV | Finden Sie gespeicherte Variablen, die zu entfernten oder unbekannten Plugins gehören, sichern Sie sie nach Plugin und bereinigen Sie sie selektiv. |
| C – Ungenutzte Add-ons | Suchen Sie nach Add-ons, die länger als ein konfigurierbarer Schwellenwert inaktiv sind, sichern Sie den Add-on-Ordner und seine gespeicherten Variablen und entfernen Sie sie dann oder stellen Sie sie als Einheit wieder her. |
| D – Konto-SV-Synchronisierung | Verknüpfen Sie SavedVariables-Verzeichnisse auf Kontoebene mit NTFS-Junctions, schreiben Sie optional neuere Einstellungen zurück und stellen Sie sie nach Konto wieder her. |
| Sichern und Wiederherstellen | Überprüfen Sie jedes Ereignis und jeden Gegenstand; ausgewählte Elemente wiederherstellen; Exportieren Sie Markdown, CSV oder PDF mit vollständigen Veranstaltungsdetails. |
| Hilfe | In-App-Workflow, Sicherheitshinweise und -beschränkungen, durchsuchbar nach der aktiven Sprache. |

## S – Synchronisierung der semantischen Rollenkonfiguration

- Wählen Sie eine Quelle und mehrere Ziele aus. Nur Charaktere mit einem zeichenspezifischen SavedVariables-Ordner können Ziele sein. Mit den Schaltflächen können Sie alle derzeit sichtbaren Ziele auswählen, alle löschen oder die sichtbare Auswahl umkehren.
– Kopieren Sie für jedes aktive Plugin `.lua`, das der Quelle gehört, die ausgewählten Einstellungen auf jedes Ziel und personalisieren Sie Identitätstoken: `Character - Realm`, `Character-Realm`, den Charakternamen und `Player-GUID`, wenn beide GUIDs bekannt sind.
– Die Ersetzung erfolgt in einem Durchgang und mit dem längsten Token zuerst, sodass ein Zielname, der den Quellnamen enthält, nicht zweimal neu geschrieben wird. Einstellungen stimmen überein; Die Zielidentität bleibt unterschiedlich.
- Ein Ziel, das noch nie ein Add-on geladen hat, hat noch kein `.lua`: Die personalisierte Quelldatei wird weiterhin erstellt. Nur-Ziel-Add-on-Dateien und `.bak`-Dateien bleiben erhalten.
– Für AceDB `profileKeys` auf Standardkontoebene wird das ausgewählte Profil des Zielcharakters in das von der Quelle ausgewählte Profil geändert. fehlende Einträge werden eingefügt. Erforderliche Abhängigkeiten werden nicht von Lua ausgeführt.
- **Vollständige Sicherung:** Vor dem Schreiben sichert der S-Snapshot den gesamten Charakterordner jedes Ziels, nicht nur `SavedVariables`. Dazu gehören `AddOns.txt`, `config-cache.*`, `chat-cache.*`, `click-bindings-cache.*`, `macros-cache.*`, Layoutdateien und verschachtelte Ordner. Außerdem wird jede betroffene Zuordnungsdatei auf Kontoebene gesichert. Sync schreibt nur aktive `.lua`-Dateien und `profileKeys`; Zwischengespeicherte Laufzeitdateien werden durch die Sicherung geschützt und nicht von der Quelle kopiert.
- **Junction-sicher:** Wenn mehrere SavedVariables-Ordner auf Kontoebene Junctions zu demselben physischen Ordner sind, werden sie kanonisiert und als eine Datei behandelt: ein Plan, eine Sicherung, ein Schreibvorgang. Dies verhindert falsche „gleichzeitige Änderungsfehler“ nach der D-Synchronisierung. Eine echte externe Änderung wird immer noch abgebrochen und rückgängig gemacht.
- **Reagiert mit Fortschritt:** S wird in einem Hintergrundthread ausgeführt. Die GUI wird ständig neu gezeichnet und zeigt die Phase, die Anzahl und den Prozentsatz an (oder einen unbestimmten animierten Balken beim Kopieren des Backups). Analyse, Sicherung, Synchronisierung pro Plugin, Aktualisierungen der Kontozuordnung und Rückleseüberprüfung werden angezeigt. Andere Schreibvorgänge und erneute Scans sind bis zum Abschluss gesperrt.
– Bei jedem Schreib-/Überprüfungsfehler werden automatisch alle Zielordner und Zuordnungsdateien aus dem S-Snapshot wiederhergestellt. Zukünftige fehlgeschlagene Manifeste sind mit `failed_rolled_back` oder `failed_rollback_failed` gekennzeichnet.
- Einschränkungen: Nicht-UTF-8-Dateien auf Kontoebene und nicht standardmäßige verschlüsselte/binäre/private Profilformate werden übersprungen statt erraten. Durch das Ersetzen des Namens-Tokens wird dieses Token auch im kopierten Chat-/Protokolltext geändert. Es wird kein Lua-Code ausgeführt.

## F – vollständige Konfigurationssicherung

Das PDF-Inventar wird vor dem ZIP generiert und umfasst enthaltene Add-ons, Zeichenkonfigurationsdateien, pro Add-on gespeicherte Variablen und Schriftarten. Die ZIP speichert `Interface/…`, `WTF/…`, `Fonts/…` und `WTFKeeper_全量备份报告.pdf` unter `FullBackups/WTF_Full_<timestamp>.zip`. Die Wiederherstellung validiert Archivpfade, extrahiert sie ins Staging unter dem Backup-Root, erstellt einen R-Sicherheits-Snapshot der aktuellen drei Ordner, ersetzt sie, überprüft Baum-Hashes und löscht dann das verwendete Archiv. R-Schnappschüsse bleiben zum Rückgängigmachen übrig.

## P – installierte Plugins, Gruppierung, Links und Berichte

- Eine Zeile pro CurseForge-Projekt. Verschiedene lokale Ordner/Module mit demselben `X-Curse-Project-ID` werden zusammengeführt. Module ohne ID erben diese über `RequiredDeps` / `Dependencies`. Alle lokalen Ordner in der Gruppe werden aufgelistet; Nicht identifizierbare Add-ons bleiben getrennt.
– Typ bevorzugt `Category-zhCN`, `Category`, Gruppenmetadaten, dann Lade-/Abhängigkeitshinweise. Beschreibung bevorzugt `Notes-zhCN`, `Notes`, `Description`. TOC-Farbcodes wurden entfernt; Auf eine fehlende Beschreibung wird ausdrücklich hingewiesen. Die Tabelle schneidet lange Beschreibungen visuell ab und zeigt den vollständigen Text an, wenn Sie mit der Maus darüber fahren. Berichte enthalten den vollständigen Text.
- **CurseForge:** Projektlink von einer numerischen/Slug-Projekt-ID oder einem CurseForge-Website-Feld; andernfalls ist ein offizieller Link zur Namenssuche deutlich gekennzeichnet.
- **Newbie Box:** offizieller On-Site-Suchlink mit dem Plugin-Namen unter Verwendung des öffentlichen Parameters `kw`.
- **Black Box Workshop:** offizielle Homepage; Bei der Add-on-Bibliothek handelt es sich um eine Desktop-Client-Funktion ohne zuverlässige öffentliche URL pro Add-on, die aus lokalen TOC-Daten abgeleitet werden kann. Suchen Sie im Client nach dem angezeigten Projektnamen.
- **NetEase DD:** offizieller WoW-Plugin-Bibliothekseintrag; Suchen Sie den angezeigten Projektnamen in der Seiten-/Clientbibliothek.
– TOC-Dateien enthalten keine IDs für diese drei chinesischen Plattformen. Das Tool bleibt offline und erstellt keine direkten Detailseiten: Newbie Box verwendet eine echte offizielle Such-URL; Black Box- und NetEase DD-Links sind als offizielle Plattformeinträge mit einem Namenssuchhinweis gekennzeichnet.
- P verfügt über Fuzzy-Suche, Filter, Sticky-Header, alles Sichtbare auswählen, löschen und invertieren. Es werden nur geprüfte Projekte exportiert. Zu den Markdown-/CSV-/PDF-Spalten gehören Name, Typ, Beschreibung, vier Plattform-Links, Projekt-ID, alle gruppierten Ordner, Version, Autor, Größe, Dateianzahl und Link-Herkunft.

## Gemeinsame Funktionen

- **Aufbewahrung:** Beim Start behält jedes Backup vom Typ `A/B/C/D/R/S` und das vollständige `F` die neuesten fünf; Ältere werden nach dem Ältesten zuerst entfernt. Nur der Startdurchlauf führt eine automatische Aufbewahrung durch.
- **Wiederherstellen:** überprüft Typ, Existenz und SHA-256/Baum/Link-Ziel nach der Wiederherstellung. Bei einer vollständig verifizierten Wiederherstellung wird das verwendete Backup gelöscht; Bei der teilweisen Wiederherstellung bleiben die verbleibenden Elemente erhalten. Vor dem Überschreiben bestehender Pfade wird ein neuer R-Sicherheits-Snapshot erstellt.
- **Berichte:** Nur Markdown, CSV und PDF. Backup & Restore exportiert Ereignisübersichten, vollständige Archivzeilen, pro-Element-Kategorie/Labels/Konto/Realm/Zeichen/Plugin/Root-Typ/Pfad/Dateianzahl/Bytes/SHA-256/Link-Ziel und D/S-Schreibprotokolle. Andere Seiten exportieren ihre aktuellen Daten. PDF bettet eine Windows-CJK-Schriftart ein; Wenn die Schriftart nicht verfügbar ist, wird eine Schriftartwarnung angezeigt.
- **Thema und Lesbarkeit:** kontrastreiches dunkles Design ist Standard; Ein Schalter wechselt zu einem hellen Thema. Die tatsächlichen Textfarben „egui normal“ und „`strong`“ werden auf Kontrast auf Hintergrund, Panel- und Kartenoberflächen sowie auf Schaltflächen, Abzeichen und Links getestet. Sieben Datentabellen verwenden Sticky-Header `TableBuilder`; Der äußere horizontale Scroller verbirgt nicht mehr die letzte Zeile hinter der Statusleiste.
- **Suchen und Filtern:** Jede Datenseite und Hilfe verfügt über eine Fuzzy-Teilsequenzsuche ohne Berücksichtigung der Groß-/Kleinschreibung (mehrere Leerzeichen-Token sind UND) sowie seitenspezifische Filter und angezeigte/Gesamtzahlen. Durch das Filtern werden ausgeblendete Auswahlen nie verändert. S select-visible/invert betrifft nur sichtbare Ziele; Clear entfernt alles.
- **Klebrige Kopfzeilen und unterer Abstand:** A/P/S/F/B/C/D-Kopfzeilen bleiben angeheftet, während die Zeilen scrollen. Zeilen haben eine ausreichende Höhe für umbrochenen Text; Die Tabellenhöhe reserviert Platz für Aktionszeilen über dem Statusfeld.
- **Backups und Datenschutz:** Snapshots und Berichte enthalten lokale Konto-/Zeichen-IDs. Sie sind empfindlich; Laden Sie sie nicht hoch. Alles läuft lokal und es werden keine Telemetriedaten gesendet.

## Grenzen und Sicherheit

- Offline-Heuristik: Das Tool kennt den Live-Waffenstatus, den Add-on-Aktivierungsstatus oder den tatsächlichen Zeitpunkt der letzten Verwendung nicht. A verwendet lokale Dienstplan-/SavedInstances-Beweise; B ist „von installierten Add-ons nicht beansprucht“, kein Beweis für die Löschung; C verwendet die aktuelle SavedVariables-Zeit; D schreibt ganze Dateien, ohne Lua-Tabellen zu analysieren; S übernimmt nur die Personalisierung auf Dateiebene und den Standard `profileKeys`.
- Durch D-Links teilen sich mehrere Konten ein physisches Verzeichnis. Jeder Kontoschreibvorgang wirkt sich auf alle verknüpften Konten aus. Es werden nur NTFS-Junction-Ziele verarbeitet, bei denen es sich um normale Verzeichnisse handelt. Führen Sie das Spiel nicht aus und schreiben Sie gleichzeitig WTF.
- Nur `_retail_` wird verarbeitet. Tragbarer Windows-Build; Kein Installationsprogramm und keine Registry-Schreibvorgänge.
– Schriftarten in der vollständigen Sicherung decken den Ordner `Fonts` ab, nicht `Fonts.bak`.

## Erstellen und testen

Anforderungen: Roststabiles MSVC. Der Offline-Build verwendet den projektlokalen Cargo-Cache, wie in den Build-Hinweisen in diesem Repository konfiguriert.

```powershell
cd wow-wtf-tool
$env:CARGO_HOME = "$PWD\.cargo-home"
cargo test --offline -- --test-threads=1
cargo build --release --offline
```

Die Suite verwendet isolierte temporäre Vorrichtungen, niemals das echte WTF. Es umfasst A/B/C/D/F/S-Flows, Wiederherstellung und Rollback, Aufbewahrung, Berichte, Verzeichnisverknüpfungs-Aliase, die Sicherung ganzer Zeichen, Fortschrittsrückrufe, gruppierte Metadaten/Plattform-Links für installierte Plugins, Kontrast, Sticky-Header, Fuzzy-Suche und die Filtersteuerung pro Seite. Neueste Version: 15 Tests plus der i18n-Abdeckungstest.

Die Laufzeitlokalisierung ist in die EXE-Datei eingebettet. `locales/*.json`, `src/i18n_data.rs` und `tools/localize.py` sorgen dafür, dass die übersetzten UI-Ressourcen für die Entwicklung reproduzierbar bleiben.
