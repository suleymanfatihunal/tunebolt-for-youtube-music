#!/bin/bash
# linux.sh <derlenmiş dosya> <çıkış klasörü>: .deb ve taşınabilir .tar.gz üretir.
set -euo pipefail
program=$(realpath "$1"); mkdir -p "$2"; out=$(realpath "$2")
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
id=com.unalsoftware.TuneBolt
root=$(mktemp -d); trap 'rm -rf "$root"' EXIT

deb=$root/deb
install -Dm755 "$program" "$deb/usr/bin/tunebolt"
install -Dm644 packaging/$id.desktop "$deb/usr/share/applications/$id.desktop"
install -Dm644 assets/icon.svg "$deb/usr/share/icons/hicolor/scalable/apps/$id.svg"
install -Dm644 assets/128x128.png "$deb/usr/share/icons/hicolor/128x128/apps/$id.png"
install -Dm644 assets/32x32.png "$deb/usr/share/icons/hicolor/32x32/apps/$id.png"
install -Dm644 THIRD_PARTY.txt "$deb/usr/share/doc/tunebolt/copyright"
install -Dm644 LICENSE "$deb/usr/share/doc/tunebolt/LICENSE"
# En yeni glibc işaretinden eski sistemlerde açılmaz.
glibc=$(objdump -T "$program" | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -1 | cut -d_ -f2)
mkdir -p "$deb/DEBIAN"
cat > "$deb/DEBIAN/control" <<CONTROL
Package: tunebolt
Version: $version
Architecture: amd64
Maintainer: unalsoftware
Installed-Size: $(du -sk "$deb/usr" | cut -f1)
Depends: libc6 (>= $glibc), libstdc++6, libasound2t64 | libasound2, libssl3t64 | libssl3, libfontconfig1, libxkbcommon0
Recommends: xdg-desktop-portal
Section: sound
Priority: optional
Homepage: https://github.com/suleymanfatihunal/tunebolt-for-youtube-music
Description: Unofficial, lightweight YouTube Music player
 TuneBolt plays YouTube Music in a small native window. It is not affiliated
 with YouTube or Google.
CONTROL
dpkg-deb --root-owner-group --build "$deb" "$out/tunebolt_${version}_amd64.deb" >/dev/null

folder=$root/TuneBolt-$version
install -Dm755 "$program" "$folder/tunebolt"
install -m644 LICENSE THIRD_PARTY.txt packaging/$id.desktop assets/icon.svg "$folder/"
tar -C "$root" --owner=0 --group=0 -czf "$out/TuneBolt-$version-linux-x86_64.tar.gz" "TuneBolt-$version"
ls -l "$out"
