"""Generates assets/icon.ico, icon.png and icon_64.rgba (run: python3 scripts/make_icon.py)."""
from PIL import Image, ImageDraw
import math

S = 1024
img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
# diagonal gradient teal -> violet
grad = Image.new("RGBA", (S, S))
px = grad.load()
c1, c2 = (0, 224, 176), (124, 92, 255)
for y in range(S):
    for x in range(S):
        t = (x + y) / (2 * S - 2)
        px[x, y] = tuple(int(c1[i] + (c2[i] - c1[i]) * t) for i in range(3)) + (255,)
mask = Image.new("L", (S, S), 0)
ImageDraw.Draw(mask).rounded_rectangle((40, 40, S - 40, S - 40), radius=230, fill=255)
img.paste(grad, (0, 0), mask)

d = ImageDraw.Draw(img)

def star(cx, cy, r, inner=0.28, color=(255, 255, 255, 255)):
    pts = []
    for i in range(8):
        a = math.pi / 2 * (i / 2) - math.pi / 2
        rad = r if i % 2 == 0 else r * inner
        pts.append((cx + rad * math.cos(a), cy + rad * math.sin(a)))
    d.polygon(pts, fill=color)

star(500, 540, 300)
star(760, 270, 120)
star(280, 250, 70, color=(255, 255, 255, 215))
img = img.resize((256, 256), Image.LANCZOS)
img.save("assets/icon.png")
img.save("assets/icon.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
open("assets/icon_64.rgba", "wb").write(img.resize((64, 64), Image.LANCZOS).tobytes())
