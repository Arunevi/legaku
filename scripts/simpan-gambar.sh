#!/bin/bash
# Menyimpan gambar tampilan terbaru ke cabang yang sedang dikerjakan. Hanya untuk CI.
set -euo pipefail
cd "$(dirname "$0")/.."
git config user.name "github-actions[bot]"
git config user.email "41898282+github-actions[bot]@users.noreply.github.com"
git add docs/gambar
# Gambar uji hanya disimpan kalau diminta, supaya reponya tetap ringan.
[ "${UJI:-}" = true ] || git reset -q -- docs/gambar/uji
git diff --cached --quiet && exit 0
git commit -qm "Perbarui gambar tampilan $1"
# Kalau dorongan lain juga menyimpan gambar yang sama, yang terbaru dipakai.
for _ in 1 2 3; do
  git checkout -q -- .
  git pull -q --rebase -X theirs && git push -q && exit 0
  sleep 5
done
exit 1
