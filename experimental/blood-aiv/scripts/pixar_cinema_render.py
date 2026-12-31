#!/usr/bin/env python3
"""
Pixar / Stylized 3D Cinema Renderer for Omega AIV DramaReelDoc IR.
Invoked headless via:
  blender --background --python scripts/pixar_cinema_render.py -- \
    <reel.json> --out-dir <dir> [--width W] [--height H] [--fps F] \
    [--samples N] [--sheet-only] [--contact-sheet <png>] [--audio <wav>] [--mp4 <mp4>]

Coordinate mapping from AIV (Y-up, +Z toward camera, +X right)
to Blender (Z-up, -Y toward camera, +X right), det = +1:
  (x, y, z)_aiv -> (x, -z, y)_bl
"""

import argparse
import json
import math
import os
import random
import subprocess
import sys
import time
from pathlib import Path

import bmesh
import bpy
from mathutils import Euler, Matrix, Vector

import glob

try:
    from PIL import Image, ImageDraw, ImageFont
except ImportError:
    for _sp in glob.glob("/opt/pyenv/versions/*/lib/python*/site-packages"):
        if _sp not in sys.path:
            sys.path.append(_sp)
    try:
        from PIL import Image, ImageDraw, ImageFont
    except ImportError:
        Image = None


def aiv_to_bl(v):
    return Vector((float(v[0]), -float(v[2]), float(v[1])))


def clamp(x, lo, hi):
    return max(lo, min(hi, x))


def lerp(a, b, t):
    return a + (b - a) * t


def lerp_vec(a, b, t):
    return [lerp(a[i], b[i], t) for i in range(3)]


def eval_ease(u, name):
    u = clamp(u, 0.0, 1.0)
    if name == "ease-in":
        return u * u
    if name == "ease-out":
        return 1.0 - (1.0 - u) * (1.0 - u)
    if name == "ease-in-out":
        return u * u * (3.0 - 2.0 * u)
    return u


def set_bsdf(bsdf, name, val):
    sock = bsdf.inputs.get(name)
    if sock is not None:
        sock.default_value = val


def make_mat(name, color=(0.5, 0.5, 0.5), roughness=0.5, metallic=0.0,
             sss=0.0, sss_scale=0.018, coat=0.0, coat_rough=0.08,
             sheen=0.0, emission=None, emission_strength=0.0, spec=0.5,
             noise_bump=0.0, noise_scale=28.0, wave_rough=False):
    if name in bpy.data.materials:
        return bpy.data.materials[name]
    mat = bpy.data.materials.new(name=name)
    mat.use_nodes = True
    nt = mat.node_tree
    nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    out.location = (600, 0)
    bsdf = nt.nodes.new("ShaderNodeBsdfPrincipled")
    bsdf.location = (260, 0)
    nt.links.new(bsdf.outputs["BSDF"], out.inputs["Surface"])

    set_bsdf(bsdf, "Base Color", (float(color[0]), float(color[1]), float(color[2]), 1.0))
    set_bsdf(bsdf, "Roughness", float(roughness))
    set_bsdf(bsdf, "Metallic", float(metallic))
    set_bsdf(bsdf, "Specular IOR Level", float(spec))
    if sss > 0.0:
        set_bsdf(bsdf, "Subsurface Weight", float(sss))
        set_bsdf(bsdf, "Subsurface Scale", float(sss_scale))
        set_bsdf(bsdf, "Subsurface Radius", (1.0, 0.36, 0.20))
    if coat > 0.0:
        set_bsdf(bsdf, "Coat Weight", float(coat))
        set_bsdf(bsdf, "Coat Roughness", float(coat_rough))
    if sheen > 0.0:
        set_bsdf(bsdf, "Sheen Weight", float(sheen))
        set_bsdf(bsdf, "Sheen Roughness", 0.55)
    if emission is not None and emission_strength > 0.0:
        set_bsdf(bsdf, "Emission Color", (float(emission[0]), float(emission[1]), float(emission[2]), 1.0))
        set_bsdf(bsdf, "Emission Strength", float(emission_strength))

    if noise_bump > 0.0:
        tc = nt.nodes.new("ShaderNodeTexCoord")
        tc.location = (-520, -220)
        noise = nt.nodes.new("ShaderNodeTexNoise")
        noise.location = (-280, -220)
        noise.inputs["Scale"].default_value = float(noise_scale)
        noise.inputs["Detail"].default_value = 5.0
        noise.inputs["Roughness"].default_value = 0.62
        nt.links.new(tc.outputs["Object"], noise.inputs["Vector"])
        bump = nt.nodes.new("ShaderNodeBump")
        bump.location = (0, -220)
        bump.inputs["Strength"].default_value = float(noise_bump)
        bump.inputs["Distance"].default_value = 0.008
        nt.links.new(noise.outputs["Fac"], bump.inputs["Height"])
        nt.links.new(bump.outputs["Normal"], bsdf.inputs["Normal"])

    if wave_rough:
        tc = nt.nodes.new("ShaderNodeTexCoord")
        tc.location = (-520, 220)
        n1 = nt.nodes.new("ShaderNodeTexNoise")
        n1.location = (-280, 220)
        n1.inputs["Scale"].default_value = 1.6
        n1.inputs["Detail"].default_value = 6.0
        n1.inputs["Roughness"].default_value = 0.58
        nt.links.new(tc.outputs["Object"], n1.inputs["Vector"])
        ramp = nt.nodes.new("ShaderNodeValToRGB")
        ramp.location = (-40, 220)
        ramp.color_ramp.elements[0].position = 0.42
        ramp.color_ramp.elements[0].color = (0.04, 0.04, 0.04, 1.0)
        ramp.color_ramp.elements[1].position = 0.60
        ramp.color_ramp.elements[1].color = (float(roughness), float(roughness), float(roughness), 1.0)
        nt.links.new(n1.outputs["Fac"], ramp.inputs["Fac"])
        nt.links.new(ramp.outputs["Color"], bsdf.inputs["Roughness"])

    return mat


def link_obj(obj, parent=None, coll=None):
    target_coll = coll or bpy.context.scene.collection
    if obj.name not in target_coll.objects:
        target_coll.objects.link(obj)
    if parent is not None:
        obj.parent = parent
    return obj


def new_empty(name, parent=None, loc=(0, 0, 0), rot=(0, 0, 0), coll=None):
    em = bpy.data.objects.new(name, None)
    em.location = loc
    em.rotation_euler = rot
    return link_obj(em, parent, coll)


def add_subsurf(obj, levels=2):
    mod = obj.modifiers.new("Subsurf", "SUBSURF")
    mod.levels = levels
    mod.render_levels = levels


def shade_smooth(obj):
    if obj.type == "MESH" and obj.data is not None:
        for poly in obj.data.polygons:
            poly.use_smooth = True


def create_mesh_obj(name, bm, mat=None, parent=None, loc=(0, 0, 0), rot=(0, 0, 0),
                    subsurf=0, coll=None):
    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    bm.free()
    obj = bpy.data.objects.new(name, mesh)
    obj.location = loc
    obj.rotation_euler = rot
    if mat is not None:
        obj.data.materials.append(mat)
    shade_smooth(obj)
    if subsurf > 0:
        add_subsurf(obj, subsurf)
    return link_obj(obj, parent, coll)


def bm_sphere(radius=1.0, segs=24, rings=16, scale=(1, 1, 1)):
    bm = bmesh.new()
    bmesh.ops.create_uvsphere(bm, u_segments=segs, v_segments=rings, radius=radius)
    bmesh.ops.scale(bm, vec=scale, verts=bm.verts)
    return bm


def bm_capsule(r0, r1, length, segs=18):
    """Vertical smooth rounded capsule centered at origin along Z (no subsurf cone pinching)."""
    bm = bmesh.new()
    half = max(0.001, length * 0.5)
    # Build profile rings from bottom pole through bottom hemisphere, shaft, top hemisphere, top pole
    rings = []
    # Bottom hemisphere (excluding south pole)
    for k in range(1, 5):
        phi = -math.pi * 0.5 + (math.pi * 0.5) * (k / 4.0)
        z = -half + math.sin(phi) * r0
        r = max(0.0008, math.cos(phi) * r0)
        ring = [bm.verts.new(Vector((math.cos(2.0 * math.pi * s / segs) * r,
                                     math.sin(2.0 * math.pi * s / segs) * r, z))) for s in range(segs)]
        rings.append(ring)
    # Mid-shaft ring for smooth taper
    rm = (r0 + r1) * 0.5
    rings.append([bm.verts.new(Vector((math.cos(2.0 * math.pi * s / segs) * rm,
                                       math.sin(2.0 * math.pi * s / segs) * rm, 0.0))) for s in range(segs)])
    # Top hemisphere (including equator)
    for k in range(0, 4):
        phi = (math.pi * 0.5) * (k / 4.0)
        z = half + math.sin(phi) * r1
        r = max(0.0008, math.cos(phi) * r1)
        ring = [bm.verts.new(Vector((math.cos(2.0 * math.pi * s / segs) * r,
                                     math.sin(2.0 * math.pi * s / segs) * r, z))) for s in range(segs)]
        rings.append(ring)
    for i in range(len(rings) - 1):
        ra, rb = rings[i], rings[i + 1]
        for s in range(segs):
            sn = (s + 1) % segs
            bm.faces.new((ra[s], ra[sn], rb[sn], rb[s]))
    sp = bm.verts.new(Vector((0.0, 0.0, -half - r0)))
    np_ = bm.verts.new(Vector((0.0, 0.0, half + r1)))
    for s in range(segs):
        sn = (s + 1) % segs
        bm.faces.new((rings[0][sn], rings[0][s], sp))
        bm.faces.new((rings[-1][s], rings[-1][sn], np_))
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    return bm


