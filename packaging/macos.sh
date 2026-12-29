#!/bin/bash
# macos.sh <çıkış klasörü> <derlenmiş dosya>...: TuneBolt.app'i ve TuneBolt.dmg'yi üretir (macOS'ta çalışır).
# Apple ve Intel işlemciler için derlenmiş iki dosya verilirse uygulama ikisinde de çalışır.
set -euo pipefail
mkdir -p "$1"; out=$(cd "$1" && pwd); shift
here=$(cd "$(dirname "$0")" && pwd); root=$here/..
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)
app=$out/TuneBolt.app
rm -rf "$app"; mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create "$@" -output "$app/Contents/MacOS/tunebolt"
cp "$root/assets/icon.icns" "$root/LICENSE" "$root/THIRD_PARTY.txt" "$app/Contents/Resources/"
sed "s/@VERSION@/$version/" "$here/Info.plist" > "$app/Contents/Info.plist"
# Apple'ın geliştirici kimliği olmadan yalnızca yerel imza atılabilir; ilk açılışta macOS izin ister.
codesign --force --sign - "$app"
python3 -m venv "$out/tools"
"$out/tools/bin/pip" install --quiet --no-deps --require-hashes -r "$here/dmg/requirements.txt"
"$out/tools/bin/dmgbuild" -s "$here/dmg/settings.py" -D "app=$app" -D "here=$here/dmg" TuneBolt "$out/TuneBolt.dmg"
rm -rf "$out/tools"
