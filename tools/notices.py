"""Writes THIRD-PARTY-NOTICES.txt: every open source part inside the apps, with its licence text.

Run from anywhere after changing a dependency:  py tools/notices.py
"""
import json, pathlib, re, subprocess, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
LICENCE = re.compile(r"^(licen[cs]e|copying|notice|unlicense|copyright|ofl)", re.I)
# Android parts that do not come from Google or JetBrains, whose own parts are all Apache-2.0.
ANDROID = {
    "com.airbnb.android": "Apache-2.0", "com.caverock": "Apache-2.0", "io.github.kyant0": "Apache-2.0", "com.squareup.okio": "Apache-2.0",
    "net.java.dev.jna": "Apache-2.0 OR LGPL-2.1-or-later", "io.github.pytgcalls": "LGPL-3.0-only",
}
GOOGLE = ("androidx.", "org.jetbrains", "com.google.guava", "com.google.auto", "org.jspecify")
EXTRA = [
    ("TDLib", "https://github.com/tdlib/td", "BSL-1.0"), ("OpenSSL, inside TDLib", "https://openssl.org", "OpenSSL and Apache-2.0"),
    ("zlib, inside TDLib", "https://zlib.net", "Zlib"), ("WebRTC, inside ntgcalls", "https://webrtc.org", "BSD-3-Clause"),
    ("Phosphor Icons", "https://phosphoricons.com", "MIT"), ("Onest font", "https://github.com/simpals/onest", "OFL-1.1"),
    ("Inter font", "https://github.com/rsms/inter", "OFL-1.1"), ("Nunito font", "https://github.com/googlefonts/nunito", "OFL-1.1"),
    ("Lora font", "https://github.com/cyrealtype/Lora-Cyrillic", "OFL-1.1"),
    ("Atkinson Hyperlegible Next font", "https://github.com/googlefonts/atkinson-hyperlegible-next", "OFL-1.1"),
    ("Emoji list", "https://unicode.org/emoji", "Unicode-3.0"),
]
parts, texts, missing = {}, {}, []


def run(cmd, cwd=ROOT):
    r = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True, encoding="utf-8", shell=isinstance(cmd, str))
    if r.returncode:
        sys.exit(r.stderr[-2000:])
    return r.stdout


def add(name, version, licence, folder):
    if ("Rust", name, version) in parts:
        return
    parts["Rust", name, version] = licence or "see text"
    found = [f for f in sorted(folder.iterdir()) if f.is_file() and LICENCE.match(f.name)]
    for f in found:
        t = "\n".join(l.rstrip() for l in f.read_text("utf-8", "replace").replace("\ufeff", "").splitlines()).strip()
        flat = re.sub(r"\W+", "", t).lower()
        # The Apache licence comes in many layouts. One copy is enough.
        if flat.startswith("apachelicenseversion20") and "endoftermsandconditions" in flat:
            flat = flat[: flat.index("endoftermsandconditions")]
        texts.setdefault(flat, (t, set()))[1].add(f"{name} {version}")
    if not found:
        missing.append(f"{name} {version}")


for package, target in (("telelink-core", "aarch64-linux-android"), ("telelink-core", "armv7-linux-androideabi"), ("telelink-desktop", "x86_64-pc-windows-msvc"),
                        ("telelink-desktop", "i686-pc-windows-msvc"), ("telelink-desktop", "aarch64-pc-windows-msvc"), ("telelink-desktop", "aarch64-apple-darwin"), ("telelink-desktop", "x86_64-apple-darwin"),
                        ("telelink-desktop", "x86_64-unknown-linux-gnu")):
    m = json.loads(run(["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target]))
    by, node = {p["id"]: p for p in m["packages"]}, {n["id"]: n for n in m["resolve"]["nodes"]}
    todo, seen = [p["id"] for p in m["packages"] if p["name"] == package], set()
    while todo:
        i = todo.pop()
        if i in seen:
            continue
        seen.add(i)
        p = by[i]
        if p["source"]:
            add(p["name"], p["version"], p["license"], pathlib.Path(p["manifest_path"]).parent)
        todo += [d["pkg"] for d in node[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]

for f in sorted((ROOT / "assets" / "fonts").glob("*-OFL.txt")):
    texts[f.name] = (f.read_text("utf-8").strip(), {f"the {f.name[:-8]} font"})

wrapper = ".\\gradlew.bat" if sys.platform == "win32" else "./gradlew"
tree = run(f"{wrapper} -q :app:dependencies --configuration highReleaseRuntimeClasspath", ROOT / "android")
for g, n, v in sorted(set(re.findall(r"--- ([\w.-]+):([\w.-]+):(?:[\w.\[\]{}, -]+ -> )?([\w.-]+)", tree))):
    if not g.startswith(GOOGLE) and g not in ANDROID:
        sys.exit(f"look up the licence of {g}:{n} and add it to ANDROID")
    parts["Android", f"{g}:{n}", v] = ANDROID.get(g, "Apache-2.0")

out = ["TeleLink is built with these open source parts. Thank you to everyone who made them.", "",
       "TeleLink does not change them. The source code of each one is at crates.io, maven.google.com, Maven Central",
       "or the address given.", "", "OTHER PARTS", ""]
out += [f"{n}: {l} ({u})" for n, u, l in EXTRA]
for group in ("Rust", "Android"):
    out += ["", group.upper(), ""] + [f"{n} {v}: {l}" for (g, n, v), l in sorted(parts.items()) if g == group]
out += ["", "LICENCE TEXTS", "", "The texts of the GNU licences are in the files LICENSE (GPL) and LICENSES/LGPL-3.0.txt (LGPL)."]
for t, names in sorted(texts.values(), key=lambda x: (-len(x[1]), sorted(x[1]))):
    out += ["", "=" * 80, "Used by: " + ", ".join(sorted(names)), "", t]
if missing:
    out += ["", "=" * 80, "These come without a text of their own; the licence named above applies: " + ", ".join(sorted(missing))]
(ROOT / "THIRD-PARTY-NOTICES.txt").write_text("\n".join(out) + "\n", "utf-8", newline="\n")
print(len(parts), "parts,", len(texts), "texts,", len(missing), "without a text")