def bm_tube_curve(points, radii, segs=14, cap=True, closed=False):
    """Build a smooth lofted tube along a 3D polyline with varying radii."""
    bm = bmesh.new()
    rings = []
    n = len(points)
    for i in range(n):
        p = Vector(points[i])
        if closed:
            p_prev = Vector(points[(i - 1) % n])
            p_next = Vector(points[(i + 1) % n])
            t = (p_next - p_prev).normalized()
        elif i == 0:
            t = (Vector(points[1]) - p).normalized()
        elif i == n - 1:
            t = (p - Vector(points[i - 1])).normalized()
        else:
            t = (Vector(points[i + 1]) - Vector(points[i - 1])).normalized()
        if t.length < 1e-6:
            t = Vector((0, 0, 1))
        up = Vector((0, 1, 0)) if abs(t.y) < 0.9 else Vector((1, 0, 0))
        bx = t.cross(up).normalized()
        by = t.cross(bx).normalized()
        r = radii[i]
        ring = []
        for s in range(segs):
            ang = 2.0 * math.pi * s / segs
            v = p + bx * (math.cos(ang) * r) + by * (math.sin(ang) * r)
            ring.append(bm.verts.new(v))
        rings.append(ring)
    seg_count = n if closed else (n - 1)
    for i in range(seg_count):
        r0, r1 = rings[i], rings[(i + 1) % n]
        for s in range(segs):
            sn = (s + 1) % segs
            bm.faces.new((r0[s], r0[sn], r1[sn], r1[s]))
    if not closed and cap and len(rings) >= 2:
        bm.faces.new(list(reversed(rings[0])))
        bm.faces.new(rings[-1])
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    return bm


def bm_sculpted_head():
    """Pixar-proportioned stylized head: soft oval cranium, gentle cheeks, tapered chin."""
    bm = bmesh.new()
    bmesh.ops.create_uvsphere(bm, u_segments=32, v_segments=24, radius=0.118)
    for v in bm.verts:
        x, y, z = v.co.x, v.co.y, v.co.z
        # Elongate slightly vertically for appealing stylized head
        z *= 1.16
        # Taper chin smoothly toward bottom front (-Z)
        if z < 0.0:
            t = clamp(-z / 0.137, 0.0, 1.0)
            jaw_w = lerp(1.0, 0.64, t ** 1.35)
            x *= jaw_w
            if y < 0.0:
                y *= lerp(1.0, 0.88, t)
                # Subtle rounded chin forward projection
                if t > 0.68 and abs(x) < 0.05:
                    y -= 0.012 * (1.0 - abs(x) / 0.05) * math.sin((t - 0.68) / 0.32 * math.pi)
        # Soft apple cheeks at y < 0, z around -0.02..+0.02
        if y < -0.02:
            cheek_l = math.exp(-((x + 0.058) ** 2 + (z + 0.012) ** 2) / 0.0018)
            cheek_r = math.exp(-((x - 0.058) ** 2 + (z + 0.012) ** 2) / 0.0018)
            y -= 0.014 * (cheek_l + cheek_r)
            # Gentle eye socket recess so large Pixar eyes sit inside naturally
            sock_l = math.exp(-((x + 0.044) ** 2 + (z - 0.020) ** 2) / 0.0011)
            sock_r = math.exp(-((x - 0.044) ** 2 + (z - 0.020) ** 2) / 0.0011)
            y += 0.018 * (sock_l + sock_r)
        # Slight back-of-cranium fullness
        if y > 0.02 and z > -0.02:
            y *= 1.08
        v.co = Vector((x, y, z))
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    return bm


def bm_coat_body(bw=1.0):
    """Tailored knee-length trenchcoat silhouette: flared hem, nipped waist, broad shoulders."""
    bm = bmesh.new()
    # Profile heights from knee (0.46) to neck base (1.38)
    stations = [
        (0.46, 0.215 * bw, 0.165),
        (0.62, 0.185 * bw, 0.148),
        (0.78, 0.158 * bw, 0.132),
        (0.95, 0.138 * bw, 0.118),  # nipped waist
        (1.12, 0.160 * bw, 0.128),  # ribcage
        (1.26, 0.195 * bw, 0.122),  # chest
        (1.33, 0.210 * bw, 0.112),  # shoulder line
        (1.38, 0.095 * bw, 0.082),  # collar base
    ]
    segs = 28
    rings = []
    for z, rx, ry in stations:
        ring = []
        for s in range(segs):
            ang = 2.0 * math.pi * s / segs
            x = math.cos(ang) * rx
            y = math.sin(ang) * ry
            # Subtle vertical coat pleat wave at the hem
            if z < 0.72:
                pleat = 1.0 + 0.04 * math.cos(ang * 6.0) * ((0.72 - z) / 0.26)
                x *= pleat
                y *= pleat
            ring.append(bm.verts.new(Vector((x, y, z))))
        rings.append(ring)
    for i in range(len(rings) - 1):
        r0, r1 = rings[i], rings[i + 1]
        for s in range(segs):
            sn = (s + 1) % segs
            bm.faces.new((r0[s], r0[sn], r1[sn], r1[s]))
    bm.faces.new(list(reversed(rings[0])))
    bm.faces.new(rings[-1])
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    return bm


def build_eye(name, side, parent, iris_color, coll):
    """Expressive Pixar eye: sclera, iris+limbal ring, pupil, clearcoat cornea, curved eyelids/lashes."""
    sx = -1.0 if side == "L" else 1.0
    root = new_empty(f"{name}_eye_{side}", parent, loc=(sx * 0.042, -0.094, 0.020), coll=coll)
    mat_sclera = make_mat("eye_sclera", (0.94, 0.92, 0.90), roughness=0.14, coat=0.85, coat_rough=0.05, spec=0.6)
    mat_iris = make_mat(f"{name}_iris", iris_color, roughness=0.22, coat=1.0, coat_rough=0.04, spec=0.7)
    mat_limbal = make_mat(f"{name}_limbal", [c * 0.35 for c in iris_color], roughness=0.2, coat=1.0, coat_rough=0.04)
    mat_pupil = make_mat("eye_pupil", (0.015, 0.015, 0.02), roughness=0.06, coat=1.0, coat_rough=0.02)
    mat_lash = make_mat("eye_lash", (0.035, 0.028, 0.025), roughness=0.45, spec=0.3)

    create_mesh_obj(f"{name}_sclera_{side}", bm_sphere(0.025, 22, 16), mat_sclera, root, subsurf=1, coll=coll)
    # Limbal ring slightly proud of sclera front (-Y)
    create_mesh_obj(f"{name}_limbal_{side}", bm_sphere(0.0162, 20, 12, (1.0, 0.32, 1.0)), mat_limbal, root, loc=(0, -0.0212, 0), coll=coll)
    create_mesh_obj(f"{name}_iris_{side}", bm_sphere(0.0142, 20, 12, (1.0, 0.30, 1.0)), mat_iris, root, loc=(0, -0.0222, 0), coll=coll)
    create_mesh_obj(f"{name}_pupil_{side}", bm_sphere(0.0080, 16, 10, (1.0, 0.28, 1.0)), mat_pupil, root, loc=(0, -0.0242, 0), coll=coll)

    # Upper eyelid + dark lash arch
    lid_pivot = new_empty(f"{name}_lid_{side}", root, loc=(0, 0, 0), coll=coll)
    pts = []
    rads = []
    for k in range(9):
        t = k / 8.0
        ang = lerp(-0.62, 0.62, t) * math.pi * 0.55
        px = math.sin(ang) * 0.0265
        py = -math.cos(ang) * 0.0265
        pz = 0.012 + 0.0075 * math.cos((t - 0.5) * math.pi)
        pts.append((px, py, pz))
        rads.append(0.0036 if 0 < k < 8 else 0.0018)
    create_mesh_obj(f"{name}_lash_{side}", bm_tube_curve(pts, rads, 10), mat_lash, lid_pivot, subsurf=1, coll=coll)
    return {"root": root, "lid": lid_pivot}


