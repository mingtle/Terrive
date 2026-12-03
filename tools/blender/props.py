"""Terrive 소품 모델을 코드로 만들어 .glb로 내보낸다 (우리 오리지널 에셋).

실행:  blender --background --factory-startup --python tools/blender/props.py -- assets/models

규칙 (엔진이 읽는 방식):
- 단위는 미터, 원점은 바닥 가운데. Blender는 Z가 위, 내보내면 Y가 위가 된다.
- 재질은 기본 색만 쓴다 (툰 셰이더가 명암과 외곽선을 입힌다).
- 물체 이름에 "light"가 들어가면 밤에 불이 켜진다, "window"는 밤에 일부 창문만 켜진다,
  "noline"이 들어가면 외곽선을 그리지 않는다, "tint"는 게임이 색을 바꿔 칠한다(의자 천 등).
- 가구는 게임의 자리 크기(가로 x 세로)에 딱 맞게 만든다. 앞쪽은 게임의 +Z (Blender의 -Y).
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


_materials = {}


def clear():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    _materials.clear()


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


def half_disc(name, radius, thickness, location, verts=16):
    """아래로 늘어진 반원판 (앞을 보고 선다): 차양 끝 물결 장식"""
    bm = bmesh.new()
    pts = [(math.cos(math.pi + math.pi * i / verts) * radius,
            math.sin(math.pi + math.pi * i / verts) * radius) for i in range(verts + 1)]
    front = [bm.verts.new((x, -thickness / 2, z)) for x, z in pts]
    back = [bm.verts.new((x, thickness / 2, z)) for x, z in pts]
    bm.faces.new(front[::-1])
    bm.faces.new(back)
    for i in range(verts):
        bm.faces.new((front[i], front[i + 1], back[i + 1], back[i]))
    bm.faces.new((front[-1], front[0], back[0], back[-1]))
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    bm.free()
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.collection.objects.link(obj)
    obj.location = location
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


# ---------------------------------------------------------------- 게임 좌표 도우미
# 게임 좌표 (x 오른쪽, y 위, z 앞) → Blender (x, -z, y)

def g(x, y, z):
    return (x, -z, y)


def gbox(name, center, size, mat, bevel=0.0, segments=2):
    """게임 좌표의 중심과 크기(x, y, z)로 상자"""
    sx, sy, sz = size
    obj = box(name, (sx, sz, sy), g(*center))
    b = min(bevel, sx * 0.45, sy * 0.45, sz * 0.45)
    return finish(obj, mat, bevel=b, segments=segments)


def gcyl(name, x, y0, z, radius, height, mat, verts=16, top_radius=None, bevel=0.0):
    """게임 좌표 (x, z) 위, 높이 y0부터 세운 원기둥"""
    obj = cylinder(name, radius, height, y0, verts=verts, top_radius=top_radius)
    obj.location.x = x
    obj.location.y = -z
    return finish(obj, mat, bevel=bevel)


def glying(name, center, radius, length, axis, mat, verts=16):
    """눕힌 원기둥: axis 'x'면 좌우로, 'z'면 앞뒤로 눕는다"""
    bpy.ops.mesh.primitive_cylinder_add(vertices=verts, radius=radius, depth=length,
                                        location=g(*center))
    obj = bpy.context.active_object
    obj.name = name
    obj.rotation_euler = (0, math.pi / 2, 0) if axis == "x" else (math.pi / 2, 0, 0)
    return finish(obj, mat)


def gball(name, center, radius, mat, scale=(1, 1, 1), segments=16, rings=10):
    obj = sphere(name, radius, g(*center), segments=segments, rings=rings)
    sx, sy, sz = scale
    obj.scale = (sx, sz, sy)
    return finish(obj, mat, smooth_angle=80)


# 게임 scenery.rs와 같은 색
WOOD = (0.62, 0.42, 0.26)
WOOD_DARK = (0.42, 0.27, 0.16)
DESK = (0.95, 0.88, 0.75)
DESK_LEG = (0.40, 0.40, 0.45)
MONITOR = (0.16, 0.17, 0.22)
SCREEN = (0.55, 0.85, 1.00)
CHAIR = (0.30, 0.55, 0.90)
POT = (0.80, 0.45, 0.30)
SOIL = (0.30, 0.20, 0.13)
LEAVES = ((0.22, 0.58, 0.20), (0.35, 0.70, 0.22), (0.18, 0.50, 0.30))
SOFA = (0.55, 0.45, 0.80)
SOFA_DARK = (0.44, 0.35, 0.68)
COUNTER = (0.60, 0.42, 0.30)
RUG = (0.92, 0.55, 0.50)
RUG_INNER = (1.0, 0.86, 0.70)
LAMP_SHADE = (1.00, 0.92, 0.62)
BOOKS = ((0.85, 0.35, 0.35), (0.35, 0.55, 0.85), (0.95, 0.80, 0.35), (0.45, 0.70, 0.45),
         (0.70, 0.50, 0.85))
BEDDING = (0.65, 0.80, 0.98)
PILLOW = (1.0, 1.0, 1.0)
WHITE = (0.97, 0.97, 0.95)
METAL = (0.55, 0.57, 0.62)
POLE = (0.40, 0.30, 0.25)
FISH = (0.20, 0.48, 0.85)
FISH_BELLY = (0.85, 0.90, 0.95)
LANTERNS = ((1.00, 0.45, 0.45), (1.00, 0.82, 0.35), (0.55, 0.85, 1.00), (0.80, 0.60, 1.00))


def mats(**colors):
    return {k: material(k, v) for k, v in colors.items()}


# ---------------------------------------------------------------- 가구 (집·회사)

def desk():
    """회사 책상 1.8 x 0.9: 둥근 상판, 옆판 다리, 서랍, 모니터와 키보드"""
    clear()
    m = mats(desk=DESK, leg=DESK_LEG, monitor=MONITOR, screen=SCREEN, key=WHITE, mug=POT)
    w, d = 1.8, 0.9
    gbox("top", (0, 0.725, 0), (w, 0.05, d), m["desk"], bevel=0.02)
    for x in (-w / 2 + 0.05, w / 2 - 0.05):
        gbox("side", (x, 0.35, 0), (0.05, 0.7, d - 0.08), m["leg"], bevel=0.01)
    gbox("modesty", (0, 0.45, -d / 2 + 0.08), (w - 0.12, 0.4, 0.03), m["leg"])
    gbox("drawers", (w / 2 - 0.3, 0.52, 0.0), (0.42, 0.36, d - 0.16), m["desk"], bevel=0.015)
    gbox("handle", (w / 2 - 0.3, 0.55, d / 2 - 0.075), (0.16, 0.025, 0.02), m["leg"])
    # 모니터: 받침, 목, 화면 (책상 북쪽에서 의자 쪽(+z)을 본다)
    mz = -d * 0.25
    gbox("stand", (0, 0.765, mz), (0.26, 0.03, 0.18), m["monitor"], bevel=0.01)
    gbox("neck", (0, 0.86, mz - 0.02), (0.05, 0.18, 0.04), m["monitor"])
    gbox("monitor", (0, 1.1, mz), (0.72, 0.44, 0.05), m["monitor"], bevel=0.02)
    gbox("screen_noline", (0, 1.11, mz + 0.027), (0.64, 0.36, 0.005), m["screen"])
    gbox("keyboard", (0, 0.76, 0.12), (0.46, 0.025, 0.15), m["key"], bevel=0.008)
    gcyl("mug", -0.6, 0.75, 0.05, 0.045, 0.1, m["mug"], verts=12)
    return "desk.glb"


def chair():
    """사무용 의자 0.6: 천(tint) 방석과 등받이, 가스 기둥, 다리 다섯 개와 바퀴"""
    clear()
    m = mats(chair_tint=CHAIR, leg=DESK_LEG, dark=MONITOR)
    gbox("seat_tint", (0, 0.46, 0.02), (0.5, 0.09, 0.48), m["chair_tint"], bevel=0.04, segments=3)
    gbox("back_tint", (0, 0.8, -0.23), (0.46, 0.5, 0.08), m["chair_tint"], bevel=0.04,
         segments=3)
    gbox("spine", (0, 0.55, -0.25), (0.06, 0.25, 0.03), m["leg"])
    gcyl("gas", 0, 0.12, 0, 0.03, 0.3, m["leg"], verts=10)
    for i in range(5):
        a = math.tau * i / 5
        x, z = math.cos(a) * 0.14, math.sin(a) * 0.14
        bx = box("leg", (0.28, 0.04, 0.03), g(x, 0.1, z))
        bx.rotation_euler = (0, 0, -a)
        finish(bx, m["leg"])
        gball("wheel", (math.cos(a) * 0.26, 0.04, math.sin(a) * 0.26), 0.035, m["dark"],
              segments=8, rings=6)
    return "chair.glb"


def meeting_table():
    """회의 탁자 4.0 x 1.6: 둥근 끝 상판과 기둥 다리 두 개"""
    clear()
    m = mats(desk=DESK, leg=DESK_LEG)
    w, d = 4.0, 1.6
    gbox("top", (0, 0.73, 0), (w - d, 0.06, d), m["desk"], bevel=0.015)
    for x in (-(w - d) / 2, (w - d) / 2):
        gcyl("top_end", x, 0.70, 0, d / 2, 0.06, m["desk"], verts=24, bevel=0.015)
    for x in (-1.1, 1.1):
        gcyl("pillar", x, 0.04, 0, 0.09, 0.66, m["leg"], verts=14)
        gbox("foot", (x, 0.025, 0), (0.25, 0.05, 1.0), m["leg"], bevel=0.02)
    return "meeting_table.glb"


def counter():
    """회사 탕비실 계산대 3.0 x 0.8: 판자 앞면, 넘치는 상판, 커피 머신과 컵"""
    clear()
    m = mats(counter=COUNTER, plank=WOOD_DARK, desk=DESK, machine=MONITOR, cup=WHITE,
             light=(1.0, 0.5, 0.3))
    w, d = 3.0, 0.8
    gbox("body", (0, 0.49, 0), (w - 0.06, 0.98, d - 0.06), m["counter"], bevel=0.02)
    for i in range(7):
        x = -w / 2 + 0.25 + i * (w - 0.5) / 6
        gbox("plank", (x, 0.48, d / 2 - 0.02), (0.05, 0.8, 0.02), m["plank"])
    gbox("top", (0, 1.01, 0), (w + 0.08, 0.06, d + 0.08), m["desk"], bevel=0.02)
    gbox("machine", (-0.9, 1.25, -0.15), (0.32, 0.42, 0.3), m["machine"], bevel=0.03)
    gbox("machine_light", (-0.9, 1.36, 0.005), (0.06, 0.04, 0.01), m["light"])
    for i, x in enumerate((0.3, 0.55, 0.8)):
        gcyl("cup", x, 1.04, 0.1 - i * 0.05, 0.05, 0.11, m["cup"], verts=12,
             top_radius=0.06)
    return "counter.glb"


def sofa():
    """소파 2.2 x 0.9: 방석 두 개, 등쿠션, 둥근 팔걸이, 작은 다리"""
    clear()
    m = mats(sofa=SOFA, dark=SOFA_DARK, leg=WOOD_DARK)
    w, d = 2.2, 0.9
    gbox("base", (0, 0.25, 0.02), (w - 0.1, 0.26, d - 0.06), m["dark"], bevel=0.04)
    for x in (-0.47, 0.47):
        gbox("cushion", (x, 0.44, 0.08), (0.92, 0.14, d - 0.25), m["sofa"], bevel=0.05,
             segments=3)
        gbox("back", (x, 0.68, -d / 2 + 0.15), (0.92, 0.46, 0.2), m["sofa"], bevel=0.07,
             segments=3)
    for x in (-w / 2 + 0.11, w / 2 - 0.11):
        gbox("arm", (x, 0.33, 0), (0.22, 0.42, d), m["dark"], bevel=0.04)
        glying("arm_roll", (x, 0.56, 0), 0.12, d, "z", m["sofa"])
    for x in (-w / 2 + 0.12, w / 2 - 0.12):
        for z in (-d / 2 + 0.1, d / 2 - 0.1):
            gcyl("leg", x, 0.0, z, 0.035, 0.12, m["leg"], verts=8, top_radius=0.045)
    return "sofa.glb"


def table():
    """원목 식탁 1.4 x 0.9: 두꺼운 상판, 테두리 띠, 아래로 가늘어지는 다리"""
    clear()
    m = mats(wood=WOOD, dark=WOOD_DARK)
    w, d = 1.4, 0.9
    gbox("top", (0, 0.71, 0), (w, 0.06, d), m["wood"], bevel=0.02)
    gbox("apron", (0, 0.63, 0), (w - 0.16, 0.1, d - 0.16), m["dark"])
    for x in (-w / 2 + 0.1, w / 2 - 0.1):
        for z in (-d / 2 + 0.1, d / 2 - 0.1):
            gcyl("leg", x, 0.0, z, 0.03, 0.68, m["wood"], verts=10, top_radius=0.045)
    return "table.glb"


def rug():
    """러그 2.4 x 1.6: 둥근 모서리 두 겹 (외곽선 없음)"""
    clear()
    m = mats(rug=RUG, inner=RUG_INNER)
    gbox("rug_noline", (0, 0.012, 0), (2.4, 0.024, 1.6), m["rug"], bevel=0.01)
    gbox("inner_noline", (0, 0.016, 0), (1.9, 0.024, 1.1), m["inner"], bevel=0.01)
    gbox("center_noline", (0, 0.02, 0), (1.2, 0.024, 0.5), m["rug"], bevel=0.01)
    return "rug.glb"


def lamp():
    """스탠드 0.5: 둥근 받침, 가는 기둥, 밤에 켜지는 갓"""
    clear()
    m = mats(wood=WOOD, leg=DESK_LEG, shade=LAMP_SHADE)
    gcyl("base", 0, 0.0, 0, 0.17, 0.06, m["wood"], verts=20, bevel=0.015)
    gcyl("pole", 0, 0.06, 0, 0.022, 1.1, m["leg"], verts=10)
    gcyl("shade_light", 0, 1.08, 0, 0.26, 0.34, m["shade"], verts=20, top_radius=0.15)
    return "lamp.glb"


def bookshelf():
    """책장 1.2 x 0.4 (높이 1.8): 앞이 열린 틀과 칸마다 다른 책"""
    clear()
    m = mats(wood=WOOD, dark=WOOD_DARK, **{f"book{i}": c for i, c in enumerate(BOOKS)})
    w, d, h = 1.2, 0.4, 1.8
    gbox("back", (0, h / 2, -d / 2 + 0.02), (w, h, 0.03), m["dark"])
    for x in (-w / 2 + 0.025, w / 2 - 0.025):
        gbox("side", (x, h / 2, 0), (0.05, h, d), m["wood"], bevel=0.01)
    shelves = (0.05, 0.62, 1.2, 1.77)
    for y in shelves:
        gbox("shelf", (0, y, 0), (w - 0.04, 0.04, d), m["wood"], bevel=0.008)
    seed = 7
    for row, y in enumerate(shelves[:3]):
        x = -w / 2 + 0.08
        i = 0
        while x < w / 2 - 0.15:
            seed = (seed * 1103515245 + 12345) % 2147483648
            bw = 0.05 + (seed % 5) * 0.012
            bh = 0.32 + ((seed // 7) % 5) * 0.035
            if row == 1 and i == 6:
                x += 0.12  # 비어 있는 자리
            color = m[f"book{(seed // 13) % len(BOOKS)}"]
            gbox("book", (x + bw / 2, y + 0.02 + bh / 2, 0.02), (bw, bh, 0.26), color,
                 bevel=0.006)
            x += bw + 0.008
            i += 1
    return "bookshelf.glb"


def bed():
    """침대 1.4 x 2.1: 둥근 머리판, 두툼한 매트리스, 이불, 베개"""
    clear()
    m = mats(wood=WOOD, mattress=WHITE, bedding=BEDDING, pillow=PILLOW)
    w, d = 1.4, 2.1
    gbox("frame", (0, 0.2, 0.02), (w, 0.26, d - 0.04), m["wood"], bevel=0.03)
    gbox("mattress", (0, 0.41, 0.04), (w - 0.1, 0.18, d - 0.16), m["mattress"], bevel=0.06,
         segments=3)
    gbox("blanket", (0, 0.47, 0.3), (w - 0.04, 0.1, d - 0.66), m["bedding"], bevel=0.05,
         segments=3)
    gbox("fold", (0, 0.53, -0.42), (w - 0.02, 0.06, 0.2), m["pillow"], bevel=0.03)
    gball("pillow", (0, 0.56, -d / 2 + 0.3), 0.3, m["pillow"], scale=(1.6, 0.4, 0.8))
    # 머리판: 판자와 둥근 윗부분
    gbox("headboard", (0, 0.55, -d / 2 + 0.04), (w, 0.9, 0.08), m["wood"], bevel=0.02)
    glying("headboard_top", (0, 1.0, -d / 2 + 0.04), 0.06, w + 0.04, "x", m["wood"])
    gbox("footboard", (0, 0.35, d / 2 - 0.03), (w, 0.36, 0.06), m["wood"], bevel=0.02)
    return "bed.glb"


def plant():
    """화분 0.7: 테두리 있는 화분, 흙, 몽글몽글한 잎 덩어리"""
    clear()
    m = mats(pot=POT, soil=SOIL, **{f"leaf{i}": c for i, c in enumerate(LEAVES)})
    gcyl("pot", 0, 0.0, 0, 0.17, 0.42, m["pot"], verts=16, top_radius=0.23)
    gcyl("rim", 0, 0.4, 0, 0.25, 0.08, m["pot"], verts=16, bevel=0.015)
    gcyl("soil_noline", 0, 0.45, 0, 0.22, 0.02, m["soil"], verts=16)
    blobs = ((0, 0.85, 0, 0.3), (-0.17, 0.72, 0.08, 0.2), (0.17, 0.75, -0.05, 0.22),
             (0.05, 1.08, -0.04, 0.2), (-0.06, 0.7, -0.17, 0.18), (0.1, 0.66, 0.16, 0.17))
    for i, (x, y, z, r) in enumerate(blobs):
        obj = bpy.ops.mesh.primitive_ico_sphere_add(subdivisions=2, radius=r,
                                                    location=g(x, y, z))
        obj = bpy.context.active_object
        obj.name = "leaves"
        finish(obj, m[f"leaf{i % len(LEAVES)}"], smooth_angle=80)
    return "plant.glb"


# ---------------------------------------------------------------- 가판대

def stall(name, stripes, goods):
    """가판대 2.0 x 1.2: 판자 계산대, 뒤쪽 기둥 두 개, 물결 끝 줄무늬 차양"""
    clear()
    m = mats(counter=COUNTER, plank=WOOD_DARK, top=WOOD, pole=POLE,
             stripe_a=stripes[0], stripe_b=stripes[1])
    gbox("body", (0, 0.47, 0), (1.94, 0.94, 1.14), m["counter"], bevel=0.02)
    for i in range(6):
        gbox("plank", (-0.8 + i * 0.32, 0.46, 0.575), (0.05, 0.8, 0.02), m["plank"])
    gbox("top", (0, 0.98, 0), (2.06, 0.06, 1.24), m["top"], bevel=0.02)
    for x in (-0.9, 0.9):
        gcyl("pole", x, 0.0, -0.5, 0.05, 2.5, m["pole"], verts=10)
    # 차양: 앞으로 내려가는 줄무늬 판, 앞 끝에 반원 물결
    n = 6
    tilt = math.radians(12)
    back_z, front_z, back_y = -1.0, 0.72, 2.55
    length = front_z - back_z
    mid_z = (back_z + front_z) / 2
    mid_y = back_y - math.sin(tilt) * length / 2
    front_y = back_y - math.sin(tilt) * length
    for i in range(n):
        x = -1.0 + (i + 0.5) * 2.0 / n
        mat = m["stripe_a"] if i % 2 == 0 else m["stripe_b"]
        bx = box("awning", (2.0 / n, length, 0.06), g(x, mid_y, mid_z))
        bx.rotation_euler = (tilt, 0, 0)
        finish(bx, mat)
        finish(half_disc("scallop", 1.0 / n - 0.005, 0.05, g(x, front_y, front_z - 0.01)), mat,
               smooth_angle=10)
    goods(m)
    return name


def fish_goods(_m):
    m = mats(crate=WOOD, ice=WHITE, fish=FISH, belly=FISH_BELLY, eye=MONITOR)
    gbox("crate", (0.3, 1.1, 0.0), (0.8, 0.18, 0.55), m["crate"], bevel=0.015)
    gbox("ice_noline", (0.3, 1.2, 0.0), (0.72, 0.03, 0.47), m["ice"])
    for i, (x, z) in enumerate(((0.12, -0.1), (0.42, 0.08), (0.5, -0.12))):
        gball("fish", (x, 1.26, z), 0.1, m["fish"], scale=(1.6, 0.6, 0.7))
        tail = cylinder("tail", 0.07, 0.1, 0.0, verts=4, top_radius=0.0)
        tail.location = g(x - 0.2, 1.26, z)
        tail.rotation_euler = (0, math.pi / 2, 0)
        finish(tail, m["fish"])
    gball("float", (-0.55, 1.08, 0.15), 0.07, m["ice"])
    return None


def seed_goods(_m):
    m = mats(pot=POT, soil=SOIL, leaf=LEAVES[1], **{f"pack{i}": c for i, c in enumerate(LANTERNS)})
    for i in range(len(LANTERNS)):
        bx = box("packet", (0.22, 0.03, 0.3), g(-0.75 + i * 0.28, 1.16, 0.15))
        bx.rotation_euler = (math.radians(15), 0, 0)
        finish(bx, m[f"pack{i}"], bevel=0.005)
    gcyl("pot", 0.55, 1.01, 0.0, 0.12, 0.2, m["pot"], verts=14, top_radius=0.15)
    gcyl("soil_noline", 0.55, 1.2, 0.0, 0.14, 0.015, m["soil"], verts=14)
    for (x, y, z, r) in ((0.55, 1.38, 0.0, 0.16), (0.45, 1.3, 0.06, 0.1), (0.65, 1.32, -0.04, 0.11)):
        bpy.ops.mesh.primitive_ico_sphere_add(subdivisions=2, radius=r, location=g(x, y, z))
        obj = bpy.context.active_object
        obj.name = "leaves"
        finish(obj, m["leaf"], smooth_angle=80)
    return None


def fish_stall():
    return stall("fish_stall.glb", ((0.95, 0.40, 0.35), (1.0, 1.0, 1.0)), fish_goods)


def seed_stall():
    return stall("seed_stall.glb", ((0.45, 0.75, 0.35), (1.0, 0.97, 0.85)), seed_goods)


# ---------------------------------------------------------------- 캐릭터
# 부위마다 따로 만들어 뼈(bone)에 붙인다. 물체 이름은 "뼈__설명".
# 뼈 관절 위치는 게임 코드(crates/terrive_client/src/skeleton.rs)의 PIVOTS와 같아야 한다.
# 색을 게임이 정하는 부위: tint_skin(피부), tint_outfit(옷), tint_pants(바지), tint_hat(모자)

def capsule(name, x, top, bottom, z, radius, mat, verts=14):
    """세로 캡슐 (위 끝 top, 아래 끝 bottom)"""
    gcyl(name, x, bottom, z, radius, top - bottom, mat, verts=verts)
    for y in (top, bottom):
        gball(name, (x, y, z), radius, mat, segments=verts, rings=8)


def dome(name, center, radius, height_scale, mat, segments=24, rings=12):
    """반구 (아래가 막힌 둥근 지붕): 모자"""
    bm = bmesh.new()
    bmesh.ops.create_uvsphere(bm, u_segments=segments, v_segments=rings, radius=radius)
    bmesh.ops.bisect_plane(bm, geom=bm.verts[:] + bm.edges[:] + bm.faces[:],
                           plane_co=(0, 0, 0), plane_no=(0, 0, 1), clear_inner=True)
    edges = [e for e in bm.edges if e.is_boundary]
    bmesh.ops.holes_fill(bm, edges=edges, sides=0)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    bm.free()
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.collection.objects.link(obj)
    obj.location = g(*center)
    obj.scale = (1, 1, height_scale)
    return finish(obj, mat, smooth_angle=60)


def character():
    """사람 캐릭터 (2.5등신): 큰 둥근 머리, 비니 모자, 짧은 팔다리"""
    clear()
    m = mats(tint_skin=(1.0, 0.84, 0.70), tint_outfit=(0.95, 0.42, 0.32),
             tint_pants=(0.30, 0.35, 0.55), tint_hat=(0.25, 0.45, 0.95),
             eye=(0.07, 0.05, 0.09), shine=(1.0, 1.0, 1.0), cheek=(1.0, 0.55, 0.55),
             mouth=(0.45, 0.15, 0.18), hair=(0.30, 0.20, 0.14), shoe=(0.36, 0.24, 0.20),
             sock=(0.97, 0.96, 0.92), button=(1.0, 0.95, 0.80), pom=(1.0, 1.0, 1.0),
             tongue=(0.95, 0.45, 0.45), frame=(0.15, 0.13, 0.16), lens=(0.85, 0.95, 1.0),
             bag=(0.62, 0.42, 0.28), bag_dark=(0.45, 0.30, 0.2), tint_hair=(0.30, 0.20, 0.14))
    # 엉덩이: 바지
    gbox("hips__pants_tint_pants", (0, 0.5, 0), (0.42, 0.2, 0.32), m["tint_pants"],
         bevel=0.08, segments=3)
    # 가슴: 둥근 몸통과 단추
    gball("chest__body_tint_outfit", (0, 0.77, 0), 1.0, m["tint_outfit"],
          scale=(0.26, 0.24, 0.2), segments=20, rings=12)
    for y in (0.83, 0.71):
        gball("chest__button", (0, y, 0.195), 0.022, m["button"], segments=8, rings=6)
    # 머리: 얼굴, 귀, 눈(반짝이), 볼, 입, 앞머리, 비니
    gball("head__face_tint_skin", (0, 1.4, 0), 0.42, m["tint_skin"], segments=28, rings=18)
    for x in (-0.41, 0.41):
        gball("head__ear_tint_skin", (x, 1.38, -0.02), 0.075, m["tint_skin"],
              scale=(0.7, 1, 1), segments=10, rings=8)
    for x in (-0.15, 0.15):
        # 눈과 반짝이는 깜빡일 때 함께 납작해진다 (게임이 "blink"를 찾는다)
        gball("head__eye_blink_noline", (x, 1.41, 0.385), 0.06, m["eye"],
              scale=(0.85, 1.35, 0.5), segments=12, rings=8)
        gball("head__shine_blink_noline", (x + 0.02, 1.45, 0.41), 0.018, m["shine"],
              segments=8, rings=6)
        gball("head__cheek_noline", (x * 1.75, 1.3, 0.34), 0.06, m["cheek"],
              scale=(1.1, 0.6, 0.4), segments=10, rings=6)
        bx = box("head__brow_noline", (0.08, 0.012, 0.02), g(x, 1.53, 0.385))
        bx.rotation_euler = (math.radians(-12), 0, math.radians(8 if x > 0 else -8))
        finish(bx, m["eye"])
    # 입: 평소엔 작게 다문 입, 신나면(손 흔들기·박수·춤) 벌린 입
    gball("head__mouth_smile_noline", (0, 1.285, 0.405), 0.03, m["mouth"],
          scale=(1.3, 0.55, 0.4), segments=10, rings=6)
    gball("head__mouth_open_noline", (0, 1.275, 0.398), 0.05, m["mouth"],
          scale=(1.05, 0.85, 0.42), segments=12, rings=8)
    gball("head__mouth_open_tongue_noline", (0, 1.255, 0.41), 0.026, m["tongue"],
          scale=(1.2, 0.6, 0.5), segments=8, rings=6)
    # 머리카락: 비니 아래로 옆머리와 뒷머리가 보인다
    for side in (-1, 1):
        for y, z, r in ((1.52, 0.16, 0.1), (1.5, -0.02, 0.12), (1.5, -0.2, 0.12)):
            gball("head__hair_tint_hair", (side * 0.35, y, z), r, m["tint_hair"],
                  scale=(0.7, 1.0, 1.0), segments=12, rings=8)
    gball("head__hair_tint_hair", (0, 1.48, -0.3), 0.3, m["tint_hair"], scale=(1.15, 0.45, 0.5),
          segments=16, rings=10)
    dome("head__beanie_tint_hat", (0, 1.58, -0.02), 0.455, 0.82, m["tint_hat"])
    bpy.ops.mesh.primitive_torus_add(major_radius=0.44, minor_radius=0.065, major_segments=28,
                                     minor_segments=10, location=g(0, 1.59, -0.02))
    brim = bpy.context.active_object
    brim.name = "head__brim_tint_hat"
    finish(brim, m["tint_hat"], smooth_angle=80)
    # 방울: 움직임에 따라 따로 흔들린다 (게임이 "pompom"을 찾는다)
    gball("head__pompom", (0, 1.99, -0.04), 0.09, m["pom"], segments=12, rings=8)
    # 장식 (사람마다 하나): 안경, 목도리, 배낭
    for x in (-0.15, 0.15):
        bpy.ops.mesh.primitive_torus_add(major_radius=0.085, minor_radius=0.013,
                                         major_segments=20, minor_segments=6,
                                         location=g(x, 1.41, 0.43))
        ring = bpy.context.active_object
        ring.name = "head__acc_glasses_frame"
        ring.rotation_euler = (math.pi / 2, 0, 0)
        finish(ring, m["frame"], smooth_angle=80)
        gball("head__acc_glasses_lens_noline", (x, 1.41, 0.425), 0.08, m["lens"],
              scale=(1.0, 1.0, 0.12), segments=14, rings=6)
    gbox("head__acc_glasses_frame", (0, 1.43, 0.435), (0.1, 0.022, 0.02), m["frame"])
    bpy.ops.mesh.primitive_torus_add(major_radius=0.17, minor_radius=0.075, major_segments=24,
                                     minor_segments=10, location=g(0, 0.97, 0.0))
    scarf = bpy.context.active_object
    scarf.name = "chest__acc_scarf_tint_hat"
    scarf.scale = (1.0, 0.9, 1.0)
    finish(scarf, m["tint_hat"], smooth_angle=80)
    tail = box("chest__acc_scarf_tint_hat", (0.11, 0.05, 0.26), g(0.09, 0.84, 0.19))
    tail.rotation_euler = (math.radians(-10), 0, math.radians(-8))
    finish(tail, m["tint_hat"], bevel=0.02)
    gbox("chest__acc_backpack_bag", (0, 0.78, -0.24), (0.34, 0.36, 0.16), m["bag"], bevel=0.06,
         segments=3)
    gbox("chest__acc_backpack_pocket", (0, 0.7, -0.33), (0.24, 0.16, 0.05), m["bag_dark"],
         bevel=0.02)
    gbox("chest__acc_backpack_flap", (0, 0.93, -0.27), (0.3, 0.08, 0.14), m["bag_dark"],
         bevel=0.03)
    for x in (-0.11, 0.11):
        st = box("chest__acc_backpack_strap", (0.05, 0.025, 0.3), g(x, 0.84, 0.19))
        st.rotation_euler = (math.radians(-8), 0, 0)
        finish(st, m["bag_dark"])
    # 팔: 소매(옷), 팔뚝과 손(피부). 관절에서 아래로 늘어뜨린 자세가 기본.
    for side, name in ((1, "l"), (-1, "r")):
        x = 0.27 * side
        capsule(f"arm_{name}__sleeve_tint_outfit", x, 0.95, 0.8, 0, 0.078, m["tint_outfit"])
        capsule(f"forearm_{name}__arm_tint_skin", x + 0.02 * side, 0.76, 0.64, 0, 0.06,
                m["tint_skin"])
        gball(f"forearm_{name}__hand_tint_skin", (x + 0.025 * side, 0.58, 0.01), 0.082,
              m["tint_skin"], segments=12, rings=8)
        # 다리: 허벅지(바지), 정강이(양말), 신발
        lx = 0.12 * side
        capsule(f"thigh_{name}__leg_tint_pants", lx, 0.45, 0.3, 0, 0.088, m["tint_pants"])
        capsule(f"shin_{name}__sock", lx, 0.25, 0.11, 0, 0.07, m["sock"])
        gbox(f"shin_{name}__shoe", (lx, 0.05, 0.04), (0.16, 0.1, 0.26), m["shoe"], bevel=0.045,
             segments=3)
    return "character.glb"


# ---------------------------------------------------------------- 건물 부품
# 건물은 크기가 제각각이라 통째로 만들지 않고, 부품을 만들어 게임이 벽에 붙인다.
# 물체 이름은 "부품__설명". 부품의 뒷면(z=0)이 벽 표면에 닿고, 앞은 게임의 +Z.
# 창문·출입구는 가운데가 원점, 문·굴뚝·실외기는 바닥 가운데가 원점.
# tint가 붙은 곳(덧창, 차양, 처마 지붕)은 게임이 건물 색에 맞춰 칠한다.

GLASS = (0.55, 0.80, 1.00)
TRIM = (0.97, 0.95, 0.90)
BRICK = (0.72, 0.38, 0.30)
BRICK_DARK = (0.55, 0.28, 0.22)
STONE = (0.62, 0.60, 0.58)
GOLD = (0.85, 0.65, 0.25)
DOOR_WOOD = (0.50, 0.32, 0.20)
GREY = (0.70, 0.72, 0.76)
GREY_DARK = (0.30, 0.32, 0.36)


def house_window(m):
    """집 창문 1.0 x 1.1: 창틀과 십자 창살, 창턱, 위 장식, 양쪽 덧창(색은 게임이)"""
    gbox("house_window__glass_window_noline", (0, 0, 0.02), (1.0, 1.1, 0.03), m["glass"])
    t = 0.08
    for (cx, cy, sx, sy) in ((0, 0.59, 1.16, t), (0, -0.59, 1.16, t), (-0.54, 0, t, 1.1),
                             (0.54, 0, t, 1.1)):
        gbox("house_window__frame", (cx, cy, 0.05), (sx, sy, 0.1), m["trim"], bevel=0.015)
    gbox("house_window__frame", (0, 0, 0.045), (0.05, 1.1, 0.06), m["trim"])
    gbox("house_window__frame", (0, 0.05, 0.045), (1.0, 0.05, 0.06), m["trim"])
    gbox("house_window__sill", (0, -0.67, 0.11), (1.34, 0.07, 0.22), m["trim"], bevel=0.02)
    gbox("house_window__lintel", (0, 0.68, 0.07), (1.3, 0.1, 0.14), m["trim"], bevel=0.02)
    for side in (-1, 1):
        x = side * 0.8
        gbox("house_window__shutter_tint", (x, 0, 0.035), (0.4, 1.16, 0.05), m["shutter_tint"],
             bevel=0.012)
        for k in range(6):
            gbox("house_window__slat_noline", (x, -0.45 + k * 0.18, 0.065), (0.32, 0.03, 0.01),
                 m["slat"])


def flower_box(m):
    """창 아래 꽃 화분"""
    gbox("flower_box__box", (0, 0, 0.13), (1.12, 0.22, 0.24), m["wood"], bevel=0.02)
    for i in range(7):
        x = -0.45 + i * 0.15
        gball("flower_box__leaves", (x, 0.15, 0.13), 0.09, m["leaf"], segments=10, rings=6)
        color = m["flower_a"] if i % 2 == 0 else m["flower_b"]
        gball("flower_box__leaves_flower", (x + 0.03, 0.22, 0.17), 0.05, color, segments=8,
              rings=6)


def office_window(m):
    """회사 창문 1.6 x 1.4: 가는 회색 틀, 가운데 세로살, 창턱"""
    gbox("office_window__glass_window_noline", (0, 0, 0.02), (1.6, 1.4, 0.03), m["glass"])
    t = 0.07
    for (cx, cy, sx, sy) in ((0, 0.73, 1.74, t), (0, -0.73, 1.74, t), (-0.835, 0, t, 1.4),
                             (0.835, 0, t, 1.4)):
        gbox("office_window__frame", (cx, cy, 0.045), (sx, sy, 0.09), m["grey"], bevel=0.01)
    gbox("office_window__frame", (0, 0, 0.04), (0.05, 1.4, 0.06), m["grey"])
    gbox("office_window__sill", (0, -0.8, 0.09), (1.86, 0.06, 0.18), m["grey"], bevel=0.015)


def house_door(m):
    """현관문 1.2 x 2.2: 문틀, 판넬 문, 손잡이, 작은 창, 디딤돌, 박공 처마(색은 게임이)"""
    gbox("house_door__door", (0, 1.1, 0.04), (1.1, 2.15, 0.08), m["door"], bevel=0.015)
    for y in (0.55, 1.15):
        gbox("house_door__panel", (0, y, 0.09), (0.75, 0.45, 0.03), m["door_dark"], bevel=0.01)
    gbox("house_door__glass_window_noline", (0, 1.75, 0.085), (0.6, 0.4, 0.02), m["glass"])
    gball("house_door__knob", (0.4, 1.05, 0.12), 0.05, m["gold"], segments=10, rings=6)
    for (cx, cy, sx, sy) in ((-0.62, 1.12, 0.14, 2.3), (0.62, 1.12, 0.14, 2.3),
                             (0, 2.3, 1.38, 0.14)):
        gbox("house_door__frame", (cx, cy, 0.07), (sx, sy, 0.14), m["trim"], bevel=0.02)
    gbox("house_door__step", (0, 0.07, 0.35), (1.6, 0.14, 0.6), m["stone"], bevel=0.03)
    # 처마: 앞으로 살짝 기운 판 하나와 받침
    tilt = math.radians(18)
    bx = box("house_door__canopy_tint", (1.7, 0.85, 0.08),
             g(0, 2.74 - math.sin(tilt) * 0.425, math.cos(tilt) * 0.425))
    bx.rotation_euler = (tilt, 0, 0)
    finish(bx, m["shutter_tint"], bevel=0.02)
    for x in (-0.72, 0.72):
        gbox("house_door__bracket", (x, 2.45, 0.32), (0.08, 0.3, 0.6), m["trim"], bevel=0.015)


def shop_window(m):
    """가게 진열창 2.4 x 1.6 (가운데 원점): 굵은 틀, 진열대"""
    gbox("shop_window__glass_window_noline", (0, 0, 0.02), (2.4, 1.6, 0.03), m["glass"])
    for (cx, cy, sx, sy) in ((0, 0.86, 2.6, 0.12), (0, -0.86, 2.6, 0.12), (-1.24, 0, 0.12, 1.6),
                             (1.24, 0, 0.12, 1.6)):
        gbox("shop_window__frame", (cx, cy, 0.06), (sx, sy, 0.12), m["door"], bevel=0.02)
    gbox("shop_window__frame", (0, 0, 0.05), (0.06, 1.6, 0.08), m["door"])
    gbox("shop_window__ledge", (0, -0.98, 0.14), (2.7, 0.1, 0.28), m["door"], bevel=0.02)


def awning(m):
    """가게 차양 3.4 폭: 앞으로 기운 줄무늬 천과 물결 끝 (천은 바람에 살랑)"""
    n = 8
    width = 3.4
    tilt = math.radians(25)
    length = 1.2
    for i in range(n):
        x = -width / 2 + (i + 0.5) * width / n
        mat = m["shutter_tint"] if i % 2 == 0 else m["trim"]
        mid_z = math.cos(tilt) * length / 2
        mid_y = -math.sin(tilt) * length / 2
        bx = box("awning__awning", (width / n, length, 0.04), g(x, mid_y, mid_z))
        bx.rotation_euler = (tilt, 0, 0)
        finish(bx, mat)
        finish(half_disc("awning__scallop", width / n / 2 - 0.004, 0.04,
                         g(x, -math.sin(tilt) * length, math.cos(tilt) * length)), mat,
               smooth_angle=10)
    gbox("awning__bar", (0, 0.02, 0.05), (width + 0.1, 0.08, 0.1), m["grey_dark"])


def office_entrance(m):
    """회사 출입구 2.4 x 2.5 (바닥 가운데 원점): 유리 두 짝 문, 평평한 차양과 기둥"""
    gbox("office_entrance__glass_window_noline", (0, 1.25, 0.03), (2.2, 2.4, 0.03), m["glass"])
    for x in (-1.15, 0, 1.15):
        gbox("office_entrance__frame", (x, 1.25, 0.06), (0.09, 2.5, 0.1), m["grey_dark"])
    gbox("office_entrance__frame", (0, 2.5, 0.06), (2.4, 0.1, 0.1), m["grey_dark"])
    for x in (-0.12, 0.12):
        gbox("office_entrance__handle", (x, 1.15, 0.12), (0.03, 0.5, 0.04), m["grey"])
    gbox("office_entrance__canopy", (0, 2.85, 0.9), (3.2, 0.16, 1.8), m["grey"], bevel=0.03)
    for x in (-1.45, 1.45):
        gcyl("office_entrance__pillar", x, 0.0, 1.6, 0.07, 2.8, m["grey_dark"], verts=10)
    gbox("office_entrance__step", (0, 0.06, 0.6), (3.2, 0.12, 1.2), m["stone"], bevel=0.02)


def chimney(m):
    """벽돌 굴뚝 (바닥 가운데 원점): 벽돌 줄과 위 덮개"""
    gbox("chimney__brick", (0, 0.8, 0), (0.6, 1.6, 0.6), m["brick"], bevel=0.02)
    for k in range(6):
        gbox("chimney__mortar_noline", (0, 0.35 + k * 0.22, 0), (0.62, 0.025, 0.62),
             m["brick_dark"])
    gbox("chimney__cap", (0, 1.65, 0), (0.75, 0.12, 0.75), m["stone"], bevel=0.02)


def ac_unit(m):
    """옥상 실외기 (바닥 가운데 원점): 상자, 둥근 팬, 받침"""
    gbox("ac_unit__body", (0, 0.42, 0), (1.0, 0.7, 0.6), m["grey"], bevel=0.04)
    bx = cylinder("ac_unit__fan_noline", 0.24, 0.02, 0.0, verts=20)
    bx.location = g(0.12, 0.42, 0.3)
    bx.rotation_euler = (math.pi / 2, 0, 0)
    finish(bx, m["grey_dark"])
    for x in (-0.35, 0.35):
        gbox("ac_unit__foot", (x, 0.04, 0), (0.12, 0.08, 0.66), m["grey_dark"])


def wall_lamp(m):
    """문 옆 벽 등불 (설치점 원점): 받침, 팔, 등롱 (밤에 켜짐)"""
    gbox("wall_lamp__plate", (0, 0, 0.02), (0.14, 0.24, 0.04), m["iron"], bevel=0.01)
    gbox("wall_lamp__arm", (0, 0.05, 0.12), (0.04, 0.04, 0.22), m["iron"])
    gcyl("wall_lamp__lamp_light", 0, -0.12, 0.24, 0.09, 0.22, m["lamp"], verts=6, top_radius=0.11)
    gcyl("wall_lamp__roof", 0, 0.1, 0.24, 0.14, 0.1, m["iron"], verts=6, top_radius=0.02)


def prism(name, pts, x0, x1):
    """게임 (z, y) 평면의 다각형을 x0부터 x1까지 민 기둥"""
    bm = bmesh.new()
    left = [bm.verts.new((x0, -z, y)) for z, y in pts]
    right = [bm.verts.new((x1, -z, y)) for z, y in pts]
    bm.faces.new(left)
    bm.faces.new(right[::-1])
    n = len(pts)
    for i in range(n):
        j = (i + 1) % n
        bm.faces.new((left[i], left[j], right[j], right[i]))
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    bm.free()
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.collection.objects.link(obj)
    return obj


def gable_roof(m):
    """박공지붕 (밑면 1 x 1, 높이 1, 게임이 건물 크기로 늘림): 기와 줄, 용마루, 박공벽(벽 색)"""
    finish(prism("gable_roof__gable_tint_wall", [(-0.5, 0.0), (0.5, 0.0), (0.0, 1.0)], -0.5, 0.5),
           m["wall_tint"], smooth_angle=1)
    courses = 5
    for side in (-1, 1):
        # 처마 끝(z=±0.56, y=-0.12)에서 용마루(z=0, y=1.0)까지
        z0, y0 = side * 0.56, -0.12
        z1, y1 = 0.0, 1.02
        for k in range(courses):
            a = k / courses
            b = (k + 1.25) / courses
            za, ya = z0 + (z1 - z0) * a, y0 + (y1 - y0) * a
            zb, yb = z0 + (z1 - z0) * min(b, 1.0), y0 + (y1 - y0) * min(b, 1.0)
            # 기와 한 줄: 아래 끝이 살짝 들려 계단처럼 보인다
            lift = 0.035
            pts = [(za, ya), (zb, yb), (zb + side * 0.0, yb + lift * 0.6), (za + side * 0.0, ya + lift)]
            if side < 0:
                pts = pts[::-1]
            finish(prism("gable_roof__tile_tint_roof", pts, -0.56, 0.56), m["roof_tint"],
                   smooth_angle=1)
    finish(prism("gable_roof__ridge", [(-0.05, 0.98), (0.05, 0.98), (0.05, 1.06), (-0.05, 1.06)],
                 -0.57, 0.57), m["ridge"], smooth_angle=1)


def building_kit():
    clear()
    m = mats(glass=GLASS, trim=TRIM, shutter_tint=(0.35, 0.6, 0.45), slat=(0.2, 0.3, 0.25),
             wood=WOOD, leaf=LEAVES[0], flower_a=(1.0, 0.45, 0.55), flower_b=(1.0, 0.85, 0.3),
             grey=GREY, grey_dark=GREY_DARK, door=DOOR_WOOD, door_dark=(0.4, 0.25, 0.15),
             gold=GOLD, stone=STONE, brick=BRICK, brick_dark=BRICK_DARK,
             iron=(0.12, 0.13, 0.17), lamp=(1.0, 0.85, 0.5), wall_tint=(1.0, 0.95, 0.85),
             roof_tint=(0.8, 0.35, 0.3), ridge=(0.35, 0.3, 0.3))
    for build in (gable_roof, house_window, flower_box, office_window, house_door, shop_window, awning,
                  office_entrance, chimney, ac_unit, wall_lamp):
        build(m)
    return "building_kit.glb"


# ---------------------------------------------------------------- 자연
GRASS_BLADE = (0.42, 0.72, 0.28)
GRASS_TIP = (0.62, 0.84, 0.36)


def blade(name, x, z, height, lean, yaw, mat, width=0.05):
    """풀잎 하나: 아래가 넓고 끝이 뾰족한 납작한 잎"""
    bm = bmesh.new()
    half = width / 2
    pts = [(-half, 0.0), (half, 0.0), (half * 0.6, height * 0.55), (0.0, height)]
    pts.insert(3, (-half * 0.6, height * 0.55))
    # 앞면만 있는 판이면 뒤에서 안 보이므로 두께를 조금 준다
    front = [bm.verts.new((px, -0.004, py)) for px, py in [pts[0], pts[1], pts[2], pts[4], pts[3]]]
    back = [bm.verts.new((px, 0.004, py)) for px, py in [pts[0], pts[1], pts[2], pts[4], pts[3]]]
    bm.faces.new(front)
    bm.faces.new(back[::-1])
    n = len(front)
    for i in range(n):
        j = (i + 1) % n
        bm.faces.new((front[i], front[j], back[j], back[i]))
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    bm.free()
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.collection.objects.link(obj)
    obj.location = g(x, 0.0, z)
    obj.rotation_euler = (lean, 0, yaw)
    finish(obj, mat, smooth_angle=1)
    return obj


def grass_tuft():
    """풀 한 포기: 기울어진 풀잎 여러 장 (바람에 흔들림, 외곽선 없음)"""
    clear()
    m = mats(blade=GRASS_BLADE, tip=GRASS_TIP)
    import random
    rnd = random.Random(7)
    for i in range(14):
        a = i / 14 * math.tau * 2 + rnd.uniform(-0.3, 0.3)
        r = rnd.uniform(0.0, 0.1)
        mat = m["tip"] if i % 3 == 0 else m["blade"]
        blade("grass_tuft__leaves_noline", math.cos(a) * r, math.sin(a) * r,
              rnd.uniform(0.22, 0.4), rnd.uniform(0.15, 0.5), a + math.pi / 2, mat,
              width=rnd.uniform(0.05, 0.075))
    return "grass_tuft.glb"


def bush(flowers):
    """둥근 덤불: 잎 덩어리 여러 개 (꽃 덤불은 작은 꽃이 박혀 있음)"""
    clear()
    m = mats(leaf=(0.30, 0.58, 0.26), leaf_light=(0.40, 0.68, 0.30), flower=(1.0, 0.55, 0.65),
             flower2=(1.0, 0.92, 0.95), center=(1.0, 0.85, 0.3))
    blobs = [(0.0, 0.42, 0.0, 0.46), (0.38, 0.32, 0.08, 0.34), (-0.36, 0.3, -0.05, 0.36),
             (0.1, 0.3, 0.32, 0.3), (-0.12, 0.62, -0.1, 0.3)]
    for i, (x, y, z, r) in enumerate(blobs):
        mat = m["leaf_light"] if i % 2 else m["leaf"]
        gball("bush__leaves", (x, y, z), r, mat, scale=(1.0, 0.85, 1.0), segments=14, rings=10)
    if flowers:
        import random
        rnd = random.Random(3)
        for i in range(14):
            bx, by, bz, br = blobs[i % len(blobs)]
            th = rnd.uniform(0, math.tau)
            ph = rnd.uniform(0.1, 1.2)
            px = bx + br * math.cos(th) * math.sin(ph)
            pz = bz + br * math.sin(th) * math.sin(ph)
            py = by + br * 0.85 * math.cos(ph)
            mat = m["flower"] if i % 3 else m["flower2"]
            gball("bush__leaves_flower_noline", (px, py, pz), 0.06, mat, segments=8, rings=6)
    return "bush_flowers.glb" if flowers else "bush.glb"


def bush_plain():
    return bush(False)


def bush_flowers():
    return bush(True)


def fence():
    """나무 울타리 한 칸 (길이 2, x 방향, 가운데 원점): 뾰족한 말뚝과 가로대 두 줄"""
    clear()
    m = mats(paint=(0.97, 0.95, 0.9), post=(0.9, 0.86, 0.78))
    for i in range(7):
        x = -0.86 + i * (1.72 / 6)
        gbox("fence__picket", (x, 0.38, 0.0), (0.1, 0.76, 0.04), m["paint"], bevel=0.01)
        tip = cylinder("fence__picket", 0.072, 0.1, 0.0, verts=4, top_radius=0.0)
        tip.location = g(x, 0.76, 0.0)
        tip.rotation_euler = (0, 0, math.pi / 4)
        tip.scale = (1.0, 0.4, 1.0)
        finish(tip, m["paint"])
    for y in (0.25, 0.58):
        gbox("fence__rail", (0, y, -0.04), (2.0, 0.07, 0.04), m["paint"], bevel=0.01)
    for x in (-1.0, 1.0):
        gbox("fence__post", (x, 0.45, -0.01), (0.12, 0.9, 0.12), m["post"], bevel=0.015)
        gbox("fence__post", (x, 0.92, -0.01), (0.15, 0.04, 0.15), m["post"], bevel=0.01)
    return "fence.glb"


def stepping_stone():
    """디딤돌: 납작하고 둥근 돌"""
    clear()
    m = mats(stone=(0.58, 0.56, 0.52))
    gball("stepping_stone__stone", (0, 0.0, 0), 0.32, m["stone"], scale=(1.0, 0.12, 0.75),
          segments=10, rings=6)
    return "stepping_stone.glb"


MODELS = (street_lamp, desk, chair, meeting_table, counter, sofa, table, rug, lamp, bookshelf,
          bed, plant, fish_stall, seed_stall, character, building_kit, grass_tuft,
          bush_plain, bush_flowers, fence, stepping_stone)


def main():
    out = out_dir()
    os.makedirs(out, exist_ok=True)
    only = sys.argv[sys.argv.index("--") + 2:] if "--" in sys.argv else []
    for build in MODELS:
        if only and build.__name__ not in only:
            continue
        name = build()
        export(os.path.join(out, name))


main()
