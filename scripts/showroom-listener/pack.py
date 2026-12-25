# SPDX-FileCopyrightText: 2026 Marvin Baudach
# SPDX-License-Identifier: GPL-3.0-or-later
"""Packs the listener's frames into the sheets the showroom loads: python3 pack.py <frames dir> <media dir>

listener.webp holds the figure in 4 x 4 nod steps, listener-light.webp the light on it as white with
the brightness in the alpha channel: the page gives it the colour of the music and adds it. listener-still.webp is the first look and the picture without motion.
"""

import sys

from PIL import Image, ImageChops

frames, media = sys.argv[1:3]
STEPS, ACROSS, CELL, LIGHT_CELL = 16, 4, 640, 320


def light_only(frame):
    black = Image.new("RGBA", frame.size, (0, 0, 0, 255))
    red, green, blue = Image.alpha_composite(black, frame).convert("RGB").split()
    brightest = ImageChops.lighter(ImageChops.lighter(red, green), blue)
    white = Image.new("L", frame.size, 255)
    return Image.merge("RGBA", (white, white, white, brightest))


def sheet(prefix, cell, change=lambda frame: frame):
    whole = Image.new("RGBA", (cell * ACROSS, cell * (STEPS // ACROSS)))
    for step in range(STEPS):
        frame = change(Image.open(f"{frames}/{prefix}{step:02d}.png").convert("RGBA"))
        frame = frame.resize((cell, cell), Image.LANCZOS)
        whole.paste(frame, (step % ACROSS * cell, step // ACROSS * cell))
    return whole


figure = sheet("b", CELL)
figure.save(f"{media}/listener.webp", quality=80, method=6)
sheet("l", LIGHT_CELL, light_only).save(
    f"{media}/listener-light.webp", quality=72, alpha_quality=80, method=6
)
REST = 4
left, top = REST % ACROSS * CELL, REST // ACROSS * CELL
figure.crop((left, top, left + CELL, top + CELL)).save(f"{media}/listener-still.webp", quality=84, method=6)
