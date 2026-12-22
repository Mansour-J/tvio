"""Turns the pictures `cargo xtask pictures` drew into the product page's WebP files.

Arguments: the folder of PNG files, the site's image folder, and lines of
"name width,width". The first theme picture also becomes the page's social card.
"""
import sys
from pathlib import Path

from PIL import Image

raw, out, listing = Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3]
out.mkdir(parents=True, exist_ok=True)
for line in listing.splitlines():
    name, widths = line.split()
    picture = Image.open(raw / f"{name}.png").convert("RGB")
    for w in map(int, widths.split(",")):
        h = round(picture.height * w / picture.width)
        small = picture.resize((w, h), Image.LANCZOS)
        small.save(out / f"{name}-{w}.webp", "WEBP", quality=82, method=6)
    print(f"wrote {name}")

# The social card: 1200 x 630, from the Halo theme's spotlight.
halo = Image.open(raw / "halo.png").convert("RGB")
card = halo.resize((1200, 675), Image.LANCZOS).crop((0, 22, 1200, 652))
card.save(out / "social.jpg", "JPEG", quality=84, optimize=True, progressive=True)
print("wrote social.jpg")
