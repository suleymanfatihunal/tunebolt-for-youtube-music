#!/bin/bash
# try-mac.sh <TuneBolt.dmg> <görüntü klasörü>: dosyayı bir kullanıcının yapacağı gibi açar, kurar ve dener.
# Yalnızca denemeye ayrılmış bir Mac'te çalıştır: /Applications/TuneBolt.app'i değiştirir.
# YouTube bu makineye ses vermezse, hata ayıklama derlemesi `TUNEBOLT_STREAM` ile yerel bir dosyayı çalar.
set -uo pipefail
dmg=$1; mkdir -p "$2"; pictures=$(cd "$2" && pwd)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$(dirname "$0")/../Cargo.toml" | head -1)
app=/Applications/TuneBolt.app; id=com.unalsoftware.tunebolt
data=$(mktemp -d); log=$data/tunebolt.log; failed=0
check() { if eval "$2"; then echo "tamam: $1"; else echo "HATA: $1"; failed=1; fi; }
ask() { osascript -e "tell application \"System Events\" to tell (first process whose bundle identifier is \"$id\") to $1"; }
windows() { ask "count windows" 2>&1; }
wait_for() { for _ in $(seq 40); do eval "$1" && return 0; sleep 0.5; done; return 1; }

hdiutil verify -quiet "$dmg"; check "dosya sağlam" "[ $? = 0 ]"
hdiutil attach -nobrowse -readonly -mountpoint /Volumes/TuneBolt "$dmg" > /dev/null
open /Volumes/TuneBolt; sleep 4; screencapture -x "$pictures/dmg.png"
check "Applications bağlantısı" '[ "$(readlink /Volumes/TuneBolt/Applications)" = /Applications ]'
rm -rf "$app"; cp -R /Volumes/TuneBolt/TuneBolt.app /Applications/
osascript -e 'tell application "Finder" to close windows' > /dev/null 2>&1
hdiutil detach -quiet /Volumes/TuneBolt

program=$app/Contents/MacOS/tunebolt
echo "işlemciler: $(lipo -archs "$program"), makine: $(uname -m), macOS $(sw_vers -productVersion)"
vtool -show-build "$program" | grep -E "architecture|minos"
check "imza bütün" 'codesign --verify --strict "$app"'
check "sürüm $version" '[ "$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")" = "$version" ]'
check "yalnızca sistem kitaplıkları" '! otool -L "$program" | grep "^	" | grep -vE "/usr/lib/|/System/Library/"'

echo '{"muted":true,"updates":false}' > "$data/settings.json"
# Açık lisanslı bir film; ses kapalı çalınır.
cat > "$data/session.json" <<'S'
{"queue":{"entries":[{"id":1,"order":0,"track":{"video_id":"aqz-KE-bpKQ","title":"Big Buck Bunny","artists":[],"album":null,"duration":635,"thumbnail":null,"video_type":"MUSIC_VIDEO_TYPE_UGC","counterpart":null}}],"current":0,"repeat":"Off","shuffled":false,"last_id":1,"continuation":null},"position":0.0}
S
open --env TUNEBOLT_DATA="$data" --env TUNEBOLT_STREAM="${TUNEBOLT_STREAM:-}" "$app"
check "pencere açıldı" 'wait_for "[ \"\$(windows)\" = 1 ]"'
sleep 8; screencapture -x "$pictures/acilis.png"
press() { osascript -e "tell application \"System Events\" to $1"; }
press 'key code 49'; sleep 12; screencapture -x "$pictures/calma.png"
for step in 'key down command' 'key code 40 using command down' 'key up command'; do press "$step"; sleep 0.3; done; sleep 2; screencapture -x "$pictures/komutlar.png"; press 'key code 53'
press 'key code 49'

ask 'click (first button of window 1 whose subrole is "AXCloseButton")' > /dev/null
check "kapatınca pencere gitti" 'wait_for "[ \"\$(windows)\" = 0 ]"'
check "kapatınca uygulama sürüyor" 'pgrep -xq tunebolt'
open "$app"
check "Dock'tan pencere geri geldi" 'wait_for "[ \"\$(windows)\" = 1 ]"'
sleep 2; screencapture -x "$pictures/geri.png"
touch "$data/mark"; sleep 1
osascript -e "tell application id \"$id\" to quit"
check "çıktı" 'wait_for "! pgrep -xq tunebolt"'
check "çıkarken kaydetti" '[ "$data/session.json" -nt "$data/mark" ]'
echo "çalınan yer: $(plutil -extract position raw "$data/session.json")"
echo "--- günlük"; cat "$log"; echo "---"
ls ~/Library/Logs/DiagnosticReports 2> /dev/null | grep -i tunebolt && { echo "HATA: uygulama çöktü"; failed=1; }
exit $failed
