"""Draws the pictures of the Windows installer into installer/art. Run it when they should look different; the pictures
are part of the repository, so making an installer does not need this. Needs Playwright, Microsoft Edge and Pillow.

    py tools/installer-art.py

Every picture comes in three sizes, for displays at 100, 150 and 200 percent (no ending, -150, -200).
back is behind every page, banner behind the first and the last one. The rest is laid onto the piece of background it
covers, because Setup paints a plain colour behind pictures: SPOTS has to match the places in installer/telelink.iss.
"""
import base64
from pathlib import Path

from PIL import Image
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "installer/art"
# Setup sizes its window by its font, so these are not exactly one and a half and two times 596 by 432.
SCALES = [("", 1.0), ("-150", 994 / 596), ("-200", 1272 / 596)]
SIDE = [(202, 386), (336, 643), (430, 824)]


def data(path, kind):
    return f"data:{kind};base64,{base64.b64encode((ROOT / path).read_bytes()).decode()}"


def art(name, size):
    return f'<img src="{data(f"assets/art/art_{name}.webp", "image/webp")}" style="width:{size}px;height:{size}px;display:block">'


def icon(name, size, color="#fff"):
    svg = (ROOT / f"assets/icons/{name}.svg").read_text(encoding="utf-8")
    return f'<i style="width:{size}px;height:{size}px;color:{color}">{svg}</i>'


def tile(name, size=28):
    return f'<span class="tile" style="width:{size}px;height:{size}px;border-radius:{size * .3}px">{icon(name, size * .56)}</span>'


LOGO = data("assets/brand/icon.png", "image/png")
WORD = "".join((ROOT / f"assets/brand/{n}.svg").read_text(encoding="utf-8").replace("<svg ", f'<svg class="{n}" ', 1) for n in ("wordmark", "wordmark-spark"))
HEAD = """<!doctype html><meta charset="utf-8"><style>
@font-face{font-family:Onest;src:url(%s);font-weight:100 900}
*{margin:0;box-sizing:border-box} html,body{width:100%%;height:100%%;overflow:hidden;font-family:Onest;color:#fff;background:transparent}
i{display:inline-grid;place-items:center} i svg{width:100%%;height:100%%;fill:currentColor}
.tile{display:grid;place-items:center;flex:none;background:linear-gradient(140deg,#17b48c,#1f6fe0);box-shadow:0 3px 10px rgba(0,0,0,.28)}
.card{border-radius:14px;background:#17393a;box-shadow:0 4px 14px rgba(0,0,0,.22)}
b{font-weight:700} small{color:#a9c6c4}
.bg{position:absolute;inset:0;overflow:hidden;background:#0c2222}
.bg::before,.bg::after{content:"";position:absolute;width:460px;height:460px;border-radius:50%%}
.bg::before{right:-190px;top:-250px;background:radial-gradient(circle,rgba(38,120,235,.34),transparent 66%%)}
.bg::after{left:-210px;bottom:-270px;background:radial-gradient(circle,rgba(26,190,145,.26),transparent 66%%)}
</style>""" % data("assets/fonts/Onest.ttf", "font/ttf")


def banner():
    rows = "".join(f'<div class="f">{tile(i, 24)}<div><b>{t}</b><small>{d}</small></div></div>' for i, t, d in [
        ("chat-circle-fill", "Your real chats", "groups, channels, stickers"),
        ("lock-fill", "Encrypted on this PC", "login, tags and settings"),
        ("palette-fill", "Looks like you", "colours, fonts, wallpapers")])
    return f"""{HEAD}<style>
    .ban{{position:absolute;left:0;top:0;width:202px;height:432px;overflow:hidden;background:linear-gradient(180deg,#0f4a4a,#0d2f45 55%,#0a1f2c);display:flex;flex-direction:column;align-items:center;padding:32px 14px 16px;text-align:center}}
    .ban img{{margin:2px 0 0;filter:drop-shadow(0 10px 18px rgba(0,0,0,.35))}}
    .name{{font-size:23px;font-weight:800;letter-spacing:-.02em;line-height:1}}
    .word{{position:relative;width:74px;height:17px;margin-top:12px;opacity:.8}} .word svg{{position:absolute;inset:0;width:100%;height:100%}}
    .wordmark path{{fill:#fff}} .wordmark-spark path{{fill:#3fe0b0}}
    .tag{{font-size:15px;font-weight:750;line-height:1.2;margin-top:4px}}
    .fs{{margin-top:auto;width:100%;display:grid;gap:6px;text-align:left}}
    .f{{display:flex;gap:8px;align-items:center;padding:6px 8px;border-radius:11px;background:rgba(255,255,255,.075)}}
    .f b{{display:block;font-size:10.5px;line-height:1.25}} .f small{{display:block;font-size:9px;line-height:1.3}}
    </style><div class="bg"></div><div class="ban"><div class="name">TeleLink</div>{art("welcome", 146)}
    <div class="tag">Your Telegram,<br>the way you like it.</div><div class="fs">{rows}</div><div class="word">{WORD}</div></div>"""