def build_hair(name, style, hair_color, coat_color, parent, coll):
    mat_hair = make_mat(f"{name}_hair", hair_color, roughness=0.52, spec=0.42, sheen=0.58,
                        coat=0.06, coat_rough=0.38, noise_bump=0.05, noise_scale=48.0)
    if style == "hood":
        mat_hood = make_mat(f"{name}_hood", [c * 0.85 for c in coat_color], roughness=0.72, sheen=0.65,
                            noise_bump=0.08, noise_scale=55.0)
        create_mesh_obj(f"{name}_hood_dome", bm_sphere(0.144, 24, 18, (1.02, 0.96, 1.08)), mat_hood,
                        parent, loc=(0, 0.048, 0.032), subsurf=1, coll=coll)
        return

    # Hairline dome pushed cleanly behind forehead/eyes (-Y is front!)
    create_mesh_obj(f"{name}_hair_cap", bm_sphere(0.124, 26, 18, (1.03, 0.94, 1.00)), mat_hair,
                    parent, loc=(0, 0.046, 0.056), subsurf=1, coll=coll)

    if style == "long":
        # Swept side-parted Pixar bangs framing only the upper hairline above brows
        bang_l = [(-0.010, -0.082, 0.132), (-0.058, -0.072, 0.118), (-0.098, -0.038, 0.082), (-0.116, 0.008, 0.025)]
        bang_r = [(0.006, -0.082, 0.134), (0.056, -0.072, 0.120), (0.098, -0.038, 0.084), (0.118, 0.008, 0.028)]
        create_mesh_obj(f"{name}_bang_l", bm_tube_curve(bang_l, [0.022, 0.024, 0.022, 0.016], 12), mat_hair, parent, subsurf=1, coll=coll)
        create_mesh_obj(f"{name}_bang_r", bm_tube_curve(bang_r, [0.020, 0.022, 0.021, 0.016], 12), mat_hair, parent, subsurf=1, coll=coll)
        # Flowing long locks cascading cleanly behind temples down past shoulders
        for sx in (-1.0, 1.0):
            for idx, (yo, zo, rad) in enumerate([(0.028, 0.06, 0.032), (0.064, 0.05, 0.040), (0.098, 0.04, 0.044)]):
                pts = [
                    (sx * (0.106 - idx * 0.018), yo, zo),
                    (sx * (0.124 - idx * 0.022), yo + 0.022, -0.06),
                    (sx * (0.132 - idx * 0.024), yo + 0.046, -0.18),
                    (sx * (0.142 - idx * 0.026), yo + 0.058, -0.30),
                ]
                create_mesh_obj(f"{name}_lock_{sx}_{idx}", bm_tube_curve(pts, [rad, rad * 1.04, rad * 0.90, rad * 0.52], 12),
                                mat_hair, parent, subsurf=1, coll=coll)
        # Lush back curtain
        back_pts = [(0.0, 0.098, 0.075), (0.0, 0.122, -0.05), (0.0, 0.134, -0.19), (0.0, 0.140, -0.30)]
        create_mesh_obj(f"{name}_back_hair", bm_tube_curve(back_pts, [0.086, 0.098, 0.090, 0.058], 14),
                        mat_hair, parent, subsurf=1, coll=coll)
    elif style == "bob":
        for sx in (-1.0, 1.0):
            pts = [(sx * 0.108, 0.032, 0.055), (sx * 0.124, 0.036, -0.03), (sx * 0.108, 0.032, -0.11)]
            create_mesh_obj(f"{name}_bob_{sx}", bm_tube_curve(pts, [0.034, 0.040, 0.026], 12), mat_hair, parent, subsurf=1, coll=coll)
    else:
        # Stylized short swept hair with charismatic romantic forelock perched on top hairline
        quiff = [(-0.072, -0.048, 0.124), (-0.014, -0.084, 0.146), (0.050, -0.070, 0.140), (0.092, -0.028, 0.114)]
        create_mesh_obj(f"{name}_quiff", bm_tube_curve(quiff, [0.022, 0.032, 0.028, 0.018], 12), mat_hair, parent, subsurf=1, coll=coll)
        for sx in (-1.0, 1.0):
            side_pts = [(sx * 0.104, 0.028, 0.086), (sx * 0.116, 0.040, 0.024), (sx * 0.106, 0.046, -0.032)]
            create_mesh_obj(f"{name}_side_{sx}", bm_tube_curve(side_pts, [0.026, 0.028, 0.018], 10), mat_hair, parent, subsurf=1, coll=coll)


def build_actor_rig(actor, coll):
    aid = actor["id"]
    hs = float(actor["height_scale"])
    build = actor["build"]
    bw = 1.12 if build == "broad" else (0.90 if build == "slim" else 1.0)

    skin_c = actor["skin_color"]
    coat_c = actor["coat_color"]
    accent_c = actor["accent_color"]
    hair_c = actor["hair_color"]
    eye_c = actor["eye_color"]

    mat_skin = make_mat(f"{aid}_skin", skin_c, roughness=0.42, sss=0.42, sss_scale=0.022, spec=0.48)
    mat_coat = make_mat(f"{aid}_coat", coat_c, roughness=0.72, sheen=0.70, spec=0.35, noise_bump=0.05, noise_scale=70.0)
    mat_coat_dk = make_mat(f"{aid}_coat_dk", [c * 0.68 for c in coat_c], roughness=0.74, sheen=0.65, noise_bump=0.05, noise_scale=70.0)
    mat_scarf = make_mat(f"{aid}_scarf", accent_c, roughness=0.78, sheen=0.85, noise_bump=0.11, noise_scale=95.0)
    mat_hair = make_mat(f"{aid}_hair_brow", hair_c, roughness=0.36, spec=0.55)
    mat_lip = make_mat(f"{aid}_lip", [min(1.0, skin_c[0] * 0.88 + 0.14), skin_c[1] * 0.56, skin_c[2] * 0.54], roughness=0.34, coat=0.42, coat_rough=0.22)
    mat_boot = make_mat(f"{aid}_boot", (0.04, 0.038, 0.045), roughness=0.28, coat=0.45, coat_rough=0.18)
    mat_btn = make_mat("metal_button", (0.72, 0.58, 0.34), roughness=0.24, metallic=0.92)

    root = new_empty(f"actor_{aid}", loc=(0, 0, 0), coll=coll)
    root.scale = (hs, hs, hs)

    # Legs & boots
    legs = {}
    for side, sx in (("L", -1.0), ("R", 1.0)):
        hip = new_empty(f"{aid}_hip_{side}", root, loc=(sx * 0.088 * bw, 0.0, 0.58), coll=coll)
        create_mesh_obj(f"{aid}_thigh_{side}", bm_capsule(0.052 * bw, 0.062 * bw, 0.28), mat_coat_dk, hip, loc=(0, 0, -0.15), subsurf=1, coll=coll)
        knee = new_empty(f"{aid}_knee_{side}", hip, loc=(0, 0, -0.30), coll=coll)
        create_mesh_obj(f"{aid}_knee_j_{side}", bm_sphere(0.052 * bw, 12, 10), mat_coat_dk, knee, subsurf=1, coll=coll)
        create_mesh_obj(f"{aid}_shin_{side}", bm_capsule(0.044 * bw, 0.052 * bw, 0.24), mat_coat_dk, knee, loc=(0, 0, -0.13), subsurf=1, coll=coll)
        create_mesh_obj(f"{aid}_boot_{side}", bm_sphere(0.052, 16, 12, (0.95, 1.85, 0.68)), mat_boot, knee, loc=(0, -0.042, -0.265), subsurf=1, coll=coll)
        legs[side] = {"hip": hip, "knee": knee}

    # Tailored trenchcoat body, lapels, collar, buttons
    torso = new_empty(f"{aid}_torso", root, loc=(0, 0, 0), coll=coll)
    create_mesh_obj(f"{aid}_coat", bm_coat_body(bw), mat_coat, torso, subsurf=1, coll=coll)
    # Center front lapel V & placket
    for sx in (-1.0, 1.0):
        lapel = [(sx * 0.025, -0.118, 1.15), (sx * 0.062, -0.128, 1.29), (sx * 0.095, -0.072, 1.38)]
        create_mesh_obj(f"{aid}_lapel_{sx}", bm_tube_curve(lapel, [0.016, 0.024, 0.022], 10), mat_coat_dk, torso, subsurf=1, coll=coll)
    # Coat collar band
    collar = [(-0.092, 0.028, 1.39), (-0.062, 0.082, 1.41), (0.0, 0.096, 1.41), (0.062, 0.082, 1.41), (0.092, 0.028, 1.39)]
    create_mesh_obj(f"{aid}_collar", bm_tube_curve(collar, [0.028, 0.032, 0.034, 0.032, 0.028], 10), mat_coat_dk, torso, subsurf=1, coll=coll)
    # Brass trenchcoat buttons
    for bz in (0.98, 1.09, 1.20):
        for sx in (-1.0, 1.0):
            create_mesh_obj(f"{aid}_btn_{bz}_{sx}", bm_sphere(0.010, 10, 8, (1.0, 0.45, 1.0)), mat_btn, torso,
                            loc=(sx * 0.038, -0.128, bz), coll=coll)

    # Seamless closed knit scarf draped cleanly around neck & flowing down front
    scarf_ring = []
    for k in range(16):
        ang = 2.0 * math.pi * k / 16.0
        scarf_ring.append((math.sin(ang) * 0.112 * bw, -math.cos(ang) * 0.116, 1.372 + 0.014 * math.cos(ang * 2.0)))
    create_mesh_obj(f"{aid}_scarf_wrap", bm_tube_curve(scarf_ring, [0.036] * len(scarf_ring), 12, cap=False, closed=True), mat_scarf, torso, subsurf=1, coll=coll)
    scarf_tail = new_empty(f"{aid}_scarf_tail", torso, loc=(0.062 * bw, -0.118, 1.355), coll=coll)
    tail_pts = [(0.0, -0.010, 0.0), (0.022, -0.034, -0.11), (0.032, -0.030, -0.24), (0.048, -0.042, -0.34)]
    create_mesh_obj(f"{aid}_scarf_drape", bm_tube_curve(tail_pts, [0.032, 0.030, 0.026, 0.020], 10), mat_scarf, scarf_tail, subsurf=1, coll=coll)

    # Articulated arms & hands (rounded capsules + seamless elbow sphere joints)
    arms = {}
    for side, sx in (("L", -1.0), ("R", 1.0)):
        sh = new_empty(f"{aid}_sh_{side}", torso, loc=(sx * 0.188 * bw, 0.0, 1.305), coll=coll)
        create_mesh_obj(f"{aid}_sh_cap_{side}", bm_sphere(0.047 * bw, 14, 12), mat_coat, sh, subsurf=1, coll=coll)
        create_mesh_obj(f"{aid}_uarm_{side}", bm_capsule(0.044 * bw, 0.052 * bw, 0.21), mat_coat, sh, loc=(0, 0, -0.125), subsurf=1, coll=coll)
        elb = new_empty(f"{aid}_elb_{side}", sh, loc=(0, 0, -0.25), coll=coll)
        create_mesh_obj(f"{aid}_elb_j_{side}", bm_sphere(0.044 * bw, 12, 10), mat_coat, elb, subsurf=1, coll=coll)
        create_mesh_obj(f"{aid}_farm_{side}", bm_capsule(0.036 * bw, 0.042 * bw, 0.19), mat_coat, elb, loc=(0, 0, -0.11), subsurf=1, coll=coll)
        create_mesh_obj(f"{aid}_cuff_{side}", bm_capsule(0.038 * bw, 0.040 * bw, 0.032), mat_coat_dk, elb, loc=(0, 0, -0.22), subsurf=1, coll=coll)
        hand = create_mesh_obj(f"{aid}_hand_{side}", bm_sphere(0.034, 14, 10, (0.85, 0.72, 1.25)), mat_skin, elb, loc=(0, -0.005, -0.268), subsurf=1, coll=coll)
        arms[side] = {"sh": sh, "elb": elb, "hand": hand}

    # Neck & Pixar stylized head
    create_mesh_obj(f"{aid}_neck", bm_capsule(0.046, 0.042, 0.14), mat_skin, torso, loc=(0, 0.0, 1.425), subsurf=1, coll=coll)
    head = new_empty(f"{aid}_head", torso, loc=(0, -0.005, 1.565), coll=coll)
    create_mesh_obj(f"{aid}_cranium", bm_sculpted_head(), mat_skin, head, subsurf=2, coll=coll)

    # Stylized side ears
    for sx in (-1.0, 1.0):
        create_mesh_obj(f"{aid}_ear_{sx}", bm_sphere(0.026, 12, 10, (0.48, 0.75, 1.15)), mat_skin, head,
                        loc=(sx * 0.114, 0.008, -0.004), subsurf=1, coll=coll)

    # Delicate sculpted nose
    nose_pts = [(0.0, -0.105, 0.016), (0.0, -0.124, -0.012), (0.0, -0.126, -0.022), (0.0, -0.112, -0.030)]
    create_mesh_obj(f"{aid}_nose", bm_tube_curve(nose_pts, [0.008, 0.011, 0.013, 0.009], 10), mat_skin, head, subsurf=1, coll=coll)

    # Expressive Pixar eyes
    eye_l = build_eye(aid, "L", head, eye_c, coll)
    eye_r = build_eye(aid, "R", head, eye_c, coll)

    # Arched tapered eyebrows
    brows = {}
    for side, sx in (("L", -1.0), ("R", 1.0)):
        bp = new_empty(f"{aid}_brow_{side}", head, loc=(sx * 0.042, -0.105, 0.056), coll=coll)
        pts = [(sx * -0.026, -0.004, 0.0), (sx * 0.0, -0.008, 0.008), (sx * 0.026, 0.006, -0.002)]
        create_mesh_obj(f"{aid}_brow_m_{side}", bm_tube_curve(pts, [0.0075, 0.0065, 0.0038], 8), mat_hair, bp, subsurf=1, coll=coll)
        brows[side] = bp

    # Sculpted curved lips (upper & lower, animate for smile/sad/speech)
    mouth_root = new_empty(f"{aid}_mouth", head, loc=(0, -0.106, -0.062), coll=coll)
    upper_pts = [(-0.028, 0.010, 0.0), (-0.012, -0.004, 0.0055), (0.0, -0.006, 0.0032), (0.012, -0.004, 0.0055), (0.028, 0.010, 0.0)]
    lower_pts = [(-0.026, 0.010, -0.002), (-0.011, -0.004, -0.0075), (0.0, -0.006, -0.0088), (0.011, -0.004, -0.0075), (0.026, 0.010, -0.002)]
    u_lip = create_mesh_obj(f"{aid}_ulip", bm_tube_curve(upper_pts, [0.0032, 0.0052, 0.0056, 0.0052, 0.0032], 10), mat_lip, mouth_root, subsurf=1, coll=coll)
    l_lip = create_mesh_obj(f"{aid}_llip", bm_tube_curve(lower_pts, [0.0030, 0.0058, 0.0064, 0.0058, 0.0030], 10), mat_lip, mouth_root, subsurf=1, coll=coll)

    # Layered Pixar hair / hood
    build_hair(aid, actor["hair_style"], hair_c, coat_c, head, coll)

    return {
        "root": root,
        "torso": torso,
        "head": head,
        "arms": arms,
        "legs": legs,
        "scarf_tail": scarf_tail,
        "eyes": (eye_l, eye_r),
        "brows": brows,
        "mouth": mouth_root,
        "u_lip": u_lip,
        "l_lip": l_lip,
    }


