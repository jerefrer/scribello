#!/bin/bash
# Transcribe every track under every arm; skips outputs that already exist.
B="$(cd "$(dirname "$0")" && pwd)"
M=$HOME/.cache/whisper-cpp
IAST=$(cat $B/glossary_iast.txt); ASCII=$(cat $B/glossary_ascii.txt)
for model in ${MODELS:-large-v3-turbo large-v3}; do
  for arm in none iast_initial iast_carry ascii_carry; do
    case $arm in
      none)         args=() ;;
      iast_initial) args=(--prompt "$IAST") ;;
      iast_carry)   args=(--prompt "$IAST" --carry-initial-prompt) ;;
      ascii_carry)  args=(--prompt "$ASCII" --carry-initial-prompt) ;;
    esac
    for wav in $B/wav/*.wav; do
      n=$(basename $wav .wav); out=$B/out/$model.$arm.$n
      [ -s $out.json ] && continue
      start=$(date +%s)
      whisper-cli -m $M/ggml-$model.bin -f $wav -l en -oj -of $out -np "${args[@]}" > $out.log 2>&1 \
        || { echo "FAILED $model $arm $n"; continue; }
      echo "done $model $arm $n $(( $(date +%s) - start ))s"
    done
  done
done
echo ALL_DONE
