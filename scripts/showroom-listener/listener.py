# SPDX-FileCopyrightText: 2026 Marvin Baudach
# SPDX-License-Identifier: GPL-3.0-or-later
"""The showroom's listener: a bust with headphones and a face, sculpted and lit in Blender.

    blender -b -P listener.py -- <work dir>
    python3 pack.py <work dir> <media dir>

The page moves the figure itself, so this writes no pictures of it. It writes the mesh, one vertex
after the other with the part it moves with (`listener.bin`), and for every material a sphere under
the figure's lights: `b-*` as it stands, `l-*` only what the music lights. A normal seen from the
camera looks up its light there. 1 unit = 10 cm, z up, facing -y.
"""

import math
import os
import struct
import sys

import bpy
import numpy as np
import openvdb
from mathutils import Vector
from mathutils.bvhtree import BVHTree
from mathutils.kdtree import KDTree

# Shared with showroom/src/components/seek/listenerModel.ts.
EYE = (0.34, -0.63, 0.98)
EYE_RADIUS = 0.25
SCALE = 6000  # int16 steps per unit
BODY, HEAD, UPPER_LID, LOWER_LID, EYEBALL, BROW = 0, 1, 2, 4, 6, 8  # + 1 on the figure's left (x > 0)
MATERIALS = ["skin", "hair", "cloth", "shell", "cushion", "steel", "ring", "eye"]

bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
pieces = []  # (points, normals, triangles, material, part)


# --- distance fields -------------------------------------------------------------------------


def ellipsoid(p, c, r):
    q = [(p[i] - c[i]) / r[i] for i in range(3)]
    k0 = np.sqrt(sum(v**2 for v in q))
    k1 = np.sqrt(sum((q[i] / r[i]) ** 2 for i in range(3))) + 1e-6
    return k0 * (k0 - 1) / k1


def capsule(p, a, b, ra, rb):
    a, b = np.array(a, "f"), np.array(b, "f")
    d = b - a
    t = np.clip(sum((p[i] - a[i]) * d[i] for i in range(3)) / (d @ d), 0, 1)
    return np.sqrt(sum((p[i] - a[i] - t * d[i]) ** 2 for i in range(3))) - (ra + (rb - ra) * t)


def join(a, b, k):
    h = np.maximum(k - np.abs(a - b), 0) / k
    return np.minimum(a, b) - h * h * k * 0.25


def cut(a, b, k):
    return -join(-a, b, k)


def collect(o, material, part, smooth_from=None):
    """Takes the finished shape of an object into the export."""
    evaluated = o.evaluated_get(bpy.context.evaluated_depsgraph_get())
    data = evaluated.to_mesh()
    data.calc_loop_triangles()
    points = np.array([o.matrix_world @ v.co for v in data.vertices], "f")
    if smooth_from:
        normals = np.array([smooth_from[1][smooth_from[0].find(p)[1]] for p in points], "f")
    else:
        turn = o.matrix_world.to_3x3().inverted().transposed()
        normals = np.array([(turn @ v.normal).normalized() for v in data.vertices], "f")
    triangles = np.array([t.vertices for t in data.loop_triangles], "i")
    pieces.append((points, normals, triangles, material, part))
    evaluated.to_mesh_clear()


def sculpt(name, shape, low, high, step, material, part, keep):
    """Meshes a distance field; `keep` is the share of its triangles that stays."""
    axes = [np.arange(low[i], high[i], step, dtype="f") for i in range(3)]
    field = shape(np.meshgrid(*axes, indexing="ij", sparse=True)).astype("f")
    grid = openvdb.FloatGrid(background=1.0)
    grid.copyFromArray(np.ascontiguousarray(field))
    points, quads = grid.convertToQuads(0.0)
    data = bpy.data.meshes.new(name)
    data.from_pydata((points * step + np.array(low, "f")).tolist(), [], quads.tolist())
    o = bpy.data.objects.new(name, data)
    scene.collection.objects.link(o)
    soft = o.modifiers.new("soft", "SMOOTH")
    soft.factor, soft.iterations = 0.5, 4
    bpy.context.view_layer.update()
    fine = o.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh()
    tree = KDTree(len(fine.vertices))
    for v in fine.vertices:
        tree.insert(v.co, v.index)
    tree.balance()
    normals = [v.normal.copy() for v in fine.vertices]
    o.modifiers.new("fewer", "DECIMATE").ratio = keep
    bpy.context.view_layer.update()
    collect(o, material, part, (tree, normals))
    return o


