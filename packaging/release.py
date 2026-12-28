#!/usr/bin/env python3
"""release.py <klasör>: imzalanmış dosyalardan latest.json'ı ve yayın notlarını hazırlar.

Uygulama yeni sürümü latest.json'dan öğrenir. "windows-x86_64" anahtarına 0.1 sürümlerinin güncelleyicisi bakar ve
kurulum dosyasını çalıştırır; "windows-x86_64-app" 1.0'dan sonrakilerin kendi yerlerine koyduğu exe'dir.
"""

import base64
import datetime
import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).parent.parent
FOLDER = pathlib.Path(sys.argv[1])
VERSION = re.search(r'^version = "(.+)"', (ROOT / "Cargo.toml").read_text(), re.M)[1]
DOWNLOADS = f"https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/releases/download/v{VERSION}"
KEY = re.search(r'^const KEY: &str = "(.+)";', (ROOT / "src/update.rs").read_text(), re.M)[1]


def notes():
    """CHANGELOG.md içinde bu sürümün başlığından sonraki başlığa kadar olan bölüm."""
    text = (ROOT / "CHANGELOG.md").read_text()
    found = re.search(rf"^## {re.escape(VERSION)}\n(.+?)(?=^## |\Z)", text, re.M | re.S)
    if not found:
        sys.exit(f"CHANGELOG.md içinde {VERSION} sürümünün notları yok")
    return found[1].strip()


def signed(name):
    file, signature = FOLDER / name, FOLDER / f"{name}.sig"
    content = signature.read_text().strip()
    signature.unlink()
    lines = base64.b64decode(content).decode().split("\n")
    # Uygulamadaki açık anahtara ait olmayan bir imza, güncellemenin herkeste reddedilmesi demektir.
    if base64.b64decode(lines[1])[2:10] != base64.b64decode(KEY)[2:10]:
        sys.exit(f"{name}: imza, src/update.rs içindeki açık anahtara ait değil")
    if not lines[2].endswith(f"\tversion:{VERSION}"):
        sys.exit(f"{name}: imzada {VERSION} sürümü yazmıyor")
    return {"url": f"{DOWNLOADS}/{name}", "signature": content, "size": file.stat().st_size}


body = notes()
latest = {
    "version": VERSION,
    "notes": body,
    "pub_date": datetime.datetime.now(datetime.UTC).strftime("%Y-%m-%dT%H:%M:%SZ"),
    "platforms": {"windows-x86_64": signed("TuneBolt-setup.exe"), "windows-x86_64-app": signed("TuneBolt.exe")},
}
(FOLDER / "latest.json").write_text(json.dumps(latest, ensure_ascii=False, indent=2))
(FOLDER / "notes.md").write_text(body)
