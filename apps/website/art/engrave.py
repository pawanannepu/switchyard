"""Redraws a photograph as a one ink line engraving.

Lines run across the picture and swell with the tone under them, the way a
burin cuts. They bend with the light, so round things look round. The
darkest parts get a second set of lines across the first.

  python engrave.py in.jpg out.webp --crop L T R B --width 2000 [options]
"""
import argparse
import numpy as np
from PIL import Image, ImageFilter, ImageOps

p = argparse.ArgumentParser()
p.add_argument("src"); p.add_argument("out")
p.add_argument("--crop", type=float, nargs=4, default=[0, 0, 1, 1], help="fractions: left top right bottom")
p.add_argument("--width", type=int, default=2000)
p.add_argument("--period", type=float, default=7.0, help="pixels between lines, in the output")
p.add_argument("--bend", type=float, default=26.0)
p.add_argument("--angle", type=float, default=0.0)
p.add_argument("--gamma", type=float, default=1.0)
p.add_argument("--cut", type=float, default=2.0, help="autocontrast clip in percent")
p.add_argument("--ink", default="#e5161f"); p.add_argument("--paper", default="#ffffff")
p.add_argument("--invert", action="store_true", help="draw the light, not the shade (for a colored ground)")
p.add_argument("--fade", type=float, nargs=2, help="draw nothing above the first height, all below the second")
p.add_argument("--hatch", type=float, default=0.62)
p.add_argument("--quality", type=int, default=72)
a = p.parse_args()

im = Image.open(a.src).convert("L")
w, h = im.size
l, t, r, b = a.crop
im = im.crop((int(l * w), int(t * h), int(r * w), int(b * h)))
S = 2  # supersampling
W = a.width * S
H = round(W * im.height / im.width)
im = ImageOps.autocontrast(im, cutoff=a.cut)
im = im.filter(ImageFilter.UnsharpMask(6, 90, 2)).resize((W, H), Image.LANCZOS)
soft = np.asarray(im.filter(ImageFilter.GaussianBlur(W / 130)), np.float32) / 255
lum = np.asarray(im, np.float32) / 255
lum = np.clip(lum, 0, 1) ** a.gamma
tone = lum if a.invert else 1 - lum          # how much to draw here
if a.fade:
    y = np.linspace(0, 1, H, dtype=np.float32)[:, None]
    tone = tone * np.clip((y - a.fade[0]) / (a.fade[1] - a.fade[0]), 0, 1) ** 1.4

yy, xx = np.mgrid[0:H, 0:W].astype(np.float32)
P = a.period * S

def lines(angle, bend, tone, period):
    s, c = np.sin(np.radians(angle)), np.cos(np.radians(angle))
    phase = (yy * c + xx * s + soft * bend * S) / period
    d = np.abs(phase - np.floor(phase) - 0.5) * 2         # 0 on the line, 1 between
    width = np.clip(tone, 0, 1)
    edge = 1.4 / period * 2
    cover = np.clip((width - d) / edge + 0.5, 0, 1)
    return np.where(tone > 0.06, cover, 0)

ink = lines(a.angle, a.bend, tone * 1.02, P)
deep = np.clip((tone - a.hatch) / (1 - a.hatch), 0, 1)
ink = np.maximum(ink, lines(a.angle + 58, a.bend * 0.4, deep * 0.9, P * 1.05))

rgb = lambda s: np.array([int(s[i:i + 2], 16) for i in (1, 3, 5)], np.float32)
out = rgb(a.paper)[None, None] * (1 - ink[..., None]) + rgb(a.ink)[None, None] * ink[..., None]
Image.fromarray(out.astype(np.uint8)).resize((a.width, H // S), Image.LANCZOS).save(a.out, quality=a.quality, method=6)
