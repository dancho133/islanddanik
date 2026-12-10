"""Deterministic generator for Light Island Microsoft Store / MSIX PNG assets.

Uses Pillow (PIL) with 4x supersampled antialiased geometry matching assets/logo/light-island-app.svg.
"""

from pathlib import Path
from PIL import Image, ImageDraw

OUT_DIR = Path(__file__).resolve().parent.parent / "packaging" / "msix" / "Assets"

BG = (11, 13, 18, 255)
PILL = (244, 245, 247, 255)
SKY = (125, 211, 252, 255)


def render_icon(size: int, unplated: bool = False) -> Image.Image:
    ss = 4
    w = size * ss
    img = Image.new("RGBA", (w, w), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)

    if not unplated:
        pad = int(w * 0.047)
        draw.rounded_rectangle([pad, pad, w - pad, w - pad], radius=int(w * 0.22), fill=BG)
    else:
        pad = int(w * 0.08)
        draw.rounded_rectangle([pad, pad, w - pad, w - pad], radius=int(w * 0.22), fill=BG)

    # Outer bright capsule ring
    ox0, oy0 = int(w * 0.172), int(w * 0.281)
    ox1, oy1 = int(w * 0.828), int(w * 0.594)
    draw.rounded_rectangle([ox0, oy0, ox1, oy1], radius=(oy1 - oy0) // 2, fill=PILL)

    # Inner dark chamber
    inset = int(w * 0.078)
    ix0, iy0, ix1, iy1 = ox0 + inset, oy0 + inset, ox1 - inset, oy1 - inset
    draw.rounded_rectangle([ix0, iy0, ix1, iy1], radius=(iy1 - iy0) // 2, fill=BG)

    # Active optical orb + morph bar inside capsule
    cy = (oy0 + oy1) // 2
    orb_r = int(w * 0.047)
    orb_cx = int(w * 0.344)
    draw.ellipse([orb_cx - orb_r, cy - orb_r, orb_cx + orb_r, cy + orb_r], fill=SKY)

    bx0, bx1 = int(w * 0.438), int(w * 0.695)
    bh = int(w * 0.039)
    draw.rounded_rectangle([bx0, cy - bh, bx1, cy + bh], radius=bh, fill=PILL)

    # Floating Windows horizon bar
    hx0, hx1 = int(w * 0.320), int(w * 0.680)
    hy0, hy1 = int(w * 0.672), int(w * 0.750)
    draw.rounded_rectangle([hx0, hy0, hx1, hy1], radius=(hy1 - hy0) // 2, fill=SKY)

    return img.resize((size, size), Image.Resampling.LANCZOS)


def render_wide_tile(width: int = 310, height: int = 150) -> Image.Image:
    ss = 4
    w, h = width * ss, height * ss
    img = Image.new("RGBA", (w, h), BG)
    icon = render_icon(int(height * 0.72), unplated=False)
    img_small = img.resize((width, height), Image.Resampling.LANCZOS)
    ox = (width - icon.width) // 2
    oy = (height - icon.height) // 2
    img_small.paste(icon, (ox, oy), icon)
    return img_small


def main() -> None:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    specs = {
        "StoreLogo.png": render_icon(50),
        "Square44x44Logo.png": render_icon(44),
        "Square44x44Logo.targetsize-24_altform-unplated.png": render_icon(24, unplated=True),
        "Square44x44Logo.targetsize-48_altform-unplated.png": render_icon(48, unplated=True),
        "Square44x44Logo.targetsize-256_altform-unplated.png": render_icon(256, unplated=True),
        "Square150x150Logo.png": render_icon(150),
        "Wide310x150Logo.png": render_wide_tile(310, 150),
    }
    for name, im in specs.items():
        dst = OUT_DIR / name
        im.save(dst, format="PNG")
        print(f"wrote {dst} ({im.size[0]}x{im.size[1]})")


if __name__ == "__main__":
    main()