def how():
    cols = [('<img src="%s" style="width:62px;height:62px;border-radius:16px">' % LOGO, "TeleLink", "goes onto this PC, for you only"),
            (art("site", 78), "You log in", "with your own Telegram account"),
            (art("media", 78), "Chats arrive", "straight from Telegram")]
    cards = f'<div class="go">{icon("caret-right", 13, "#3fe0b0")}</div>'.join(
        f'<div class="card"><div class="pic">{p}</div><b>{t}</b><small>{d}</small></div>' for p, t, d in cols)
    return f"""{HEAD}<style>
    .wrap{{display:grid;grid-template-columns:1fr 18px 1fr 18px 1fr;height:158px;margin:4px 3px}}
    .card{{display:flex;flex-direction:column;align-items:center;text-align:center;padding:10px 7px 0}}
    .pic{{height:82px;display:grid;place-items:center;margin-bottom:6px}}
    .card b{{font-size:11.5px}} .card small{{font-size:10px;line-height:1.3;margin-top:3px}} .go{{display:grid;place-items:center}}
    </style><div class="wrap">{cards}</div>"""


def folder():
    rows = "".join(f'<div class="r">{icon(i, 14, c)}<b>{n}</b><small>{d}</small></div>' for i, n, d, c in [
        ("chat-circle-fill", "telelink.exe", "The app itself", "#3fe0b0"),
        ("paper-plane-tilt-fill", "tdjson.dll", "Telegram's own library, which talks to Telegram", "#6fb4ff"),
        ("gear-six-fill", "vcruntime140", "Microsoft's C++ files, which the app needs to run", "#c3cfe6"),
        ("trash", "unins000.exe", "The uninstaller", "#ffad8c"),
        ("file-fill", "LICENSE, NOTICE", "The licences of TeleLink and of the parts it uses", "#a9c6c4")])
    return f"""{HEAD}<style>
    .card{{margin:3px;height:118px;padding:9px 14px}} .top{{display:flex;gap:7px;align-items:center;font-size:11.5px;font-weight:700;margin-bottom:3px}}
    .r{{display:grid;grid-template-columns:16px 104px 1fr;gap:7px;align-items:center;height:16.6px;margin-left:8px;font-size:10.5px}} .r small{{font-size:10.5px}}
    </style><div class="card"><div class="top">{icon("folder-fill", 16, "#3fe0b0")}What goes into this folder</div>{rows}</div>"""


def doing():
    cards = "".join(f'<div class="card">{tile(i, 32)}<b>{t}</b><small>{d}</small></div>' for i, t, d in [
        ("download-simple-fill", "Copying the app", "into the folder you saw"),
        ("squares-four", "Adding shortcuts", "Start menu, and the desktop if you ticked it"),
        ("shield-check-fill", "Adding the uninstaller", "so that Windows can remove it all again")])
    return f"""{HEAD}<style>
    .row{{display:grid;grid-template-columns:repeat(3,1fr);gap:11px;margin:4px}} .card{{padding:12px;height:104px;display:grid;justify-items:start;align-content:start}}
    .card b{{font-size:11.5px;margin-top:9px}} .card small{{font-size:10px;line-height:1.3;margin-top:2px}}
    .foot{{margin:11px 4px 0;display:flex;gap:9px;align-items:center;font-size:10.5px;color:#cfe3e1}}
    </style><div class="row">{cards}</div><div class="foot">{icon("lock-fill", 14, "#3fe0b0")}Nothing is sent anywhere while Setup works. TeleLink connects only after you open it.</div>"""


