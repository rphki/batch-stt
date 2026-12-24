"""Prints timings and text differences for the runs collected by compare.sh."""

import difflib
import json
import sys
from pathlib import Path

out, runs = Path(sys.argv[1]), int(sys.argv[2])


def load(kind, i):
    data = json.loads((out / f"{kind}{i}.json").read_text())
    data["wall"] = float((out / f"{kind}{i}.time").read_text().split()[1])
    return data


for i in range(1, runs + 1):
    py, rs = load("py", i), load("rs", i)
    p, r = py["timings"], rs["timings"]
    print(f"run {i}: audio {p['audio_duration']:.1f}s")
    print(f"  python  load {p['load']:.2f}  transcribe {p['whisper_with_audio']:.2f} (one audio read {p['audio']:.2f})  peak {p['peak_gb']:.2f} GB")
    print(f"  rust    load {r['load']:.2f}  transcribe {r['whisper'] + r['audio']:.2f} (audio read {r['audio']:.2f})  peak {r['peak_gb']:.2f} GB  process {rs['wall']:.2f}")
    a, b = py["text"].split(), rs["text"].split()
    ops = [o for o in difflib.SequenceMatcher(None, a, b, autojunk=False).get_opcodes() if o[0] != "equal"]
    same_tokens = [s["tokens"] for s in py["segments"]] == [s["tokens"] for s in rs["segments"]]
    fallback = sum(s["temperature"] > 0 for s in py["segments"]), sum(s["temperature"] > 0 for s in rs["segments"])
    print(f"  text identical {py['text'] == rs['text']}, tokens and timestamps identical {same_tokens}, "
          f"{len(ops)} differences in {len(a)} words, segments with fallback py/rs {fallback}")
    for _, i1, i2, j1, j2 in ops[:15]:
        print(f"    python {' '.join(a[i1:i2])!r}  rust {' '.join(b[j1:j2])!r}")
