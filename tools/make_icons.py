#!/usr/bin/env python3
"""Generate the LUDOrust launcher icons (legacy + adaptive foreground).

Run from the project root:  python3 tools/make_icons.py
Requires Pillow. The output goes to android/res/mipmap-*dpi/.
"""

from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parent.parent
RES = ROOT / "android" / "res"

DENSITIES = {"mdpi": 1.0, "hdpi": 1.5, "xhdpi": 2.0, "xxhdpi": 3.0, "xxxhdpi": 4.0}
SS = 4  # supersampling factor

# Palette shared with src/theme.rs.
RED = ("#FF9082", "#F0524C", "#AE2336")
GREEN = ("#86EFC7", "#2AC08C", "#11875C")
YELLOW = ("#FFE38F", "#F6BB36", "#C48713")
BLUE = ("#8DB9FF", "#3F81FF", "#1D4BC0")


def hex_rgb(value: str):
    value = value.lstrip("#")
    return tuple(int(value[i : i + 2], 16) for i in (0, 2, 4))


def mix(a, b, t):
    return tuple(round(a[i] + (b[i] - a[i]) * t) for i in range(3))


def tri_gradient(w: int, h: int, c0, c1, c2) -> Image.Image:
    img = Image.new("RGB", (1, h))
    px = img.load()
    for y in range(h):
        t = y / max(1, h - 1)
        if t < 0.5:
            px[0, y] = mix(c0, c1, t * 2.0)
        else:
            px[0, y] = mix(c1, c2, (t - 0.5) * 2.0)
    return img.resize((w, h), Image.NEAREST)


def rounded_mask(size, box, radius) -> Image.Image:
    mask = Image.new("L", size, 0)
    ImageDraw.Draw(mask).rounded_rectangle(box, radius=radius, fill=255)
    return mask


def paste_rounded_gradient(img, box, radius, colors):
    x0, y0, x1, y1 = box
    w, h = x1 - x0, y1 - y0
    layer = Image.new("RGB", img.size, (0, 0, 0))
    layer.paste(tri_gradient(w, h, *[hex_rgb(c) for c in colors]), (x0, y0))
    img.paste(layer, (0, 0), rounded_mask(img.size, box, radius))


def paste_gloss(img, box, radius, alpha):
    overlay = Image.new("RGBA", img.size, (0, 0, 0, 0))
    ImageDraw.Draw(overlay).rounded_rectangle(box, radius=radius, fill=(255, 255, 255, alpha))
    img.alpha_composite(overlay)


