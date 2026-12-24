import struct
import sys

from PIL import Image, ImageDraw, ImageFont

FONT = sys.argv[1] if len(sys.argv) > 1 else "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"
SIZE = int(sys.argv[2]) if len(sys.argv) > 2 else 16
NAME = sys.argv[3] if len(sys.argv) > 3 else "dejavu-sans-16"
OUT = sys.argv[4] if len(sys.argv) > 4 else "assets/font"

ATLAS_WIDTH = 256
PADDING = 1
CODES = list(range(32, 127)) + list(range(160, 256))

font = ImageFont.truetype(FONT, SIZE)
ascent, descent = font.getmetrics()
line_height = ascent + descent

placed = {}
cursor_x, cursor_y, shelf = PADDING, PADDING, 0
for code in CODES:
    char = chr(code)
    left, top, right, bottom = font.getbbox(char, anchor="ls")
    width, height = right - left, bottom - top
    if cursor_x + width + PADDING > ATLAS_WIDTH:
        cursor_x, cursor_y, shelf = PADDING, cursor_y + shelf + PADDING, 0
    placed[code] = (cursor_x, cursor_y, width, height, left, ascent + top, font.getlength(char))
    cursor_x += width + PADDING
    shelf = max(shelf, height)

atlas_height = 1
while atlas_height < cursor_y + shelf + PADDING:
    atlas_height *= 2

coverage = Image.new("L", (ATLAS_WIDTH, atlas_height), 0)
draw = ImageDraw.Draw(coverage)
for code, (x, y, width, height, left, top, advance) in placed.items():
    if width > 0 and height > 0:
        draw.text((x - left, y + (ascent - top) + 0), chr(code), font=font, fill=255, anchor="ls")

rgba = bytearray()
for value in coverage.tobytes():
    rgba += bytes((255, 255, 255, value))

table = bytearray()
for code in range(256):
    if code == 0:
        row = (float(ATLAS_WIDTH), float(atlas_height), float(line_height), float(ascent), 0.0, 0.0, 0.0, float(len(CODES)))
    elif code in placed:
        x, y, width, height, left, top, advance = placed[code]
        row = (float(x), float(y), float(width), float(height), float(left), float(top), float(advance), 1.0)
    else:
        row = (0.0,) * 8
    table += struct.pack("<8d", *row)

with open(f"{OUT}/{NAME}.atlas", "wb") as handle:
    handle.write(rgba)
with open(f"{OUT}/{NAME}.glyphs", "wb") as handle:
    handle.write(table)
print(f"{NAME}: atlas {ATLAS_WIDTH}x{atlas_height} ({len(rgba)} bytes), glyph table {len(table)} bytes, line height {line_height}, ascent {ascent}")