# --- the figure ------------------------------------------------------------------------------


def egg(p):
    return join(ellipsoid(p, (0, 0.16, 1.34), (0.83, 1.02, 1.04)), ellipsoid(p, (0, -0.24, 0.58), (0.64, 0.72, 0.76)), 0.8)


def groove(d, line, width, depth):
    """Cuts a line drawn in x and z into the surface, no deeper than `depth`."""
    return -join(-d, np.maximum(line - width, -(d + depth)), 0.035)


def head(p):
    x, y, z = p
    q = (np.abs(x), y, z)
    d = egg(p)
    d = join(d, ellipsoid(p, (0, -0.78, 0.02), (0.27, 0.20, 0.17)), 0.42)  # chin
    d = join(d, ellipsoid(q, (0.40, -0.62, 0.52), (0.22, 0.22, 0.20)), 0.40)  # cheek
    d = join(d, ellipsoid(q, (0.34, -0.74, 1.33), (0.30, 0.10, 0.07)), 0.30)  # brow
    d = join(d, ellipsoid(p, (0, -0.80, 0.30), (0.26, 0.16, 0.18)), 0.25)  # around the mouth
    d = cut(d, ellipsoid(q, EYE, (0.31, 0.30, 0.29)), 0.10)
    d = join(d, capsule(p, (0, -0.84, 1.00), (0, -1.05, 0.66), 0.03, 0.09), 0.20)  # nose
    d = join(d, ellipsoid(q, (0.085, -0.97, 0.62), (0.075, 0.09, 0.06)), 0.08)
    d = join(d, ellipsoid(p, (0, -0.955, 0.225), (0.15, 0.06, 0.045)), 0.10)  # lower lip
    d = join(d, ellipsoid(q, (0.06, -0.965, 0.355), (0.10, 0.05, 0.035)), 0.10)  # upper lip
    smile = np.sqrt((z - (0.285 + 1.1 * x**2)) ** 2 + np.maximum(q[0] - 0.22, 0) ** 2)
    return np.where(y < -0.3, groove(d, smile, 0.004, 0.02), d)


def hair(p):
    x, y, z = p
    back = np.clip((y + 0.45) / 1.0, 0, 1)
    line = 1.60 - 1.25 * back * back * (3 - 2 * back)  # the hairline drops from forehead to nape
    # Combed from a parting on the figure's left: the strands run away from it.
    strands = 0.016 * np.sin(24 * np.arctan2(y + 0.9, 0.55 * (x - 0.42)) + 3 * z)
    d = -join(-(egg(p) - 0.10 + strands), z - line, 0.12)
    parting = (0.36, -0.40, 2.02)
    for end, thick in (
        ((-0.70, -0.44, 1.50), 0.20), ((-0.50, -0.70, 1.52), 0.20), ((-0.24, -0.84, 1.60), 0.19),
        ((0.06, -0.84, 1.74), 0.17), ((0.64, -0.50, 1.62), 0.16),
    ):
        d = join(d, capsule(p, parting, end, 0.17, thick * 0.62) + strands, 0.20)
    return d


def neck(p):
    return capsule(p, (0, 0.25, -1.2), (0, 0.08, 0.7), 0.54, 0.44)


def sweater(p):
    q = (np.abs(p[0]), p[1], p[2])
    d = join(ellipsoid(p, (0, 0.28, -2.7), (1.75, 1.05, 1.75)), capsule(q, (1.35, 0.3, -1.75), (2.0, 0.25, -3.4), 0.62, 0.55), 0.7)
    d = join(d, capsule(q, (0.3, 0.3, -1.05), (1.4, 0.3, -1.6), 0.42, 0.55), 0.6)
    ring_at = np.sqrt((np.sqrt(p[0] ** 2 + ((p[1] - 0.22) / 1.02) ** 2) - 0.72) ** 2 + (p[2] + 0.86 - 0.16 * p[1]) ** 2) - 0.15
    d = cut(d, capsule(p, (0, 0.22, -0.3), (0, 0.15, 0.5), 0.62, 0.8), 0.08)
    return join(d, ring_at, 0.06)


