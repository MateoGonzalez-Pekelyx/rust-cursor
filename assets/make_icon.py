"""Genera el ícono de RustCursor (python make_icon.py [a|b]). Requiere Pillow.

El cangrejo está inspirado en Ferris, la mascota no oficial de Rust (dominio público, CC0).
"""
import os
import sys
from PIL import Image, ImageDraw, ImageFilter

S = 1024
ORANGE, LIGHT, DARK, INK = (232, 93, 30), (249, 128, 54), (168, 56, 12), (32, 24, 28)

def base():
    im = Image.new("RGBA", (S, S))
    d = ImageDraw.Draw(im)
    d.rounded_rectangle([16, 16, S - 16, S - 16], radius=220, fill=(255, 255, 255), outline=(222, 222, 228), width=8)
    return im, d

def eye(d, x, y, r):
    d.ellipse([x - r, y - r * 1.2, x + r, y + r * 1.2], fill=INK)
    d.ellipse([x - r * .1, y - r * .85, x + r * .65, y - r * .1], fill="white")

def claw(d, x, y, r, gap):
    """Pinza redonda con una muesca hacia `gap` grados."""
    d.ellipse([x - r, y - r, x + r, y + r], fill=ORANGE)
    d.pieslice([x - r - 6, y - r - 6, x + r + 6, y + r + 6], gap - 24, gap + 24, fill="white")

def crab_with_cursor():
    im, d = base()

    for side in (-1, 1):
        for i, (dx, dy) in enumerate([(300, 95), (262, 165), (190, 215)]):
            start = (512 + side * (180 - i * 40), 610 + i * 20)
            knee = (512 + side * dx, 600 + dy - 40)
            foot = (512 + side * (dx + 22), 660 + dy + 20)
            d.line([start, knee, foot], fill=DARK, width=50, joint="curve")
            d.ellipse([foot[0] - 25, foot[1] - 25, foot[0] + 25, foot[1] + 25], fill=DARK)

    d.line([(330, 500), (215, 400)], fill=ORANGE, width=72)
    d.line([(694, 500), (809, 400)], fill=ORANGE, width=72)
    claw(d, 190, 310, 128, 290)
    claw(d, 834, 310, 128, 250)

    spikes = [(232, 570), (250, 455), (315, 472), (335, 372), (410, 420), (455, 322), (512, 398),
              (569, 322), (614, 420), (689, 372), (709, 472), (774, 455), (792, 570)]
    d.polygon(spikes, fill=ORANGE)
    d.ellipse([232, 420, 792, 750], fill=ORANGE)
    eye(d, 430, 525, 44)
    eye(d, 594, 525, 44)

    arrow = [(512, 600), (512, 958), (598, 878), (656, 1000), (744, 958), (688, 842), (802, 832)]
    arrow = [(x, y - 22) for x, y in arrow]
    d.line(arrow + arrow[:2], fill=INK, width=68, joint="curve")
    d.polygon(arrow, fill="white")
    return im

def crab_pointer():
    im, d = base()
    arrow = [(230, 130), (230, 800), (400, 660), (510, 900), (665, 830), (555, 600), (790, 585)]
    shadow = Image.new("RGBA", (S, S))
    ImageDraw.Draw(shadow).polygon([(x + 20, y + 30) for x, y in arrow], fill=(60, 20, 0, 90))
    im.alpha_composite(shadow.filter(ImageFilter.GaussianBlur(22)))
    d = ImageDraw.Draw(im)
    d.line(arrow + arrow[:2], fill=DARK, width=80, joint="curve")
    d.polygon(arrow, fill=ORANGE)
    eye(d, 330, 450, 40)
    eye(d, 460, 450, 40)
    d.arc([355, 480, 435, 545], 20, 160, fill=INK, width=18)
    d.line([(600, 420), (690, 330)], fill=ORANGE, width=56)
    claw(d, 740, 270, 112, 300)
    return im

variant = sys.argv[1] if len(sys.argv) > 1 else "a"
icon = crab_with_cursor() if variant == "a" else crab_pointer()
big = icon.resize((256, 256), Image.LANCZOS)
if "--preview" in sys.argv:
    big.save(f"/tmp/mock/icon-{variant}.png")
else:
    os.chdir(os.path.dirname(os.path.abspath(__file__)))
    big.save("rustcursor.ico", sizes=[(s, s) for s in [16, 20, 24, 32, 40, 48, 64, 128, 256]])
    big.save("rustcursor.png")
    open("rustcursor-64.rgba", "wb").write(icon.resize((64, 64), Image.LANCZOS).tobytes())
