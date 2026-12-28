#!/usr/bin/env python3
"""rs-mark.svg + the controller shape -> app-icon-{dark,light}.svg and Windows/Assets/icon.ico.

Needs rsvg-convert (librsvg). Run from anywhere.
"""
import re
import struct
import subprocess
from pathlib import Path

here = Path(__file__).resolve().parent
MARK = re.search(r' d="([^"]+)"', (here / "rs-mark.svg").read_text())[1]
MARK_W, MARK_H = 476.3, 283.0
# Controller outline on a 1024 canvas; spans x 134..890, y 300..782 along the middle of the line.
PAD = ("M330,300 C290,300 250,318 226,356 C176,436 140,560 134,664 C130,742 178,782 232,782 C278,782 306,756 340,714 "
       "C364,684 388,668 424,668 L600,668 C636,668 660,684 684,714 C718,756 746,782 792,782 C846,782 894,742 890,664 "
       "C884,560 848,436 798,356 C774,318 734,300 694,300 Z")
DARK, LIGHT = ("#262626", "#F5F5F5"), ("#FAFAFA", "#262626")


def icon(colors, zoom, mark_width, line, radius):
    """`zoom` enlarges the controller around the middle of the canvas."""
    back, front = colors
    k = mark_width / MARK_W
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">'
            f'<rect width="1024" height="1024" rx="{radius}" fill="{back}"/>'
            f'<g transform="translate(512,512) scale({zoom}) translate(-512,-541)">'
            f'<path fill="none" stroke="{front}" stroke-width="{line}" stroke-linejoin="round" d="{PAD}"/>'
            f'<path fill="{front}" transform="translate({512 - mark_width / 2:.2f},{486 - MARK_H * k / 2:.2f}) scale({k:.4f})" d="{MARK}"/>'
            f'</g></svg>\n')


# Like the other Rs apps, a light system shows the dark icon and a dark system the light one.
# Windows has one icon per program, so it uses the dark one.
(here / "app-icon-dark.svg").write_text(icon(DARK, 1.0, 400, 44, 0))
(here / "app-icon-light.svg").write_text(icon(LIGHT, 1.0, 400, 44, 0))
normal, small = here / "windows.svg", here / "windows-small.svg"
normal.write_text(icon(DARK, 1.0, 400, 44, 228))
# In the tray and title bar every pixel counts: less margin, a slightly heavier line.
small.write_text(icon(DARK, 1.2, 400, 48, 160))

images = []
for size in (16, 20, 24, 32, 40, 48, 64, 128, 256):
    source = small if size <= 24 else normal
    png = subprocess.run(["rsvg-convert", "-w", str(size), "-h", str(size), source], check=True, capture_output=True).stdout
    images.append((size, png))
normal.unlink()
small.unlink()

header, offset = struct.pack("<HHH", 0, 1, len(images)), 6 + 16 * len(images)
for size, png in images:
    header += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(png), offset)
    offset += len(png)
(here.parent.parent / "Windows/Assets/icon.ico").write_bytes(header + b"".join(png for _, png in images))
