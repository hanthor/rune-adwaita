#!/usr/bin/env python3
"""Turns GNOME Settings' illustrations into the pictures in ../data/pictures.

    pictures.py GNOME-CONTROL-CENTER-SOURCE

They are shapes that the app fills with the accent color, so only how solid each point is is kept.
Of the videos that is their first frame, which is what GNOME shows until the pointer is over them.
Needs rsvg-convert, ffmpeg and Pillow.
"""

import io
import pathlib
import subprocess
import sys

from PIL import Image


def run(*command):
    return Image.open(io.BytesIO(subprocess.run(command, stdout=subprocess.PIPE, check=True).stdout))


source, here = pathlib.Path(sys.argv[1]) / "panels", pathlib.Path(__file__).parent
for path in sorted([*source.glob("mouse/assets/*.webm"), *source.glob("multitasking/assets/*.svg")]):
    if path.stem.endswith("-rtl"):
        continue
    if path.suffix == ".svg":
        # Twice the size, for sharp screens.
        solid = run("rsvg-convert", "-z", "2", path).convert("RGBA").getchannel("A")
    else:
        frame = ["-frames:v", "1", "-f", "image2pipe", "-c:v", "png", "-"]
        solid = run("ffmpeg", "-v", "error", "-i", path, *frame).convert("L")
        # At most 128 points tall, twice that for sharp screens.
        if solid.height > 256:
            solid = solid.resize((round(solid.width * 256 / solid.height), 256), Image.LANCZOS)
    white = Image.new("L", solid.size, 255)
    Image.merge("LA", (white, solid)).save(here.parent / "data/pictures" / f"{path.stem}.png", optimize=True)
    print(path.stem, *solid.size)
