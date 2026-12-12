"""Makes the Moon Explorer splash the installer and the updater show:

    crates/rf-app/assets/splash.webp   1040 x 600, 90 frames at 30 a second (the app's own update window, update_splash.rs)
    crates/rf-app/assets/splash.gif    520 x 300, 15 frames a second (Velopack's installer splash)

The night sky of the Moon apps (the gradient of the app icon, twinkling stars, the crescent with its glow) with the wordmark
(assets/moon-explorer-wordmark.svg, made by tools/make_wordmark.py) in the middle. The loop is seamless: every star twinkles a
whole number of times in it.

    python tools/make_splash.py      (needs Pillow and resvg-py)
"""
import io
import math
import random
from pathlib import Path

import resvg_py
from PIL import Image, ImageDraw, ImageFilter

ASSETS = Path(__file__).resolve().parent.parent / "crates" / "rf-app" / "assets"
W, H = 1040, 600
FRAMES = 90  # 3 s at 30 a second
TOP, BOTTOM = (0x2A, 0x20, 0x60), (0x0B, 0x09, 0x20)
STAR_COLOURS = [(255, 255, 255), (214, 207, 253), (154, 215, 245)]


def background():
    bg = Image.new("RGB", (W, H))
    d = ImageDraw.Draw(bg)
    for y in range(H):
        t = y / (H - 1)
        d.line([(0, y), (W, y)], fill=tuple(int(TOP[i] + (BOTTOM[i] - TOP[i]) * t) for i in range(3)))
    bg = bg.convert("RGBA")
    # the crescent at the top right: a disc with an offset disc taken out, a soft glow under it
    moon = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    md = ImageDraw.Draw(moon)
    cx, cy, r = W - 120, 70, 150
    md.ellipse([cx - r, cy - r, cx + r, cy + r], fill=(244, 241, 255, 110))
    md.ellipse([cx - r + 70, cy - r - 40, cx + r + 70, cy + r - 40], fill=(0, 0, 0, 0))
    bg = Image.alpha_composite(bg, moon.filter(ImageFilter.GaussianBlur(30)))
    return Image.alpha_composite(bg, moon)


def main():
    base = background()
    svg = (ASSETS / "moon-explorer-wordmark.svg").read_text(encoding="utf-8")
    mark = Image.open(io.BytesIO(bytes(resvg_py.svg_to_bytes(svg_string=svg, width=760)))).convert("RGBA")
    pos = ((W - mark.width) // 2, (H - mark.height) // 2 + 10)
    rnd = random.Random(7)
    # (x, y, radius, phase, colour, twinkles per loop)
    stars = [
        (rnd.randrange(W), rnd.randrange(H), rnd.choice([1.4, 1.8, 2.4]), rnd.random() * math.tau, rnd.choice(STAR_COLOURS), rnd.choice([2, 3, 4, 5]))
        for _ in range(90)
    ]
    frames = []
    for f in range(FRAMES):
        im = base.copy()
        d = ImageDraw.Draw(im)
        for x, y, s, ph, col, k in stars:
            a = int(40 + 215 * (0.5 + 0.5 * math.sin(ph + k * f / FRAMES * math.tau)))
            d.ellipse([x - s, y - s, x + s, y + s], fill=col + (a,))
        im.alpha_composite(mark, pos)
        frames.append(im.convert("RGB"))
    frames[0].save(
        ASSETS / "splash.webp", save_all=True, append_images=frames[1:], duration=33, loop=0, lossless=True, quality=100, method=4, minimize_size=False
    )
    small = [fr.resize((W // 2, H // 2), Image.LANCZOS) for fr in frames[::2]]
    small[0].save(ASSETS / "splash.gif", save_all=True, append_images=small[1:], duration=66, loop=0, optimize=True)
    print("wrote", ASSETS / "splash.webp", "and", ASSETS / "splash.gif")


if __name__ == "__main__":
    main()
