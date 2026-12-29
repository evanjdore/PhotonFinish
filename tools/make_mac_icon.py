"""Draw the Mac app icon (src-tauri/icons/icon.icns) from branding/PhotonFinish.icon.

Icon Composer's .icon format can only be compiled by Xcode's actool. Without Xcode this
draws a plain version instead: the fill colour, the artwork with a soft shadow, and the
rounded-square Mac icon shape. The glass effects are not reproduced.

    python3 tools/make_mac_icon.py        (needs Pillow and numpy; macOS for iconutil)
"""
import json, pathlib, subprocess, tempfile

import numpy as np
from PIL import Image, ImageFilter

ROOT = pathlib.Path(__file__).resolve().parent.parent
SOURCE = ROOT / "branding" / "PhotonFinish.icon"
SIZE, SHAPE = 1024, 824  # canvas, and the icon shape inside it, as macOS expects


def colour(text):
    """'display-p3:r,g,b,a' or 'srgb:r,g,b,a' as an sRGB tuple."""
    space, values = text.split(":")
    rgb = np.array([float(v) for v in values.split(",")[:3]])
    if space == "display-p3":
        lin = np.where(rgb <= 0.04045, rgb / 12.92, ((rgb + 0.055) / 1.055) ** 2.4)
        lin = np.clip(np.array([[1.2249, -0.2247, 0], [-0.0420, 1.0419, 0], [-0.0197, -0.0786, 1.0979]]) @ lin, 0, 1)
        rgb = np.where(lin <= 0.0031308, lin * 12.92, 1.055 * lin ** (1 / 2.4) - 0.055)
    return tuple(int(round(v * 255)) for v in rgb)


spec = json.loads((SOURCE / "icon.json").read_text())
fill = spec["fill"]
if "solid" in fill:
    back = Image.new("RGBA", (SIZE, SIZE), colour(fill["solid"]) + (255,))
else:  # a gradient, drawn lighter end at the top
    bottom, top = (np.array(colour(c)) for c in fill["linear-gradient"])
    t = np.linspace(0, 1, SIZE)[:, None, None]
    back = Image.fromarray(np.broadcast_to(top * (1 - t) + bottom * t, (SIZE, SIZE, 3)).astype("uint8")).convert("RGBA")

big = SIZE * 4
yy, xx = np.mgrid[0:big, 0:big]
inside = (np.abs((xx - big / 2) / (SHAPE * 2)) ** 5.0 + np.abs((yy - big / 2) / (SHAPE * 2)) ** 5.0) <= 1
shape = Image.fromarray((inside * 255).astype("uint8")).resize((SIZE, SIZE), Image.LANCZOS)

for group in spec["groups"]:
    for layer in group["layers"]:
        art = Image.open(SOURCE / "Assets" / layer["image-name"]).convert("RGBA")
        side = round(art.width * SHAPE / SIZE)
        art = art.resize((side, side), Image.LANCZOS)
        at = ((SIZE - side) // 2, (SIZE - side) // 2)
        shadow = Image.new("RGBA", art.size, (60, 25, 0, 255))
        shadow.putalpha(art.split()[3].point(lambda v: int(v * 0.35)))
        under = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
        under.paste(shadow, (at[0], at[1] + 10), shadow)
        back = Image.alpha_composite(back, under.filter(ImageFilter.GaussianBlur(14)))
        back.alpha_composite(art, at)

icon = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
icon.paste(back, (0, 0), shape)
with tempfile.TemporaryDirectory() as folder:
    iconset = pathlib.Path(folder) / "PhotonFinish.iconset"
    iconset.mkdir()
    for points in (16, 32, 128, 256, 512):
        icon.resize((points, points), Image.LANCZOS).save(iconset / f"icon_{points}x{points}.png")
        icon.resize((points * 2, points * 2), Image.LANCZOS).save(iconset / f"icon_{points}x{points}@2x.png")
    subprocess.run(["iconutil", "-c", "icns", str(iconset), "-o", str(ROOT / "src-tauri" / "icons" / "icon.icns")], check=True)
print("Wrote src-tauri/icons/icon.icns")
