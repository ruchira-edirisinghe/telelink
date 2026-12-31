"""Makes the pictures for the store listing: the icon, the wide banner and the phone screenshots.

py tools/store_pictures.py <folder with screenshots 1.png, 2.png, ...>
"""
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
ART = ROOT / "assets/art"
TO = ROOT / "fastlane/metadata/android/en-US/images"


def banner():
    # The colours of the TeleLink theme, from the top left to the bottom right corner.
    a, b, c = (143, 211, 201), (208, 226, 224), (246, 220, 178)
    small = Image.new("RGB", (64, 32))
    for x in range(64):
        for y in range(32):
            t = (x / 63 + y / 31) / 2
            p, q, u = (a, b, t * 2) if t < 0.5 else (b, c, t * 2 - 1)
            small.putpixel((x, y), tuple(round(m + (n - m) * u) for m, n in zip(p, q)))
    out = small.resize((1024, 500), Image.BICUBIC)
    art = Image.open(ART / "art_welcome.webp").convert("RGBA").resize((470, 470), Image.LANCZOS)
    out.paste(art, (530, 15), art)
    draw = ImageDraw.Draw(out)

    def font(size, weight):
        f = ImageFont.truetype(ROOT / "assets/fonts/Onest.ttf", size)
        f.set_variation_by_axes([weight])
        return f

    draw.text((64, 160), "TeleLink", (12, 42, 42), font(92, 800))
    draw.text((68, 278), "Your Telegram chats, in a home\nthat feels like yours.", (40, 74, 74), font(28, 500), spacing=10)
    return out


phone = TO / "phoneScreenshots"
phone.mkdir(parents=True, exist_ok=True)
Image.open(ROOT / "assets/brand/icon.png").convert("RGBA").resize((512, 512), Image.LANCZOS).save(TO / "icon.png", optimize=True)
banner().save(TO / "featureGraphic.png", optimize=True)
for shot in sorted(Path(sys.argv[1]).glob("[0-9].png")):
    # The store wants no see-through parts, and sides no more than two to one.
    picture = Image.open(shot).convert("RGB")
    wide = max(picture.width, -(-picture.height // 2))
    left = (wide - picture.width) // 2
    page = Image.new("RGB", (wide, picture.height))
    # The first and last columns go on to the sides, so the background has no edge.
    for at, x in ((0, 0), (left, picture.width - 1)):
        page.paste(picture.crop((x, 0, x + 1, picture.height)).resize((wide - left, picture.height)), (at, 0))
    page.paste(picture, (left, 0))
    page.resize((960, round(page.height * 960 / wide)), Image.LANCZOS).save(phone / shot.name, optimize=True)
