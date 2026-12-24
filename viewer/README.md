# BatchSTT Viewer

Liest Ordner mit Aufnahmen, die BatchSTT schon umgewandelt hat: ansehen, Abschnitt für Abschnitt abspielen, korrigieren, mit KI bereinigen und zu einem Text zusammenfassen.

## Bauen

Braucht Node und Rust.

    npm install
    npx tauri build            # Programm unter target/release/bundle/macos/
    npx tauri dev              # zum Entwickeln
    cargo test -p batch-stt-archive -p batch-stt-ai

## Dateien neben der Aufnahme

- `<Name>.json`: Ergebnis von Whisper, wird nie verändert.
- `<Name>.edits.json`: Korrekturen, erledigt, wichtig. Gleiches Format wie im PHP-Prototyp.
- `<Name>.ai.json`: was die KI geändert hat, und das Textkompilat. Löschen stellt den Zustand ohne KI wieder her.
- `<Name>.txt`: wird nur mit „Textdatei neu schreiben“ überschrieben.
- `.index.html`: Notiz zum Ordner, wird nur gelesen.

## Aufbau

- `core/`: Dateien lesen und schreiben, Suche, Töne (Symphonia)
- `ai/`: Sprachmodelle, Aufträge an sie und Prüfung ihrer Antworten; liest und schreibt keine Dateien
- `src-tauri/`: Fenster und Befehle
- `src/`: Oberfläche (Svelte)

## KI-Dienste

Lokale Server und OpenAI, Mistral und Grok über `/chat/completions`, Claude über das Rust-SDK von Anthropic. Die Schlüssel liegen im Schlüsselbund. Gefragt wird vor jedem Senden an eine Adresse außerhalb des eigenen Netzwerks. Gilt als eigenes Netzwerk: siehe `is_private` in `ai/src/client.rs`.
