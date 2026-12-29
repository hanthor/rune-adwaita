"""compare_images.py PAGES DIR: how much of each page in DIR/real and DIR/ours differs.

Writes DIR/sheet.png with a row per page: real, ours, and the difference. A pixel counts as
different when a colour channel is off by more than 24 of 255. With MAX set, exits 1 when more
than that percentage of any page differs.
"""

import os
import sys

import numpy as np
from PIL import Image

pages, folder = sys.argv[1:]
rows, shares = [], []
for line in open(pages):
    page = line.split()[0]
    pair = [Image.open(f"{folder}/{w}/{page}.png").convert("RGB") for w in ("real", "ours")]
    a, b = (np.asarray(i, int) for i in pair)
    # Two windows that never opened would match perfectly.
    if min(a.std(), b.std()) < 1:
        sys.exit(f"{page}: a picture is blank, see its log in {folder}")
    off = np.abs(a - b).max(axis=2)
    shares.append((off > 24).mean() * 100)
    print(f"{page:16}{shares[-1]:6.2f}%")
    difference = Image.fromarray(np.minimum(off * 3, 255).astype("uint8")).convert("RGB")
    tall = 800 * pair[0].height // pair[0].width
    rows.append([i.resize((800, tall)) for i in (*pair, difference)])
print(f"{'average':16}{sum(shares) / len(shares):6.2f}%")
sheet = Image.new("RGB", (2400, (tall + 10) * len(rows)))
for y, row in enumerate(rows):
    for x, image in enumerate(row):
        sheet.paste(image, (800 * x, (tall + 10) * y))
sheet.save(f"{folder}/sheet.png")
limit = os.environ.get("MAX")
if limit and max(shares) > float(limit):
    sys.exit(f"a page differs by more than {limit}%")
