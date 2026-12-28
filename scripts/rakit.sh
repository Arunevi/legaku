#!/bin/bash
# Merakit Legaku.app dan berkas pemasangnya (.dmg) di folder dist. Hanya jalan di Mac.
set -euo pipefail
cd "$(dirname "$0")/.."

versi=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
export MACOSX_DEPLOYMENT_TARGET=13.0
# Satu aplikasi untuk Mac dengan Apple Silicon maupun Intel.
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release -p legaku --target aarch64-apple-darwin
cargo build --release -p legaku --target x86_64-apple-darwin

mkdir -p dist
kerja=$(mktemp -d "${TMPDIR:-/tmp}/legaku-rakit.XXXXXX")
app="$kerja/isi/Legaku.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$kerja/Legaku.iconset"
lipo -create -output "$app/Contents/MacOS/legaku" target/{aarch64,x86_64}-apple-darwin/release/legaku
sed "s/VERSI/$versi/g" crates/legaku-app/assets/Info.plist > "$app/Contents/Info.plist"
cp crates/legaku-app/assets/icons/LICENSE "$app/Contents/Resources/Lisensi ikon Lucide.txt"

for s in 16 32 128 256 512; do
  sips -z $s $s crates/legaku-app/assets/ikon.png --out "$kerja/Legaku.iconset/icon_${s}x${s}.png" >/dev/null
  d=$((s * 2))
  sips -z $d $d crates/legaku-app/assets/ikon.png --out "$kerja/Legaku.iconset/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$kerja/Legaku.iconset" -o "$app/Contents/Resources/Legaku.icns"

# Tanda tangan ad-hoc: cukup supaya macOS di Apple Silicon mau menjalankannya,
# tetapi bukan pengganti sertifikat Apple Developer.
codesign --force --sign - --identifier com.arunevi.legaku "$app"
codesign --verify --strict "$app"

ln -s /Applications "$kerja/isi/Applications"
hdiutil create -quiet -ov -volname Legaku -srcfolder "$kerja/isi" -format UDZO "dist/Legaku-$versi-Mac.dmg"
ditto "$app" "dist/Legaku.app"
du -sh "dist/Legaku.app" "dist/Legaku-$versi-Mac.dmg"
