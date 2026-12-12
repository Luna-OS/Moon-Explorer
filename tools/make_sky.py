"""Writes the Moon night sky the night theme draws behind the window (crates/rf-app/src/sky.rs):

    crates/rf-app/assets/moon-sky-stars.png   the stars, transparent: 1600 x 1000 at twice the pixels (drawn to cover the window)
    crates/rf-app/assets/moon-sky-moon.png    the crescent with its glow, transparent, 880 x 880 (shown 440 x 440)

They are the Electron app's CSS sky (the `.me-sky` and `.me-moon` rules of the Moon apps' tokens.css) as pictures: two tiles of
stars, 320 and 540 px, and a 260 px crescent at the top right, turned -12 degrees, with a lavender glow, at 40 % opacity.

    python tools/make_sky.py      (needs Pillow)
"""
import math
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

ASSETS = Path(__file__).resolve().parent.parent / "crates" / "rf-app" / "assets"
SS = 2  # supersampling, for round stars

# (x, y, radius, rgba) per tile, as in tokens.css
SMALL_TILE = 320, [
    (23, 41, 1.5, (255, 255, 255, 0.8)),
    (142, 88, 1.5, (255, 255, 255, 0.6)),
    (251, 17, 1.5, (214, 207, 253, 0.9)),
    (67, 196, 1.5, (255, 255, 255, 0.55)),
    (199, 243, 1.5, (255, 255, 255, 0.7)),
    (297, 158, 1.5, (154, 215, 245, 0.7)),
    (111, 281, 1.5, (255, 255, 255, 0.5)),
    (309, 300, 1.5, (214, 207, 253, 0.6)),
]
BIG_TILE = 540, [
    (60, 90, 2.0, (255, 255, 255, 0.95)),
    (380, 210, 2.5, (214, 207, 253, 0.95)),
    (250, 460, 2.0, (255, 255, 255, 0.9)),
    (470, 40, 2.5, (255, 255, 255, 0.95)),
]
BIG_TILE_OPACITY = 0.8


def star(draw, cx, cy, r, rgba, opacity=1.0):
    """A soft dot: full colour in the middle, fading to nothing at r (a CSS radial-gradient to transparent)."""
    red, green, blue, a = rgba
    steps = 6
    for i in range(steps, 0, -1):
        rr = r * SS * i / steps
        alpha = int(255 * a * opacity * (1 - (i - 1) / steps))
        draw.ellipse([cx * SS - rr, cy * SS - rr, cx * SS + rr, cy * SS + rr], fill=(red, green, blue, alpha))


def stars(width, height, density=2):
    """The star tiles over width x height (CSS pixels), drawn at `density` pixels per CSS pixel."""
    im = Image.new("RGBA", (width * density * SS, height * density * SS), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    for (tile, points), opacity in ((SMALL_TILE, 1.0), (BIG_TILE, BIG_TILE_OPACITY)):
        for ty in range(0, height + tile, tile):
            for tx in range(0, width + tile, tile):
                for x, y, r, rgba in points:
                    star(d, (tx + x) * density, (ty + y) * density, r * density, rgba, opacity)
    return im.resize((width * density, height * density), Image.LANCZOS)


def moon():
    size, pad = 260, 90  # the crescent's circle, and room for the glow around it
    s = 2  # drawn at twice its size
    full = (size + 2 * pad) * s
    box = [pad * s, pad * s, (pad + size) * s, (pad + size) * s]
    disc = Image.new("L", (full, full), 0)
    ImageDraw.Draw(disc).ellipse(box, fill=255)
    # inset shadow -46px 22px: the part of the disc that the disc moved 46 left and 22 down leaves uncovered
    moved = ImageChops.offset(disc, -46 * s, 22 * s)
    crescent = ImageChops.subtract(disc, moved)
    out = Image.new("RGBA", (full, full), (0, 0, 0, 0))
    # glow: 0 0 90px -20px lavender at 45 %, around the disc
    glow_mask = Image.new("L", (full, full), 0)
    gm = 20 * s
    ImageDraw.Draw(glow_mask).ellipse([box[0] + gm, box[1] + gm, box[2] - gm, box[3] - gm], fill=int(255 * 0.45))
    glow_mask = glow_mask.filter(ImageFilter.GaussianBlur(45 * s))
    out.paste((185, 174, 251, 255), (0, 0), glow_mask)
    # the crescent: moon-100 at 92 %
    face = Image.new("RGBA", (full, full), (244, 241, 255, 0))
    face.putalpha(crescent.point(lambda v: int(v * 0.92)))
    out = Image.alpha_composite(out, face)
    out = out.rotate(12, resample=Image.BICUBIC)  # CSS rotate(-12deg) is counter-clockwise; PIL's angle is counter-clockwise too
    # opacity: 0.4 for the whole element
    alpha = out.getchannel("A").point(lambda v: int(v * 0.4))
    out.putalpha(alpha)
    return out


def main():
    stars(1600, 1000).save(ASSETS / "moon-sky-stars.png", optimize=True)
    moon().save(ASSETS / "moon-sky-moon.png", optimize=True)
    print("wrote", ASSETS / "moon-sky-stars.png", "and", ASSETS / "moon-sky-moon.png")


if __name__ == "__main__":
    main()
