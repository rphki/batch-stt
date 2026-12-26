# BatchSTT

Wandelt Diktate und andere Aufnahmen in Text um, ganze Ordner auf einmal, und zeigt sie danach zum Anhören, Korrigieren und Weiterverarbeiten. Die Umwandlung mit Whisper läuft auf dem eigenen Computer, keine Aufnahme verlässt ihn. Nur wer einen KI-Dienst einrichtet, schickt ihm auf Wunsch einzelne Texte.

BatchSTT ist vor allem für den Mac gebaut, weil Whisper dort dank Apple-Chip richtig schnell läuft. Fassungen für Windows und Linux gibt es auch, sie sind **experimentell**: einfach ausprobieren, your mileage may vary.

Mit KI-Agenten gebaut. Wie das geht, zeige ich in Workshops: [rphki.com](https://rphki.com). Beratung für eigene Software- und KI-Projekte: [customwebcode.com](https://customwebcode.com).

## Warum es das gibt

Ich habe ein großes Archiv mit Diktaten. Es über die Whisper-API von OpenAI umzuwandeln, hätte nach meiner Rechnung ein paar hundert Euro gekostet. Für das Geld kaufe ich mir lieber einen Mac, den habe ich danach noch. Also wandelt BatchSTT die Aufnahmen auf dem eigenen Computer um.

Die Texte danach mit KI zu bereinigen, kostet auch über eine API nicht mehr viel. Wenn die Privatsphäre keine Rolle spielt, liefert ein Cloud-Modell wie Claude dabei bessere Ergebnisse als lokale KI. Für Vertrauliches geht es lokal.

## Was der Computer können muss

| | Mac | Windows, Linux (experimentell) |
|---|---|---|
| System | macOS 26.2 oder neuer | Windows 10/11 oder ein Linux mit WebKitGTK 4.1, etwa ab Ubuntu 22.04 |
| Prozessor | Apple-Chip (M1 oder neuer), **kein Intel-Mac** | 64 Bit, Intel oder AMD, mit AVX2 (etwa ab 2013 bis 2015) |
| Whisper läuft auf | der Grafikeinheit, mit MLX | der Grafikkarte (Nvidia, AMD oder Intel, mit Vulkan) oder dem Prozessor, mit whisper.cpp |

macOS 26.2 (Tahoe) ist im Dezember 2025 erschienen. Es ist ein kostenloses Update für jeden Mac mit Apple-Chip.

**Tempo:** Ein M5 mit 24 GB schafft mit dem besten Modell rund das Zehnfache der Echtzeit, 10 Stunden Aufnahme also in etwa 1 Stunde. Unter Windows und Linux hängt es von der Grafikkarte ab. Mit Vulkan 1.2 und aktuellem Treiber nutzt BatchSTT sie von selbst, sonst rechnet der Prozessor. Der ist deutlich langsamer, mit dem besten Modell oft langsamer als das Anhören. Voreingestellt ist dort deshalb das kleine Modell.

**Probelauf:** Beim ersten Start schätzt BatchSTT grob ein, was der Computer schafft. Auf Wunsch lädt es das kleinste Whisper-Modell (rund 75 MB), wandelt eine Minute Testaufnahme um und sagt, wie lange 1 Stunde Aufnahme ungefähr dauert. Unter Windows und Linux misst es Grafikkarte und Prozessor und nimmt danach, was schneller ist. Bei Ärger mit dem Treiber lässt sich „Nur Prozessor“ einstellen. Später geht das jederzeit unter „Computer testen“.

**Lokale KI für die Texte** ist auf dem M5 mit 24 GB brauchbar, aber nicht überragend. Auf Computern mit weniger Speicher oder ohne große Grafikkarte ist der API-Schlüssel eines Cloud-Dienstes meist die bessere Wahl.

## Installieren

Alle Fassungen stehen unter [Releases](https://github.com/rphki/batch-stt/releases).

- **Mac:** DMG öffnen und BatchSTT in den Ordner „Programme“ ziehen. Das Programm ist nicht bei Apple beglaubigt, deshalb warnt macOS beim ersten Start. Dann unter Systemeinstellungen, Datenschutz & Sicherheit „Dennoch öffnen“ wählen. Falls macOS das Programm für beschädigt hält:

      xattr -dr com.apple.quarantine /Applications/BatchSTT.app

- **Windows:** die Datei `…-setup.exe` starten. Das Programm ist nicht signiert, deshalb warnt Windows. Dann „Weitere Informationen“ und „Trotzdem ausführen“ wählen.
- **Linux:** das Paket `.deb` (Debian, Ubuntu) oder `.rpm` (Fedora) mit der Paketverwaltung installieren, zum Beispiel `sudo apt install ./BatchSTT_….deb`.

## Tonformate

- **Ohne Zutun:** MP3, WAV, FLAC, AIFF, CAF und OGG/Vorbis.
- **Über das Betriebssystem:** M4A, MP4, 3GA und AAC, also auch Sprachmemos vom iPhone, dazu AMR. BatchSTT bringt dafür keinen eigenen Decoder mit, weil AAC Lizenzfragen aufwirft. Auf dem Mac liest sie macOS, unter Windows Media Foundation, unter Linux das installierte `ffmpeg`. Ob auch AMR geht, hängt unter Windows und Linux vom System ab.
- **WMA und AVI:** auf dem Mac nicht möglich. Solche Dateien vorher in MP3 oder WAV umwandeln.

Kann das Betriebssystem eine Datei nicht lesen, sagt das Programm das.

## Bauen

Auf dem Mac braucht es Rust, Node und Xcode mit Metal Toolchain (`xcodebuild -downloadComponent MetalToolchain`). `python3` holt nur beim Einrichten CMake nach `.deps/`.

    scripts/setup.sh
    cd viewer
    npm install
    npx tauri build                  # DMG unter viewer/target/release/bundle/dmg/
    npx tauri dev                    # zum Entwickeln

Unter Windows und Linux braucht es statt Xcode CMake, LLVM (libclang), das [Vulkan SDK](https://vulkan.lunarg.com/sdk/home) und einen C++-Compiler, unter Linux dazu die [Pakete für Tauri](https://tauri.app/start/prerequisites/#linux). `scripts/setup.sh` entfällt, dafür muss `CMAKE=cmake` gesetzt sein. Wie es genau geht, steht in [release.yml](.github/workflows/release.yml): Ein Tag wie `v0.3.0` baut dort die Installer und legt sie in einen Release-Entwurf. Das DMG kommt von Hand dazu.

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
