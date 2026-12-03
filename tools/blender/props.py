"""Terrive 소품 모델을 코드로 만들어 .glb로 내보낸다 (우리 오리지널 에셋).

실행:  blender --background --factory-startup --python tools/blender/props.py -- assets/models

규칙 (엔진이 읽는 방식):
- 단위는 미터, 원점은 바닥 가운데. Blender는 Z가 위, 내보내면 Y가 위가 된다.
- 재질은 기본 색만 쓴다 (툰 셰이더가 명암과 외곽선을 입힌다).
- 물체 이름에 "light"가 들어가면 밤에 불이 켜진다, "window"는 밤에 일부 창문만 켜진다,
  "noline"이 들어가면 외곽선을 그리지 않는다.
"""

import math
import os
import sys

import bpy
import bmesh


def out_dir():
    argv = sys.argv
    args = argv[argv.index("--") + 1:] if "--" in argv else []
    return os.path.abspath(args[0] if args else "assets/models")


def clear():
    bpy.ops.wm.read_factory_settings(use_empty=True)


_materials = {}


def material(name, rgb):
    """기본 색 재질 (선형 RGB)"""
    if name in _materials:
        return _materials[name]
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    bsdf = m.node_tree.nodes.get("Principled BSDF")
    bsdf.inputs["Base Color"].default_value = (*rgb, 1.0)
    bsdf.inputs["Roughness"].default_value = 0.8
    _materials[name] = m
    return m


def finish(obj, mat, bevel=0.0, segments=2, smooth_angle=35.0):
    """재질을 입히고 모서리를 둥글게, 부드러운 면은 매끄럽게"""
    obj.data.materials.clear()
    obj.data.materials.append(mat)
    if bevel > 0.0:
        mod = obj.modifiers.new("bevel", "BEVEL")
        mod.width = bevel
        mod.segments = segments
        mod.limit_method = "ANGLE"
    bpy.context.view_layer.objects.active = obj
    obj.select_set(True)
    try:
        bpy.ops.object.shade_smooth_by_angle(angle=math.radians(smooth_angle))
    except Exception:
        bpy.ops.object.shade_smooth()
    obj.select_set(False)
    return obj


def cylinder(name, radius, depth, z, verts=16, top_radius=None):
    if top_radius is None:
        bpy.ops.mesh.primitive_cylinder_add(vertices=verts, radius=radius, depth=depth,
                                            location=(0, 0, z + depth / 2))
    else:
        bpy.ops.mesh.primitive_cone_add(vertices=verts, radius1=radius, radius2=top_radius,
                                        depth=depth, location=(0, 0, z + depth / 2))
    obj = bpy.context.active_object
    obj.name = name
    return obj


def box(name, size, location):
    bpy.ops.mesh.primitive_cube_add(size=1.0, location=location)
    obj = bpy.context.active_object
    obj.scale = size
    bpy.ops.object.transform_apply(scale=True)
    obj.name = name
    return obj


def sphere(name, radius, location, segments=16, rings=10):
    bpy.ops.mesh.primitive_uv_sphere_add(segments=segments, ring_count=rings, radius=radius,
                                         location=location)
    obj = bpy.context.active_object
    obj.name = name
    return obj


def export(path):
    bpy.ops.export_scene.gltf(
        filepath=path,
        export_format="GLB",
        export_apply=True,
        export_yup=True,
        export_normals=True,
        export_texcoords=False,
        export_materials="EXPORT",
        export_cameras=False,
        export_lights=False,
        export_animations=False,
    )
    print(f"[props] {path}")


# ---------------------------------------------------------------- 가로등

def street_lamp():
    """동화 마을 가로등: 둥근 받침, 가늘어지는 기둥, 장식 고리, 육각 등롱, 뾰족 지붕"""
    clear()
    iron = material("iron", (0.10, 0.12, 0.16))
    gold = material("brass", (0.75, 0.55, 0.20))
    glass = material("glass", (1.00, 0.88, 0.55))

    finish(cylinder("base", 0.28, 0.12, 0.0, verts=20), iron, bevel=0.03)
    finish(cylinder("base_step", 0.20, 0.18, 0.12, verts=20, top_radius=0.12), iron, bevel=0.02)
    finish(cylinder("pole", 0.075, 2.9, 0.30, verts=14, top_radius=0.055), iron)
    for z in (0.95, 3.05):
        bpy.ops.mesh.primitive_torus_add(major_radius=0.085, minor_radius=0.025,
                                         major_segments=20, minor_segments=8,
                                         location=(0, 0, z))
        bpy.context.active_object.name = "ring"
        finish(bpy.context.active_object, gold, smooth_angle=80)
    # 등롱 받침 (위로 넓어지는 접시)
    finish(cylinder("cup", 0.07, 0.14, 3.18, verts=12, top_radius=0.2), iron, bevel=0.01)
    # 빛나는 유리 (육각기둥)
    glass_obj = cylinder("lamp_light", 0.22, 0.46, 3.32, verts=6, top_radius=0.26)
    finish(glass_obj, glass, smooth_angle=10)
    # 유리 모서리의 철제 살
    for i in range(6):
        a = math.tau * i / 6
        x, y = math.cos(a) * 0.245, math.sin(a) * 0.245
        box("frame", (0.035, 0.035, 0.5), (x, y, 3.55))
        obj = bpy.context.active_object
        obj.rotation_euler = (0, 0, a)
        finish(obj, iron)
    # 지붕: 육각 뿔과 꼭대기 구슬
    finish(cylinder("roof", 0.34, 0.3, 3.78, verts=6, top_radius=0.02), iron, bevel=0.015)
    finish(sphere("finial", 0.05, (0, 0, 4.12), segments=10, rings=6), gold, smooth_angle=80)
    return "street_lamp.glb"


def main():
    out = out_dir()
    os.makedirs(out, exist_ok=True)
    for build in (street_lamp,):
        name = build()
        export(os.path.join(out, name))


main()
