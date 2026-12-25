# SPDX-FileCopyrightText: 2026 Marvin Baudach
# SPDX-License-Identifier: GPL-3.0-or-later
"""The showroom's listener: a bust with headphones that nods, sculpted and rendered in Blender.

    blender -b -P listener.py -- <frames dir> [test]

Every nod step is rendered twice: `b##` is the figure under its own light, `l##` only what the
music lights: the rings of the headphones and an edge on the figure. The page adds the second picture in the colour of the music.
pack.py turns the frames into the two sheets the page loads. 1 unit = 10 cm, z up, facing -y.
"""

import math
import os
import sys

import bpy
import numpy as np
import openvdb
from mathutils import Euler, Vector

STEPS = 16
CHIN_UP, CHIN_DOWN = -5, 15  # degrees over the steps
SIZE = 640
HEADING = -34  # degrees: looks down at the track on its left
NECK_JOINT = Vector((0, 0.02, 0.12))

bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene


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


def mesh(name, shape, low, high, step, material, parent):
    axes = [np.arange(low[i], high[i], step, dtype="f") for i in range(3)]
    field = shape(np.meshgrid(*axes, indexing="ij", sparse=True)).astype("f")
    grid = openvdb.FloatGrid(background=1.0)
    grid.copyFromArray(np.ascontiguousarray(field))
    points, quads = grid.convertToQuads(0.0)
    data = bpy.data.meshes.new(name)
    data.from_pydata((points * step + np.array(low, "f")).tolist(), [], quads.tolist())
    data.polygons.foreach_set("use_smooth", np.ones(len(data.polygons), "b"))
    data.materials.append(material)
    o = bpy.data.objects.new(name, data)
    scene.collection.objects.link(o)
    o.parent = parent
    soft = o.modifiers.new("soft", "SMOOTH")
    soft.factor, soft.iterations = 0.5, 10
    return o


# --- materials -------------------------------------------------------------------------------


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


skin = material("skin", (0.25, 0.25, 0.30), 0.58)
cloth = material("cloth", (0.035, 0.036, 0.055), 0.9, sheen=0.5)
shell = material("shell", (0.018, 0.019, 0.026), 0.28, metal=0.3, coat=0.8)
cushion = material("cushion", (0.03, 0.03, 0.036), 0.65)
steel = material("steel", (0.45, 0.46, 0.52), 0.25, metal=1)
ring = bpy.data.materials.new("ring")
ring.use_nodes = True
glow = ring.node_tree.nodes["Principled BSDF"]
glow.inputs["Base Color"].default_value = (0.08, 0.08, 0.1, 1)
glow.inputs["Emission Color"].default_value = (1, 1, 1, 1)


# --- the figure ------------------------------------------------------------------------------


def empty(name, parent=None, at=(0, 0, 0)):
    o = bpy.data.objects.new(name, None)
    scene.collection.objects.link(o)
    o.parent, o.location = parent, at
    return o


figure = empty("figure")
figure.rotation_euler.z = math.radians(HEADING)
joint = empty("joint", figure, NECK_JOINT)


def head(p):
    """An egg with the faint planes of a face, so the nod has a direction."""
    x, y, z = p
    q = (np.abs(x), y, z)
    egg = join(ellipsoid(p, (0, 0.16, 1.34), (0.83, 1.05, 1.06)), ellipsoid(p, (0, -0.24, 0.58), (0.58, 0.74, 0.80)), 0.8)
    d = join(egg, ellipsoid(p, (0, -0.80, -0.02), (0.26, 0.22, 0.20)), 0.45)  # chin
    d = join(d, capsule(p, (0, -0.86, 1.20), (0, -1.16, 0.66), 0.04, 0.12), 0.32)  # nose
    d = join(d, ellipsoid(q, (0.30, -0.78, 1.30), (0.34, 0.14, 0.08)), 0.35)  # brow
    d = cut(d, ellipsoid(q, (0.36, -1.16, 1.00), (0.27, 0.30, 0.20)), 0.42)  # hollow of the eye
    d = join(d, ellipsoid(p, (0, -0.93, 0.30), (0.24, 0.12, 0.09)), 0.22)  # mouth
    d = join(d, ellipsoid(q, (0.42, -0.56, 0.66), (0.20, 0.22, 0.20)), 0.40)  # cheekbone
    return egg * 0.5 + d * 0.5


def neck(p):
    return capsule(p, (0, 0.25, -1.2), (0, 0.08, 0.7), 0.58, 0.47)


def sweater(p):
    q = (np.abs(p[0]), p[1], p[2])
    d = join(ellipsoid(p, (0, 0.28, -2.7), (1.75, 1.05, 1.75)), capsule(q, (1.35, 0.3, -1.75), (2.0, 0.25, -3.4), 0.62, 0.55), 0.7)
    d = join(d, capsule(q, (0.3, 0.3, -1.05), (1.4, 0.3, -1.6), 0.42, 0.55), 0.6)
    ring_at = np.sqrt((np.sqrt(p[0] ** 2 + ((p[1] - 0.22) / 1.02) ** 2) - 0.72) ** 2 + (p[2] + 0.86 - 0.16 * p[1]) ** 2) - 0.15
    d = cut(d, capsule(p, (0, 0.22, -0.3), (0, 0.15, 0.5), 0.62, 0.8), 0.08)
    return join(d, ring_at, 0.06)


