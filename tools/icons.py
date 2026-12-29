"""Downloads the Phosphor icons both apps use (MIT) and makes the Android versions. Run: py tools/icons.py"""
import re
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = "https://cdn.jsdelivr.net/npm/@phosphor-icons/core@2.1.1/assets"
REGULAR = """arrow-bend-up-left arrow-down-left arrow-up-right bell caret-left caret-right chat-circle closed-captioning
code copy drop-half gear-six hard-drives key link lock magnifying-glass moon paperclip phone phone-x plus push-pin screencast
sign-out smiley sparkle address-book archive arrow-up arrow-square-out backspace arrow-bend-up-right arrow-counter-clockwise article at bell-slash
calendar-blank camera chart-bar-horizontal check-circle clock-clockwise device-mobile devices dots-three dots-three-vertical eye fingerprint gif
download-simple export eye-slash envelope-simple-open file flag folder gift globe heart hourglass image info lightning lock-open map-pin microphone
music-note music-notes note-pencil palette pause paper-plane-tilt play prohibit push-pin-slash qr-code question robot shield-check sliders-horizontal squares-four
sort-ascending star selection-all tag text-b text-italic text-strikethrough text-underline sticker text-aa timer user user-circle users-three translate trash user-focus users video-camera wallet wifi-high wifi-slash x
crop arrow-clockwise flip-horizontal paint-brush text-t magnifying-glass-plus magnifying-glass-minus""".split()
BOLD = "caret-down check checks clock pencil-simple warning-circle".split()
FILL = """address-book archive bell bell-slash bookmark-simple star check-circle device-mobile download-simple file folder globe hard-drives key lightning lock map-pin
music-note palette pause push-pin question shield-check sign-out sticker user-circle balloon camera-rotate chat-circle closed-captioning confetti fire gear-six heart image microphone microphone-slash
paper-plane-tilt phone phone-disconnect play screencast sparkle speaker-high seal-check tag thumbs-up user-focus users video-camera
video-camera-slash""".split()


def get(item):
    name, weight = item
    file = name if weight == "regular" else f"{name}-{weight}"
    svg = urllib.request.urlopen(f"{SRC}/{weight}/{file}.svg", timeout=30).read().decode()
    (ROOT / "assets/icons" / f"{file}.svg").write_text(svg, encoding="utf-8", newline="\n")
    paths = re.findall(r'<path d="([^"]+)"', svg)
    assert paths, file
    body = "".join(f'\n    <path android:fillColor="#FF000000" android:pathData="{d}"/>' for d in paths)
    xml = ('<vector xmlns:android="http://schemas.android.com/apk/res/android" android:width="24dp" '
           f'android:height="24dp" android:viewportWidth="256" android:viewportHeight="256">{body}\n</vector>\n')
    (ROOT / "android/app/src/main/res/drawable" / f"ic_{file.replace('-', '_')}.xml").write_text(xml, encoding="utf-8", newline="\n")


items = [(n, w) for w, names in (("regular", REGULAR), ("bold", BOLD), ("fill", FILL)) for n in names]
with ThreadPoolExecutor(10) as pool:
    list(pool.map(get, items))
print(len(items), "icons")
