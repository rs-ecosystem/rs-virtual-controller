#!/usr/bin/env python3
"""rs-mark.svg + the controller shape -> app-icon-{dark,light}.svg, Windows/Assets/icon.ico,
Windows/Assets/menu-bar.png, installer/side.bmp and macos/icon.icns.

Needs rsvg-convert (librsvg) and macOS's iconutil. Run from anywhere.
"""
import re
import struct
import subprocess
import tempfile
import zlib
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


def bitmap(png):
    """An opaque PNG as a 24-bit BMP, the only format the installer reads."""
    width, height = struct.unpack(">II", png[16:24])
    n = {2: 3, 6: 4}[png[25]]  # bytes for each pixel: RGB or RGBA
    data, at = b"", 8
    while at < len(png):
        length, kind = struct.unpack(">I4s", png[at:at + 8])
        data += png[at + 8:at + 8 + length] if kind == b"IDAT" else b""
        at += length + 12
    raw, stride, above, rows = zlib.decompress(data), width * n, bytearray(width * n), []
    for y in range(height):
        start = y * (stride + 1)
        method, row = raw[start], bytearray(raw[start + 1:start + 1 + stride])
        for i in range(stride):
            a, b, c = row[i - n] if i >= n else 0, above[i], above[i - n] if i >= n else 0
            paeth = min((abs(b - c), 0, a), (abs(a - c), 1, b), (abs(a + b - 2 * c), 2, c))[2]
            row[i] = (row[i] + (0, a, b, (a + b) // 2, paeth)[method]) & 255
        above = row
        line = b"".join(bytes((row[i + 2], row[i + 1], row[i])) for i in range(0, stride, n))
        rows.append(line + bytes(-len(line) % 4))
    pixels = b"".join(reversed(rows))
    return (struct.pack("<2sIII", b"BM", 54 + len(pixels), 0, 54)
            + struct.pack("<IiiHHIIiiII", 40, width, height, 1, 24, 0, len(pixels), 5669, 5669, 0, 0) + pixels)


# Beside the text on the last page of the installer: 164 x 314, twice as large for sharp screens.
inner = re.search(r"<g .*</g>", icon(DARK, 1.0, 400, 44, 0))[0]
side = (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 164 314"><rect width="164" height="314" fill="{DARK[0]}"/>'
        f'<g transform="translate(22,97) scale({120 / 1024})">{inner}</g></svg>')
png = subprocess.run(["rsvg-convert", "-w", "328", "-h", "628"], input=side.encode(), check=True, capture_output=True).stdout
(here.parent.parent / "installer/side.bmp").write_bytes(bitmap(png))

def render(svg, size):
    return subprocess.run(["rsvg-convert", "-w", str(size), "-h", str(size)], input=svg.encode(), check=True, capture_output=True).stdout


# macOS: the same icon on Apple's grid, where the rounded square is 824 of 1024 wide.
body = re.search(r"<svg[^>]*>(.*)</svg>", icon(DARK, 1.0, 400, 44, 228), re.S)[1]
mac = f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024"><g transform="translate(100,100) scale({824 / 1024})">{body}</g></svg>'
with tempfile.TemporaryDirectory(suffix=".iconset") as folder:
    for size in (16, 32, 128, 256, 512):
        (Path(folder) / f"icon_{size}x{size}.png").write_bytes(render(mac, size))
        (Path(folder) / f"icon_{size}x{size}@2x.png").write_bytes(render(mac, size * 2))
    subprocess.run(["iconutil", "-c", "icns", folder, "-o", here.parent.parent / "macos/icon.icns"], check=True)

# The menu bar only uses the shape and colours it itself.
shape = re.search(r"<g .*</g>", icon((None, "#000000"), 1.28, 400, 52, 0))[0]
menu = f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">{shape}</svg>'
(here.parent.parent / "Windows/Assets/menu-bar.png").write_bytes(render(menu, 44))