mesh("head", head, (-1.2, -1.6, -0.6), (1.2, 1.6, 2.7), 0.025, skin, joint)
mesh("neck", neck, (-1.6, -0.9, -2.0), (1.6, 1.4, 0.9), 0.03, skin, figure)
mesh("sweater", sweater, (-3.0, -1.4, -4.0), (3.0, 1.8, 0.2), 0.03, cloth, figure)


def place(o, m, at, turn=(0, 0, 0), bevel=0.0):
    o.data.materials.append(m)
    o.parent, o.location, o.rotation_euler = joint, at, turn
    if bevel:
        b = o.modifiers.new("bevel", "BEVEL")
        b.width, b.segments = bevel, 5
    for face in o.data.polygons:
        face.use_smooth = True
    return o


CUP_Z, CUP_Y = 0.92, 0.18
for side in (-1, 1):
    lie = (0, math.radians(90 * side), 0)
    bpy.ops.mesh.primitive_torus_add(major_radius=0.36, minor_radius=0.15, major_segments=96, minor_segments=24)
    place(bpy.context.object, cushion, (side * 0.88, CUP_Y, CUP_Z), lie)
    bpy.ops.mesh.primitive_cylinder_add(vertices=128, radius=0.50, depth=0.26)
    place(bpy.context.object, shell, (side * 1.10, CUP_Y, CUP_Z), lie, 0.07)
    bpy.ops.mesh.primitive_torus_add(major_radius=0.345, minor_radius=0.03, major_segments=128, minor_segments=16)
    place(bpy.context.object, ring, (side * 1.235, CUP_Y, CUP_Z), lie)
    bpy.ops.mesh.primitive_cylinder_add(vertices=48, radius=0.075, depth=0.5)
    place(bpy.context.object, steel, (side * 1.10, CUP_Y, CUP_Z + 0.62), (0, math.radians(-7 * side), 0), 0.02)


def band(name, m, rx, rz, width, thick, start):
    """A strap over the head: an arc in the xz plane, as wide as the curve is extruded."""
    curve = bpy.data.curves.new(name, "CURVE")
    curve.dimensions, curve.extrude, curve.bevel_depth, curve.bevel_resolution = "2D", width, thick, 4
    curve.fill_mode = "NONE"
    line = curve.splines.new("POLY")
    angles = np.linspace(math.radians(start), math.radians(180 - start), 90)
    line.points.add(len(angles) - 1)
    for point, a in zip(line.points, angles):
        point.co = (rx * math.cos(a), rz * math.sin(a), 0, 1)
    line.use_smooth = True
    curve.materials.append(m)
    o = bpy.data.objects.new(name, curve)
    scene.collection.objects.link(o)
    o.parent, o.location, o.rotation_euler = joint, (0, CUP_Y, CUP_Z), (math.radians(90), 0, 0)


band("band", shell, 1.13, 1.66, 0.13, 0.045, 24)
band("pad", cushion, 1.02, 1.55, 0.10, 0.06, 42)


# --- light and camera ------------------------------------------------------------------------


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
lens.lens = 36 * 30 / 5.4
camera.location = (0, -30, 2.2)
camera.rotation_euler = (Vector((0, 0, 0.32)) - camera.location).to_track_quat("-Z", "Y").to_euler()

r = scene.render
r.engine = "CYCLES"
r.film_transparent, r.use_persistent_data = True, True
r.resolution_x = r.resolution_y = SIZE
r.image_settings.file_format, r.image_settings.color_mode = "PNG", "RGBA"
scene.cycles.use_denoising, scene.cycles.max_bounces = True, 4


def shot(name, samples, lit):
    if os.path.exists(f"{out}/{name}.png"):
        return
    scene.view_settings.view_transform = "Standard" if lit else "AgX"
    glow.inputs["Emission Strength"].default_value = 9 if lit else 0
    background.inputs[1].default_value = 0 if lit else 0.10
    for light in lights:
        light.hide_render = lit
    for light in music:
        light.hide_render = not lit
    scene.cycles.samples = samples
    r.filepath = f"{out}/{name}.png"
    bpy.ops.render.render(write_still=True)


args = sys.argv[sys.argv.index("--") + 1 :]
out, test = args[0], "test" in args
os.makedirs(out, exist_ok=True)
if test:
    r.resolution_percentage = 75
for lit in (False, True):
    for step in (STEPS // 2,) if test else range(STEPS):
        angle = CHIN_UP + (CHIN_DOWN - CHIN_UP) * step / (STEPS - 1)
        joint.rotation_euler = Euler((math.radians(angle), 0, 0))
        shot(f"{'test-' if test else ''}{'l' if lit else 'b'}{step:02d}", 24 if test else 64, lit)
