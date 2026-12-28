#!/bin/bash
# Mengambil gambar jendela Legaku yang sudah dirakit, memakai folder rumah buatan. Hanya jalan di Mac.
# Pemakaian: scripts/gambar.sh <folder hasil>
set -euo pipefail
cd "$(dirname "$0")/.."
hasil=$1
mkdir -p "$hasil"
kerja=$(mktemp -d "${TMPDIR:-/tmp}/legaku-gambar.XXXXXX")
swiftc -O scripts/jendela.swift -o "$kerja/jendela"
export LEGAKU_CONTOH="$kerja/contoh" LEGAKU_PERSEN="${LEGAKU_PERSEN:-20}"

for warna in terang gelap; do
  for layar in ringkasan bersihkan jelajahi; do
    LEGAKU_WARNA=$warna LEGAKU_LAYAR=$layar dist/Legaku.app/Contents/MacOS/legaku 2>"$kerja/$warna-$layar.log" &
    pid=$!
    sleep 6
    echo "$warna $layar: $(ps -o rss=,time= -p $pid)"
    cat "$kerja/$warna-$layar.log"
    screencapture -x -o -l "$("$kerja/jendela" $pid)" "$hasil/$warna-$layar.png"
    kill $pid
    wait $pid 2>/dev/null || true
  done
done
