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
  banding() { "$baru" --biasa --putaran ${PUTARAN:-3} "$folder"; }
fi
dinginkan() {
  if [ "$(uname)" = Darwin ]; then sudo purge; else pwsh -NoProfile -File scripts/dinginkan.ps1; fi
}
kecil=$folder
[ "$(uname)" = Darwin ] || kecil='C:\Program Files'

echo "== cache terisi, bergantian"
for _ in 1 2 3; do
  echo "pembanding"; banding
  echo "versi ini"; "$baru" "$folder"
done
echo "== cache kosong, bergantian ($kecil)"
for pekerja in 0 4 8 16 32 0; do
  dinginkan
  if [ $pekerja = 0 ]; then
    echo "pembanding"; PUTARAN=1 folder=$kecil banding
  else
    "$baru" --putaran 1 --pekerja $pekerja "$kecil"
  fi
done
echo "== cache terisi, pilihan lain"
for buffer in 32 64 256; do "$baru" --putaran 4 --buffer $buffer "$folder"; done
for pekerja in 2 3 4 6 8 16; do "$baru" --putaran 4 --pekerja $pekerja "$folder"; done