HALF = ((-1.2, -1.6, -0.6), (1.2, 1.6, 2.8))
sculpt("head", head, *HALF, 0.02, "skin", HEAD, 0.12)
sculpt("hair", hair, *HALF, 0.025, "hair", HEAD, 0.10)
sculpt("neck", neck, (-1.6, -0.9, -2.0), (1.6, 1.4, 0.9), 0.08, "skin", BODY, 1.0)
sculpt("sweater", sweater, (-3.0, -1.4, -3.2), (3.0, 1.8, 0.2), 0.04, "cloth", BODY, 0.06)


def place(o, material, part, at=(0, 0, 0), turn=(0, 0, 0), bevel=0.0):
    o.location, o.rotation_euler = at, turn
    if bevel:
        b = o.modifiers.new("bevel", "BEVEL")
        b.width, b.segments = bevel, 3
    for face in o.data.polygons:
        face.use_smooth = True
    bpy.context.view_layer.update()
    collect(o, material, part)
    return o


CUP_Z, CUP_Y = 0.92, 0.18
add = bpy.ops.mesh
for side in (-1, 1):
    lie = (0, math.radians(90 * side), 0)
    add.primitive_torus_add(major_radius=0.36, minor_radius=0.15, major_segments=32, minor_segments=8)
    place(bpy.context.object, "cushion", HEAD, (side * 0.90, CUP_Y, CUP_Z), lie)
    add.primitive_cylinder_add(vertices=40, radius=0.50, depth=0.26)
    place(bpy.context.object, "shell", HEAD, (side * 1.12, CUP_Y, CUP_Z), lie, 0.07)
    add.primitive_torus_add(major_radius=0.345, minor_radius=0.03, major_segments=40, minor_segments=6)
    place(bpy.context.object, "ring", HEAD, (side * 1.255, CUP_Y, CUP_Z), lie)
    add.primitive_cylinder_add(vertices=16, radius=0.075, depth=0.5)
    place(bpy.context.object, "steel", HEAD, (side * 1.12, CUP_Y, CUP_Z + 0.62), (0, math.radians(-7 * side), 0), 0.02)


def tube(points, thick, flat=0.0):
    """A round or, with `flat`, a strap-like body along a line."""
    curve = bpy.data.curves.new("tube", "CURVE")
    curve.dimensions, curve.extrude, curve.bevel_depth, curve.bevel_resolution = "3D", flat, 1.0, 2
    if flat:
        curve.dimensions, curve.bevel_depth, curve.fill_mode = "2D", thick, "NONE"
    curve.use_fill_caps = True
    line = curve.splines.new("POLY")
    line.points.add(len(points) - 1)
    for i, (point, at) in enumerate(zip(line.points, points)):
        point.co = (*at, 1)
        if not flat:
            t = 2 * i / (len(points) - 1) - 1
            point.radius = thick * math.sqrt(max(0.03, 1 - t**4))
    line.use_smooth = True
    o = bpy.data.objects.new("tube", curve)
    scene.collection.objects.link(o)
    return o


def band(material, rx, rz, width, thick, start):
    angles = np.linspace(math.radians(start), math.radians(180 - start), 28)
    o = tube([(rx * math.cos(a), rz * math.sin(a), 0) for a in angles], thick, width)
    o.location, o.rotation_euler = (0, CUP_Y, CUP_Z), (math.radians(90), 0, 0)
    bpy.context.view_layer.update()
    collect(o, material, HEAD)


band("shell", 1.15, 1.72, 0.13, 0.045, 24)
band("cushion", 1.04, 1.61, 0.10, 0.06, 42)