def draw_motif(img: Image.Image, cx: float, cy: float, span: float):
    """Four glossy colour tiles (red, green, yellow, blue) around a white die."""
    gap = span * 0.05
    tile = (span - gap) * 0.5
    radius = tile * 0.27
    left = cx - span * 0.5
    top = cy - span * 0.5
    positions = [
        (left, top, RED),  # red: top-left
        (left + tile + gap, top, GREEN),  # green: top-right
        (left + tile + gap, top + tile + gap, YELLOW),  # yellow: bottom-right
        (left, top + tile + gap, BLUE),  # blue: bottom-left
    ]
    for x, y, colors in positions:
        # Soft drop shadow under each tile.
        sh = Image.new("RGBA", img.size, (0, 0, 0, 0))
        ImageDraw.Draw(sh).rounded_rectangle(
            (x + tile * 0.02, y + tile * 0.09, x + tile * 1.02, y + tile * 1.09),
            radius=radius,
            fill=(4, 8, 24, 110),
        )
        sh = sh.filter(ImageFilter.GaussianBlur(tile * 0.07))
        img.alpha_composite(sh)
        paste_rounded_gradient(img, (round(x), round(y), round(x + tile), round(y + tile)), radius, colors)
        paste_gloss(
            img,
            (round(x + tile * 0.08), round(y + tile * 0.06), round(x + tile * 0.92), round(y + tile * 0.44)),
            tile * 0.19,
            52,
        )

        # White ring (a "token") in the middle of each yard.
        ring_r = tile * 0.2
        tx, ty = x + tile * 0.5, y + tile * 0.5
        layer = Image.new("RGBA", img.size, (0, 0, 0, 0))
        d = ImageDraw.Draw(layer)
        d.ellipse((tx - ring_r, ty - ring_r, tx + ring_r, ty + ring_r), fill=(255, 255, 255, 60))
        rim = tile * 0.13
        d.ellipse((tx - rim, ty - rim, tx + rim, ty + rim), fill=(255, 255, 255, 215))
        d.ellipse(
            (tx - rim * 0.55, ty - rim * 0.55, tx + rim * 0.55, ty + rim * 0.55),
            fill=hex_rgb(colors[1]) + (255,),
        )
        img.alpha_composite(layer)

    # Centre die with five pips.
    die = span * 0.31
    dx0, dy0 = cx - die * 0.5, cy - die * 0.5
    dr = die * 0.27
    sh = Image.new("RGBA", img.size, (0, 0, 0, 0))
    ImageDraw.Draw(sh).rounded_rectangle(
        (dx0, dy0 + die * 0.1, dx0 + die, dy0 + die * 1.1), radius=dr, fill=(4, 8, 24, 140)
    )
    sh = sh.filter(ImageFilter.GaussianBlur(die * 0.11))
    img.alpha_composite(sh)

    base = Image.new("RGB", img.size, (0, 0, 0))
    base.paste(tri_gradient(int(die), int(die), *[hex_rgb(c) for c in ("#FFFFFF", "#F4F6FF", "#D5DCF5")]), (round(dx0), round(dy0)))
    img.paste(base, (0, 0), rounded_mask(img.size, (round(dx0), round(dy0), round(dx0 + die), round(dy0 + die)), dr))

    layer = Image.new("RGBA", img.size, (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    pip_r = die * 0.078
    off = die * 0.27
    for px, py in [(-off, -off), (off, -off), (0, 0), (-off, off), (off, off)]:
        d.ellipse(
            (cx + px - pip_r, cy + py - pip_r, cx + px + pip_r, cy + py + pip_r),
            fill=hex_rgb("#18285C") + (255,),
        )
    img.alpha_composite(layer)


def legacy_icon(size: int, round_shape: bool) -> Image.Image:
    s = size * SS
    base = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    # Navy backdrop with a soft blue glow behind the motif.
    bg = Image.new("RGB", (s, s), (0, 0, 0))
    bg.paste(tri_gradient(s, s, *[hex_rgb(c) for c in ("#33489E", "#1B2A66", "#0C132E")]), (0, 0))
    base.paste(bg, (0, 0))

    glow = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    ImageDraw.Draw(glow).ellipse(
        (s * 0.08, s * 0.02, s * 0.92, s * 0.86), fill=(90, 130, 255, 110)
    )
    glow = glow.filter(ImageFilter.GaussianBlur(s * 0.1))
    base.alpha_composite(glow)

    draw_motif(base, s * 0.5, s * 0.5, s * 0.72)

    if round_shape:
        mask = Image.new("L", (s, s), 0)
        ImageDraw.Draw(mask).ellipse((0, 0, s - 1, s - 1), fill=255)
    else:
        mask = rounded_mask((s, s), (0, 0, s - 1, s - 1), s * 0.225)
    base.putalpha(mask)
    return base.resize((size, size), Image.LANCZOS)


def adaptive_foreground(size: int) -> Image.Image:
    s = size * SS
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    # The launcher shows the central 72/108 of the layer and masks the rest;
    # keep the motif inside the 66/108 safe circle.
    draw_motif(img, s * 0.5, s * 0.5, s * 0.50)
    return img.resize((size, size), Image.LANCZOS)


def main():
    for name, scale in DENSITIES.items():
        folder = RES / f"mipmap-{name}"
        folder.mkdir(parents=True, exist_ok=True)
        legacy_icon(round(48 * scale), False).save(folder / "ic_launcher.png", optimize=True)
        legacy_icon(round(48 * scale), True).save(folder / "ic_launcher_round.png", optimize=True)
        adaptive_foreground(round(108 * scale)).save(
            folder / "ic_launcher_foreground.png", optimize=True
        )
        print(f"{name}: {round(48 * scale)}px legacy, {round(108 * scale)}px adaptive foreground")

    # Large preview for the README.
    docs = ROOT / "docs"
    docs.mkdir(exist_ok=True)
    legacy_icon(512, False).save(docs / "icon.png", optimize=True)


if __name__ == "__main__":
    main()
