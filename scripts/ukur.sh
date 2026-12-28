#!/bin/bash
# Membandingkan kecepatan pindai versi ini dengan pembandingnya, bergantian di folder yang sama.
# Pembandingnya versi 0.1.0 di Mac, dan cara baca biasa di Windows (0.1.0 belum ada di sana).
set -euo pipefail
cd "$(dirname "$0")/.."
kerja="${RUNNER_TEMP:-/tmp}/legaku-ukur"
mkdir -p "$kerja"
cargo build --release -p legaku-core --example ukur
cp target/release/examples/ukur* "$kerja/"
baru="$kerja/ukur"
if [ "$(uname)" = Darwin ]; then
  folder=/System/Volumes/Data
  git worktree add -f "$kerja/lama" 4a9e739
  (cd "$kerja/lama" && cargo build --release -p legaku-core --example ukur --target-dir "$kerja/target-lama")
  banding() { "$kerja/target-lama/release/examples/ukur" "$folder" | grep -v ' du:'; }
else
  folder='C:\'
  banding() { "$baru" --biasa "$folder"; }
fi
for putaran in 1 2 3; do
  echo "== putaran $putaran"
  echo "pembanding"; banding
  echo "versi ini"; "$baru" "$folder"
done
for buffer in 16 32 64 128 256; do echo "== buffer $buffer KB"; "$baru" --putaran 4 --buffer $buffer "$folder"; done
for pekerja in 2 3 4 6 8 12; do echo "== pekerja $pekerja"; "$baru" --putaran 4 --pekerja $pekerja "$folder"; done
