# batch-stt (PoC)

Transkribiert eine Aufnahme mit Whisper auf Apple MLX, direkt aus Rust. Zur Laufzeit wird weder
Python noch ffmpeg gebraucht. Kein fertiges Programm: keine Oberfläche, kein Ordnerlauf, kein
Modell-Download.

## Bauen und starten

Voraussetzungen: Mac mit Apple Silicon, macOS 26.2 oder neuer, Rust, Xcode mit Metal Toolchain
(`xcodebuild -downloadComponent MetalToolchain`). `python3` holt nur beim Einrichten CMake nach
`.deps/`.

    scripts/setup.sh
    scripts/build.sh
    target/release/batch-stt AUFNAHME --language de

Standardmodell ist `mlx-community/whisper-large-v3-mlx`; es muss bereits im Hugging-Face-Cache
liegen. `--json DATEI` schreibt zusätzlich Segmente und Zeiten.

## Mit dem Python-Programm vergleichen

    scripts/compare.sh AUFNAHME [MODELL] [SPRACHE] [LÄUFE]

Erwartet das alte Projekt in `../mlx-whisper-batch` (sonst `OLD_PROJECT` setzen) und liest es nur.

## Bekannte Grenzen

- **Formate:** WAV, MP3, M4A/AAC, FLAC, AIFF und CAF laufen. WMA und Opus scheitern; dafür braucht
  es ffmpeg oder weitere Decoder. OGG/Vorbis, AMR und Videoformate sind nicht geprüft.
- **Resampling:** Bei Aufnahmen, die nicht schon 16 kHz mono sind, rechnet Rust anders um als
  ffmpeg. Einzelne Wörter können dadurch abweichen.
- **Zufall:** Verwirft Whisper einen Abschnitt, versucht es ihn mit Zufallsauswahl erneut. Diese
  Stellen unterscheiden sich von Lauf zu Lauf, auch in Python.
- **Sackgasse in den Zeitstempel-Regeln:** Wie in mlx-whisper 0.4.3 können bei diesen Neuversuchen
  alle Token gesperrt sein. Dann entsteht unsinniger Text. Für Vergleichbarkeit nicht korrigiert.
- Nicht enthalten: Wort-Zeitstempel, quantisierte und rein englische Modelle.
- `mlx-rs` ist auf einen Commit festgelegt, der MLX 0.32.4 mitbringt.

## Größe

Programm samt MLX: 19,5 MB, dazu `mlx.metallib` mit 3,5 MB (zusammen gepackt 7 MB). Die Datei muss
neben dem Programm oder in `Resources/` daneben liegen. Mit der vorgefertigten MLX-Bibliothek wären
es 238 MB zusätzlich, davon 214 MB vorübersetzte GPU-Programme. Hier (`metal-jit`) übersetzt macOS
sie bei Bedarf und merkt sie sich. Nur der allererste Lauf dauert dadurch einige Sekunden länger;
Tempo und Text sind gleich.
