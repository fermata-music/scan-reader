"""rgba.py <page image> <out.rgba>: the page as "w h\\n" and its RGBA bytes, for scripts/smoke.mjs."""
import sys
from PIL import Image
im = Image.open(sys.argv[1]).convert("RGBA")
with open(sys.argv[2], "wb") as f:
    f.write(f"{im.width} {im.height}\n".encode()); f.write(im.tobytes())
