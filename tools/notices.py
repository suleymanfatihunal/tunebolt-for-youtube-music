#!/usr/bin/env python3
"""THIRD_PARTY.txt dosyasını üretir: herhangi bir sistemin derlemesine giren her kütüphanenin lisansı ve metni."""
import json
import pathlib
import subprocess

ROOT = pathlib.Path(__file__).resolve().parent.parent
TARGETS = ("x86_64-pc-windows-gnu", "x86_64-unknown-linux-gnu", "aarch64-apple-darwin")
NAMES = ("license", "licence", "copying", "notice", "copyright")


def run(*command):
    return subprocess.run(command, cwd=ROOT, check=True, capture_output=True, text=True).stdout


used, packages = set(), {}
for target in TARGETS:
    tree = run("cargo", "tree", "--target", target, "-e", "normal", "--prefix", "none", "-f", "{p}")
    used |= {tuple(line.split()[:2]) for line in tree.splitlines() if line.strip()}
    found = json.loads(run("cargo", "metadata", "--format-version", "1", "--filter-platform", target))["packages"]
    packages |= {package["id"]: package for package in found}

texts, listed = {}, []
for package in sorted(packages.values(), key=lambda item: (item["name"], item["version"])):
    name, version = package["name"], package["version"]
    if (name, f"v{version}") not in used or name == "tunebolt":
        continue
    listed.append(f"{name} {version}: {package['license'] or 'see text'} {package['repository'] or ''}".rstrip())
    folder = pathlib.Path(package["manifest_path"]).parent
    for file in sorted(folder.iterdir()):
        if file.is_file() and file.name.lower().startswith(NAMES):
            text = file.read_text("utf-8", "replace").strip().replace("\r\n", "\n")
            # Yalnızca satır düzeni farklı olan aynı metin bir kez yazılır.
            texts.setdefault(" ".join(text.split()), (text, []))[1].append(name)

parts = [
    "TuneBolt for YouTube Music, copyright (C) 2026 unalsoftware. GPL-3.0-only.",
    "TuneBolt includes the work of others:",
    "Slint is used under its GPL-3.0 option.\n"
    "Symphonia (MPL-2.0) is used unmodified; its source is at https://github.com/pdeljanov/Symphonia.\n"
    "Icons: Material Symbols by Google, Apache-2.0. https://github.com/google/material-design-icons\n"
    "The Windows build contains GNU libstdc++ (GPL-3.0 with the GCC Runtime Library Exception). https://gcc.gnu.org\n"
    "Font: Roboto, SIL Open Font License 1.1 (text below).",
    "\n".join(listed),
    "=" * 78 + "\nTuneBolt, Slint: GPL-3.0\n" + "=" * 78 + "\n" + (ROOT / "LICENSE").read_text("utf-8"),
    "=" * 78 + "\nRoboto: SIL OFL 1.1\n" + "=" * 78 + "\n" + (ROOT / "ui/fonts/OFL.txt").read_text("utf-8"),
]
for text, names in texts.values():
    parts.append("=" * 78 + "\n" + ", ".join(dict.fromkeys(names)) + "\n" + "=" * 78 + "\n" + text)
(ROOT / "THIRD_PARTY.txt").write_text("\n\n".join(parts) + "\n", "utf-8")
print(len(listed), "kütüphane,", len(texts), "metin")
for line in listed:
    if not any(ok in line for ok in ("MIT", "Apache-2.0", "BSD", "ISC", "Zlib", "CC0", "Unlicense", "0BSD", "BSL", "Unicode")):
        print("elle bak:", line)