# Eyes: a ball, and two half shells that turn about its x axis. They are modelled with their edges
# level and facing straight ahead; the page opens them.
for left, side in enumerate((-1, 1)):
    at = Vector((side * EYE[0], EYE[1], EYE[2]))
    add.primitive_uv_sphere_add(segments=20, ring_count=12, radius=EYE_RADIUS)
    place(bpy.context.object, "eye", EYEBALL + left, at)
    for part, up in ((UPPER_LID, 1), (LOWER_LID, -1)):
        rings, around, inner, outer = 5, 24, EYE_RADIUS + 0.006, EYE_RADIUS + 0.03
        points, faces = [], []
        for radius in (inner, outer):
            for i in range(rings + 1):
                height = math.radians(90 * i / rings) * up
                for j in range(around):
                    a = 2 * math.pi * j / around
                    points.append((radius * math.cos(height) * math.cos(a), radius * math.cos(height) * math.sin(a), radius * math.sin(height)))
        size = (rings + 1) * around
        for i in range(rings):
            for j in range(around):
                a, b = i * around + j, i * around + (j + 1) % around
                quad = [size + a, size + b, size + b + around, size + a + around]
                faces.append(quad if up > 0 else quad[::-1])
        for j in range(around):
            k = (j + 1) % around
            quad = [j, k, size + k, size + j]
            faces.append(quad if up > 0 else quad[::-1])
        data = bpy.data.meshes.new("lid")
        data.from_pydata(points, [], faces)
        o = bpy.data.objects.new("lid", data)
        scene.collection.objects.link(o)
        place(o, "skin", part + left, at)
    lash = np.linspace(math.radians(-162), math.radians(-18), 20)
    o = tube([(0.279 * math.cos(a), 0.279 * math.sin(a), 0) for a in lash], 0.017)
    o.location = at
    bpy.context.view_layer.update()
    collect(o, "hair", UPPER_LID + left)

# The line of the mouth and the brows lie on the skin, wherever it is.
skin_tree = BVHTree.FromPolygons([Vector(p) for p in pieces[0][0]], pieces[0][2].tolist())
mouth = []
for x in np.linspace(-0.25, 0.25, 21):
    z = 0.285 + 1.1 * x**2
    hit = skin_tree.ray_cast(Vector((x, -3, z)), Vector((0, 1, 0)))[0]
    mouth.append((x, hit.y + 0.004, z))
o = tube(mouth, 0.017)
bpy.context.view_layer.update()
collect(o, "hair", HEAD)
for left, side in enumerate((-1, 1)):
    points = []
    for t in np.linspace(0, 1, 14):
        x, z = side * (0.13 + 0.44 * t), 1.335 + 0.10 * math.sin(math.pi * (0.15 + 0.72 * t)) - 0.04 * t
        hit = skin_tree.ray_cast(Vector((x, -3, z)), Vector((0, 1, 0)))[0]
        points.append((x, hit.y - 0.012, z))
    o = tube(points, 0.038)
    bpy.context.view_layer.update()
    collect(o, "hair", BROW + left)


# --- export ----------------------------------------------------------------------------------

args = sys.argv[sys.argv.index("--") + 1 :]
out = args[0]
os.makedirs(out, exist_ok=True)

def solid(parts):
    points, faces = [], []
    for piece in pieces:
        if piece[4] in parts:
            faces += (piece[2] + len(points)).tolist()
            points += [Vector(p) for p in piece[0]]
    return BVHTree.FromPolygons(points, faces)


# How open the sky is over each point. The head turns, so the body leaves no shadow on it.
around_body, around_head = solid((BODY, HEAD)), solid((HEAD,))
rng = np.random.default_rng(7)
rays = rng.normal(size=(72, 3))
rays /= np.linalg.norm(rays, axis=1)[:, None]


def openness(point, normal, around):
    towards = rays * np.where(rays @ normal < 0, -1, 1)[:, None]
    weights = towards @ normal
    start = Vector(point + normal * 0.02)
    free = sum(w for ray, w in zip(towards, weights) if around.ray_cast(start, Vector(ray), 1.6)[0] is None)
    return free / weights.sum()


vertices, indices, count = bytearray(), [], 0
for points, normals, triangles, name, part in pieces:
    for point, normal in zip(points, normals):
        light = openness(point, normal, around_body if part == BODY else around_head) if part in (BODY, HEAD) else 1
        # The neck follows the head the more the higher up it is.
        follow = 1.0 if part != BODY else float(np.clip((point[2] + 0.85) / 1.1, 0, 1)) if name == "skin" else 0.0
        vertices += struct.pack("<4h3bB2B2x", *(int(round(v * SCALE)) for v in point), int(follow * 32767),
                                *(int(round(v * 127)) for v in normal), int(light * 255), part, MATERIALS.index(name))
    indices.append(triangles + count)
    count += len(points)
