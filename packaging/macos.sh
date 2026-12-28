#!/bin/bash
# macos.sh <derlenmiş dosya> <çıkış klasörü>: TuneBolt.app klasörünü ve .zip'ini üretir (macOS'ta çalışır).
set -euo pipefail
program=$(cd "$(dirname "$1")" && pwd)/$(basename "$1"); mkdir -p "$2"; out=$(cd "$2" && pwd)
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app=$out/TuneBolt.app/Contents
mkdir -p "$app/MacOS" "$app/Resources"
cp "$program" "$app/MacOS/tunebolt"
cp assets/icon.icns LICENSE THIRD_PARTY.txt "$app/Resources/"
sed "s/@VERSION@/$version/" packaging/Info.plist > "$app/Info.plist"
# Geliştirici kimliği olmadan yerel imza; ilk açılışta macOS yine de izin ister.
codesign --force --deep --sign - "$out/TuneBolt.app"
ditto -c -k --keepParent "$out/TuneBolt.app" "$out/TuneBolt-$version-macos.zip"
