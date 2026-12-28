#!/bin/bash
# Memasang Legaku dari berkas .dmg ke folder sementara dan membukanya dengan data contoh. Hanya untuk CI.
set -euo pipefail
kerja=$(mktemp -d "${TMPDIR:-/tmp}/legaku-coba.XXXXXX")
hdiutil attach -quiet -nobrowse -mountpoint "$kerja/dmg" "$1"
ditto "$kerja/dmg/Legaku.app" "$kerja/Legaku.app"
hdiutil detach -quiet "$kerja/dmg"
codesign --verify --strict "$kerja/Legaku.app"
program="$kerja/Legaku.app/Contents/MacOS/legaku"
lipo -archs "$program"
buka() {
  echo "Membuka sebagai $1"
  LEGAKU_CONTOH="$kerja/contoh" LEGAKU_PERSEN=5 arch "-$1" "$program" &
  local pid=$!
  sleep 15
  kill -0 $pid
  kill $pid
  wait $pid 2>/dev/null || true
}
buka arm64
# Bagian Intel hanya bisa dicoba kalau Rosetta terpasang.
if arch -x86_64 /usr/bin/true 2>/dev/null; then buka x86_64; else echo "Rosetta tidak ada, bagian Intel tidak dicoba."; fi
