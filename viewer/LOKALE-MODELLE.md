# Lokale Sprachmodelle für den Viewer

Stand: 24.12.2026. Rechner: Apple M5, 10 GPU-Kerne, 24 GB Arbeitsspeicher, GPU-Limit 14.336 MB.

## Aktuell benutzt

`qwen3.5:9b-mlx` (8,9 GB) über Ollama, Adresse im Viewer: `localhost:11434`.

Der Viewer bittet lokale Server, nicht erst "nachzudenken" (`reasoning_effort: "none"`). Ohne das kam nach über 8 Minuten keine Antwort.

## Bisherige Tests

Nur mit erfundenem Text, 12 Zeilen, Aufgabe "bereinigen":

| Modell | Ergebnis |
|---|---|
| `qwen2.5:3b` | Unbrauchbar: nichts korrigiert, Platzhalter statt Text |
| `qwen3:1.7b` | Unbrauchbar: Platzhalter statt Text |
| `qwen3.5:9b-mlx` | Klar besser als die kleinen, 13 Sekunden |

Mit neueren Anweisungen liefern die beiden kleinen keine Platzhalter mehr, korrigieren aber fast nichts. `qwen2.5:0.5b` verdreht sogar den Sinn.

Langer Test mit `qwen3.5:9b-mlx`, 150 erfundene Zeilen, nachdem der Viewer `temperature: 0` und `presence_penalty: 0` mitschickt und kürzere Portionen bereinigt:

| | vorher | jetzt |
|---|---|---|
| Behobene Fehler | 21 von 54 | 41 von 54 |
| Entfernte "äh"/"ähm" | 0 von 20 | 12 von 20 |
| Neue Fehler | 11 | 0 |
| Lücken im Textkompilat | 3 | 0 |
| Bereinigen / Textkompilat | 74 s / 126 s | 141 s / 202 s |

Schwächen: falsch geratene Wörter ("Porfür" wurde "Pflaster" statt "Porphyr"), einzelne falsche Zuordnungen im Textkompilat, zwei Läufe sind nicht ganz gleich (53 und 59 Änderungen). Diese Werte muss ein anderes Modell schlagen.

## Option 1: Gemma 4 12B mit llama-server (zuerst probieren)

- Datei `gemma-4-12B-it-Q4_K_M.gguf`, rund 7,7 GB, von <https://huggingface.co/bartowski/gemma-4-12B-it-GGUF>. Noch nicht heruntergeladen.
- Passt unter das GPU-Limit.
- In einer [Studie von 2025](https://arxiv.org/html/2505.06004v1) lag Gemma 9B bei der Textkorrektur, auch auf Deutsch, vorn. Für Gemma 4 ist kein solcher Vergleich bekannt.

Startzeile, noch nicht ausprobiert. **Der erste Start lädt die 7,7 GB herunter:**

```sh
llama-server -hf bartowski/gemma-4-12B-it-GGUF:Q4_K_M --no-mmproj \
  -c 8192 -np 1 -ngl all -fa on --jinja --reasoning off \
  --host 127.0.0.1 --port 9091
```

Im Viewer dann `localhost:9091` als weiteren lokalen Dienst eintragen.

- `-c 8192` sollte reichen, weil der Viewer lokal nur etwa 4.000 Zeichen auf einmal schickt.
- Port 9091, damit `start-llama.sh` (Port 9090, zum Coden mit pi) unberührt bleibt.

## Option 2: Vorhandenes Qwen 4 mit llama-server

- `Qwen4-35B-A3B`, 2 Bit (`UD-Q2_K_XL`), liegt schon vollständig auf der Platte: 16,2 GB plus 11,5 GB Tabelle, die von der SSD gelesen werden kann.
- Pro Token rechnen nur rund 3 der 35 Milliarden Parameter, deshalb könnte es trotz der Größe flott sein.
- Knapp: etwa 16 GB im Speicher plus Kontext. Ein kleinerer Kontext hilft wenig, den Platz brauchen die Gewichte. Vorher RustRover und Ollama schließen.
- Offen, wie stark 2 Bit dem Deutsch schaden.
- Zum Probieren eine Kopie von `start-llama.sh` mit `-c 8192`, `--reasoning off` und Port 9091 nehmen. Das Skript nennt kein Modell, es wird erst bei der ersten Anfrage geladen.

## Weitere Kandidaten, nicht geprüft

- Ministral 3 14B: 9,1 GB.
- Gemma 4 26B A4B: 14,4 bis 15,3 GB, damit über dem jetzigen GPU-Limit.
- Qwen3.8-27B: 18 GB, für 24 GB Arbeitsspeicher wohl zu groß.

Größen aus [aiprimetech.io](https://aiprimetech.io/blog/best-local-llms-december-2026/) und [insiderllm.com](https://insiderllm.com/guides/best-local-llms-mac-2026/).

## Offene Fragen

- Ist llama-server hier wirklich schneller als Ollama? Fair nur mit vergleichbaren Modellen messen.
- Schaltet llama-server das Nachdenken auch auf Anfrage ab? Laut [Anleitung](https://github.com/ggml-org/llama.cpp/blob/master/tools/server/README.md) genügt `reasoning_effort: "none"`. Bis das geprüft ist, `--reasoning off` beim Start setzen.

## So vergleichen

1. Immer denselben erfundenen Text nehmen, keine echten Diktate.
2. Nur ein Modell gleichzeitig laden.
3. Notieren: Dauer, richtige Korrekturen, übersehene Fehler, veränderter Sinn.
4. Danach das Textkompilat prüfen: Fehlt etwas, wurde etwas erfunden?
