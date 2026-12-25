"""Turns the full-size artwork into what the apps ship: illustrations and app icons.

    py tools/art.py <folder with art_*.png and icon.png>
"""
import sys
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageOps

root = Path(__file__).resolve().parent.parent
src = Path(sys.argv[1])
res = root / "android/app/src/main/res"
(res / "drawable-nodpi").mkdir(exist_ok=True)

for f in sorted(src.glob("art_*.png")):
    im = Image.open(f).convert("RGBA")
    # The renders carry a pale haze that looks like smoke on dark backgrounds, so only firm parts stay.
    alpha = im.getchannel("A").point(lambda a: max(0, min(255, (a - 200) * 255 // 48)))
    im.putalpha(alpha)
    im = im.crop(alpha.getbbox())
    side = max(im.size)
    square = Image.new("RGBA", (side, side))
    square.paste(im, ((side - im.width) // 2, (side - im.height) // 2))
    square = square.resize((840, 840), Image.LANCZOS)
    square.save(res / "drawable-nodpi" / f"{f.stem}.webp", quality=86)
    square.save(root / "assets/art" / f"{f.stem}.webp", quality=86)

icon = Image.open(src / "icon.png").convert("RGBA")
# Cut a little inside the drawn edge, which is ragged.
left, top, right, bottom = icon.getchannel("A").point(lambda a: 255 * (a > 200)).getbbox()
tile = icon.crop((left + 9, top + 9, right - 9, bottom - 9)).resize((1024, 1024), Image.LANCZOS)
under = Image.new("RGBA", tile.size, (6, 16, 36, 255))
tile = Image.alpha_composite(under, tile).convert("RGB")
mask = Image.new("L", (4096, 4096))
ImageDraw.Draw(mask).rounded_rectangle((0, 0, 4095, 4095), 1000, fill=255)
mask = mask.resize((1024, 1024), Image.LANCZOS)
app = tile.convert("RGBA")
app.putalpha(mask)
app.save(root / "assets/brand/icon.png")
app.save(root / "assets/brand/icon.ico", sizes=[(s, s) for s in (16, 24, 32, 48, 64, 128, 256)])
app.resize((512, 512), Image.LANCZOS).save(res / "drawable-nodpi/brand.webp", quality=92)

# Launchers crop to the middle two thirds, so the tile fills that part and melts into plain navy.
navy = tile.getpixel((24, 512))
layer = Image.new("RGB", (648, 648), navy)
soft = mask.resize((452, 452)).filter(ImageFilter.GaussianBlur(9))
edge = Image.new("L", (452, 452))
ImageDraw.Draw(edge).rounded_rectangle((16, 16, 435, 435), 96, fill=255)
soft = ImageChops.multiply(soft, edge.filter(ImageFilter.GaussianBlur(10)))
layer.paste(tile.resize((452, 452), Image.LANCZOS), (98, 98), soft)
layer.save(res / "drawable-nodpi/app_icon_layer.webp", quality=94)
print("navy #%02x%02x%02x" % navy)

# The other launcher icons are the same picture in other colours.
def tinted(dark, light):
    """Maps the picture's shadows to one colour and its lights to another."""
    grey = layer.convert("L")
    return ImageOps.colorize(grey, dark, light, mid=tuple((a + b) // 2 for a, b in zip(dark, light)))


for name, picture in (
    ("light", tinted((28, 120, 214), (255, 255, 255))),
    ("sunset", tinted((120, 24, 60), (255, 232, 196))),
    ("mono", tinted((16, 17, 19), (255, 255, 255))),
):
    picture.save(res / f"drawable-nodpi/app_icon_{name}_layer.webp", quality=92)
(res / "mipmap-anydpi").mkdir(exist_ok=True)
for name in ("", "_light", "_sunset", "_mono"):
    (res / f"mipmap-anydpi/app_icon{name}.xml").write_text(
        '<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">\n'
        f'    <background android:drawable="@drawable/app_icon{name}_layer" />\n'
        '    <foreground android:drawable="@android:color/transparent" />\n</adaptive-icon>\n', encoding="utf-8")

# The welcome picture in pieces, for the launch animation.
import numpy
from scipy import ndimage

whole = Image.open(res / "drawable-nodpi/art_welcome.webp").convert("RGBA")
pieces, _ = ndimage.label(numpy.array(whole)[..., 3] > 40)
for i, (down, across) in enumerate(ndimage.find_objects(pieces)):
    box = (max(across.start - 3, 0), max(down.start - 3, 0), min(across.stop + 3, 840), min(down.stop + 3, 840))
    keep = ndimage.binary_dilation(pieces == i + 1, iterations=3)
    piece = numpy.array(whole)
    piece[..., 3] = piece[..., 3] * keep
    part = Image.fromarray(piece).crop(box)
    part.save(res / f"drawable-nodpi/launch_{i}.webp", quality=88)
    part.save(root / f"assets/art/launch_{i}.webp", quality=88)
    print(f"launch_{i}", box)
