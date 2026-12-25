"""Turns the full-size artwork into what the apps ship: illustrations and app icons.

    py tools/art.py <folder with art_*.png, icon.png and icon_mark.png>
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
# Icons on a Mac keep some room around them.
mac = Image.new("RGBA", (1024, 1024))
mac.paste(app.resize((824, 824), Image.LANCZOS), (100, 100))
mac.save(root / "assets/brand/icon.icns")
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
        '    <foreground android:drawable="@android:color/transparent" />\n    <monochrome android:drawable="@drawable/app_icon_mark" />\n</adaptive-icon>\n', encoding="utf-8")

# Themed icons on Android 13 and later: only the shape counts.
mark = Image.open(src / "icon_mark.png").convert("RGBA").resize((452, 452), Image.LANCZOS)
flat = Image.new("RGBA", (648, 648), (255, 255, 255, 0))
flat.paste(Image.new("RGBA", mark.size, "white"), (98, 98), mark.getchannel("A"))
flat.save(res / "drawable-nodpi/app_icon_mark.webp", quality=90)

# Every picture in pieces, so each floating thing can move by itself.
import numpy
from scipy import ndimage

for old in (*(res / "drawable-nodpi").glob("part_*"), *(root / "assets/art").glob("part_*"), *(res / "drawable-nodpi").glob("launch_*"), *(root / "assets/art").glob("launch_*")):
    old.unlink()
rows = []
for f in sorted((root / "assets/art").glob("art_*.webp")):
    name = f.stem.removeprefix("art_")
    pixels = numpy.array(Image.open(f).convert("RGBA"))
    pieces, count = ndimage.label(pixels[..., 3] > 60)
    sizes = ndimage.sum(pieces > 0, pieces, range(1, count + 1))
    # Specks belong to the biggest piece.
    kept = [i + 1 for i, s in enumerate(sizes) if s > 260]
    biggest = int(numpy.argmax(sizes)) + 1
    for n, i in enumerate(sorted(kept, key=lambda i: -sizes[i - 1])):
        keep = numpy.isin(pieces, [i] + ([j + 1 for j, s in enumerate(sizes) if s <= 260] if i == biggest else []))
        keep = ndimage.binary_dilation(keep, iterations=3)
        piece = pixels.copy()
        piece[..., 3] = piece[..., 3] * keep
        part = Image.fromarray(piece)
        box = part.getbbox()
        part = part.crop(box)
        for folder in (res / "drawable-nodpi", root / "assets/art"):
            part.save(folder / f"part_{name}_{n}.webp", quality=88)
        rows.append(f'    ("{name}", [{", ".join(map(str, box))}]),')
(root / "core/src/art.rs").write_text(f"""//! Where the pieces of every picture belong. Written by tools/art.py.

/// Left, top, right and bottom of `part_<picture>_<n>`, in a picture of 840 by 840. The biggest piece comes first.
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct ArtPart {{
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}}

#[uniffi::export]
pub fn art_parts(name: String) -> Vec<ArtPart> {{
    PARTS.iter().filter(|(n, _)| *n == name).map(|(_, b)| ArtPart {{ left: b[0] as f32, top: b[1] as f32, right: b[2] as f32, bottom: b[3] as f32 }}).collect()
}}

const PARTS: [(&str, [u16; 4]); {len(rows)}] = [
{chr(10).join(rows)}
];
""", encoding="utf-8", newline="\n")
print(len(rows), "pieces")