def steps():
    rows = "".join(f'<div class="card">{tile(i, 28)}<div><b>{t}</b><small>{d}</small></div></div>' for i, t, d in [
        ("palette-fill", "Pick how it looks", "Light or dark, and your colour"),
        ("key-fill", "Get your own Telegram API details", "Free at my.telegram.org. TeleLink guides you"),
        ("device-mobile-fill", "Log in", "With a code from Telegram, as on a new phone")])
    return f"""{HEAD}<style>
    .h{{font-size:11.5px;font-weight:700;margin:0 4px 7px}} .card{{display:flex;gap:11px;align-items:center;padding:9px 12px;margin:0 4px 8px}}
    .card b{{display:block;font-size:11.5px}} .card small{{display:block;font-size:10.5px;margin-top:1px}}
    </style><div class="h">What comes next</div>{rows}"""


def again():
    return f"""{HEAD}<style>.card{{margin:4px;height:178px;display:flex;align-items:center;gap:14px;padding:14px 18px}}
    b{{font-size:14px;display:block;margin-bottom:5px}} small{{font-size:11px;line-height:1.4;display:block}}
    </style><div class="card">{art("ready", 138)}<div><b>All as you left it</b><small>Your login, chats, tags and settings are still here. There is nothing to set up again.</small></div></div>"""


ICONS = {"app": "chat-circle-fill", "data": "lock-fill", "start": "squares-four", "desktop": "arrow-square-out", "alerts": "bell-fill",
         "remove": "trash", "telegram": "paper-plane-tilt-fill", "github": "download-simple-fill", "voice": "microphone-fill",
         "files": "folder-fill", "robot": "sparkle-fill"}
# name: width, height, what it shows
PICTURES = {
    "back": (596, 432, HEAD + '<div class="bg"></div>'),
    "banner": (596, 432, banner()),
    "small": (58, 58, HEAD + f'<img src="{LOGO}" style="width:52px;height:52px;margin:3px;border-radius:13px">'),
    "how": (362, 166, how()),
    "folder": (516, 124, folder()),
    "doing": (516, 150, doing()),
    "steps": (362, 196, steps()),
    "again": (362, 186, again()),
    **{f"icon-{n}": (28, 28, HEAD + f'<style>.tile{{box-shadow:none}}</style>{tile(i, 28)}') for n, i in ICONS.items()},
}
SPOTS = {"how": ("banner", 214, 124), "steps": ("banner", 214, 112), "again": ("banner", 214, 112),
         "small": ("back", 538, 0), "folder": ("back", 40, 216), "doing": ("back", 40, 172), **{f"icon-{n}": ("back", 40, 200) for n in ICONS}}

OUT.mkdir(exist_ok=True)
with sync_playwright() as p:
    edge = p.chromium.launch(channel="msedge")
    for end, scale in SCALES:
        page = edge.new_context(device_scale_factor=scale).new_page()
        for name, (w, h, html) in PICTURES.items():
            page.set_viewport_size({"width": w, "height": h})
            page.set_content(html)
            page.evaluate("document.fonts.ready")
            page.screenshot(path=OUT / f"{name}{end}.png", omit_background=name != "back" and name != "banner")
    edge.close()

for (end, scale), side in zip(SCALES, SIDE):
    for name, (under, x, y) in SPOTS.items():
        file = OUT / f"{name}{end}.png"
        top = Image.open(file).convert("RGBA")
        x0, y0 = round(x * scale), round(y * scale)
        page = Image.open(OUT / f"{under}{end}.png").convert("RGBA").crop((x0, y0, x0 + top.width, y0 + top.height))
        page.alpha_composite(top)
        page.convert("RGB").save(file, optimize=True)
    # Setup's own picture on the left is the top of the banner; the background shows the rest of it.
    Image.open(OUT / f"banner{end}.png").convert("RGB").crop((0, 0, *side)).save(OUT / f"side{end}.png", optimize=True)
print(sum(f.stat().st_size for f in OUT.glob("*.png")) // 1024, "KB")