def apply_actor_pose(rig, blk, shot_dur, local_t, global_t, dialogue_active):
    u = 0.0 if shot_dur <= 1e-6 else clamp(local_t / shot_dur, 0.0, 1.0)
    e = eval_ease(u, blk["ease"])
    pos = lerp_vec(blk["pos_start"], blk["pos_end"], e)
    yaw_deg = lerp(blk["yaw_start_deg"], blk["yaw_end_deg"], e)
    breath = math.sin(global_t * 2.0) * 0.006
    pose = blk["pose"]

    stride = math.sin(global_t * 5.8) * 0.34 if pose == "walk" else 0.0
    bob = abs(math.cos(global_t * 5.8)) * 0.022 if pose == "walk" else 0.0

    bl_pos = aiv_to_bl(pos)
    rig["root"].location = (bl_pos.x, bl_pos.y, bl_pos.z)
    rig["root"].rotation_euler = (0.0, 0.0, math.radians(yaw_deg))
    rig["torso"].location = (0.0, 0.0, bob + breath)
    rig["torso"].rotation_euler = (0.0, 0.0, 0.0)
    rig["scarf_tail"].rotation_euler = (math.radians(4.0) * math.sin(global_t * 3.1),
                                         math.radians(6.0) * math.sin(global_t * 2.4 + yaw_deg * 0.02),
                                         0.0)

    # Legs (negative X rotation swings -Z forward toward -Y; positive bends knee backward)
    rig["legs"]["L"]["hip"].rotation_euler = (-stride, 0.0, 0.0)
    rig["legs"]["R"]["hip"].rotation_euler = (stride, 0.0, 0.0)
    rig["legs"]["L"]["knee"].rotation_euler = (max(0.0, stride) * 0.50, 0.0, 0.0)
    rig["legs"]["R"]["knee"].rotation_euler = (max(0.0, -stride) * 0.50, 0.0, 0.0)

    # Arms (negative X rotation swings -Z FORWARD toward -Y!)
    l_sh, l_elb = (-0.06, 0.08), (-0.18, 0.0, 0.0)
    r_sh, r_elb = (-0.06, -0.08), (-0.18, 0.0, 0.0)
    if pose == "walk":
        l_sh = (stride * 0.65 - 0.06, 0.08)
        r_sh = (-stride * 0.65 - 0.06, -0.08)
        l_elb = (-0.28, 0.0, 0.0)
        r_elb = (-0.28, 0.0, 0.0)
    elif pose == "reach":
        # Romantic gentle reach FORWARD with soft bent elbows meeting near center
        l_sh = (-1.18, -0.06)
        l_elb = (-0.26, 0.0, 0.08)
        r_sh = (-1.12, 0.06)
        r_elb = (-0.22, 0.0, -0.08)
    elif pose == "turn_reveal":
        l_sh = (-0.38, 0.12)
        l_elb = (-0.65, 0.0, 0.18)
        r_sh = (-0.16, -0.10)
        r_elb = (-0.30, 0.0, -0.10)
    elif pose == "confront":
        l_sh = (-0.52, 0.16)
        l_elb = (-0.45, 0.0, 0.14)
        r_sh = (-0.58, -0.16)
        r_elb = (-0.42, 0.0, -0.14)

    rig["arms"]["L"]["sh"].rotation_euler = (l_sh[0], l_sh[1], 0.0)
    rig["arms"]["L"]["elb"].rotation_euler = l_elb
    rig["arms"]["R"]["sh"].rotation_euler = (r_sh[0], r_sh[1], 0.0)
    rig["arms"]["R"]["elb"].rotation_euler = r_elb

    # Head rotation (+pitch looks down toward floor in AIV; in BL -X pitches down)
    head_yaw = math.radians(blk.get("head_yaw_deg", 0.0))
    head_pitch = -math.radians(blk.get("head_pitch_deg", 0.0))
    rig["head"].rotation_euler = (head_pitch, 0.0, head_yaw)

    # Blink every ~3.4s
    bp = global_t % 3.4
    blink = 1.0 if (3.18 < bp < 3.30) else 0.0
    expr = blk["expression"]
    lid_rot = 0.24 * blink
    if expr == "sad":
        lid_rot = max(lid_rot, 0.10)
        rig["brows"]["L"].rotation_euler = (0.0, math.radians(-18.0), 0.0)
        rig["brows"]["R"].rotation_euler = (0.0, math.radians(18.0), 0.0)
        rig["brows"]["L"].location.z = 0.060
        rig["brows"]["R"].location.z = 0.060
        rig["mouth"].rotation_euler = (math.radians(-6.0), 0.0, 0.0)
        rig["u_lip"].location.z = -0.002
        rig["l_lip"].location.z = -0.003
    elif expr == "smirk":
        rig["brows"]["L"].rotation_euler = (0.0, math.radians(-6.0), 0.0)
        rig["brows"]["R"].rotation_euler = (0.0, math.radians(10.0), 0.0)
        rig["brows"]["L"].location.z = 0.062
        rig["brows"]["R"].location.z = 0.065
        # Warm gentle smile!
        rig["mouth"].rotation_euler = (math.radians(16.0), math.radians(-4.0), 0.0)
        rig["u_lip"].location.z = 0.002
        rig["l_lip"].location.z = -0.001
    elif expr == "angry":
        rig["brows"]["L"].rotation_euler = (0.0, math.radians(20.0), 0.0)
        rig["brows"]["R"].rotation_euler = (0.0, math.radians(-20.0), 0.0)
        rig["brows"]["L"].location.z = 0.052
        rig["brows"]["R"].location.z = 0.052
        rig["mouth"].rotation_euler = (math.radians(-8.0), 0.0, 0.0)
    elif expr == "determined":
        rig["brows"]["L"].rotation_euler = (0.0, math.radians(10.0), 0.0)
        rig["brows"]["R"].rotation_euler = (0.0, math.radians(-10.0), 0.0)
        rig["brows"]["L"].location.z = 0.056
        rig["brows"]["R"].location.z = 0.056
        rig["mouth"].rotation_euler = (0.0, 0.0, 0.0)
    else:
        rig["brows"]["L"].rotation_euler = (0.0, math.radians(-4.0), 0.0)
        rig["brows"]["R"].rotation_euler = (0.0, math.radians(4.0), 0.0)
        rig["brows"]["L"].location.z = 0.058
        rig["brows"]["R"].location.z = 0.058
        rig["mouth"].rotation_euler = (math.radians(6.0), 0.0, 0.0)

    rig["eyes"][0]["lid"].rotation_euler = (-lid_rot, 0.0, 0.0)
    rig["eyes"][1]["lid"].rotation_euler = (-lid_rot, 0.0, 0.0)

    # Lip-sync speaking motion
    talk = (0.5 + 0.5 * math.sin(global_t * 14.5)) * 0.0055 if (blk.get("speaking") and dialogue_active) else 0.0
    rig["l_lip"].location.z = -0.001 - talk


