"""Draws the small moving pictures of the sample chats: py tools/moving.py

They are our own, so the sample chats and the tests need nothing from Telegram.
"""
import gzip
import json
import math
import random
from pathlib import Path

OUT = Path(__file__).parent.parent / "core/src/samples"
LONG = 90


def rgb(c):
    return [int(c[i:i + 2], 16) / 255 for i in (0, 2, 4)] + [1]


def still(v):
    return {"a": 0, "k": v}


def moving(steps):
    """Steps are (frame, value). Everything eases in and out."""
    ease = {"i": {"x": [0.5], "y": [1]}, "o": {"x": [0.5], "y": [0]}}
    return {"a": 1, "k": [{"t": t, "s": v if isinstance(v, list) else [v], **ease} for t, v in steps]}


def path(points, tension=None):
    """Points are (x, y, in x, in y, out x, out y)."""
    return {"ty": "sh", "ks": still({"c": True, "v": [[p[0], p[1]] for p in points], "i": [[p[2], p[3]] for p in points], "o": [[p[4], p[5]] for p in points]})}


def round_(x, y, w, h):
    return {"ty": "el", "p": still([x, y]), "s": still([w, h])}


def fill(c):
    return {"ty": "fl", "c": still(rgb(c)), "o": still(100), "r": 1}


def group(*parts):
    return {"ty": "gr", "it": [*parts, {"ty": "tr", "p": still([0, 0]), "a": still([0, 0]), "s": still([100, 100]), "r": still(0), "o": still(100)}]}


def layer(shapes, p=None, s=None, r=None, o=None, start=0, end=LONG):
    return {"ty": 4, "ip": start, "op": end, "st": 0, "sr": 1, "ks": {"p": p or still([256, 256, 0]), "a": still([0, 0, 0]), "s": s or still([100, 100, 100]), "r": r or still(0), "o": o or still(100)}, "shapes": shapes}


def save(name, layers, long=LONG):
    for i, l in enumerate(layers):
        l["ind"] = i + 1
        l["nm"] = str(i + 1)
    v = {"tgs": 1, "v": "5.5.2", "fr": 60, "ip": 0, "op": long, "w": 512, "h": 512, "nm": name, "ddd": 0, "assets": [], "layers": layers}
    data = json.dumps(v, separators=(",", ":")).encode()
    (OUT / f"{name}.tgs").write_bytes(gzip.compress(data, 9, mtime=0))


def heart(k=1.0):
    pts = [(0, 170, 0, 0, 0, 0), (-190, -30, 0, 90, 0, -80), (-95, -140, -55, 0, 45, 0), (0, -75, -20, -40, 20, -40), (95, -140, -45, 0, 55, 0), (190, -30, 0, -80, 0, 90)]
    return path([tuple(n * k for n in p) for p in pts])


def star(big, small, n=5):
    pts = []
    for i in range(n * 2):
        a, r = math.pi * i / n - math.pi / 2, small if i % 2 else big
        pts.append((r * math.cos(a), r * math.sin(a), 0, 0, 0, 0))
    return path(pts)


beat = moving([(0, [100, 100, 100]), (12, [114, 114, 100]), (24, [98, 98, 100]), (36, [110, 110, 100]), (54, [100, 100, 100]), (90, [100, 100, 100])])
shine = group(path([(-130, -50, 0, 25, 0, -30), (-85, -100, -25, 0, 14, 0), (-105, -52, 8, -22, -8, 20)]), fill("ff9d9d"))
save("heart", [layer([shine, group(heart(), fill("f0384f"))], s=beat)])

lean = moving([(0, -4), (30, 4), (60, -4), (90, -4)])
save("flame", [layer([
    group(path([(0, 190, 55, 0, -55, 0), (-75, 110, 0, 45, 0, -60), (0, -20, -25, 40, 30, 45), (75, 110, 0, -55, 0, 45)]), fill("ffd84a")),
    group(path([(0, 200, 95, 0, -95, 0), (-150, 60, 0, 85, 0, -90), (-40, -190, 20, 75, 25, 80), (70, -40, -35, -40, 25, -25), (150, 60, 0, -65, 0, 85)]), fill("ff7a2e")),
], r=lean, s=moving([(0, [100, 100, 100]), (20, [96, 106, 100]), (45, [103, 97, 100]), (70, [97, 104, 100]), (90, [100, 100, 100])]))])

nod = moving([(0, [256, 256, 0]), (15, [256, 226, 0]), (30, [256, 262, 0]), (45, [256, 236, 0]), (60, [256, 256, 0]), (90, [256, 256, 0])])
save("face", [layer([
    group(path([(-95, 30, 0, 0, 0, 0), (0, 125, -65, 0, 65, 0), (95, 30, 0, 65, 0, 0)]), fill("6b2f14")),
    group(round_(-70, -45, 42, 62), round_(70, -45, 42, 62), fill("6b2f14")),
    group(round_(0, 0, 400, 400), fill("ffc93c")),
], p=nod)])

turn = moving([(0, 0), (45, 72), (90, 72)])
save("star", [layer([group(star(215, 105), fill("8f6bff"))], r=turn, s=moving([(0, [90, 90, 100]), (45, [108, 108, 100]), (90, [90, 90, 100])]))])
save("leaf", [layer([
    group(path([(0, 200, 0, 0, 0, 0), (-10, -120, 0, 0, 0, 0), (8, -120, 0, 0, 0, 0), (14, 200, 0, 0, 0, 0)]), fill("1f8a5b")),
    group(path([(0, 150, 0, 0, -150, -60), (0, -200, -130, 90, 130, 90)]), fill("3ecf8e")),
], r=moving([(0, -12), (45, 12), (90, -12)]))])

random.seed(4)


def bits(name, count, colours, shape, reach, long):
    """Small things that fly away from the middle and fade."""
    out = []
    for i in range(count):
        a = 2 * math.pi * (i + random.random() * .6) / count
        far = reach * (.6 + .4 * random.random())
        x, y = 256 + far * math.cos(a), 256 + far * math.sin(a)
        first = random.randrange(0, 8)
        out.append(layer([group(shape, fill(colours[i % len(colours)]))], p=moving([(first, [256, 256, 0]), (long * .7, [x, y, 0]), (long, [x, y + 14, 0])]),
                         s=moving([(first, [10, 10, 100]), (long * .4, [100, 100, 100]), (long, [20, 20, 100])]), r=moving([(first, 0), (long, random.randrange(-160, 160))]),
                         o=moving([(first, 0), (first + 4, 100), (long * .7, 100), (long, 0)]), start=first, end=long))
    save(name, out, long)


bits("burst", 16, ["ffc93c", "f0384f", "8f6bff", "3ecf8e"], star(30, 14), 220, 60)

rain = []
for i in range(26):
    x, first, k = 30 + 452 * random.random(), random.randrange(0, 50), .14 + .2 * random.random()
    rain.append(layer([group(heart(k), fill(["f0384f", "ff7a9c", "ffb3c4"][i % 3]))], p=moving([(first, [x, 560, 0]), (first + 85, [x + random.randrange(-60, 60), -40, 0])]),
                      r=moving([(first, random.randrange(-25, 0)), (first + 85, random.randrange(0, 25))]), o=moving([(first, 0), (first + 8, 100), (first + 60, 100), (first + 85, 0)]), start=first, end=first + 86))
save("shower", rain, 140)
