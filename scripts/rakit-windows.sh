#!/bin/bash
# Merakit legaku.exe dan pemasangnya di folder dist. Jalan di Windows lewat Git Bash, butuh Inno Setup 6.
set -euo pipefail
cd "$(dirname "$0")/.."

versi=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
cargo build --release -p legaku
mkdir -p dist
iscc=$(command -v iscc || echo "/c/Program Files (x86)/Inno Setup 6/ISCC.exe")
MSYS2_ARG_CONV_EXCL='*' "$iscc" /Qp "/DVersi=$versi" 'scripts\pemasang.iss'
ls -la dist target/release/legaku.exe