def build_environment(location, coll):
    """Build rich architectural Pixar set per location."""
    objs = []
    if location in ("harbor_pier", "golden_balcony"):
        # Wet wooden pier planks with rain puddles
        mat_wood = make_mat(f"{location}_wood", (0.14, 0.095, 0.068), roughness=0.42,
                            coat=0.62, coat_rough=0.06, noise_bump=0.09, noise_scale=22.0, wave_rough=True)
        mat_iron = make_mat(f"{location}_iron", (0.045, 0.048, 0.058), roughness=0.36, metallic=0.82)
        mat_rail = make_mat(f"{location}_rail", (0.18, 0.12, 0.085), roughness=0.48, coat=0.42, coat_rough=0.14)
        mat_globe = make_mat(f"{location}_globe", (1.0, 0.85, 0.62), roughness=0.25,
                             emission=(1.0, 0.72, 0.36), emission_strength=9.0)
        mat_water = make_mat(f"{location}_water", (0.025, 0.045, 0.085), roughness=0.09,
                             coat=1.0, coat_rough=0.03, spec=0.8, noise_bump=0.11, noise_scale=4.5)

        # Individual bevelled pier deck planks along X (y from -1.8 to +2.8 in BL)
        for i in range(18):
            py = -1.7 + i * 0.28
            bm = bmesh.new()
            bmesh.ops.create_cube(bm, size=1.0)
            bmesh.ops.scale(bm, vec=(11.0, 0.265, 0.08), verts=bm.verts)
            bmesh.ops.bevel(bm, geom=bm.edges, offset=0.008, segments=2, affect='EDGES', clamp_overlap=True)
            objs.append(create_mesh_obj(f"plank_{i}", bm, mat_wood, loc=(0, py, -0.04), coll=coll))

        # Ornate railing behind actors (y = +1.72 in BL)
        objs.append(create_mesh_obj("rail_top", bm_capsule(0.042, 0.042, 10.6), mat_rail,
                                    loc=(0, 1.72, 0.98), rot=(0, math.pi * 0.5, 0), coll=coll))
        objs.append(create_mesh_obj("rail_mid", bm_capsule(0.026, 0.026, 10.6), mat_iron,
                                    loc=(0, 1.72, 0.20), rot=(0, math.pi * 0.5, 0), coll=coll))
        for bx in [x * 0.44 for x in range(-11, 12)]:
            is_post = (abs(bx) < 0.01 or abs(abs(bx) - 1.76) < 0.05 or abs(abs(bx) - 3.52) < 0.05)
            r = 0.052 if is_post else 0.018
            m = mat_rail if is_post else mat_iron
            objs.append(create_mesh_obj(f"bal_{bx:.2f}", bm_capsule(r, r * 0.9, 1.0), m,
                                        loc=(bx, 1.72, 0.50), coll=coll))

        # Vintage harbor streetlamps flanking the frame
        for lx in (-1.76, 1.76):
            objs.append(create_mesh_obj(f"lamp_post_{lx}", bm_capsule(0.036, 0.052, 2.35), mat_iron,
                                        loc=(lx, 1.72, 1.25), coll=coll))
            objs.append(create_mesh_obj(f"lamp_globe_{lx}", bm_sphere(0.16, 20, 14), mat_globe,
                                        loc=(lx, 1.72, 2.52), subsurf=1, coll=coll))
            ld = bpy.data.lights.new(f"lamp_pt_{lx}", "POINT")
            ld.energy = 110.0
            ld.color = (1.0, 0.72, 0.38)
            ld.shadow_soft_size = 0.28
            lo = bpy.data.objects.new(f"lamp_pt_{lx}", ld)
            lo.location = (lx, 1.55, 2.48)
            objs.append(link_obj(lo, coll=coll))

        # Shimmering dark twilight ocean plane
        bm = bmesh.new()
        bmesh.ops.create_grid(bm, x_segments=16, y_segments=16, size=42.0)
        objs.append(create_mesh_obj("ocean", bm, mat_water, loc=(0, 38.0, -0.55), coll=coll))

        # Distant harbor silhouette buildings + lit twilight windows + creamy bokeh orbs
        mat_sil = make_mat("harbor_sil", (0.032, 0.046, 0.092), roughness=0.92)
        mat_win_w = make_mat("harbor_win_w", (1.0, 0.80, 0.48), emission=(1.0, 0.72, 0.36), emission_strength=5.5)
        mat_win_c = make_mat("harbor_win_c", (0.65, 0.82, 1.0), emission=(0.52, 0.74, 1.0), emission_strength=4.2)
        rng = random.Random(42)
        for bi in range(14):
            bw = rng.uniform(2.2, 4.8)
            bh = rng.uniform(3.2, 8.8)
            bx = -18.0 + bi * 2.8 + rng.uniform(-0.6, 0.6)
            by = rng.uniform(26.0, 36.0)
            bm = bmesh.new()
            bmesh.ops.create_cube(bm, size=1.0)
            bmesh.ops.scale(bm, vec=(bw, 2.4, bh), verts=bm.verts)
            objs.append(create_mesh_obj(f"bldg_{bi}", bm, mat_sil, loc=(bx, by, bh * 0.5 - 0.6), coll=coll))
            # Sprinkle warm/cool distant apartment windows on the front face (-Y)
            for row in range(int(bh * 0.8)):
                for col in range(3):
                    if rng.random() < 0.42:
                        wx = bx + (col - 1) * (bw * 0.28) + rng.uniform(-0.12, 0.12)
                        wz = 0.2 + row * 1.05
                        if wz < bh - 1.1:
                            wbm = bmesh.new()
                            bmesh.ops.create_cube(wbm, size=1.0)
                            bmesh.ops.scale(wbm, vec=(0.24, 0.06, 0.32), verts=wbm.verts)
                            wm = mat_win_w if rng.random() < 0.72 else mat_win_c
                            objs.append(create_mesh_obj(f"win_{bi}_{row}_{col}", wbm, wm, loc=(wx, by - 1.24, wz), coll=coll))

        bokeh_warm = make_mat("bokeh_warm", (1.0, 0.80, 0.48), emission=(1.0, 0.72, 0.34), emission_strength=8.5)
        bokeh_cool = make_mat("bokeh_cool", (0.58, 0.78, 1.0), emission=(0.45, 0.72, 1.0), emission_strength=6.5)
        for oi in range(22):
            ox = rng.uniform(-10.0, 10.0)
            oy = rng.uniform(14.0, 25.0)
            oz = rng.uniform(0.7, 5.2)
            rad = rng.uniform(0.09, 0.19)
            m = bokeh_warm if (oi % 3 != 0) else bokeh_cool
            objs.append(create_mesh_obj(f"bokeh_{oi}", bm_sphere(rad, 10, 8), m, loc=(ox, oy, oz), coll=coll))
    else:
        # Wet neon rooftop / studio
        mat_floor = make_mat("roof_floor", (0.045, 0.052, 0.072), roughness=0.38,
                             coat=0.72, coat_rough=0.05, noise_bump=0.06, noise_scale=18.0, wave_rough=True)
        bm = bmesh.new()
        bmesh.ops.create_grid(bm, x_segments=4, y_segments=4, size=14.0)
        objs.append(create_mesh_obj("roof_floor", bm, mat_floor, loc=(0, 0, 0), coll=coll))

        mat_cy = make_mat("neon_cy", (0.15, 0.90, 1.0), emission=(0.12, 0.88, 1.0), emission_strength=12.0)
        mat_pk = make_mat("neon_pk", (1.0, 0.22, 0.56), emission=(1.0, 0.16, 0.52), emission_strength=12.0)
        objs.append(create_mesh_obj("neon_l", bm_capsule(0.06, 0.06, 3.8), mat_cy, loc=(-2.1, 2.5, 1.9), coll=coll))
        objs.append(create_mesh_obj("neon_r", bm_capsule(0.06, 0.06, 3.8), mat_pk, loc=(2.1, 2.5, 1.9), coll=coll))

    return objs


