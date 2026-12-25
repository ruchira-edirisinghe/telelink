"""Makes core/src/emoji.txt from Unicode's emoji-test.txt: py tools/emoji.py <emoji-test.txt>
Lines with # start a group; the others are an emoji, a tab and its name. Skin tones are left out."""
import re, sys
from pathlib import Path

NAMES = {"Smileys & Emotion": "Smileys", "People & Body": "People", "Animals & Nature": "Nature", "Food & Drink": "Food", "Travel & Places": "Places"}
out, skip = [], False
for line in Path(sys.argv[1]).read_text(encoding="utf8").splitlines():
    if line.startswith("# group:"):
        name = line[8:].strip()
        skip = name == "Component"
        if not skip:
            out.append("#" + NAMES.get(name, name))
    m = re.match(r"[0-9A-F ]+; fully-qualified\s+# (\S+) E([\d.]+) (.+)", line)
    # Newer ones are empty boxes on many phones and PCs.
    if m and not skip and "skin tone" not in m[3] and float(m[2]) <= 15:
        out.append(f"{m[1]}\t{m[3]}")
Path(__file__).parent.parent.joinpath("core/src/emoji.txt").write_text("\n".join(out) + "\n", encoding="utf8", newline="\n")
print(len(out))
