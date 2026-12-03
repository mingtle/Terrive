"""Kenney Mini Characters(CC0)를 Terrive 캐릭터 모델로 바꾼다.

사용:
  blender -b --python tools/blender/kenney_characters.py -- tools/kenney/mini_characters assets/models/people

하는 일 (캐릭터 하나마다 <out>/<이름>.glb):
- 팔을 벌린 기본 자세(T자)에서 팔을 몸 옆으로 내린다 (Terrive의 서 있는 기본 자세).
- 조각마다 붙은 뼈를 Terrive 뼈 이름으로: torso→chest, head→head, arm-left→arm_l, leg-left→thigh_l ...
- 색 지도 텍스처(colormap)에서 면마다 색을 읽어, 같은 뼈·같은 색 면끼리 한 물체로 묶고 그 색의 재질을 준다
  (Terrive는 UV 없이 물체 색으로 그린다). 피부색 면은 `mat_skin`, 머리 쪽 나머지는 `mat_hair`,
  몸통·팔다리 옷은 `fabric`(텍스처 없이 매끈한 천)으로 이름을 붙여 셰이더가 재질을 고르게 한다.
- 키를 Terrive 캐릭터에 맞춰 키운다 (약 1.55m).

원본(Kenney, CC0): tools/kenney/mini_characters (License.txt)
"""

import bpy
import bmesh
import math
import os
import sys

import mathutils

BONES = {
    "torso": "chest",
    "head": "head",
    "arm-left": "arm_l",
    "arm-right": "arm_r",
    "leg-left": "thigh_l",
    "leg-right": "thigh_r",
}
HEIGHT = 1.55
# 내린 팔이 몸에서 살짝 벌어지는 각도
ARM_OPEN = math.radians(6.0)


def srgb_to_linear(c):
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def is_skin(rgb):
    r, g, b = rgb
    # 따뜻한 주황 계열 (어두운 피부부터 밝은 피부까지)
    return r > g > b and r > 0.18 and (r - b) > 0.12 and (r - b) < 0.62 and (g - b) > 0.03


def read_pixels(image):
    w, h = image.size
    px = list(image.pixels)
    return w, h, px


def sample(img, uv):
    w, h, px = img
    x = min(w - 1, max(0, int(uv[0] % 1.0 * w)))
    y = min(h - 1, max(0, int(uv[1] % 1.0 * h)))
    i = (y * w + x) * 4
    return (px[i], px[i + 1], px[i + 2])


def cluster(groups, reach=0.13):
    """뼈마다 비슷한 색을 묶는다 (색 지도가 칸마다 살짝 번져 있어 면마다 색이 조금씩 다르다).
    많이 쓰인 색부터 무리를 만들고, 가까운 색은 그 무리에 넣는다. 무리 색은 면 수로 가중 평균."""
    by_bone = {}
    for (bone, rgb), tris in groups.items():
        by_bone.setdefault(bone, []).append((rgb, tris))
    out = {}
    for bone, items in by_bone.items():
        items.sort(key=lambda it: -len(it[1]))
        clusters = []  # [sum_rgb, count, tris]
        for rgb, tris in items:
            best = None
            for c in clusters:
                mean = [v / c[1] for v in c[0]]
                d = math.dist(mean, rgb)
                if d < reach and (best is None or d < best[0]):
                    best = (d, c)
            n = len(tris)
            if best is None:
                clusters.append([[v * n for v in rgb], n, list(tris)])
            else:
                c = best[1]
                c[0] = [a + v * n for a, v in zip(c[0], rgb)]
                c[1] += n
                c[2].extend(tris)
        for total, n, tris in clusters:
            out[(bone, tuple(round(v / n, 4) for v in total))] = tris
    return out


