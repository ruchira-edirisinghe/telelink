"""Draws assets/doodles.svg, the pattern behind the chats: Phosphor icons strewn over a tile that repeats.

    py tools/doodles.py <folder with Phosphor's light icons>
"""
import math, pathlib, random, re, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
FROM = pathlib.Path(sys.argv[1])
WIDE, TALL, GAP = 620, 1100, 7
NAMES = """paper-plane-tilt chat-circle-dots heart star moon-stars rocket-launch planet cat dog fish bird butterfly flower-lotus
cactus tree-palm umbrella ice-cream coffee pizza cake cookie gift balloon music-notes guitar headphones camera game-controller bicycle
airplane-tilt sailboat house-line key lightbulb book-open paint-brush crown diamond ghost alien smiley smiley-wink clover sun-horizon
cloud lightning leaf anchor compass popcorn hamburger carrot paw-print puzzle-piece trophy soccer-ball envelope-simple sunglasses
hand-peace alarm film-slate mountains tent globe-hemisphere-east""".split()
random.seed(7)
icons = [re.search(r"<path.*?/>", (FROM / f"{n}-light.svg").read_text())[0] for n in NAMES]
placed, out = [], []


def free(x, y, r):
    for a, b, c in placed:
        dx, dy = abs(x - a), abs(y - b)
        # The tile repeats, so its edges are neighbours.
        if math.hypot(min(dx, WIDE - dx), min(dy, TALL - dy)) < r + c + GAP:
            return False
    return True


order = []
for size, tries in ((66, 900), (52, 2600), (38, 5000), (24, 7000)):
    for _ in range(tries):
        x, y, r = random.uniform(0, WIDE), random.uniform(0, TALL), size * .5
        if not free(x, y, r):
            continue
        placed.append((x, y, r))
        order = order or random.sample(range(len(icons)), len(icons))
        icon, turn, s = icons[order.pop()], random.uniform(-32, 32), size / 256 * 1.08
        for ox in (-WIDE, 0, WIDE):
            for oy in (-TALL, 0, TALL):
                if -size < x + ox < WIDE + size and -size < y + oy < TALL + size:
                    out.append(f'<g transform="translate({x + ox:.1f} {y + oy:.1f}) rotate({turn:.0f}) scale({s:.3f}) translate(-128 -128)">{icon}</g>')
for _ in range(9000):
    x, y, r = random.uniform(0, WIDE), random.uniform(0, TALL), random.choice((1.4, 2, 2.6))
    if free(x, y, r + 1.5):
        placed.append((x, y, r + 1.5))
        out.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{r}"/>')
for to in ("assets/doodles.svg", "android/app/src/main/assets/doodles.svg"):
    (ROOT / to).write_text(f'<svg xmlns="http://www.w3.org/2000/svg" width="{WIDE}" height="{TALL}" viewBox="0 0 {WIDE} {TALL}">' + "".join(out) + "</svg>\n", "utf-8", newline="\n")
print(len(placed), "marks")
