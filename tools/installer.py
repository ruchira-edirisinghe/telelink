"""Makes the Windows installer from a release build. Needs Inno Setup 6, Visual Studio's C++ tools and Pillow.

    cargo build --release -p telelink-desktop
    py tools/installer.py                   for 64-bit Intel and AMD, from target/release
    py tools/installer.py x86 <folder>      for 32-bit Windows, from the folder with telelink.exe and tdjson.dll
    py tools/installer.py arm64 <folder>    for ARM
"""
import os, re, subprocess, sys, tempfile
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
ARCH = sys.argv[1] if len(sys.argv) > 1 else "x64"
BUILD, OUT = Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else ROOT / "target/release", ROOT / "dist"
# What the head of a Windows program says about its processor.
MACHINE = {"x64": 0x8664, "x86": 0x14C, "arm64": 0xAA64}[ARCH]
PROGRAMS = [Path(os.environ[n]) for n in ("ProgramFiles(x86)", "ProgramFiles")]


def newest(found, what):
    return max(found, default=None) or sys.exit(f"{what} was not found")


compiler = newest([p for p in [*(d / "Inno Setup 6/ISCC.exe" for d in PROGRAMS), Path(os.environ["LOCALAPPDATA"]) / "Programs/Inno Setup 6/ISCC.exe"] if p.exists()], "Inno Setup 6")
runtime = newest([p.parent for d in PROGRAMS for p in d.glob(f"Microsoft Visual Studio/*/*/VC/Redist/MSVC/*/{ARCH}/Microsoft.VC*.CRT/vcruntime140.dll")], "Microsoft's C++ runtime")
for name in ("telelink.exe", "tdjson.dll"):
    if not (BUILD / name).exists():
        sys.exit(f"{BUILD / name} is missing")
    head = (BUILD / name).read_bytes()[:4096]
    at = int.from_bytes(head[0x3C:0x40], "little")
    if int.from_bytes(head[at + 4:at + 6], "little") != MACHINE:
        sys.exit(f"{BUILD / name} is not for {ARCH}")
# Error messages name source files, and those would tell everybody who built the app. GitHub's computers belong to nobody.
if "GITHUB_ACTIONS" not in os.environ and str(Path.home()).encode() in (BUILD / "telelink.exe").read_bytes():
    sys.exit(f"The program names your own folder. Build it again with RUSTFLAGS=--remap-path-prefix={Path.home()}=home and CFLAGS=/d1trimfile:{Path.home()}")
version = re.search(r'^version = "(.+)"', (ROOT / "Cargo.toml").read_text(encoding="utf-8"), re.M)[1]

with tempfile.TemporaryDirectory() as work:
    def picture(name, size, source, share):
        page = Image.new("RGB", size, "#0E2725")
        art = Image.open(ROOT / source).convert("RGBA")
        art.thumbnail((int(size[0] * share), size[1]), Image.LANCZOS)
        page.paste(art, ((size[0] - art.width) // 2, (size[1] - art.height) // 2), art)
        page.save(Path(work) / name)

    picture("side.bmp", (492, 942), "assets/art/art_welcome.webp", 0.94)
    icon = Image.open(ROOT / "assets/brand/icon.png").convert("RGBA").resize((174, 174), Image.LANCZOS)
    small = Image.new("RGB", icon.size, "white")
    small.paste(icon, (0, 0), icon)
    small.save(Path(work) / "small.bmp")
    set_ = {"Version": version, "Arch": ARCH, "Build": BUILD, "Runtime": runtime, "Work": work, "Out": OUT}
    subprocess.run([compiler, "/Qp", *(f"/D{k}={v}" for k, v in set_.items()), ROOT / "installer/telelink.iss"], check=True)
print(OUT / f"TeleLink-Setup-{version}-{ARCH}.exe")