def convert(src, out_dir, colormap):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.fbx(filepath=src)
    arm = next(o for o in bpy.data.objects if o.type == "ARMATURE")
    heads = {b.name: arm.matrix_world @ b.head_local for b in arm.data.bones}
    meshes = [o for o in bpy.data.objects if o.type == "MESH"]
    top = max((o.matrix_world @ v.co).z for o in meshes for v in o.data.vertices)
    scale = HEIGHT / top

    # (뼈, 색) → 삼각형 목록
    groups = {}
    for o in meshes:
        mw = o.matrix_world
        names = {g.index: g.name for g in o.vertex_groups}
        bm = bmesh.new()
        bm.from_mesh(o.data)
        bmesh.ops.triangulate(bm, faces=bm.faces[:])
        uv_layer = bm.loops.layers.uv.active
        deform = bm.verts.layers.deform.active
        for f in bm.faces:
            # 면의 뼈: 정점들 무게가 가장 큰 그룹
            weights = {}
            for v in f.verts:
                for gi, w in v[deform].items():
                    weights[gi] = weights.get(gi, 0.0) + w
            if not weights:
                continue
            bone = names[max(weights, key=weights.get)]
            if bone not in BONES:
                continue
            uv = [sum(l[uv_layer].uv[i] for l in f.loops) / len(f.loops) for i in range(2)]
            rgb = sample(colormap, uv)
            key = (bone, tuple(round(c, 3) for c in rgb))
            tri = []
            for v in f.verts:
                p = mw @ v.co
                # 팔을 내린다: 어깨를 축으로 앞뒤 축(Y) 둘레로 돌린다
                if bone in ("arm-left", "arm-right"):
                    side = 1.0 if bone == "arm-left" else -1.0
                    pivot = heads[bone]
                    angle = side * (math.pi / 2 - ARM_OPEN)
                    rot = mathutils.Matrix.Rotation(angle, 3, "Y")
                    p = pivot + rot @ (p - pivot)
                tri.append(p * scale)
            groups.setdefault(key, []).append(tri)
        bm.free()

    groups = cluster(groups)

    # 원래 물체를 지우고 (뼈, 재질)마다 정점 색을 가진 물체 하나씩 새로 만든다
    for o in list(bpy.data.objects):
        bpy.data.objects.remove(o, do_unlink=True)
    white = bpy.data.materials.new("white")
    white.use_nodes = True
    white.node_tree.nodes.get("Principled BSDF").inputs["Base Color"].default_value = (1, 1, 1, 1)
    parts = {}
    for (bone, rgb), tris in groups.items():
        ours = BONES[bone]
        if is_skin(rgb):
            kind = "mat_skin"
        elif ours == "head":
            kind = "mat_hair"
        else:
            kind = "fabric"
        linear = tuple(srgb_to_linear(c) for c in rgb)
        parts.setdefault((ours, kind), []).extend((t, linear) for t in tris)
    for (ours, kind), tris in sorted(parts.items()):
        name = f"{ours}__{kind}"
        mesh = bpy.data.meshes.new(name)
        verts, faces = [], []
        for tri, _ in tris:
            base = len(verts)
            verts.extend(tuple(v) for v in tri)
            faces.append((base, base + 1, base + 2))
        mesh.from_pydata(verts, [], faces)
        mesh.update()
        attr = mesh.color_attributes.new("Color", "FLOAT_COLOR", "CORNER")
        for poly, (_, color) in zip(mesh.polygons, tris):
            for li in poly.loop_indices:
                attr.data[li].color = (*color, 1.0)
        mesh.color_attributes.active_color = attr
        mesh.color_attributes.render_color_index = 0
        # 같은 자리 정점을 합쳐 매끄러운 면 (색은 꼭짓점마다 따로 남는다)
        bm = bmesh.new()
        bm.from_mesh(mesh)
        bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-5)
        bm.to_mesh(mesh)
        bm.free()
        mesh.materials.append(white)
        obj = bpy.data.objects.new(name, mesh)
        bpy.context.scene.collection.objects.link(obj)
        bpy.context.view_layer.objects.active = obj
        obj.select_set(True)
        try:
            bpy.ops.object.shade_smooth_by_angle(angle=math.radians(30))
        except Exception:
            bpy.ops.object.shade_flat()
        obj.select_set(False)

    name = os.path.splitext(os.path.basename(src))[0].replace("character-", "")
    path = os.path.join(out_dir, f"{name}.glb")
    bpy.ops.export_scene.gltf(filepath=path, export_format="GLB", export_apply=True,
                              export_materials="EXPORT", export_yup=True,
                              export_vertex_color="ACTIVE")
    print(f"[kenney] {name}: 색 {len(groups)}개, 조각 {len(parts)}개 → {path}")


def main():
    args = sys.argv[sys.argv.index("--") + 1:]
    src_dir, out_dir = os.path.abspath(args[0]), os.path.abspath(args[1])
    os.makedirs(out_dir, exist_ok=True)
    img = bpy.data.images.load(os.path.join(src_dir, "Textures", "colormap.png"))
    colormap = read_pixels(img)
    for f in sorted(os.listdir(src_dir)):
        if f.startswith("character-") and f.endswith(".fbx"):
            convert(os.path.join(src_dir, f), out_dir, colormap)


if __name__ == "__main__":
    main()
