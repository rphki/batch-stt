# Die App

Zwei Ansichten in einem Fenster: Aufnahmen umwandeln, und das Ergebnis Abschnitt für Abschnitt anhören, korrigieren, mit KI bereinigen und zu einem Text zusammenfassen. Bauen: siehe [README](../README.md) eine Ebene höher.

    npm run check                                   # Oberfläche prüfen
    cargo test -p batch-stt-archive -p batch-stt-ai -p batch-stt-whisper
    cargo test --release -p batch-stt-whisper -- --ignored --nocapture   # Probelauf, lädt das kleinste Modell

## Dateien neben der Aufnahme

- `<Name>.json`: Ergebnis von Whisper. Nur eine neue Umwandlung ersetzt es.
- `<Name>.edits.json`: Korrekturen, erledigt, wichtig. Passt eine Korrektur nach einer neuen Umwandlung nicht mehr, steht sie dort unter `replaced`.
- `<Name>.ai.json`: was die KI geändert hat, und das Textkompilat. Löschen stellt den Zustand ohne KI wieder her.
- `<Name>.txt`: der Text von Whisper. Überschrieben wird er nur von einer neuen Umwandlung und mit „Textdatei neu schreiben“.
- `.index.html`: Notiz zum Ordner, wird nur gelesen.

## Aufbau

- `core/`: Dateien lesen und schreiben, Suche, Töne (Symphonia, sonst über das Betriebssystem)
- `ai/`: Sprachmodelle, Aufträge an sie und Prüfung ihrer Antworten; liest und schreibt keine Dateien
- `whisper/`: Umwandlung hinter einer gemeinsamen Schnittstelle (MLX auf dem Mac, sonst whisper.cpp auf Grafikkarte oder Prozessor), Laden der Modelle, Blick auf die Hardware
- `src-tauri/`: Fenster und Befehle, Warteschlange der Umwandlung, Probelauf
- `src/`: Oberfläche (Svelte)
- `licenses/`: Lizenztexte, die `scripts/licenses.mjs` nicht selbst findet

## KI-Dienste

Lokale Server und OpenAI, Mistral und Grok über `/chat/completions`, Claude über das Rust-SDK von Anthropic. Die Schlüssel liegen im Schlüsselbund. Gefragt wird vor jedem Senden an eine Adresse außerhalb des eigenen Netzwerks. Gilt als eigenes Netzwerk: siehe `is_private` in `ai/src/client.rs`.
