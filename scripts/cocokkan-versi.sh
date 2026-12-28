#!/bin/bash
# Memastikan tag rilisnya sama dengan versi di Cargo.toml dan catatannya sudah ditulis.
set -euo pipefail
cd "$(dirname "$0")/.."
versi=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
if [ "v$versi" != "$1" ]; then
  echo "Tag $1 tidak cocok dengan versi $versi"
  exit 1
fi
test -f "docs/rilis/$versi.md"