def build_props(props, coll):
    objs = []
    for prop in props:
        pid = prop["id"]
        pos = aiv_to_bl(prop["position"])
        sz = prop["size"]
        mdef = prop["material"]
        if prop["kind"] == "sphere":
            em = mdef["emission"] if mdef["kind"] == "emissive" else None
            em_s = max(em) * 2.2 if em else 0.0
            mat = make_mat(f"prop_{pid}", mdef["albedo"], roughness=mdef["roughness"],
                           emission=(em[0] / max(em), em[1] / max(em), em[2] / max(em)) if (em and max(em) > 0) else None,
                           emission_strength=em_s)
            objs.append(create_mesh_obj(f"prop_{pid}", bm_sphere(sz[0], 20, 14), mat, loc=pos, subsurf=1, coll=coll))
            if em and max(em) > 0.5:
                ld = bpy.data.lights.new(f"prop_lt_{pid}", "POINT")
                ld.energy = 68.0
                ld.color = (em[0] / max(em), em[1] / max(em), em[2] / max(em))
                ld.shadow_soft_size = 0.16
                lo = bpy.data.objects.new(f"prop_lt_{pid}", ld)
                lo.location = pos
                objs.append(link_obj(lo, coll=coll))
        else:
            mat = make_mat(f"prop_{pid}", mdef["albedo"], roughness=mdef["roughness"],
                           metallic=0.78 if mdef["kind"] == "metal" else 0.0)
            bm = bmesh.new()
            bmesh.ops.create_cube(bm, size=1.0)
            bmesh.ops.scale(bm, vec=(sz[0] * 2.0, sz[2] * 2.0, sz[1] * 2.0), verts=bm.verts)
            bmesh.ops.bevel(bm, geom=bm.edges, offset=0.012, segments=2, affect='EDGES', clamp_overlap=True)
            objs.append(create_mesh_obj(f"prop_{pid}", bm, mat, loc=pos, coll=coll))
    return objs


def build_rain(density, coll):
    if density <= 0.05:
        return []
    mat_rain = make_mat("rain_streak", (0.82, 0.90, 1.0), roughness=0.05,
                        emission=(0.68, 0.78, 0.96), emission_strength=0.65)
    rng = random.Random(77)
    count = int(clamp(density * 56, 12, 64))
    objs = []
    for i in range(count):
        rx = rng.uniform(-2.6, 2.6)
        ry = rng.uniform(0.4, 4.8)  # Behind actors / away from close-up lens
        rz = rng.uniform(0.2, 3.6)
        o = create_mesh_obj(f"rain_{i}", bm_capsule(0.0014, 0.0008, rng.uniform(0.24, 0.38), segs=6),
                            mat_rain, loc=(rx, ry, rz), rot=(0.0, math.radians(6.5), 0.0), coll=coll)
        objs.append((o, rz, rng.uniform(3.8, 5.4)))
    return objs


def setup_world_sky(scene, shot_atm):
    world = scene.world or bpy.data.worlds.new("World")
    scene.world = world
    world.use_nodes = True
    nt = world.node_tree
    nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputWorld")
    out.location = (600, 0)
    bg = nt.nodes.new("ShaderNodeBackground")
    bg.location = (320, 0)
    bg.inputs["Strength"].default_value = 0.85

    tc = nt.nodes.new("ShaderNodeTexCoord")
    tc.location = (-520, 0)
    sep = nt.nodes.new("ShaderNodeSeparateXYZ")
    sep.location = (-300, 0)
    ramp = nt.nodes.new("ShaderNodeValToRGB")
    ramp.location = (-40, 0)
    e0 = ramp.color_ramp.elements[0]
    e0.position = 0.02
    # Warm golden horizon glow transitioning into velvet twilight indigo zenith
    e0.color = (0.72, 0.36, 0.19, 1.0)
    e1 = ramp.color_ramp.elements[1]
    e1.position = 0.42
    e1.color = (0.045, 0.075, 0.18, 1.0)

    nt.links.new(tc.outputs["Generated"], sep.inputs["Vector"])
    nt.links.new(sep.outputs["Z"], ramp.inputs["Fac"])
    nt.links.new(ramp.outputs["Color"], bg.inputs["Color"])
    nt.links.new(bg.outputs["Background"], out.inputs["Surface"])


def setup_3point_lights(cam_pos_bl, target_bl, atm, coll):
    # Soft warm key sculpting face from ~40 deg front-right/left
    kd = aiv_to_bl(atm["key_light_dir"]).normalized()
    key_pos = target_bl + Vector((kd.x * 2.8, -abs(kd.y) * 2.2 - 1.8, max(2.2, kd.z * 2.6 + 1.8)))
    key_data = bpy.data.lights.new("key_area", "AREA")
    key_data.shape = "DISK"
    key_data.size = 1.6
    key_data.energy = 115.0
    kc = atm["key_light_color"]
    km = max(1.0, max(kc))
    key_data.color = (kc[0] / km, kc[1] / km, kc[2] / km)
    key_obj = bpy.data.objects.new("key_area", key_data)
    key_obj.location = key_pos
    key_obj.rotation_euler = (target_bl - key_pos).to_track_quat("-Z", "Y").to_euler()
    link_obj(key_obj, coll=coll)

    # Cool twilight rim light separating hair & shoulders
    rim_pos = target_bl + Vector((-0.8, 3.0, 2.5))
    rim_data = bpy.data.lights.new("rim_area", "AREA")
    rim_data.shape = "RECTANGLE"
    rim_data.size = 2.6
    rim_data.size_y = 1.2
    rim_data.energy = 140.0
    rc = atm["rim_light_color"]
    rm = max(1.0, max(rc))
    rim_data.color = (rc[0] / rm, rc[1] / rm, rc[2] / rm)
    rim_obj = bpy.data.objects.new("rim_area", rim_data)
    rim_obj.location = rim_pos
    rim_obj.rotation_euler = (target_bl - rim_pos).to_track_quat("-Z", "Y").to_euler()
    link_obj(rim_obj, coll=coll)

    # Soft cool bounce fill near camera so shadow side retains rich skin tone
    fill_pos = cam_pos_bl + Vector((-1.4, -0.4, 0.5))
    fill_data = bpy.data.lights.new("fill_area", "AREA")
    fill_data.shape = "DISK"
    fill_data.size = 2.4
    fill_data.energy = 26.0
    fill_data.color = (0.68, 0.78, 1.0)
    fill_obj = bpy.data.objects.new("fill_area", fill_data)
    fill_obj.location = fill_pos
    fill_obj.rotation_euler = (target_bl - fill_pos).to_track_quat("-Z", "Y").to_euler()
    link_obj(fill_obj, coll=coll)


def configure_cycles(scene, width, height, samples, exposure_linear):
    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.samples = int(samples)
    scene.cycles.use_adaptive_sampling = True
    scene.cycles.adaptive_threshold = 0.05
    denoisers = [i.identifier for i in scene.cycles.bl_rna.properties["denoiser"].enum_items]
    if "OPENIMAGEDENOISE" in denoisers:
        scene.cycles.use_denoising = True
        scene.cycles.denoiser = "OPENIMAGEDENOISE"
        scene.cycles.denoising_input_passes = "RGB_ALBEDO_NORMAL"
    else:
        scene.cycles.use_denoising = False
    scene.render.use_persistent_data = True
    scene.cycles.max_bounces = 2
    scene.cycles.diffuse_bounces = 1
    scene.cycles.glossy_bounces = 1
    scene.cycles.transmission_bounces = 1
    scene.cycles.transparent_max_bounces = 2
    scene.cycles.sample_clamp_indirect = 8.0

    scene.render.resolution_x = int(width)
    scene.render.resolution_y = int(height)
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = "PNG"
    scene.render.image_settings.color_mode = "RGB"

    try:
        scene.view_settings.view_transform = "AgX"
    except Exception:
        try:
            scene.view_settings.view_transform = "Filmic"
        except Exception:
            pass
    try:
        scene.view_settings.look = "AgX - Punchy"
    except Exception:
        try:
            scene.view_settings.look = "None"
        except Exception:
            pass
    scene.view_settings.exposure = clamp(math.log2(max(0.15, exposure_linear)), -1.6, 1.2)

    # Subtle Pixar compositor bloom (FOG_GLOW) + light firefly despeckle
    scene.use_nodes = True
    nt = scene.node_tree
    if nt is not None and not nt.nodes.get("PixarGlare"):
        nt.nodes.clear()
        rl = nt.nodes.new("CompositorNodeRLayers")
        rl.location = (-400, 0)
        ds = nt.nodes.new("CompositorNodeDespeckle")
        ds.location = (-160, 0)
        ds.threshold = 0.35
        ds.threshold_neighbor = 0.25
        gl = nt.nodes.new("CompositorNodeGlare")
        gl.name = "PixarGlare"
        gl.location = (80, 0)
        gl.glare_type = "FOG_GLOW"
        gl.quality = "MEDIUM"
        gl.threshold = 1.05
        gl.size = 7
        gl.mix = -0.35
        comp = nt.nodes.new("CompositorNodeComposite")
        comp.location = (360, 0)
        nt.links.new(rl.outputs["Image"], ds.inputs["Image"])
        nt.links.new(ds.outputs["Image"], gl.inputs["Image"])
        nt.links.new(gl.outputs["Image"], comp.inputs["Image"])


