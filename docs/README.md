# Page Reader – Details

Lokale Desktop-App für die Vorbereitung und Vertonung von Hörbüchern. Der aktuelle Entwicklungsstand ist **0.21.0**. Die App verwendet Tauri 2, Rust, Vue 3 und SQLite.

## Funktionen

- Projekte aus TXT, PDF und EPUB anlegen, importierte Quelldateien unverändert archivieren und einen ausdrücklich gespeicherten Stand aus **01 Text & Import** als neue Originalgrundlage verwenden. Projekte lassen sich vollständig als ZIP exportieren und importieren.
- Lesefassung bearbeiten, Original vergleichen, Rechtschreibung und Grammatik prüfen sowie ein gespeichertes Figuren-Skript mit sichtbaren Sprecherabschnitten lokal erzeugen. Ein sichtbarer LLM-Prüflauf nutzt anschließend den erzeugten Aufgabenzettel aus Sprecherregel, Kontext und Figurenkandidaten, um offene oder falsche Zuordnungen zu ergänzen. Text- und Skriptansicht werden pro Dokument gespeichert; veraltete Blockgrenzen aus Blatt 04 sperren weder die Skriptumwandlung noch die Figurenverwaltung in Blatt 03.
- Text in Blöcke teilen, über die Buchübersicht navigieren und Figuren eine vorbereitete Voice zuordnen. Nach einer neuen Originalgrundlage bleibt die vorherige Blockfassung lesbar und kann ausdrücklich auf den neuen Text synchronisiert werden. Die Voice-Anweisung wird als bearbeitbare Vorlage für die Figur übernommen; eine Blockanweisung kann sie dort ersetzen.
- TTS-Provider technisch einrichten und getrennt davon mehrere Voice-Varianten derselben Anbieter-Stimme mit Alter, Geschlecht, Anweisung und Hörproben vorbereiten. Große Voice-Listen sind paginiert; ein Klick öffnet die eigene Voice-Seite mit allen Hörproben. OpenAI, OpenRouter, ElevenLabs und OmniVoice verwenden; einzelne oder alle freigegebenen Blöcke seriell vertonen. Ausgeblendete Blöcke werden im Sammellauf übersprungen und alle vollständigen Inhalte in eckigen Klammern – beispielsweise `[Daniel]` oder `[***]` – grundsätzlich nicht an TTS-Anbieter gesendet.
- Unterstützte Audio-Tags ohne eckige Klammern, etwa SSML-Pausen, als Markierungen im Block setzen, ohne den Lesetext zu verändern. Eckige Audio-Tags werden wegen der allgemeinen Filterregel nicht angeboten.
- Blockinfos für Autor und Vertonung schreiben, WAV/MP3/FLAC-Soundschnipsel anhängen oder direkt im Hörbuchschnitt hochladen. Vor dem Import bestätigt der Nutzer die Umwandlung in 16-Bit-PCM-WAV; eine neue `_studio.wav`-Datei liegt neben dem Original. Aktive Blockaufnahmen und Sounds auf einer Zeitachse unabhängig von der Textreihenfolge verschieben, mehrere Clips gemeinsam markieren und ziehen oder mit **Auf Anfang** lückenlos ab 00:00 anordnen. Sounds lassen sich kopieren, einzeln pegeln und mit Stille oder Überlagerungen setzen. Der Abspielstrich bleibt nach Stop stehen; die Leertaste schaltet Play/Stop. Aktive Blockstimmen einzeln mit Buch- und Blocknamen als WAV, MP3 oder FLAC in einen gewählten Ordner exportieren; der gesamte Schnitt bleibt als WAV exportierbar.
- Nicht mehr benötigte Blockaufnahmen und Hörproben samt Dateien gezielt löschen. LLM-, Theme-, TTS- und Voice-Einstellungen speichern nach Änderungen automatisch.
- LLM- und TTS-Provider auf einer eigenen Einstellungsseite verwalten; der neue Voice-Tab hält Persönlichkeiten und Hörproben. Mehrere Theme-Versionen zeigen Vorschauen aller Varianten. Entfernte TTS-Profile bleiben mit ihren Einstellungen und bisherigen Aufnahmen nachlesbar.

DOCX-Import, freie Annotationen sowie eine persistente Render-Queue mit Retry und automatischem Chunking sind noch offen.

## Entwicklung

Voraussetzungen: Node.js/npm, Rust, Python 3 (Figuren-Skript) und die [Tauri-Systemvoraussetzungen](https://v2.tauri.app/start/prerequisites/).

```sh
npm ci
npm run tauri dev
```

`npm run dev` startet nur die Browser-Vorschau ohne Rust-Projektspeicher.

## Prüfen und bauen

```sh
npm run check
npm run tauri build -- --debug --bundles app
```

Das macOS-Debug-Bundle liegt anschließend unter `src-tauri/target/debug/bundle/macos/Page Reader.app`. Der aktuelle Stand wurde auf macOS entwickelt; eine vollständige Windows-Abnahme steht noch aus.

Ein 64-Bit-Windows-Installer lässt sich auf dem Entwicklungs-Mac als NSIS-Setup bauen:

```sh
brew install llvm nsis
rustup target add x86_64-pc-windows-msvc
cargo install --locked cargo-xwin
npm run build:windows
```

Die fertige EXE liegt anschließend unter `src-tauri/target/x86_64-pc-windows-msvc/release/bundle/nsis/`. Der Cross-Build ist nicht signiert und sollte vor der Weitergabe einmal auf einem echten Windows-10/11-System installiert und geprüft werden.

## Daten und Schlüssel

API-Keys liegen in `keys.json` im lokalen App-Datenordner (Unix-Dateirechte 0600), getrennt von Einstellungen und Projektarchiven. Alte Schlüssel lassen sich optional einmalig über die TTS-Einstellungen übernehmen. Der Hugging-Face-Key für OmniVoice bleibt auf dem Rechner, auf dem OmniVoice läuft. Build-Dateien, lokale Projekt-/SQLite-Daten und lokale Konfiguration gehören nicht ins Repository.

## Lizenz

[Apache License 2.0](../LICENSE)
