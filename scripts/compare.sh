#!/bin/zsh
# Compares the Rust program with today's Python batch-stt: scripts/compare.sh AUDIO [MODEL] [LANGUAGE] [RUNS]
set -eu
cd "${0:A:h}/.."
audio=$1 model=${2:-mlx-community/whisper-large-v3-mlx} language=${3:-de} runs=${4:-2}
old=${OLD_PROJECT:-../mlx-whisper-batch}
out=$(mktemp -d)
export PYTHONDONTWRITEBYTECODE=1 HF_HUB_OFFLINE=1
# One at a time and alternating: parallel runs would share the GPU and spoil the timings.
for i in {1..$runs}; do
  /usr/bin/time -p -o $out/py$i.time $old/.venv/bin/python scripts/reference.py $audio $model $language $out/py$i.json
  /usr/bin/time -p -o $out/rs$i.time target/release/batch-stt $audio --model $model --language $language --json $out/rs$i.json >/dev/null 2>&1
done
$old/.venv/bin/python scripts/diff.py $out $runs
