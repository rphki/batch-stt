# BatchSTT

Wandelt Diktate und andere Aufnahmen in Text um, ganze Ordner auf einmal, und zeigt sie danach zum Anhören, Korrigieren und Weiterverarbeiten. Die Umwandlung mit Whisper läuft auf dem eigenen Computer, keine Aufnahme verlässt ihn. Nur wer einen KI-Dienst einrichtet, schickt ihm auf Wunsch einzelne Texte.

Im Moment gibt es BatchSTT für Macs mit Apple Silicon und macOS 26.2 oder neuer.

Mit KI-Agenten gebaut. Wie das geht, zeige ich in Workshops: [rphki.com](https://rphki.com). Beratung für eigene Software- und KI-Projekte: [customwebcode.com](https://customwebcode.com).

## Installieren

DMG öffnen und BatchSTT in den Ordner „Programme“ ziehen. Das Programm ist nicht bei Apple beglaubigt, deshalb warnt macOS beim ersten Start. Dann unter Systemeinstellungen, Datenschutz & Sicherheit „Dennoch öffnen“ wählen. Falls macOS das Programm für beschädigt hält:

    xattr -dr com.apple.quarantine /Applications/BatchSTT.app

## Tonformate

- **Ohne Zutun:** MP3, WAV, FLAC, AIFF, CAF und OGG/Vorbis.
- **Über macOS:** M4A, MP4, 3GA und AAC, also auch Sprachmemos vom iPhone, dazu AMR. BatchSTT bringt dafür keinen eigenen Decoder mit, weil AAC Lizenzfragen aufwirft. Kann das Betriebssystem eine Datei nicht lesen, sagt das Programm das.
- **Nicht möglich:** WMA und AVI. Solche Dateien vorher in MP3 oder WAV umwandeln.

## Bauen

Braucht Rust, Node und Xcode mit Metal Toolchain (`xcodebuild -downloadComponent MetalToolchain`). `python3` holt nur beim Einrichten CMake nach `.deps/`.

    scripts/setup.sh
    cd viewer
    npm install
    npx tauri build                  # DMG unter viewer/target/release/bundle/dmg/
    npx tauri dev                    # zum Entwickeln

Aus dem Hauptordner geht nach dem Einrichten auch `pnpm tauri dev` oder `npm run tauri dev`.

Das Sprachmodell lädt die App beim ersten Umwandeln von Hugging Face, in denselben Cache wie andere Programme.

## Aufbau

- `src/`: Whisper auf Apple MLX, dazu ein kleines Programm für die Kommandozeile
- `viewer/`: die App, siehe [viewer/README.md](viewer/README.md)
- `scripts/`: Einrichten, Bauen, Vergleichen

## Kommandozeile

    scripts/build.sh
    target/release/batch-stt AUFNAHME --language de

Standardmodell ist `mlx-community/whisper-large-v3-mlx`; hier muss es schon im Hugging-Face-Cache liegen. `--json DATEI` schreibt zusätzlich Segmente und Zeiten.

`scripts/compare.sh AUFNAHME [MODELL] [SPRACHE] [LÄUFE]` vergleicht Text und Tempo mit dem früheren Python-Programm in `../mlx-whisper-batch` (sonst `OLD_PROJECT` setzen).

## Bekannte Grenzen der Umwandlung

- **Resampling:** Bei Aufnahmen, die nicht schon 16 kHz mono sind, rechnet Rust anders um als ffmpeg. Einzelne Wörter können dadurch vom Python-Programm abweichen.
- **Zufall:** Verwirft Whisper einen Abschnitt, versucht es ihn mit Zufallsauswahl erneut. Diese Stellen unterscheiden sich von Lauf zu Lauf, auch in Python.
- **Sackgasse in den Zeitstempel-Regeln:** Wie in mlx-whisper 0.4.3 können bei diesen Neuversuchen alle Token gesperrt sein. Dann entsteht unsinniger Text.
- Nicht enthalten: Wort-Zeitstempel, quantisierte und rein englische Modelle.
- `mlx-rs` ist auf einen Commit festgelegt, der MLX 0.32.4 mitbringt.

## Lizenz

Copyright 2026 Raphael Kirchner. Der Code steht unter der [Apache License 2.0](LICENSE). Das Programmsymbol und das Foto im Fenster „Über BatchSTT“ sind davon ausgenommen, alle Rechte daran bleiben vorbehalten, siehe [NOTICE](NOTICE).

Die Lizenztexte aller mitgelieferten Bibliotheken entstehen beim Bauen und stehen in der App unter „Über BatchSTT“.
