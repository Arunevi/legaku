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

while read -r warna layar; do
  nama="$warna-$(echo "$layar" | tr ' ' '-')"
  LEGAKU_WARNA=$warna LEGAKU_LAYAR="$layar" dist/Legaku.app/Contents/MacOS/legaku 2>"$kerja/$nama.log" </dev/null &
  pid=$!
  # Pertama kali dibuka, folder contohnya dibuat dulu, jadi tunggu sampai jendelanya muncul.
  jendela=""
  for _ in $(seq 1 120); do
    jendela=$("$kerja/jendela" $pid 2>/dev/null) && break
    sleep 0.5
  done
  sleep 4
  echo "$warna $layar: $(ps -o rss=,time= -p $pid)"
  cat "$kerja/$nama.log"
  if [ -z "$jendela" ]; then
    echo "Jendela tidak muncul."
    sample $pid 1 -mayDie 2>/dev/null | head -40 || true
    exit 1
  fi
  screencapture -x -o -l "$jendela" "$hasil/mac-$nama.png"
  kill $pid
  wait $pid 2>/dev/null || true
done <<DAFTAR
terang ringkasan
gelap ringkasan
terang bersihkan
gelap jelajahi
terang berkas kembar
terang copot aplikasi
gelap yang bertambah
DAFTAR
