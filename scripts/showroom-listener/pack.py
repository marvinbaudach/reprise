# SPDX-FileCopyrightText: 2026 Marvin Baudach
# SPDX-License-Identifier: GPL-3.0-or-later
"""Packs what listener.py wrote into what the showroom loads: python3 pack.py <work dir> <media dir>

listener.bin is the mesh, gzipped because the host does not compress it. listener-materials.webp
holds a lit sphere per material, above under the figure's own light and below under the music's.
"""

import gzip
import sys

import numpy as np
from PIL import Image

work, media = sys.argv[1:3]
MATERIALS = ["skin", "hair", "cloth", "shell", "cushion", "steel", "ring", "eye"]
CELL = 128

atlas = Image.new("RGB", (CELL * len(MATERIALS), CELL * 2))
y, x = np.mgrid[0:CELL, 0:CELL]
middle = (CELL - 1) / 2
reach = np.maximum(1, np.hypot(x - middle, y - middle) / (middle - 2.5))
# Beyond the sphere its own edge goes on, so a grazing normal never reads the empty corner.
from_x = np.round(middle + (x - middle) / reach).astype(int)
from_y = np.round(middle + (y - middle) / reach).astype(int)
for column, name in enumerate(MATERIALS):
    for row, light in enumerate("bl"):
        ball = np.array(Image.open(f"{work}/{light}-{name}.png").convert("RGB"))
        atlas.paste(Image.fromarray(ball[from_y, from_x]), (column * CELL, row * CELL))
atlas.save(f"{media}/listener-materials.webp", quality=90, method=6)

with open(f"{work}/listener.bin", "rb") as mesh:
    packed = gzip.compress(mesh.read(), 9, mtime=0)
with open(f"{media}/listener.bin", "wb") as file:
    file.write(packed)