indices = np.concatenate(indices).astype("<u2").reshape(-1)
assert count < 65536
with open(f"{out}/listener.bin", "wb") as file:
    file.write(struct.pack("<2I", count, len(indices)) + vertices + indices.tobytes())
print("MESH", count, "vertices", len(indices) // 3, "triangles", [(p[3], p[4], len(p[0])) for p in pieces[:4]])


# --- the light on every material ---------------------------------------------------------------


def material(name, color, rough, metal=0.0, coat=0.0, sheen=0.0):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*color, 1)
    b.inputs["Roughness"].default_value = rough
    b.inputs["Metallic"].default_value = metal
    b.inputs["Coat Weight"].default_value = coat
    b.inputs["Sheen Weight"].default_value = sheen
    return m


looks = {
    "skin": material("skin", (0.40, 0.30, 0.27), 0.50),
    "hair": material("hair", (0.020, 0.016, 0.022), 0.55),
    "cloth": material("cloth", (0.035, 0.036, 0.055), 0.9, sheen=0.5),
    "shell": material("shell", (0.018, 0.019, 0.026), 0.28, metal=0.3, coat=0.8),
    "cushion": material("cushion", (0.03, 0.03, 0.036), 0.65),
    "steel": material("steel", (0.45, 0.46, 0.52), 0.25, metal=1),
    "ring": material("ring", (0.08, 0.08, 0.1), 0.5),
    "eye": material("eye", (0.62, 0.62, 0.64), 0.25, coat=0.5),
}


def area(at, size, power, color, aim=(0, 0, 0.6)):
    light = bpy.data.lights.new("light", "AREA")
    light.size, light.energy, light.color = size, power, color
    o = bpy.data.objects.new("light", light)
    o.location = at
    o.rotation_euler = (Vector(aim) - Vector(at)).to_track_quat("-Z", "Y").to_euler()
    scene.collection.objects.link(o)
    return o


lights = [
    area((-4, -9, 7), 4, 700, (0.86, 0.90, 1.0)),  # soft key
    area((-7, 4, 3.5), 2.5, 1500, (0.10, 0.85, 0.78)),  # the brand's teal from behind on the left
    area((6.5, 4.5, 4), 2.5, 1500, (1.0, 0.20, 0.13)),  # and its coral on the right
    area((1, 7, 9), 3, 500, (0.62, 0.45, 1.0)),
]
# What the music lights: the rings themselves, and the figure from the side of the track below it.
music = [area((-5, -5, -2.5), 3, 240, (1, 1, 1)), area((6, 3, 3), 2, 240, (1, 1, 1))]
world = bpy.data.worlds.new("world")
scene.world = world
world.use_nodes = True
background = world.node_tree.nodes["Background"]
background.inputs[0].default_value = (0.55, 0.6, 1, 1)

lens = bpy.data.cameras.new("camera")
camera = bpy.data.objects.new("camera", lens)
scene.collection.objects.link(camera)
scene.camera = camera
camera.location = (0, -30, 2.2)
camera.rotation_euler = (Vector((0, 0, 0.32)) - camera.location).to_track_quat("-Z", "Y").to_euler()
lens.type, lens.ortho_scale = "ORTHO", 2.0

for o in list(scene.collection.objects):
    if o.type in ("MESH", "CURVE"):
        o.hide_render = True
add.primitive_uv_sphere_add(segments=128, ring_count=64, radius=1, location=(0, 0, 0.32))
ball = bpy.context.object
for face in ball.data.polygons:
    face.use_smooth = True

r = scene.render
r.engine = "CYCLES"
r.film_transparent = True
r.resolution_x = r.resolution_y = 128
r.image_settings.file_format, r.image_settings.color_mode = "PNG", "RGBA"
scene.cycles.use_denoising, scene.cycles.max_bounces, scene.cycles.samples = True, 4, 128
for name, look in looks.items():
    ball.data.materials.clear()
    ball.data.materials.append(look)
    for lit in (False, True):
        scene.view_settings.view_transform = "Standard" if lit else "AgX"
        background.inputs[1].default_value = 0 if lit else 0.10
        for light in lights:
            light.hide_render = lit
        for light in music:
            light.hide_render = not lit
        r.filepath = f"{out}/{'l' if lit else 'b'}-{name}.png"
        bpy.ops.render.render(write_still=True)