def clear_collection(coll):
    for obj in list(coll.objects):
        bpy.data.objects.remove(obj, do_unlink=True)


def load_font(size, bold=True):
    candidates = [
        "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf" if bold else "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf" if bold else "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ]
    for p in candidates:
        if os.path.exists(p):
            try:
                return ImageFont.truetype(p, size, layout_engine=ImageFont.Layout.BASIC)
            except Exception:
                return ImageFont.truetype(p, size)
    return ImageFont.load_default()


def overlay_graphics(img_path, reel, shot, local_t):
    if Image is None or not os.path.exists(img_path):
        return
    im = Image.open(img_path).convert("RGBA")
    w, h = im.size
    ov = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    dr = ImageDraw.Draw(ov)

    # Letterbox bars
    lb_h = int(round(h * float(reel.get("letterbox", 0.0))))
    if lb_h > 0:
        dr.rectangle([0, 0, w, lb_h], fill=(0, 0, 0, 255))
        dr.rectangle([0, h - lb_h, w, h], fill=(0, 0, 0, 255))

    # Title card (hook / cliffhanger)
    tc = shot.get("title_card")
    if tc and tc["start_sec"] <= local_t <= tc["end_sec"]:
        fi = clamp((local_t - tc["start_sec"]) / 0.25, 0.0, 1.0)
        fo = clamp((tc["end_sec"] - local_t) / 0.25, 0.0, 1.0)
        alpha = fi * fo
        f_head = load_font(max(18, int(w * 0.072)), bold=True)
        f_sub = load_font(max(11, int(w * 0.036)), bold=True)
        head = tc["headline"]
        sub = tc.get("subline", "")
        hb = dr.textbbox((0, 0), head, font=f_head)
        hw, hh = hb[2] - hb[0], hb[3] - hb[1]
        sb = dr.textbbox((0, 0), sub, font=f_sub) if sub else (0, 0, 0, 0)
        sw, sh_h = sb[2] - sb[0], sb[3] - sb[1]
        pad_x, pad_y = int(w * 0.05), int(h * 0.018)
        box_w = max(hw, sw) + pad_x * 2
        box_h = hh + (sh_h + 10 if sub else 0) + pad_y * 2
        bx = (w - box_w) // 2
        by = int(h * (0.14 if tc.get("style") == "cliffhanger" else 0.11))
        dr.rounded_rectangle([bx, by, bx + box_w, by + box_h], radius=16,
                             fill=(10, 12, 20, int(152 * alpha)),
                             outline=(255, 212, 118, int(110 * alpha)), width=2)
        hx = (w - hw) // 2
        hy = by + pad_y - hb[1]
        dr.text((hx + 2, hy + 2), head, font=f_head, fill=(0, 0, 0, int(160 * alpha)))
        dr.text((hx, hy), head, font=f_head, fill=(255, 246, 224, int(255 * alpha)))
        if sub:
            sx = (w - sw) // 2
            sy = by + pad_y + hh + 10 - sb[1]
            dr.text((sx + 1, sy + 1), sub, font=f_sub, fill=(0, 0, 0, int(150 * alpha)))
            dr.text((sx, sy), sub, font=f_sub, fill=(255, 202, 92, int(245 * alpha)))

    # Kinetic Reels karaoke caption
    if reel.get("caption_style", "reels_bold") != "none":
        for cue in shot.get("dialogue", []):
            if cue["start_sec"] <= local_t <= cue["end_sec"]:
                dur = max(0.05, cue["end_sec"] - cue["start_sec"])
                prog = clamp((local_t - cue["start_sec"]) / dur, 0.0, 1.0)
                fi = clamp((local_t - cue["start_sec"]) / 0.14, 0.0, 1.0)
                fo = clamp((cue["end_sec"] - local_t) / 0.14, 0.0, 1.0)
                alpha = fi * fo
                words = [wd for wd in cue["text"].split(" ") if wd]
                active_idx = min(len(words) - 1, int(prog * len(words))) if words else 0

                f_cap = load_font(max(14, int(w * 0.048)), bold=True)
                f_spk = load_font(max(10, int(w * 0.028)), bold=True)
                max_w = int(w * 0.80)
                # Wrap words into lines
                lines = []
                cur = []
                for wi, wd in enumerate(words):
                    test_txt = " ".join([cw[1] for cw in cur] + [wd])
                    tb = dr.textbbox((0, 0), test_txt, font=f_cap)
                    if cur and (tb[2] - tb[0]) > max_w:
                        lines.append(cur)
                        cur = [(wi, wd)]
                    else:
                        cur.append((wi, wd))
                if cur:
                    lines.append(cur)

                line_h = int(f_cap.size * 1.28)
                sp_w = dr.textbbox((0, 0), " ", font=f_cap)[2]
                max_lw = 0
                for ln in lines:
                    tb = dr.textbbox((0, 0), " ".join([x[1] for x in ln]), font=f_cap)
                    max_lw = max(max_lw, tb[2] - tb[0])
                box_w = max_lw + 32
                box_h = len(lines) * line_h + 20
                bx = (w - box_w) // 2
                by = int(h * 0.78) - box_h // 2
                dr.rounded_rectangle([bx, by, bx + box_w, by + box_h], radius=14,
                                     fill=(12, 14, 22, int(186 * alpha)))

                # Speaker pill badge
                spk = cue["speaker"]
                sb = dr.textbbox((0, 0), spk, font=f_spk)
                sw, sh_h = sb[2] - sb[0], sb[3] - sb[1]
                px0 = (w - sw - 20) // 2
                py0 = by - sh_h - 14
                dr.rounded_rectangle([px0, py0, px0 + sw + 20, py0 + sh_h + 10], radius=10,
                                     fill=(216, 48, 72, int(235 * alpha)))
                dr.text((px0 + 10, py0 + 5 - sb[1]), spk, font=f_spk, fill=(255, 255, 255, int(255 * alpha)))

                for li, ln in enumerate(lines):
                    full_txt = " ".join([x[1] for x in ln])
                    ltb = dr.textbbox((0, 0), full_txt, font=f_cap)
                    cx = (w - (ltb[2] - ltb[0])) // 2
                    cy = by + 10 + li * line_h
                    for wi, wd in ln:
                        wb = dr.textbbox((0, 0), wd, font=f_cap)
                        col = (255, 210, 76, int(255 * alpha)) if wi == active_idx else (255, 252, 246, int(255 * alpha))
                        dr.text((cx + 2, cy + 2), wd, font=f_cap, fill=(0, 0, 0, int(180 * alpha)))
                        dr.text((cx, cy), wd, font=f_cap, fill=col)
                        cx += (wb[2] - wb[0]) + sp_w

    out = Image.alpha_composite(im, ov).convert("RGB")
    out.save(img_path, "PNG")


def build_contact_sheet(paths, out_path):
    if Image is None or not paths:
        return
    imgs = [Image.open(p).convert("RGB") for p in paths]
    tw, th = imgs[0].size
    pad = 12
    sheet = Image.new("RGB", (len(imgs) * tw + (len(imgs) + 1) * pad, th + 2 * pad), (10, 12, 16))
    for i, im in enumerate(imgs):
        sheet.paste(im, (pad + i * (tw + pad), pad))
    sheet.save(out_path, "PNG")


def blend_images(path_a, path_b, u, out_path):
    if Image is None:
        return
    a = Image.open(path_a).convert("RGB")
    b = Image.open(path_b).convert("RGB")
    Image.blend(a, b, clamp(u, 0.0, 1.0)).save(out_path, "PNG")


def render_frame_to_path(scene, shot, actors_map, actors_rigs, env_coll, rain_objs,
                         shot_dur, local_t, global_t, width, height, samples, out_path, reel):
    u = 0.0 if shot_dur <= 1e-6 else clamp(local_t / shot_dur, 0.0, 1.0)
    cam_cfg = shot["camera"]
    ce = eval_ease(u, cam_cfg["ease"])
    cam_pos = aiv_to_bl(lerp_vec(cam_cfg["pos_start"], cam_cfg["pos_end"], ce))
    cam_tgt = aiv_to_bl(lerp_vec(cam_cfg["target_start"], cam_cfg["target_end"], ce))
    fov = lerp(cam_cfg["fov_start"], cam_cfg["fov_end"], ce)
    roll = math.radians(lerp(cam_cfg["roll_start_deg"], cam_cfg["roll_end_deg"], ce))
    focus = max(0.3, lerp(cam_cfg["focus_start"], cam_cfg["focus_end"], ce))
    shake = float(cam_cfg.get("shake", 0.0))
    if shake > 0.0:
        sx = (math.sin(global_t * 3.1) * 0.6 + math.sin(global_t * 7.7) * 0.4) * shake
        sz = (math.cos(global_t * 2.7) * 0.6 + math.sin(global_t * 6.3) * 0.4) * shake
        cam_tgt += Vector((sx * 0.35, 0.0, sz * 0.25))

    cam_obj = scene.camera
    cam_obj.location = cam_pos
    quat = (cam_tgt - cam_pos).to_track_quat("-Z", "Y")
    eul = quat.to_euler()
    eul.rotate_axis("Z", roll)
    cam_obj.rotation_euler = eul
    cam_data = cam_obj.data
    cam_data.sensor_fit = "VERTICAL"
    cam_data.sensor_height = 24.0
    cam_data.lens = (cam_data.sensor_height * 0.5) / math.tan(math.radians(clamp(fov, 10.0, 120.0)) * 0.5)
    ap = float(cam_cfg.get("aperture", 0.04))
    cam_data.dof.use_dof = ap > 0.005
    cam_data.dof.focus_distance = focus
    cam_data.dof.aperture_fstop = clamp(0.11 / max(ap, 0.01), 1.8, 8.0)
    cam_data.dof.aperture_blades = 6

    # Toggle active actors & pose them
    blocked = {b["actor_id"]: b for b in shot["cast_blocking"]}
    dlg_active = any(c["start_sec"] <= local_t <= c["end_sec"] for c in shot.get("dialogue", []))
    for aid, rig in actors_rigs.items():
        active = aid in blocked
        for obj in [rig["root"]] + list(rig["root"].children_recursive):
            obj.hide_render = not active
        if active:
            apply_actor_pose(rig, blocked[aid], shot_dur, local_t, global_t, dlg_active)

    # Animate rain streaks downward wrapping smoothly
    for o, z0, speed in rain_objs:
        o.location.z = ((z0 - global_t * speed) % 3.4) + 0.15

    configure_cycles(scene, width, height, samples, float(shot["atmosphere"]["exposure"]))
    scene.render.filepath = str(out_path)
    bpy.ops.render.render(write_still=True)


def parse_args():
    argv = sys.argv
    if "--" in argv:
        argv = argv[argv.index("--") + 1:]
    else:
        argv = []
    ap = argparse.ArgumentParser()
    ap.add_argument("reel_json")
    ap.add_argument("--out-dir", required=True)
    ap.add_argument("--width", type=int, default=432)
    ap.add_argument("--height", type=int, default=768)
    ap.add_argument("--fps", type=int, default=24)
    ap.add_argument("--samples", type=int, default=20)
    ap.add_argument("--sheet-only", action="store_true")
    ap.add_argument("--contact-sheet", default="")
    ap.add_argument("--audio", default="")
    ap.add_argument("--mp4", default="")
    return ap.parse_args(argv)


def main():
    args = parse_args()
    out_dir = Path(args.out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    with open(args.reel_json, "r", encoding="utf-8") as f:
        reel = json.load(f)

    # Reset scene cleanly
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    cam_data = bpy.data.cameras.new("Camera")
    cam_obj = bpy.data.objects.new("Camera", cam_data)
    scene.collection.objects.link(cam_obj)
    scene.camera = cam_obj

    cast_coll = bpy.data.collections.new("Cast")
    scene.collection.children.link(cast_coll)
    env_coll = bpy.data.collections.new("Env")
    scene.collection.children.link(env_coll)
    light_coll = bpy.data.collections.new("Lights")
    scene.collection.children.link(light_coll)

    actors_map = {a["id"]: a for a in reel["actors"]}
    actors_rigs = {a["id"]: build_actor_rig(a, cast_coll) for a in reel["actors"]}

    shots = reel["shots"]
    current_loc = None
    current_shot_idx = None
    rain_objs = []

    def prepare_shot(si):
        nonlocal current_loc, current_shot_idx, rain_objs
        sh = shots[si]
        if current_loc != sh["location"]:
            clear_collection(env_coll)
            build_environment(sh["location"], env_coll)
            current_loc = sh["location"]
        if current_shot_idx != si:
            # Rebuild per-shot props, lights, world sky, rain
            for o in list(env_coll.objects):
                if o.name.startswith("prop_") or o.name.startswith("rain_"):
                    bpy.data.objects.remove(o, do_unlink=True)
            build_props(sh.get("props", []), env_coll)
            rain_objs = build_rain(float(sh["atmosphere"].get("rain_density", 0.0)), env_coll)
            clear_collection(light_coll)
            c0 = aiv_to_bl(sh["camera"]["pos_start"])
            t0 = aiv_to_bl(sh["camera"]["target_start"])
            setup_3point_lights(c0, t0, sh["atmosphere"], light_coll)
            setup_world_sky(scene, sh["atmosphere"])
            current_shot_idx = si

    # 1. Render keyframe stills & contact sheet
    sheet_paths = []
    t_acc = 0.0
    t_start = time.time()
    for si, sh in enumerate(shots):
        prepare_shot(si)
        sample_lt = sh["duration_sec"] * 0.45
        if sh.get("dialogue"):
            c0 = sh["dialogue"][0]
            sample_lt = c0["start_sec"] + (c0["end_sec"] - c0["start_sec"]) * 0.35
        kf_path = out_dir / f"shot_{si:04d}_{sh['id']}.png"
        t0 = time.time()
        render_frame_to_path(scene, sh, actors_map, actors_rigs, env_coll, rain_objs,
                             sh["duration_sec"], sample_lt, t_acc + sample_lt,
                             args.width, args.height, args.samples, kf_path, reel)
        overlay_graphics(str(kf_path), reel, sh, sample_lt)
        print(f"rendered keyframe {kf_path} ({args.width}x{args.height}, spp={args.samples}, {time.time()-t0:.2f}s)", flush=True)
        sheet_paths.append(str(kf_path))
        t_acc += sh["duration_sec"]

    if args.contact_sheet:
        build_contact_sheet(sheet_paths, args.contact_sheet)
        print(f"wrote contact sheet {args.contact_sheet}", flush=True)

    print(f"keyframes total elapsed: {time.time()-t_start:.2f}s", flush=True)
    if args.sheet_only:
        return

    # 2. Render full animation sequence with shot transitions
    total_sec = sum(sh["duration_sec"] for sh in shots)
    total_frames = max(1, int(round(total_sec * args.fps)))
    shot_starts = []
    acc = 0.0
    for sh in shots:
        shot_starts.append((acc, acc + sh["duration_sec"]))
        acc += sh["duration_sec"]

    print(f"rendering {total_frames} frames ({args.width}x{args.height}, {args.fps} fps, {args.samples} spp)...", flush=True)
    import shutil
    last_shot_raw = out_dir / "_last_shot_raw.png"
    prev_si = -1
    last_raw_copy = out_dir / "_curr_raw.png"
    t_anim = time.time()
    for f in range(total_frames):
        gt = f / float(args.fps)
        si = len(shots) - 1
        for i, (s0, s1) in enumerate(shot_starts):
            if gt < s1:
                si = i
                break
        if prev_si != -1 and si != prev_si and last_raw_copy.exists():
            shutil.copyfile(str(last_raw_copy), str(last_shot_raw))
        sh = shots[si]
        lt = clamp(gt - shot_starts[si][0], 0.0, sh["duration_sec"])
        frame_path = out_dir / f"frame_{f:04d}.png"
        if os.environ.get("PIXAR_RESUME") == "1" and frame_path.exists() and frame_path.stat().st_size > 10000:
            prev_si = si
            continue
        prepare_shot(si)
        render_frame_to_path(scene, sh, actors_map, actors_rigs, env_coll, rain_objs,
                             sh["duration_sec"], lt, gt, args.width, args.height, args.samples, frame_path, reel)
        shutil.copyfile(str(frame_path), str(last_raw_copy))

        tr_kind = sh.get("transition_in", "cut")
        tr_sec = float(sh.get("transition_sec", 0.0))
        if si > 0 and tr_sec > 0.01 and lt < tr_sec and tr_kind == "dissolve" and last_shot_raw.exists():
            blend_images(str(last_shot_raw), str(frame_path), lt / tr_sec, str(frame_path))
        elif si > 0 and tr_sec > 0.01 and lt < tr_sec and tr_kind == "dip_black" and Image is not None:
            im = Image.open(str(frame_path)).convert("RGB")
            black = Image.new("RGB", im.size, (0, 0, 0))
            Image.blend(black, im, lt / tr_sec).save(str(frame_path), "PNG")

        overlay_graphics(str(frame_path), reel, sh, lt)
        prev_si = si
        if f % 12 == 0 or f == total_frames - 1:
            elapsed = time.time() - t_anim
            rate = (f + 1) / max(0.01, elapsed)
            print(f"  frame {f+1}/{total_frames} ({elapsed:.1f}s elapsed, {1.0/rate:.2f}s/frame)", flush=True)

    for tmp_p in (last_shot_raw, last_raw_copy):
        if tmp_p.exists():
            tmp_p.unlink()

    if args.mp4:
        cmd = [
            "ffmpeg", "-y",
            "-framerate", str(args.fps),
            "-i", str(out_dir / "frame_%04d.png"),
        ]
        if args.audio and os.path.exists(args.audio):
            cmd += ["-i", args.audio, "-c:a", "aac", "-b:a", "192k", "-shortest"]
        cmd += ["-vf", "hqdn3d=3.5:2.5:5:4,fps=24",
                "-c:v", "libx264", "-preset", "medium", "-crf", "17",
                "-pix_fmt", "yuv420p", "-movflags", "+faststart", args.mp4]
        subprocess.run(cmd, check=True)
        print(f"encoded MP4 {args.mp4}", flush=True)


if __name__ == "__main__":
    main()
