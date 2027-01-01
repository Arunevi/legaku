#!/bin/bash
# Mengambil gambar jendela Legaku yang sudah dirakit, memakai folder rumah buatan. Hanya jalan di Mac.
# Pemakaian: scripts/gambar.sh <folder hasil>
# Daftarnya ada di scripts/gambar.txt. Yang punya keadaan atau ukuran sendiri masuk ke subfolder "uji".
set -euo pipefail
cd "$(dirname "$0")/.."
hasil=$1
mkdir -p "$hasil/uji"
kerja=$(mktemp -d "${TMPDIR:-/tmp}/legaku-gambar.XXXXXX")
swiftc -O scripts/jendela.swift -o "$kerja/jendela"
export LEGAKU_CONTOH="$kerja/contoh" LEGAKU_PERSEN="${LEGAKU_PERSEN:-20}"

while IFS='|' read -r sistem warna layar keadaan ukuran nama; do
  case $sistem in semua | mac) ;; *) continue ;; esac
  export LEGAKU_UKURAN="$ukuran"
  if [ -n "$keadaan" ]; then export LEGAKU_KEADAAN="$keadaan"; else unset LEGAKU_KEADAAN; fi
  if [ "$keadaan" = izin ]; then export LEGAKU_TANPA_IZIN=1; else unset LEGAKU_TANPA_IZIN; fi
  LEGAKU_WARNA=$warna LEGAKU_LAYAR="$layar" dist/Legaku.app/Contents/MacOS/legaku 2>"$kerja/galat.log" </dev/null &
  pid=$!
  # Pertama kali dibuka, folder contohnya dibuat dulu, jadi tunggu sampai jendelanya muncul.
  jendela=""
  for _ in $(seq 1 120); do
    jendela=$("$kerja/jendela" $pid 2>/dev/null) && break
    sleep 0.5
  done
  sleep 4
  echo "$nama: $(ps -o rss=,time= -p $pid)"
  cat "$kerja/galat.log"
  if [ -z "$jendela" ]; then
    echo "Jendela tidak muncul."
    sample $pid 1 -mayDie 2>/dev/null | head -40 || true
    exit 1
  fi
  screencapture -x -o -l "$jendela" "$hasil/$(dirname "$nama")/mac-$(basename "$nama").png"
  kill $pid
  wait $pid 2>/dev/null || true
done < <(grep -v '^#' scripts/gambar.txt)
