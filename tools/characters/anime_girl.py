"""Terrive 오리지널 만화풍 캐릭터를 Blender로 만든다 (스크립트만으로, 외부 에셋 없음).

    blender --background --factory-startup --python tools/characters/anime_girl.py -- <출력 폴더>

출력: front.png, side.png, face.png, face_<표정>.png, anime_girl.blend
"""

import json
import math
import os
import sys

import bmesh
import bpy
from mathutils import Matrix, Vector

OUT = sys.argv[sys.argv.index("--") + 1] if "--" in sys.argv else "."
os.makedirs(OUT, exist_ok=True)

# 비율은 참고 모델(5번 "GirlA", CC0)의 뼈대와 높이별 폭을 Blender에서 재어 키 1.5m로 늘린 값.
# 머리·얼굴·머리카락은 반지름 0.1 기준으로 원점에서 만들고, 끝에 K배로 키워 목 위에 올린다.
R = 0.1  # 만들 때의 머리 반지름
HEAD = Vector((0.0, 0.0, 0.0))  # 만들 때의 머리 중심
K = 1.37  # 실제 머리 크기 배율 (턱~정수리 약 0.32m)
HEAD_AT = Vector((0.0, 0.006, 1.331))  # 실제 머리 중심 (턱 1.183m)
FACE_W = 0.8  # 머리통 좌우 폭 비율
# CHAR=boy: 같은 얼굴·몸 틀로 만드는 남자 (조금 큰 키, 짧은 머리, 셔츠·넥타이·바지)
BOY = os.environ.get("CHAR", "girl") == "boy"
OUT_SCALE = 1.07 if BOY else 1.0  # 게임으로 내보낼 때 전체 크기

# ================================================================ 재질


def lin(c):
    """sRGB 0~1 → 선형"""
    return tuple(x / 12.92 if x <= 0.04045 else ((x + 0.055) / 1.055) ** 2.4 for x in c) + (1.0,)


def toon(name, base, shade, light=None, sphere=None, edge=0.3):
    """빛을 두세 단으로 끊는 셀 재질: 그늘 / 밝음 / (반짝임).
    sphere: 그 점에서 바깥으로 향하는 법선을 쓴다 (얼굴 명암이 굴곡 없이 둥글게)"""
    m = bpy.data.materials.new(name)
    MAT_BASE[m.name] = lin(base)[:3]
    m.use_nodes = True
    nt = m.node_tree
    nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    dif = nt.nodes.new("ShaderNodeBsdfDiffuse")
    s2r = nt.nodes.new("ShaderNodeShaderToRGB")
    ramp = nt.nodes.new("ShaderNodeValToRGB")
    emit = nt.nodes.new("ShaderNodeEmission")
    ramp.color_ramp.interpolation = "CONSTANT"
    e = ramp.color_ramp.elements
    ramp.color_ramp.interpolation = "EASE"
    e[0].position = max(0.0, edge - 0.09)
    e[0].color = lin(shade)
    e[1].position = edge + 0.09
    e[1].color = lin(base)
    if light:
        x = e.new(0.8)
        x.color = lin(base)
        x = e.new(0.9)
        x.color = lin(light)
    if sphere is not None:
        geo = nt.nodes.new("ShaderNodeNewGeometry")
        sub = nt.nodes.new("ShaderNodeVectorMath")
        sub.operation = "SUBTRACT"
        sub.inputs[1].default_value = sphere
        nrm = nt.nodes.new("ShaderNodeVectorMath")
        nrm.operation = "NORMALIZE"
        nt.links.new(geo.outputs["Position"], sub.inputs[0])
        nt.links.new(sub.outputs[0], nrm.inputs[0])
        nt.links.new(nrm.outputs[0], dif.inputs["Normal"])
    nt.links.new(dif.outputs[0], s2r.inputs[0])
    nt.links.new(s2r.outputs[0], ramp.inputs[0])
    nt.links.new(ramp.outputs[0], emit.inputs[0])
    nt.links.new(emit.outputs[0], out.inputs[0])
    return m


PYOPS = {
    "ADD": lambda a, b: a + b, "SUBTRACT": lambda a, b: a - b, "MULTIPLY": lambda a, b: a * b,
    "MAXIMUM": max, "MINIMUM": min, "GREATER_THAN": lambda a, b: float(a > b),
    "LESS_THAN": lambda a, b: float(a < b), "ABSOLUTE": abs,
}
# 재질 이름 → 게임에 넘길 밝은 쪽 색 (선형). None이면 위치에 따라 색이 갈리는 재질
MAT_BASE = {}


class Expr:
    """노드 수식: 셰이더 노드로 짜는 작은 산술 (위치에 따라 색 영역을 나눌 때)"""

    nt = None

    def __init__(self, sock):
        self.s = sock

    @classmethod
    def op(cls, kind, *args):
        if not any(isinstance(a, Expr) for a in args):
            return PYOPS[kind](*(float(a) for a in args))
        n = cls.nt.nodes.new("ShaderNodeMath")
        n.operation = kind
        for i, a in enumerate(args):
            if isinstance(a, Expr):
                cls.nt.links.new(a.s, n.inputs[i])
            else:
                n.inputs[i].default_value = a
        return Expr(n.outputs[0])

    def __add__(self, o): return Expr.op("ADD", self, o)
    def __radd__(self, o): return Expr.op("ADD", o, self)
    def __sub__(self, o): return Expr.op("SUBTRACT", self, o)
    def __rsub__(self, o): return Expr.op("SUBTRACT", o, self)
    def __mul__(self, o): return Expr.op("MULTIPLY", self, o)
    def __rmul__(self, o): return Expr.op("MULTIPLY", o, self)
    def __gt__(self, o): return Expr.op("GREATER_THAN", self, o)
    def __lt__(self, o): return Expr.op("LESS_THAN", self, o)
    def __abs__(self): return Expr.op("ABSOLUTE", self)


def MIN(a, b):
    return Expr.op("MINIMUM", a, b)


def AND(*xs):
    r = xs[0]
    for x in xs[1:]:
        r = Expr.op("MULTIPLY", r, x)
    return r


def OR(*xs):
    r = xs[0]
    for x in xs[1:]:
        r = Expr.op("MAXIMUM", r, x)
    return r


REGIONS = {}


def toon_regions(name, base, regions, edge=0.3):
    """여러 색 영역을 가진 셀 재질. regions(x, y, z) → [(마스크, (밝은색, 그늘색)), ...] 뒤가 위에 칠해진다"""
    m = toon(name, (1, 1, 1), (0, 0, 0), edge=edge)
    MAT_BASE[m.name] = None
    REGIONS[m.name] = (base, regions)
    nt = m.node_tree
    Expr.nt = nt
    ramp = next(n for n in nt.nodes if n.type == "VALTORGB")
    emit = next(n for n in nt.nodes if n.type == "EMISSION")
    geo = nt.nodes.new("ShaderNodeNewGeometry")
    sep = nt.nodes.new("ShaderNodeSeparateXYZ")
    nt.links.new(geo.outputs["Position"], sep.inputs[0])
    x, y, z = (Expr(sep.outputs[i]) for i in range(3))

    def rgb(c):
        n = nt.nodes.new("ShaderNodeRGB")
        n.outputs[0].default_value = lin(c)
        return n.outputs[0]

    def mix(fac, a, b):
        n = nt.nodes.new("ShaderNodeMix")
        n.data_type = "RGBA"
        nt.links.new(fac, n.inputs["Factor"])
        nt.links.new(a, n.inputs["A"])
        nt.links.new(b, n.inputs["B"])
        return n.outputs["Result"]

    lit, shade = rgb(base[0]), rgb(base[1])
    for mask, (cl, cs) in regions(x, y, z):
        lit = mix(mask.s, lit, rgb(cl))
        shade = mix(mask.s, shade, rgb(cs))
    light = nt.nodes.new("ShaderNodeSeparateColor")
    nt.links.new(ramp.outputs[0], light.inputs[0])
    nt.links.new(mix(light.outputs[0], shade, lit), emit.inputs[0])
    return m


def flat(name, color):
    """빛을 안 받는 단색 (눈, 입, 외곽선)"""
    m = bpy.data.materials.new(name)
    MAT_BASE[m.name] = lin(color)[:3]
    m.use_nodes = True
    nt = m.node_tree
    nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    emit = nt.nodes.new("ShaderNodeEmission")
    emit.inputs[0].default_value = lin(color)
    nt.links.new(emit.outputs[0], out.inputs[0])
    return m


def outline_material():
    m = flat("outline", (0.24, 0.21, 0.22))
    m.use_backface_culling = True
    # 외곽선 껍데기는 몸 전체를 감싸므로 햇빛을 막지 않게: 그림자 광선에는 투명
    nt = m.node_tree
    path = nt.nodes.new("ShaderNodeLightPath")
    clear = nt.nodes.new("ShaderNodeBsdfTransparent")
    mix = nt.nodes.new("ShaderNodeMixShader")
    nt.links.new(path.outputs["Is Shadow Ray"], mix.inputs[0])
    nt.links.new(nt.nodes["Emission"].outputs[0], mix.inputs[1])
    nt.links.new(clear.outputs[0], mix.inputs[2])
    nt.links.new(mix.outputs[0], nt.nodes["Material Output"].inputs[0])
    return m


OUTLINE = outline_material()
SKIN_C = ((1.0, 0.93, 0.88), (0.97, 0.8, 0.74))  # 하얗게 질리지 않게 살구빛
SKIN = toon("skin", *SKIN_C)
FACE = toon("face", *SKIN_C, sphere=HEAD_AT + Vector((0, 0.06, -0.12)) * K, edge=0.22)
LID_SKIN = flat("lid_skin", SKIN_C[0])
def hair_material():
    m = toon("hair", (0.34, 0.28, 0.27), (0.2, 0.16, 0.16))
    nt = m.node_tree
    ramp = next(n for n in nt.nodes if n.type == "VALTORGB")
    emit = next(n for n in nt.nodes if n.type == "EMISSION")
    geo = nt.nodes.new("ShaderNodeNewGeometry")
    rel = nt.nodes.new("ShaderNodeVectorMath")
    rel.operation = "SUBTRACT"
    rel.inputs[1].default_value = HEAD_AT
    nt.links.new(geo.outputs["Position"], rel.inputs[0])
    # 가로로 촘촘하고 세로로 길게 늘인 잡음 → 결
    sc = nt.nodes.new("ShaderNodeVectorMath")
    sc.operation = "MULTIPLY"
    sc.inputs[1].default_value = (420.0, 420.0, 2.0)
    nt.links.new(rel.outputs[0], sc.inputs[0])
    noise = nt.nodes.new("ShaderNodeTexNoise")
    noise.inputs["Scale"].default_value = 1.0
    noise.inputs["Detail"].default_value = 1.0
    nt.links.new(sc.outputs[0], noise.inputs["Vector"])
    band = nt.nodes.new("ShaderNodeMapRange")
    band.inputs["From Min"].default_value = 0.4
    band.inputs["From Max"].default_value = 0.6
    band.inputs["To Min"].default_value = 0.97
    band.inputs["To Max"].default_value = 1.03
    nt.links.new(noise.outputs["Fac"], band.inputs["Value"])
    mul = nt.nodes.new("ShaderNodeMix")
    mul.data_type = "RGBA"
    mul.blend_type = "MULTIPLY"
    mul.inputs["Factor"].default_value = 1.0
    nt.links.new(ramp.outputs[0], mul.inputs["A"])
    nt.links.new(band.outputs[0], mul.inputs["B"])
    nt.links.new(mul.outputs["Result"], emit.inputs[0])
    return m


HAIR = hair_material()
SHIRT_C = ((0.99, 0.99, 0.99), (0.86, 0.87, 0.9))
SAILOR_C = ((0.3, 0.3, 0.31), (0.19, 0.19, 0.2))  # 세일러 깃·소매 끝동
STRIPE_C = ((0.93, 0.93, 0.94), (0.72, 0.73, 0.78))
STRIPE2_C = ((0.66, 0.66, 0.68), (0.48, 0.48, 0.52))
UNDER_C = ((0.72, 0.79, 0.83), (0.55, 0.61, 0.68))  # 깃 속 하늘색 줄무늬 속옷
COLLAR = toon("cuff", *SAILOR_C)
CUFF_LINE = toon("cuff_line", *STRIPE_C)
SKIRT = toon("skirt", (0.31, 0.31, 0.32), (0.17, 0.17, 0.18))
SHIRT = toon("shirt", *SHIRT_C)  # 남자: 흰 셔츠
PANTS = toon("pants", (0.24, 0.25, 0.3), (0.13, 0.13, 0.17))
TIE = toon("tie", (0.22, 0.26, 0.42), (0.12, 0.14, 0.25))
DARK_SOCKS = toon("socks_dark", (0.2, 0.2, 0.22), (0.1, 0.1, 0.12))
SWEATER = toon("sweater", (0.9, 0.82, 0.66), (0.7, 0.62, 0.48))  # 여자 스웨터 차림
BLOUSE = toon("blouse", *SHIRT_C)
FRAME = toon("glasses", (0.2, 0.15, 0.14), (0.1, 0.07, 0.07))  # 안경테
WOOL = toon("scarf_wool", (0.72, 0.2, 0.22), (0.45, 0.1, 0.14))  # 목도리
BAG = toon("backpack", (0.3, 0.4, 0.55), (0.17, 0.23, 0.34))  # 책가방
BAG_TRIM = toon("backpack_trim", (0.16, 0.16, 0.18), (0.08, 0.08, 0.1))
HOODIE = toon("hoodie", (0.56, 0.62, 0.7), (0.36, 0.4, 0.5))  # 남자 후드티 (마을 사람은 색을 바꿔 칠한다)
STRING = toon("hoodie_string", (0.92, 0.92, 0.9), (0.66, 0.66, 0.66))
SOCKS = toon("socks", (0.99, 0.99, 0.99), (0.85, 0.86, 0.89))
SHOES = toon("shoes", (0.17, 0.17, 0.18), (0.08, 0.08, 0.09), (0.42, 0.42, 0.44))
RIBBON = toon("ribbon", (0.82, 0.35, 0.29), (0.7, 0.26, 0.22))


def finish(obj, mat, outline=0.003, smooth=2):
    obj.data.materials.append(mat)
    if outline:
        obj.data.materials.append(OUTLINE)
    if smooth:
        sub = obj.modifiers.new("smooth", "SUBSURF")
        sub.levels = smooth
        sub.render_levels = smooth
    if outline:
        # 뒤집은 껍데기: 앞면은 버려지고 테두리만 남는다
        sol = obj.modifiers.new("outline", "SOLIDIFY")
        sol.thickness = outline
        sol.offset = 1.0
        sol.use_flip_normals = True
        sol.material_offset = 1
    for p in obj.data.polygons:
        p.use_smooth = True
    return obj


def link(name, mesh):
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.collection.objects.link(obj)
    return obj


# ================================================================ 몸: 뼈대 사슬에 굵기를 입힌다


class Chains:
    """점과 굵기를 사슬로 이어 Skin 모디파이어로 살을 붙인다"""

    def __init__(self):
        self.v, self.r, self.e = [], [], []

    def chain(self, pts, radii, start=None):
        first = len(self.v)
        for p, r in zip(pts, radii):
            self.v.append(p)
            self.r.append(r if isinstance(r, tuple) else (r, r))
        if start is not None:
            self.e.append((start, first))
        for i in range(first, len(self.v) - 1):
            self.e.append((i, i + 1))
        return first

    def build(self, name, mat, outline=0.003, smooth=2):
        me = bpy.data.meshes.new(name)
        me.from_pydata(self.v, self.e, [])
        obj = link(name, me)
        mod = obj.modifiers.new("skin", "SKIN")
        mod.use_smooth_shade = True
        mod.branch_smoothing = 0.6
        for i, r in enumerate(self.r):
            obj.data.skin_vertices[0].data[i].radius = r
        obj.data.skin_vertices[0].data[0].use_root = True
        return finish(obj, mat, outline, smooth)


def mx(pts, side):
    return [(x * side, y, z) for x, y, z in pts]


# 몸통 (골반 → 목): 골반은 넓게, 허리는 잘록, 가슴은 살짝 앞으로
SPINE = [(0, 0.0, 0.74), (0, 0.0, 0.8), (0, 0.0, 0.85), (0, -0.003, 0.92), (0, -0.006, 0.99), (0, -0.002, 1.07), (0, 0.002, 1.12)]
SPINE_R = [(0.1, 0.08), (0.092, 0.074), (0.084, 0.07), (0.09, 0.078), (0.098, 0.086), (0.1, 0.08), (0.064, 0.052)]
NECK = [(0, 0.006, 1.13), (0, 0.01, 1.21)]
NECK_R = [0.037, 0.033]  # 참고 모델 목 굵기 (더 가늘면 막대처럼 보인다)
# 다리: 허벅지 위 → 허벅지 가운데 → 무릎 → 종아리 → 발목
LEG = [(0.074, 0.0, 0.72), (0.068, -0.004, 0.6), (0.062, 0.0, 0.449), (0.058, 0.006, 0.35), (0.055, 0.004, 0.2), (0.052, 0.008, 0.073)]
# 허벅지는 통통하게, 무릎은 가늘게, 종아리는 둥글게 (막대 다리처럼 곧지 않게)
LEG_R = [(0.07, 0.072), 0.059, 0.04, 0.047, 0.031, 0.024]
FOOT = [(0.052, -0.03, 0.04), (0.052, -0.105, 0.022)]
FOOT_R = [(0.028, 0.024), (0.024, 0.016)]
# 팔: 어깨 → 위팔 → 팔꿈치 → 아래팔 → 손목
# 참고 모델과 같은 T자 기본자세 (리깅·애니메이션의 기준 자세)
ARM = [(0.098, -0.004, 1.1), (0.19, -0.001, 1.097), (0.281, 0.002, 1.094), (0.36, 0.0, 1.094), (0.434, -0.001, 1.095)]
ARM_DIR = (Vector(ARM[-1]) - Vector(ARM[-2])).normalized()  # 손목에서 손끝 쪽
ARM_R = [0.035, 0.031, 0.025, 0.026, 0.019]
HS = 1.15  # 손 크기


def sleeve_r(loose):
    """소매 굵기 (어깨 안쪽 → 어깨 끝 → 위팔 → 팔꿈치 → 아래팔 → 손목).
    참고 모델처럼 어깨부터 손목까지 거의 같은 굵기의 곧은 통으로 (위팔만 굵고 아래로 가늘어지면 알통처럼 보인다).
    loose: 옷감이 두꺼운 만큼 더 굵게"""
    return [r + loose for r in (0.044, 0.042, 0.035, 0.033, 0.034, 0.036)]


def body():
    c = Chains()
    # 셔츠 속 몸통은 가늘게 해 옷을 뚫고 나오지 않게 (골반은 치마가 덮는다)
    c.chain(SPINE, [SPINE_R[0]] + [(a * 0.8, b * 0.8) for a, b in SPINE_R[1:]])
    top = len(SPINE) - 1
    c.chain(NECK, NECK_R, start=top)
    for s in (1, -1):
        if not BOY:  # 남자 다리는 바지·양말·구두가 다 덮는다 (맨다리가 바지 밖으로 비치지 않게 만들지 않는다)
            leg = c.chain(mx(LEG, s), LEG_R, start=0)
            c.chain(mx(FOOT, s), FOOT_R, start=leg + len(LEG) - 1)
        c.chain(mx(ARM, s), [r * 0.8 for r in ARM_R[:-1]] + ARM_R[-1:], start=top - 1)
    c.build("body", SKIN)
    hands()


HAND_SHAPES = ("open", "fist", "grip")  # 편 손(평소) · 주먹(달리기) · 쥔 손(낚싯대·벽 잡기)


def hands():
    """손은 모양마다 따로 만든다: 게임이 동작에 맞는 손 하나만 그린다 (손목은 끝동 속에서 팔과 이어진다)"""
    for shape in HAND_SHAPES:
        for s in (1, -1):
            c = Chains()
            first = c.chain(mx(ARM[3:], s), [ARM_R[3] * 0.8, ARM_R[4]])
            hand(c, s, first + 1, shape)
            h = c.build(f"hand_{shape}", SKIN)
            h.hide_render = shape != "open"  # 미리보기 그림에는 편 손만


def hand(c, s, wrist, shape="open"):
    """손바닥과 손가락 네 개, 엄지 (아래로 늘어뜨린 꼴로 짜고 T자로 돌린다).
    open: 살짝 오므린 자연스러운 손, fist: 주먹, grip: 막대를 쥔 손 (손가락이 C자로 감긴다)"""
    wx, wy, wz = ARM[-1]

    def P(dx, dy, dz):
        # 늘어뜨린 손의 (안팎, 앞뒤, 아래) → T자: 아래 → 바깥, 안팎 → 아래위
        return (wx * s - dz * s, wy + dy, wz + dx)

    palm = c.chain([P(0.002, -0.002, -0.035 * HS)], [(0.011 * HS, 0.02 * HS)], start=wrist)
    for i, off in enumerate((-0.0135, -0.0045, 0.0045, 0.0135)):
        ln = (0.04, 0.046, 0.044, 0.036)[i]
        y = -0.002 + off * HS
        # 손가락 사이를 조금 벌리고 (끝으로 갈수록 살짝 퍼진다), 마디마다 손바닥 쪽으로 오므린다
        spread = off * 0.25
        if shape == "fist":
            # 둘째 마디에서 꺾여 끝이 손바닥으로 돌아온다
            pts = [P(0.003, y, -0.058 * HS), P(-0.011, y, -(0.058 + ln * 0.3) * HS), P(-0.015, y, -0.047 * HS)]
            radii = [0.0058 * HS, 0.0054 * HS, 0.0048 * HS]
        elif shape == "grip":
            pts = [P(0.003, y, -0.058 * HS), P(-0.012, y, -(0.058 + ln * 0.45) * HS), P(-0.027, y, -(0.058 + ln * 0.28) * HS)]
            radii = [0.0054 * HS, 0.0048 * HS, 0.004 * HS]
        else:
            pts = [P(0.004, y, -0.058 * HS), P(-0.002, y + spread - 0.002, -(0.058 + ln * 0.5) * HS),
                   P(-0.011, y + spread * 1.6 - 0.004, -(0.058 + ln * 0.92) * HS)]
            radii = [0.0052 * HS, 0.0046 * HS, 0.0037 * HS]
        c.chain(pts, radii, start=palm)
    thumb = {
        "open": [(-0.008, -0.014, -0.035), (-0.012, -0.024, -0.058), (-0.012, -0.03, -0.075)],
        # 주먹: 엄지가 검지·중지 마디 위를 가로지른다
        "fist": [(-0.008, -0.014, -0.035), (-0.017, -0.02, -0.045), (-0.021, -0.006, -0.054)],
        # 쥔 손: 엄지가 손가락 반대편에서 막대를 누른다
        "grip": [(-0.008, -0.014, -0.035), (-0.019, -0.022, -0.05), (-0.03, -0.016, -0.062)],
    }[shape]
    c.chain(
        [P(x * HS, y * HS, z * HS) for x, y, z in thumb],
        [0.0075 * HS, 0.006 * HS, 0.0048 * HS],
        start=palm,
    )


# 세일러복 몸통: 허리 아래까지 내려오는 상자꼴 상의 (z, 반폭, 반깊이, 앞뒤 중심)
def _ring(z, hw, front, back):
    """참고 모델 단면 (다리 중심에서 앞·뒤로 잰 거리) → (z, 반폭, 반깊이, 앞뒤 중심)"""
    return (z, hw, (front + back) / 2, 0.006 + (back - front) / 2)


TOP_RINGS = [_ring(0.862, 0.11, 0.108, 0.07), _ring(0.92, 0.112, 0.114, 0.072), _ring(0.99, 0.114, 0.116, 0.07),
             _ring(1.04, 0.118, 0.106, 0.072), _ring(1.09, 0.114, 0.09, 0.074), _ring(1.13, 0.094, 0.07, 0.068),
             _ring(1.158, 0.052, 0.046, 0.046)]
if BOY:
    TOP_RINGS = [(z, hw * (1.0 + 0.08 * min(1.0, max(0.0, (z - 0.9) / 0.15))), d, yo) for z, hw, d, yo in TOP_RINGS]
V_TIP = 1.03  # 깃 V 끝 (스카프 매듭)
BACK_W, BACK_Z = 0.125, 1.03  # 등 깃 반폭, 아래 끝


def sailor_regions(x, y, z):
    ax = abs(x)
    inner = 0.42 * (z - V_TIP)
    outer = 1.0 * (z - (V_TIP - 0.012))
    front = AND(y < 0.02, z > V_TIP - 0.012, ax > inner, ax < outer)
    back = AND(y > 0.0, ax < BACK_W, z > BACK_Z)
    collar = OR(front, back)
    # 깃 테두리에서 안쪽으로 잰 거리: 앞은 가로, 등은 옆·아래 중 가까운 쪽
    edge_front = outer - ax
    edge_back = MIN(BACK_W - ax, z - BACK_Z)
    edge = Expr.op("MAXIMUM", AND(front, edge_front), AND(back, edge_back))
    stripe = AND(collar, edge > 0.008, edge < 0.0135)
    stripe2 = AND(collar, edge > 0.0165, edge < 0.019)
    under = AND(y < 0.0, z > V_TIP, ax < inner)
    neck = AND(under, z > 1.122)  # 깃 V 위쪽은 목살이 보인다
    under_line = AND(under, OR(AND(z > 1.097, z < 1.104), AND(z > 1.072, z < 1.079)))
    return [(under, UNDER_C), (under_line, STRIPE_C), (neck, SKIN_C), (collar, SAILOR_C), (stripe2, STRIPE2_C), (stripe, STRIPE_C)]


def ring_tube(name, rings, n=64, power=2.6):
    """고리 단면(초타원)을 이어 붙인 열린 관"""
    bm = bmesh.new()
    rows = []
    for z, rx, ry, yo in rings:
        row = []
        for i in range(n):
            a = i / n * math.tau
            c, sn = math.cos(a), math.sin(a)
            cx = math.copysign(abs(c) ** (2 / power), c)
            sy = math.copysign(abs(sn) ** (2 / power), sn)
            row.append(bm.verts.new((cx * rx, sy * ry + yo, z)))
        rows.append(row)
    for r0, r1 in zip(rows, rows[1:]):
        for i in range(n):
            bm.faces.new((r0[i], r0[(i + 1) % n], r1[(i + 1) % n], r1[i]))
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    return link(name, me)


def glasses(head_obj):
    """둥근 뿔테 안경 (머리 단위 좌표, 앞 = -y): 눈 앞의 테 두 개, 콧등 다리, 귀로 가는 다리"""
    def front(x, z):  # 얼굴 앞면에서 조금 띄운 점
        hit, loc, _, _ = head_obj.ray_cast(Vector((x, -0.3, z)), Vector((0, 1, 0)))
        return (x, (loc.y if hit else -0.095) - 0.009, z)

    c = Chains()
    inner = []  # 두 테의 콧등 쪽 점 (다리로 이어 한 덩어리로 만든다)
    for s in (1, -1):
        ex, ez = EYE_X * s, EYE_Z - 0.002
        loop = []
        for i in range(20):
            a = i / 20 * math.tau
            x, z = ex + math.cos(a) * 0.026, ez + math.sin(a) * 0.021
            loop.append(front(x, z))
        first = c.chain(loop, [(0.0017, 0.0017)] * len(loop))
        c.e.append((first + len(loop) - 1, first))
        # 다리: 테 바깥에서 귀 쪽으로
        # a = 0은 +x 쪽: 왼눈(s=1)에선 바깥, 오른눈에선 안쪽
        outer, inside = (first, first + 10) if s > 0 else (first + 10, first)
        inner.append(inside)
        ox, oy, oz = loop[outer - first]
        c.chain([(ox + 0.006 * s, oy + 0.006, oz + 0.004), (0.083 * s, -0.02, ez + 0.006)], [0.0016, 0.0016], start=outer)
    # 콧등 다리: 두 테의 안쪽 점을 잇는다
    mid = front(0.0, EYE_Z + 0.004)
    bridge = c.chain([(0.0, mid[1] - 0.003, mid[2])], [0.0016], start=inner[0])
    c.e.append((bridge, inner[1]))
    g = c.build("head_acc_glasses", FRAME, outline=0.0, smooth=1)
    g.visible_shadow = False
    return g


def scarf_and_bag():
    """목도리 (목을 감고 앞으로 한 자락이 늘어진다)와 책가방 (등에 메고 어깨끈 두 줄)"""
    made = []
    # 깃 위로 두툼하게 감는다 (깃·후드 모자보다 바깥)
    sc = ring_tube("acc_scarf", [(1.1, 0.094, 0.09, 0.008), (1.122, 0.092, 0.088, 0.01), (1.146, 0.08, 0.076, 0.012), (1.168, 0.066, 0.062, 0.014), (1.182, 0.058, 0.055, 0.014)])
    th = sc.modifiers.new("thick", "SOLIDIFY")
    th.thickness = 0.016
    finish(sc, WOOL, outline=0.0024, smooth=2)
    made.append(sc)
    c = Chains()
    c.chain([(0.04, -0.09, 1.12), (0.046, -0.108, 1.07), (0.048, -0.116, 1.0), (0.05, -0.118, 0.94)],
            [(0.026, 0.01), (0.028, 0.009), (0.028, 0.009), (0.03, 0.009)])
    made.append(c.build("acc_scarf_tail", WOOL, outline=0.0022))
    c = Chains()
    c.chain([(0.0, 0.17, 0.86), (0.0, 0.178, 0.95), (0.0, 0.176, 1.03), (0.0, 0.164, 1.08)],
            [(0.1, 0.05), (0.105, 0.056), (0.102, 0.054), (0.088, 0.04)])
    made.append(c.build("acc_backpack", BAG, outline=0.0026))
    c = Chains()
    c.chain([(0.0, 0.232, 0.9), (0.0, 0.236, 0.96)], [(0.07, 0.012), (0.068, 0.012)])  # 앞주머니
    made.append(c.build("acc_backpack_pocket", BAG, outline=0.002))
    for s in (1, -1):
        c = Chains()
        c.chain(mx([(0.062, 0.13, 1.08), (0.07, 0.05, 1.158), (0.072, -0.035, 1.15), (0.072, -0.108, 1.08), (0.076, -0.116, 1.0),
                    (0.084, -0.104, 0.93), (0.116, -0.02, 0.9), (0.11, 0.08, 0.88), (0.08, 0.135, 0.88)], s),
                [(0.014, 0.005)] * 9)
        made.append(c.build("acc_backpack_strap", BAG_TRIM, outline=0.0016, smooth=1))
    for o in made:
        o.hide_render = True  # 미리보기에는 안 보인다
    return made


OUTFIT_OF = {}  # 옷 종류별 물체 이름 → 옷 (게임은 사람마다 한 벌만 그린다)


def clothes():
    if BOY:
        return boy_clothes()
    before = set(bpy.data.objects)
    sailor_top()
    for o in set(bpy.data.objects) - before:
        OUTFIT_OF[o.name] = "sailor"
    before = set(bpy.data.objects)
    sweater_top()
    for o in set(bpy.data.objects) - before:
        OUTFIT_OF[o.name] = "sweater"
        o.hide_render = True  # 미리보기에는 세일러복
    legs_and_skirt()


def sweater_top():
    """니트 스웨터 차림: 스웨터 몸판·소매, 흰 셔츠 깃, 빨간 리본"""
    top = ring_tube("shirt", [(z, hw + 0.003, d + 0.003, yo) for z, hw, d, yo in TOP_RINGS])
    th = top.modifiers.new("thick", "SOLIDIFY")
    th.thickness = 0.005
    finish(top, SWEATER, outline=0.0028, smooth=2)
    collar = ring_tube("shirt_collar", [(1.118, 0.06, 0.056, 0.004), (1.14, 0.052, 0.048, 0.006), (1.162, 0.046, 0.043, 0.008)])
    th = collar.modifiers.new("thick", "SOLIDIFY")
    th.thickness = 0.004
    finish(collar, BLOUSE, outline=0.0022, smooth=2)
    for s in (1, -1):
        c = Chains()
        end = Vector(ARM[4]) - ARM_DIR * 0.03
        arm = [(0.07 * s, 0.002, 1.115), (0.118 * s, 0.0, 1.106)] + mx(ARM[1:4], s) + mx([tuple(end)], s)
        c.chain(arm, sleeve_r(0.0))
        c.build("sleeve", SWEATER)
        w = Vector(ARM[4])
        c = Chains()
        c.chain([((w - ARM_DIR * d).x * s, (w - ARM_DIR * d).y, (w - ARM_DIR * d).z) for d in (0.05, 0.004)], [0.038, 0.037])
        cuff = c.build("cuff", SWEATER)
        cuff.modifiers["smooth"].levels = cuff.modifiers["smooth"].render_levels = 2
    # 리본: 가운데 매듭과 양쪽 고리, 아래로 늘어진 두 꼬리
    c = Chains()
    knot = c.chain([(0.0, -0.078, 1.114)], [(0.009, 0.006)])
    for s in (1, -1):
        c.chain([(0.017 * s, -0.078, 1.119), (0.034 * s, -0.076, 1.124)], [(0.011, 0.005), (0.01, 0.005)], start=knot)
        c.chain([(0.007 * s, -0.082, 1.097), (0.015 * s, -0.089, 1.068)], [(0.006, 0.003), (0.008, 0.003)], start=knot)
    c.build("ribbon", RIBBON, outline=0.0016)


def sailor_top():
    shirt_mat = toon_regions("sailor", SHIRT_C, sailor_regions)
    top = ring_tube("shirt", TOP_RINGS)
    th = top.modifiers.new("thick", "SOLIDIFY")
    th.thickness = 0.004
    finish(top, shirt_mat, outline=0.0028, smooth=2)
    # 소매: 어깨에서 손목까지 곧게 내려오는 긴소매
    for s in (1, -1):
        c = Chains()
        end = Vector(ARM[4]) - ARM_DIR * 0.03
        arm = [(0.07 * s, 0.002, 1.115), (0.118 * s, 0.0, 1.106)] + mx(ARM[1:4], s) + mx([tuple(end)], s)
        # 어깨 끝은 둥근 어깨선 (상자 모서리에서 관이 튀어나온 것처럼 보이지 않게)
        c.chain(arm, sleeve_r(-0.001))
        c.build("sleeve", shirt_mat)
    # 소매 끝동: 짙은 회색에 흰 줄 두 개
    for s in (1, -1):
        w = Vector(ARM[4])

        def along(d):  # 손목에서 어깨 쪽으로 d만큼
            p = w - ARM_DIR * d
            return (p.x * s, p.y, p.z)

        c = Chains()
        c.chain([along(0.058), along(0.004)], [0.039, 0.039])
        cuff = c.build("cuff", COLLAR)
        cuff.modifiers["smooth"].levels = cuff.modifiers["smooth"].render_levels = 2  # 팔각형으로 각지지 않게
        for z0 in (0.044, 0.032):
            c = Chains()
            c.chain([along(z0), along(z0 - 0.004)], [0.0398, 0.0398])
            line = c.build("cuff_line", CUFF_LINE, outline=0)
            line.modifiers["smooth"].levels = line.modifiers["smooth"].render_levels = 2
    scarf(top)


def legs_and_skirt():
    # 니삭스와 구두
    for s in (1, -1):
        c = Chains()
        c.chain(mx([(0.059, 0.005, 0.39)] + LEG[4:] + FOOT, s), [0.05, 0.0355, 0.0275, (0.03, 0.027), (0.026, 0.019)])
        c.build("sock", SOCKS, outline=0.0024)
        c = Chains()
        c.chain(
            [(0.052 * s, 0.028, 0.048), (0.052 * s, -0.03, 0.034), (0.052 * s, -0.112, 0.027)],
            [(0.031, 0.033), (0.031, 0.028), (0.025, 0.019)],
        )
        shoe = c.build("shoe", SHOES)
        shoe.modifiers["smooth"].levels = shoe.modifiers["smooth"].render_levels = 1
    skirt()


def boy_clothes():
    """남자: 교복 셔츠 차림이나 후드티 차림 중 한 벌, 바지·양말·구두는 같이 입는다"""
    before = set(bpy.data.objects)
    boy_shirt()
    for o in set(bpy.data.objects) - before:
        OUTFIT_OF[o.name] = "shirt"
    before = set(bpy.data.objects)
    hoodie_top()
    for o in set(bpy.data.objects) - before:
        OUTFIT_OF[o.name] = "hoodie"
        o.hide_render = True  # 미리보기에는 교복
    boy_legs()


def hoodie_top():
    """후드티: 넉넉한 몸판, 등에 접혀 얹힌 모자, 앞에 늘어진 끈 두 줄, 넓은 시보리"""
    top = ring_tube("shirt", [(z, hw + 0.01, d + 0.01, yo) for z, hw, d, yo in TOP_RINGS])
    th = top.modifiers.new("thick", "SOLIDIFY")
    th.thickness = 0.006
    finish(top, HOODIE, outline=0.0028, smooth=2)
    # 밑단 시보리: 허리 아래를 감싸는 띠
    hem = ring_tube("hoodie_hem", [(z, hw + 0.012, d + 0.012, yo) for z, hw, d, yo in TOP_RINGS[:2]])
    th = hem.modifiers.new("thick", "SOLIDIFY")
    th.thickness = 0.006
    finish(hem, HOODIE, outline=0.0024, smooth=2)
    for s in (1, -1):
        c = Chains()
        end = Vector(ARM[4]) - ARM_DIR * 0.03
        arm = [(0.07 * s, 0.002, 1.115), (0.122 * s, 0.0, 1.104)] + mx(ARM[1:4], s) + mx([tuple(end)], s)
        c.chain(arm, sleeve_r(0.004))
        c.build("sleeve", HOODIE)
        w = Vector(ARM[4])
        c = Chains()
        c.chain([((w - ARM_DIR * d).x * s, (w - ARM_DIR * d).y, (w - ARM_DIR * d).z) for d in (0.055, 0.004)], [0.037, 0.036])
        cuff = c.build("cuff", HOODIE)
        cuff.modifiers["smooth"].levels = cuff.modifiers["smooth"].render_levels = 2
    # 모자: 목 둘레를 앞에서 뒤로 감아 돌고, 등 쪽은 두툼하게 접혀 내려앉는다
    c = Chains()
    ring = [(0.03, -0.062, 1.118), (0.062, -0.035, 1.13), (0.074, 0.012, 1.142), (0.058, 0.06, 1.15), (0.0, 0.088, 1.15)]
    widths = [(0.016, 0.014), (0.022, 0.018), (0.026, 0.022), (0.03, 0.026), (0.034, 0.028)]
    left = c.chain(ring, widths)
    c.chain(mx(ring[:-1][::-1], -1), widths[:-1][::-1], start=left + len(ring) - 1)
    c.chain([(0.0, 0.104, 1.115), (0.0, 0.108, 1.065)], [(0.05, 0.024), (0.038, 0.018)], start=left + len(ring) - 1)
    c.build("hoodie_hood", HOODIE, outline=0.0024)
    # 끈: 목 앞에서 가슴으로 늘어진다
    for s in (1, -1):
        c = Chains()
        c.chain([(0.022 * s, -0.07, 1.112), (0.025 * s, -0.09, 1.07), (0.027 * s, -0.103, 1.03), (0.027 * s, -0.106, 1.012)],
                [0.0035, 0.0033, 0.0033, 0.005])
        c.build("hoodie_string", STRING, outline=0.0012, smooth=1)


def boy_shirt():
    """남자 교복: 흰 셔츠(세운 깃) · 남색 넥타이"""
    top = ring_tube("shirt", TOP_RINGS)
    th = top.modifiers.new("thick", "SOLIDIFY")
    th.thickness = 0.004
    finish(top, SHIRT, outline=0.0028, smooth=2)
    collar = ring_tube("shirt_collar", [(1.118, 0.062, 0.058, 0.004), (1.142, 0.054, 0.05, 0.006), (1.168, 0.047, 0.044, 0.008)])
    th = collar.modifiers.new("thick", "SOLIDIFY")
    th.thickness = 0.004
    finish(collar, SHIRT, outline=0.0022, smooth=2)
    for s in (1, -1):
        c = Chains()
        end = Vector(ARM[4]) - ARM_DIR * 0.03
        arm = [(0.07 * s, 0.002, 1.115), (0.12 * s, 0.0, 1.106)] + mx(ARM[1:4], s) + mx([tuple(end)], s)
        c.chain(arm, sleeve_r(0.001))
        c.build("sleeve", SHIRT)
        w = Vector(ARM[4])
        c = Chains()
        c.chain([((w - ARM_DIR * d).x * s, (w - ARM_DIR * d).y, (w - ARM_DIR * d).z) for d in (0.05, 0.004)], [0.036, 0.036])
        cuff = c.build("cuff", SHIRT)
        cuff.modifiers["smooth"].levels = cuff.modifiers["smooth"].render_levels = 2
    # 넥타이: 깃 아래 매듭에서 셔츠 앞면을 따라 내려온다
    c = Chains()
    c.chain([(0.0, -0.066, 1.122), (0.0, -0.083, 1.085), (0.0, -0.104, 1.02), (0.0, -0.113, 0.97), (0.0, -0.114, 0.948)],
            [(0.011, 0.008), (0.008, 0.004), (0.013, 0.004), (0.016, 0.004), (0.004, 0.003)])
    c.build("tie", TIE, outline=0.0018)


def boy_legs():
    """바지 · 짙은 양말 · 구두"""
    # 바지: 허리에서 두 다리로 갈라져 발목까지
    c = Chains()
    # 몸(골반)보다 넉넉하게: 갈라지는 곳이 가늘어져 살이 비치지 않게
    c.chain([(0.0, 0.0, 0.885), (0.0, 0.0, 0.81), (0.0, 0.0, 0.75)], [(0.12, 0.098), (0.121, 0.099), (0.119, 0.097)])
    for s in (1, -1):
        c.chain(mx([(0.07, 0.0, 0.73)] + LEG[1:5] + [(0.053, 0.007, 0.1)], s),
                [(0.09, 0.088), 0.071, 0.058, 0.059, 0.05, 0.046], start=2)
    c.build("pants", PANTS, outline=0.0028)
    for s in (1, -1):
        c = Chains()
        c.chain(mx([(0.059, 0.005, 0.39)] + LEG[4:] + FOOT, s), [0.045, 0.034, 0.0275, (0.03, 0.027), (0.026, 0.019)])
        c.build("sock", DARK_SOCKS, outline=0.0024)
        c = Chains()
        c.chain(
            [(0.052 * s, 0.03, 0.048), (0.052 * s, -0.03, 0.034), (0.052 * s, -0.118, 0.027)],
            [(0.033, 0.035), (0.033, 0.03), (0.027, 0.02)],
        )
        shoe = c.build("shoe", SHOES)
        shoe.modifiers["smooth"].levels = shoe.modifiers["smooth"].render_levels = 1


def skirt():
    """주름치마: 허리에서 아래로 퍼지고, 주름이 지그재그로 접힌다"""
    bm = bmesh.new()
    n = 80
    # (z, 반폭, 반깊이, 주름, 앞뒤 중심): 참고 모델처럼 앞이 조금 더 나온다
    rings = [(0.88, 0.11, 0.074, 0.0, -0.01), (0.8, 0.14, 0.11, 0.5, -0.008), (0.65, 0.17, 0.136, 0.9, -0.008), (0.49, 0.19, 0.153, 1.0, -0.006)]
    rows = []
    for z, rx, ry, pleat, yo in rings:
        row = []
        for i in range(n):
            a = i / n * math.tau
            k = 1.0 + (0.09 if i % 2 else -0.04) * pleat
            row.append(bm.verts.new((math.cos(a) * rx * k, math.sin(a) * ry * k + yo, z - (0.005 * pleat if i % 2 else 0))))
        rows.append(row)
    for r0, r1 in zip(rows, rows[1:]):
        for i in range(n):
            bm.faces.new((r0[i], r0[(i + 1) % n], r1[(i + 1) % n], r1[i]))
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    me = bpy.data.meshes.new("skirt")
    bm.to_mesh(me)
    obj = link("skirt", me)
    sol = obj.modifiers.new("thick", "SOLIDIFY")
    sol.thickness = 0.005
    finish(obj, SKIRT, smooth=1, outline=0.0028)


def scarf(shirt):
    """빨간 세일러 스카프: V 끝 매듭에서 양쪽 꼬리가 넓게 내려온다 (셔츠 앞면에 붙인다)"""
    # 외곽선 껍데기에 붙지 않게 껍데기 없는 셔츠 사본을 대상으로
    target = shirt.copy()
    target.name = "shirt_wrap"
    target.modifiers.remove(target.modifiers["outline"])
    target.hide_render = True
    bpy.context.collection.objects.link(target)
    for s in (1, -1):
        # 참고 모델처럼 매듭에서 옆으로 벌어졌다가 나뭇잎꼴로 뾰족하게 내려온다 (볼록 다각형)
        pts = [(0.004 * s, V_TIP + 0.002), (0.05 * s, 1.022), (0.082 * s, 1.0), (0.084 * s, 0.95),
               (0.066 * s, 0.888), (0.03 * s, 0.962), (0.01 * s, 1.018)]
        bm = bmesh.new()
        vs = [bm.verts.new((x, -0.3, z)) for x, z in pts]
        bm.faces.new(vs if s < 0 else vs[::-1])
        bmesh.ops.poke(bm, faces=bm.faces[:])  # 가운데에서 부채꼴 삼각형으로
        bmesh.ops.subdivide_edges(bm, edges=bm.edges[:], cuts=5, use_grid_fill=True)
        me = bpy.data.meshes.new("scarf")
        bm.to_mesh(me)
        o = link("scarf", me)
        sw = o.modifiers.new("wrap", "SHRINKWRAP")
        sw.target = target
        sw.wrap_method = "PROJECT"
        sw.use_project_y = True
        sw.use_negative_direction = sw.use_positive_direction = True
        sw.offset = 0.007
        o.modifiers.new("t", "SOLIDIFY").thickness = 0.0025
        finish(o, RIBBON, smooth=0, outline=0.0015)


# ================================================================ 머리: 참고 모델에서 잰 외곽 (구면 격자)

ENV = json.load(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "girlA_envelope.json"), encoding="utf-8"))
NAZ, EL0, DEL = ENV["az_bins"], ENV["el0"], ENV["del"]
NEL = len(ENV["hair"][0])
# 잴 때 참고 모델(+Y 정면)을 X는 그대로 두고 Y만 뒤집어 좌우가 바뀌었다: 방위를 거꾸로 읽어 되돌린다
for _k in ("hair", "face"):
    ENV[_k] = ENV[_k][::-1]


def fill(g, mask=None, passes=40):
    """빈 칸을 이웃 평균으로 채운다 (mask가 있으면 그 안만)"""
    g = [row[:] for row in g]
    for _ in range(passes):
        todo = 0
        for a in range(NAZ):
            for e in range(NEL):
                if g[a][e] is not None or (mask and not mask[a][e]):
                    continue
                n = [g[(a + da) % NAZ][e + de] for da, de in ((1, 0), (-1, 0), (0, 1), (0, -1)) if 0 <= e + de < NEL]
                n = [v for v in n if v is not None]
                if n:
                    g[a][e] = sum(n) / len(n)
                    todo += 1
        if not todo:
            break
    return g


def smooth(g, passes=1):
    for _ in range(passes):
        h = [row[:] for row in g]
        for a in range(NAZ):
            for e in range(NEL):
                if g[a][e] is None:
                    continue
                n = [g[(a + da) % NAZ][min(max(e + de, 0), NEL - 1)] for da in (-1, 0, 1) for de in (-1, 0, 1)]
                n = [v for v in n if v is not None]
                h[a][e] = sum(n) / len(n)
        g = h
    return g


def sample(g, az, el):
    """방위(0 = 정면)·고도(도)에서 반지름을 쌍선형 보간"""
    fa = ((az + 180.0) / 360.0 * NAZ - 0.5) % NAZ
    fe = min(max((el - EL0) / DEL, 0.0), NEL - 1.0)
    a0, e0 = int(fa), int(fe)
    ta, te = fa - a0, fe - e0
    a1, e1 = (a0 + 1) % NAZ, min(e0 + 1, NEL - 1)
    v = [g[a0][e0], g[a1][e0], g[a0][e1], g[a1][e1]]
    w = [(1 - ta) * (1 - te), ta * (1 - te), (1 - ta) * te, ta * te]
    pairs = [(x, y) for x, y in zip(v, w) if x is not None]
    if not pairs:
        return None
    sw = sum(y for _, y in pairs)
    return sum(x * y for x, y in pairs) / sw if sw > 1e-9 else pairs[0][0]


def direction(az, el):
    a, e = math.radians(az), math.radians(el)
    return Vector((math.sin(a) * math.cos(e), -math.cos(a) * math.cos(e), math.sin(e)))


def head_grid():
    """머리통 반지름 격자: 얼굴은 참고 모델 얼굴 외곽, 머리카락 아래는 머리카락 안쪽으로"""
    face = ENV["face"]
    hair_g = ENV["hair"]
    g = [[face[a][e] if face[a][e] is not None else (hair_g[a][e] * 0.86 if hair_g[a][e] is not None else None) for e in range(NEL)] for a in range(NAZ)]
    known = [[v is not None for v in row] for row in g]
    # 턱 아래는 목 속으로 오므린다 (잰 값이 없는 아래쪽)
    for a in range(NAZ):
        for e in range(NEL):
            el = EL0 + e * DEL
            if g[a][e] is None and el < -55:
                g[a][e] = 0.035 + (el + 90) / 35 * 0.03
                known[a][e] = True
    g = fill(g)
    # 잰 값이 없던 곳(턱 아래, 정수리 안쪽)은 여러 번 고르게 펴서 매끈하게
    for _ in range(12):
        h = smooth(g, 1)
        g = [[g[a][e] if known[a][e] else h[a][e] for e in range(NEL)] for a in range(NAZ)]
    g = smooth(g, 1)
    lowband = smooth(g, 3)
    return [[lowband[a][e] if EL0 + e * DEL < -35 else g[a][e] for e in range(NEL)] for a in range(NAZ)]


def head():
    g = head_grid()
    bpy.ops.mesh.primitive_uv_sphere_add(segments=64, ring_count=40, radius=1.0, location=(0, 0, 0))
    obj = bpy.context.object
    obj.name = "head"
    for v in obj.data.vertices:
        d = Vector(v.co).normalized()
        az = math.degrees(math.atan2(d.x, -d.y))
        el = math.degrees(math.asin(max(-1.0, min(1.0, d.z))))
        r = sample(g, az, el) or R
        v.co = d * r
    obj.location = HEAD
    finish(obj, FACE, smooth=1, outline=0.0024)
    obj.visible_shadow = False
    # 데칼을 붙일 표면: 외곽선 껍데기(뒤집힌 면)에 붙으면 머리 속으로 파묻히므로 껍데기 없는 사본
    wrap = obj.copy()
    wrap.name = "head_wrap"
    wrap.modifiers.remove(wrap.modifiers["outline"])
    wrap.hide_render = True
    bpy.context.collection.objects.link(wrap)
    WRAP[obj.name] = wrap
    return obj


WRAP = {}


# ---------------------------------------------------------------- 얼굴 그림 (투영 데칼)

FEATURES = []  # (표정 이름, 객체)


def decal(expr, name, shape, mat, head_obj, depth, nearest=False):
    """얼굴에 붙이는 납작한 그림: XZ 평면 모양을 머리 앞면에 투영"""
    me = bpy.data.meshes.new(name)
    verts, faces = shape
    me.from_pydata([(x, -0.3, z) for x, z in verts], [], faces)
    obj = link(f"{expr}_{name}", me)
    head_obj = WRAP.get(head_obj.name, head_obj)
    sw = obj.modifiers.new("wrap", "SHRINKWRAP")
    sw.target = head_obj
    sw.wrap_method = "PROJECT"
    sw.use_project_y = True
    sw.use_negative_direction = True
    sw.use_positive_direction = True
    sw.offset = depth
    if nearest:  # 얼굴 가장자리까지 걸치는 그림(볼 홍조)은 빗나간 점도 면으로 끌어당긴다
        near = obj.modifiers.new("near", "SHRINKWRAP")
        near.target = head_obj
        near.wrap_method = "NEAREST_SURFACEPOINT"
        near.wrap_mode = "OUTSIDE_SURFACE"
        near.offset = depth
    obj.data.materials.append(mat)
    obj.visible_shadow = False
    FEATURES.append((expr, obj))
    return obj


def ellipse_pts(cx, cz, rx, rz, a0, a1, seg, squash_top=0.0, corner=0.0, side=1):
    pts = []
    for i in range(seg + 1):
        a = math.radians(a0 + (a1 - a0) * i / seg)
        s = math.sin(a)
        z = s * rz
        if s > 0:
            z *= 1.0 - squash_top * s
        x = math.cos(a) * rx
        # 눈 바깥쪽 끝을 뾰족하게
        if corner and math.cos(a) > 0:
            z *= 1.0 - corner * math.cos(a) ** 6
        pts.append((cx + x * side, cz + z))
    return pts


def fan(outline_pts, center):
    """닫힌 외곽선을 중심에서 고리로 잘게 채운다 (투영이 곡면을 따라가게)"""
    cx, cz = center
    rings = 4
    n = len(outline_pts)
    verts = [(cx, cz)]
    for k in range(1, rings + 1):
        f = k / rings
        for x, z in outline_pts:
            verts.append((cx + (x - cx) * f, cz + (z - cz) * f))
    faces = [(0, 1 + i, 1 + (i + 1) % n) for i in range(n)]
    for k in range(1, rings):
        a0, a1 = 1 + (k - 1) * n, 1 + k * n
        for i in range(n):
            j = (i + 1) % n
            faces.append((a0 + i, a0 + j, a1 + j, a1 + i))
    return verts, faces


def disc(cx, cz, rx, rz, seg=28, squash_top=0.0, corner=0.0, side=1):
    return fan(ellipse_pts(cx, cz, rx, rz, 0, 360 - 360 / seg, seg - 1, squash_top, corner, side), (cx, cz))


def band(pts, widths, tilt=0.0, pivot=(0, 0)):
    """선을 따라 굵기가 변하는 띠 (눈꺼풀, 눈썹, 입)"""
    verts, faces = [], []
    n = len(pts)
    px, pz = pivot
    ct, st = math.cos(tilt), math.sin(tilt)
    for i, (x, z) in enumerate(pts):
        x0, z0 = pts[max(i - 1, 0)]
        x1, z1 = pts[min(i + 1, n - 1)]
        tx, tz = x1 - x0, z1 - z0
        ln = math.hypot(tx, tz) or 1.0
        nx, nz = -tz / ln, tx / ln
        w = widths(i / (n - 1)) * 0.5
        for sgn in (1, -1):
            vx, vz = x + nx * w * sgn - px, z + nz * w * sgn - pz
            verts.append((px + vx * ct - vz * st, pz + vx * st + vz * ct))
        if i:
            b = 2 * i
            faces.append((b - 2, b, b + 1, b - 1))
    return verts, faces


EYE_WHITE = flat("eye_white", (0.98, 0.97, 1.0))
IRIS = flat("iris", (0.46, 0.3, 0.22))
IRIS_DARK = flat("iris_dark", (0.24, 0.15, 0.12))
IRIS_LIGHT = flat("iris_light", (0.78, 0.56, 0.38))
PUPIL = flat("pupil", (0.16, 0.15, 0.14))
GLINT = flat("glint", (1.0, 1.0, 1.0))
LASH = flat("lash", (0.2, 0.14, 0.14))
CREASE = flat("crease", (0.62, 0.48, 0.46))
BROW = flat("brow", (0.3, 0.28, 0.28))
MOUTH = flat("mouth", (0.5, 0.36, 0.36))
NOSE = flat("nose", (0.78, 0.62, 0.6))
MOUTH_IN = flat("mouth_in", (0.62, 0.22, 0.27))
TONGUE = flat("tongue", (0.95, 0.55, 0.55))
BLUSHES = [flat("blush0", (1.0, 0.93, 0.92)), flat("blush1", (1.0, 0.9, 0.89)), flat("blush2", (0.99, 0.87, 0.87))]
TEAR = flat("tear", (0.75, 0.88, 1.0))
BLUSH_LINE = flat("blush_line", (0.96, 0.74, 0.74))

EYE_X = 0.038
EYE_Z = HEAD.z - 0.022
EW, EH = 0.018, 0.0148  # 눈 반폭, 반높이 (참고 모델: 옆으로 긴 아몬드꼴)
if BOY:
    EW, EH = 0.0172, 0.0124


def lash_width(t):
    w = (0.0034 if BOY else 0.0048) * (0.5 + 0.5 * math.sin(math.pi * min(t * 1.1, 1.0)) ** 0.5)
    if t < 0.2:  # 바깥쪽 끝은 꼬리처럼 굵게
        w += 0.0018 * (0.2 - t) / 0.2
    return w


def open_eye(expr, h, s, iris_scale=1.0, lid_drop=0.0, look=(0.0, 0.0), lid_tilt=0.0):
    ex, ez = EYE_X * s, EYE_Z
    d = 0.0011
    ix, iz = ex + look[0] * s - 0.0005 * s, ez + 0.0008 + look[1]
    decal(expr, "white", disc(ex, ez, EW, EH, squash_top=0.3, corner=0.3, side=s), EYE_WHITE, h, d)
    ir, irz = 0.0128 * iris_scale, 0.0152 * iris_scale
    decal(expr, "iris_rim", disc(ix, iz, ir, irz), IRIS_DARK, h, d + 0.0004)
    decal(expr, "iris", disc(ix, iz - irz * 0.04, ir * 0.9, irz * 0.92), IRIS, h, d + 0.0006)
    decal(expr, "iris_low", disc(ix, iz - irz * 0.42, ir * 0.66, irz * 0.42), IRIS_LIGHT, h, d + 0.0008)
    decal(expr, "iris_top", disc(ix, iz + irz * 0.62, ir * 0.9, irz * 0.36), IRIS_DARK, h, d + 0.0009)
    decal(expr, "pupil", disc(ix, iz - irz * 0.05, ir * 0.07, irz * 0.26), PUPIL, h, d + 0.0011)
    # 반짝임은 두 눈 모두 화면 오른쪽에 작고 납작하게
    decal(expr, "glint", disc(ix + ir * 0.42, iz + irz * 0.3, 0.0036, 0.0032, seg=16), GLINT, h, d + 0.0015)
    decal(expr, "glint2", disc(ix - ir * 0.4, iz - irz * 0.45, 0.0016, 0.0013, seg=12), GLINT, h, d + 0.0015)
    # 위 눈꺼풀 선: lid_drop만큼 내려오고, 그 위는 피부로 덮는다
    drop = EH * 1.8 * lid_drop
    lid = ellipse_pts(ex, ez - drop, EW * 1.16, EH * 0.96, -14, 172, 26, side=s)
    decal(expr, "lash", band(lid, lash_width, tilt=lid_tilt * s, pivot=(ex, ez)), LASH, h, d + 0.0018, nearest=True)
    if lid_drop or lid_tilt:
        cover = ellipse_pts(ex, ez - drop, EW * 1.25, EH * 0.98, -10, 190, 24, side=s)
        top = [(x, ez + EH * 1.6) for x, _ in reversed(cover)]
        verts, faces = band(cover, lambda t: 0.0, tilt=lid_tilt * s, pivot=(ex, ez))
        cov = [verts[2 * i] for i in range(len(cover))]
        poly = cov + top
        decal(expr, "lid", fan(poly, (ex, ez + EH * 1.2)), LID_SKIN, h, d + 0.0016, nearest=True)
    # 쌍꺼풀 선: 눈꺼풀 선 위로 가늘게
    crease = ellipse_pts(ex + 0.001 * s, ez - drop + 0.004, EW * 1.02, EH * 0.98, 15, 160, 18, side=s)
    decal(expr, "crease", band(crease, lambda t: 0.0007 * math.sin(math.pi * t) + 0.0002, tilt=lid_tilt * s, pivot=(ex, ez)), CREASE, h, d + 0.0012, nearest=True)
    # 아래 눈꺼풀: 바깥쪽 절반만 옅게
    low = ellipse_pts(ex, ez + 0.001, EW * 0.97, EH, 300, 350, 10, side=s)
    decal(expr, "lash_low", band(low, lambda t: 0.0009 * math.sin(math.pi * t) + 0.0002), CREASE, h, d + 0.0018, nearest=True)


def closed_eye(expr, h, s, happy=True):
    ex, ez = EYE_X * s, EYE_Z
    if happy:  # ∩ 웃는 눈
        pts = ellipse_pts(ex, ez - 0.006, EW * 0.95, 0.011, 10, 170, 20, side=s)
    else:  # ∪ 편안히 감은 눈
        pts = ellipse_pts(ex, ez + 0.004, EW * 1.05, 0.008, 195, 345, 20, side=s)
    decal(expr, "closed", band(pts, lambda t: 0.0038 * (0.4 + 0.6 * math.sin(math.pi * t))), LASH, h, 0.0028)


def brow(expr, h, s, lift=0.0, tilt=0.0):
    """tilt > 0: 안쪽 끝이 올라감 (슬픔·걱정), < 0: 안쪽 끝이 내려감 (화남)"""
    bx, bz = (EYE_X + 0.002) * s, EYE_Z + 0.033 + lift
    pts = ellipse_pts(bx, bz - 0.006, 0.022, 0.007, 25, 155, 16, side=s)
    shape = band(pts, lambda t: 0.0024 * (0.35 + 0.65 * math.sin(math.pi * (0.15 + 0.7 * t))), tilt=-tilt * s, pivot=(bx, bz))
    decal(expr, "brow", shape, BROW, h, 0.0016)  # 참고 모델처럼 앞머리 밑에 숨는다


MZ = HEAD.z - 0.079


def mouth(expr, h, kind):
    if kind == "smile":
        pts = ellipse_pts(0.0, MZ + 0.004, 0.009, 0.005, 200, 340, 14)
        decal(expr, "mouth", band(pts, lambda t: 0.0014 + 0.0006 * math.sin(math.pi * t)), MOUTH, h, 0.0014)
    elif kind == "open":  # 웃으며 벌린 입: 위는 평평, 아래는 둥글게
        pts = ellipse_pts(0.0, MZ + 0.004, 0.011, 0.012, 180, 360, 18)
        decal(expr, "mouth", fan(pts, (0.0, MZ - 0.002)), MOUTH_IN, h, 0.0012)
        decal(expr, "tongue", disc(0.0, MZ - 0.004, 0.0065, 0.0035), TONGUE, h, 0.0015)
        decal(expr, "mouth_line", band(pts + [pts[0]], lambda t: 0.0011), MOUTH, h, 0.0017)
    elif kind == "o":
        decal(expr, "mouth", disc(0.0, MZ, 0.0045, 0.006), MOUTH_IN, h, 0.0012)
        decal(expr, "mouth_line", band(ellipse_pts(0.0, MZ, 0.0045, 0.006, 0, 360, 20), lambda t: 0.001), MOUTH, h, 0.0015)
    elif kind == "frown":
        pts = ellipse_pts(0.0, MZ - 0.006, 0.008, 0.004, 20, 160, 12)
        decal(expr, "mouth", band(pts, lambda t: 0.0014), MOUTH, h, 0.0014)
    elif kind == "flat":
        pts = [(-0.006 + 0.012 * i / 8, MZ + 0.0005 * math.sin(i)) for i in range(9)]
        decal(expr, "mouth", band(pts, lambda t: 0.0012), MOUTH, h, 0.0014)
    elif kind == "grit":  # 이를 악문 화난 입
        pts = ellipse_pts(0.0, MZ - 0.002, 0.01, 0.005, 180, 360, 14)
        decal(expr, "mouth", fan(pts, (0.0, MZ - 0.004)), EYE_WHITE, h, 0.0012)
        decal(expr, "mouth_line", band(pts + [pts[0]], lambda t: 0.0012), MOUTH, h, 0.0016)


def blush(expr, h, strong=False):
    if BOY and not strong:
        return
    for s in (1, -1):
        bz = HEAD.z - 0.058
        for i, (k, mat) in enumerate(zip((1.0, 0.72, 0.45), BLUSHES)):
            decal(expr, "blush", disc((EYE_X + 0.006) * s, bz + 0.004, 0.012 * k, 0.0055 * k * (1.3 if strong else 1.0)), mat, h, 0.0004 + 0.0001 * i, nearest=True)
        # 볼의 빗금 (참고 모델처럼 늘 옅게, 부끄러울 때 진하게)
        for k in range(3):
            x = (EYE_X + 0.001 + k * 0.0045) * s
            decal(expr, "hatch", band([(x - 0.0012 * s, bz + 0.001), (x + 0.0012 * s, bz + 0.0065)], lambda t: 0.0006 if not strong else 0.0009), BLUSH_LINE if not strong else MOUTH, h, 0.0008)


EXPRESSIONS = ["neutral", "smile", "laugh", "surprised", "angry", "sad", "shy", "wink", "sleepy"]
MOUTHS = {"neutral": "flat", "smile": "smile", "laugh": "open", "surprised": "o", "angry": "grit", "sad": "frown", "shy": "flat", "wink": "open", "sleepy": "flat"}


def face(h):
    for e in EXPRESSIONS:
        decal(e, "nose", disc(0.0, HEAD.z - 0.047, 0.0012, 0.001, seg=10), NOSE, h, 0.0008)
        for s in (1, -1):
            if e == "neutral":
                open_eye(e, h, s)
                brow(e, h, s)
            elif e == "smile":
                open_eye(e, h, s, lid_drop=0.12)
                brow(e, h, s, lift=0.002, tilt=0.08)
            elif e == "laugh":
                closed_eye(e, h, s, happy=True)
                brow(e, h, s, lift=0.004, tilt=0.12)
            elif e == "surprised":
                open_eye(e, h, s, iris_scale=0.78)
                brow(e, h, s, lift=0.008)
            elif e == "angry":
                open_eye(e, h, s, lid_drop=0.18, lid_tilt=-0.22)
                brow(e, h, s, lift=-0.004, tilt=-0.38)
            elif e == "sad":
                open_eye(e, h, s, lid_drop=0.12, look=(0, -0.002), lid_tilt=0.15)
                brow(e, h, s, lift=0.002, tilt=0.35)
            elif e == "shy":
                open_eye(e, h, s, lid_drop=0.2, look=(-0.003, -0.003))
                brow(e, h, s, tilt=0.22)
            elif e == "wink":
                if s > 0:
                    open_eye(e, h, s)
                else:
                    closed_eye(e, h, s, happy=True)
                brow(e, h, s, lift=0.003 if s > 0 else -0.001, tilt=0.05)
            elif e == "sleepy":
                open_eye(e, h, s, lid_drop=0.45, look=(0, -0.002))
                brow(e, h, s, lift=-0.001, tilt=0.1)
        mouth(e, h, MOUTHS[e])
        blush(e, h, strong=e in ("shy", "laugh"))
        if e == "sad":
            for s in (1, -1):
                decal(e, "tear", disc((EYE_X + 0.014) * s, EYE_Z - 0.019, 0.0024, 0.0035), TEAR, h, 0.002)


# ---------------------------------------------------------------- 머리카락: 참고 모델 외곽을 따른 둥근 단발 껍데기


def smoothstep(a, b, x):
    t = min(1.0, max(0.0, (x - a) / (b - a)))
    return t * t * (3 - 2 * t)


BANGS = sorted((float(k), v) for k, v in json.load(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "girlA_bangs.json"), encoding="utf-8")).items())
BANG_X = 0.058


def bang_bottom(x):
    """정면에서 본 앞머리 끝 높이 (머리 단위). 가까운 값을 살짝 고르게 평균"""
    w = [(v, max(0.0, 0.0035 - abs(k - x))) for k, v in BANGS]
    sw = sum(b for _, b in w)
    z = (sum(v * b for v, b in w) / sw if sw > 0 else -0.1) + 0.004
    # 눈 위에서는 눈꺼풀 위까지만 (눈을 가린 앞머리는 무섭게 보인다). 미간은 조금 더 내려와도 된다
    eye_top = EYE_Z - HEAD.z + EH + 0.005
    near_eye = smoothstep(0.012, 0.018, abs(x)) * smoothstep(0.072, 0.064, abs(x))
    if BOY:
        return max(z + 0.008, eye_top + 0.012) if abs(x) < 0.064 else z + 0.008
    return max(z, eye_top * near_eye + (eye_top - 0.008) * (1.0 - near_eye)) if abs(x) < 0.064 else z


def hair():
    g = ENV["hair"]
    # 방위마다 정수리에서 아래로 끊기지 않고 이어진 데까지가 머리카락 (앞은 앞머리 끝, 옆·뒤는 턱 높이)
    bottom = []
    mask = [[False] * NEL for _ in range(NAZ)]
    for a in range(NAZ):
        e = NEL - 1
        gap = 0
        low = e
        while e >= 0:
            if g[a][e] is not None:
                low, gap = e, 0
            else:
                gap += 1
                # 정수리 쪽은 잰 점이 성글어 빈칸이 있어도 이어진 것으로 본다
                if gap > 1 and EL0 + e * DEL < 50:
                    break
            e -= 1
        for k in range(low, NEL):
            mask[a][k] = True
        bottom.append(EL0 + low * DEL)
    # 앞머리: 참고 모델을 정면에서 본 머리카락 끝선(x → z)을 따라 내린다
    for a in range(NAZ):
        az = -180.0 + (a + 0.5) * 360.0 / NAZ
        if abs(az) > 75:
            continue
        el = 80.0
        best = bottom[a]
        while el > -60:
            r = g[a][min(max(int(round((el - EL0) / DEL)), 0), NEL - 1)] or R * 1.08
            p = direction(az, el) * r
            if abs(p.x) < BANG_X:
                if p.z < bang_bottom(p.x):
                    break
                best = el
            elif el < bottom[a]:
                break
            el -= 0.5
        bottom[a] = min(bottom[a], best) if abs(az) > 40 else best
        for k in range(NEL):
            if EL0 + k * DEL >= bottom[a] - DEL:
                mask[a][k] = True
    for _ in range(6):
        b2 = bottom[:]
        for a in range(NAZ):
            az = -180.0 + (a + 0.5) * 360.0 / NAZ
            if abs(az) > 45:
                b2[a] = 0.25 * bottom[(a - 1) % NAZ] + 0.5 * bottom[a] + 0.25 * bottom[(a + 1) % NAZ]
        bottom[:] = b2
    gg = smooth(fill(g, mask), 1)
    # 얼굴을 뚫지 않게: 머리카락은 늘 얼굴보다 조금 앞에
    hg = head_grid()
    gg = [[max(v, hg[a][e] + 0.011) if v is not None else v for e, v in enumerate(row)] for a, row in enumerate(gg)]
    if CUR["volume"] < 1.0:
        # 짧은 머리·묶은 머리는 머리통에 더 붙는다
        gg = [[hg[a][e] + 0.011 + (v - hg[a][e] - 0.011) * CUR["volume"] if v is not None else v for e, v in enumerate(row)]
              for a, row in enumerate(gg)]
    # 곧게 떨어뜨려도 끝 높이(z)는 참고 모델 그대로: 잰 끝의 높이를 새 각도로 바꾼다
    for a in range(NAZ):
        if bottom[a] >= HANG_EL:
            continue
        az = -180.0 + (a + 0.5) * 360.0 / NAZ
        z_b = (sample(gg, az, bottom[a]) or R * 1.1) * math.sin(math.radians(bottom[a])) * 0.94
        h0 = (sample(gg, az, HANG_EL) or R * 1.1) * math.cos(math.radians(HANG_EL)) * 0.985
        w = hang_weight(az)
        bottom[a] = w * math.degrees(math.atan2(z_b, h0)) + (1 - w) * bottom[a]
    # 옆·뒤 끝 높이를 참고 모델에서 잰 높이로: 옆은 턱 아래까지, 뒤는 목덜미에서 조금 위
    for a in range(NAZ):
        az = -180.0 + (a + 0.5) * 360.0 / NAZ
        w = smoothstep(*CUR["blend"], abs(az))
        if w <= 0.0:
            continue
        zt = end_height(abs(az))
        el = -10.0
        while el > -82.0 and hang(gg, az, el) * math.sin(math.radians(el)) > zt:
            el -= 0.25
        bottom[a] = w * el + (1 - w) * bottom[a]
    global HAIR_HEAD
    HAIR_HEAD = hg
    cols, rows = 288, 40
    bm = bmesh.new()
    grid = []
    for i in range(cols):
        az = -180.0 + (i + 0.5) * 360.0 / cols
        fa = ((az + 180.0) / 360.0 * NAZ - 0.5) % NAZ
        a0 = int(fa)
        t = fa - a0
        low = bottom[a0] * (1 - t) + bottom[(a0 + 1) % NAZ] * t + 4.0
        col = []
        for j in range(rows):
            u = j / rows
            el = low + (88.0 - low) * (u**1.3)
            r = hang(gg, az, el) * 0.985
            col.append(bm.verts.new(HEAD + bob(az, el, low - 4.0, r)))
        grid.append(col)
    top = bm.verts.new(HEAD + Vector((0, 0, sample(gg, 0.0, 90.0) or R * 1.2)))
    for i in range(cols):
        a, b = grid[i], grid[(i + 1) % cols]
        for j in range(rows - 1):
            bm.faces.new((a[j], b[j], b[j + 1], a[j + 1]))
        bm.faces.new((a[-1], b[-1], top))
    me = bpy.data.meshes.new("hair")
    bm.to_mesh(me)
    h = link("hair", me)
    thick = h.modifiers.new("thick", "SOLIDIFY")
    thick.thickness = 0.008
    thick.offset = -1.0
    finish(h, HAIR, outline=0.0022, smooth=1)
    h.visible_shadow = False  # 얼굴에 지저분한 그림자를 드리우지 않게
    hair_locks(gg, bottom)


def hang(gg, az, el):
    """머리카락 반지름: 귀 높이 아래로는 수평 거리를 유지해 곧게 떨어진다 (목 쪽으로 말려 들어가지 않게)"""
    r = sample(gg, az, el) or R * 1.1
    if el < HANG_EL:
        r0 = sample(gg, az, HANG_EL) or R * 1.1
        rh = max(r, r0 * math.cos(math.radians(HANG_EL)) / math.cos(math.radians(el)) * 0.985)
        r += (rh - r) * hang_weight(az)
    return r


HAIR_HEAD = None  # 머리통 반지름 격자 (hair()가 채운다)
# 머리 모양: end = 방위 |az| → 끝 높이 z (머리 단위, 머리 중심 기준), blend = 이 방위부터 그 높이를 따른다,
# volume = 숱 (머리통에서 떨어진 정도 배율), taper/span = 끝에서 위로 span°까지 목 쪽으로 오므리는 정도,
# nape = 뒤통수 아래가 목덜미로 감겨 드는 정도
HAIR_STYLES = {
    # 참고 모델에서 잰 둥근 단발 (주인공)
    "bob": dict(end=[(60.0, -0.104), (90.0, -0.112), (120.0, -0.111), (150.0, -0.11), (180.0, -0.113)],
                blend=(50.0, 65.0), volume=1.0, taper=0.27, span=24.0, nape=0.7),
    # 긴 생머리: 옆은 어깨 위, 뒤는 등 가운데까지 곧게 (등에서 뜨지 않게 아래로 갈수록 몸 쪽으로)
    "long": dict(end=[(60.0, -0.12), (90.0, -0.13), (120.0, -0.17), (150.0, -0.21), (180.0, -0.22)],
                 blend=(50.0, 65.0), volume=0.92, taper=0.32, span=50.0, nape=0.0),
    # 포니테일: 옆·뒤를 묶어 올려 귀가 보이고, 뒤통수에서 꼬리가 내려온다
    "pony": dict(end=[(30.0, -0.04), (90.0, -0.05), (120.0, -0.07), (150.0, -0.085), (180.0, -0.09)],
                 blend=(38.0, 52.0), volume=0.7, taper=0.1, span=16.0, nape=0.0, tail=True),
    # 남자 짧은 머리: 옆은 귀 높이(구레나룻), 뒤는 목덜미 위
    "short": dict(end=[(30.0, -0.03), (60.0, -0.036), (90.0, -0.04), (120.0, -0.058), (150.0, -0.076), (180.0, -0.085)],
                  blend=(36.0, 50.0), volume=0.55, taper=0.27, span=24.0, nape=0.7),
    # 남자 덮은 머리: 귀를 반쯤 덮고 뒤는 목덜미까지 내려오는 부드러운 머리
    "mid": dict(end=[(30.0, -0.045), (60.0, -0.06), (90.0, -0.072), (120.0, -0.088), (150.0, -0.1), (180.0, -0.104)],
                blend=(36.0, 50.0), volume=0.72, taper=0.3, span=26.0, nape=0.75),
}
STYLES = ["short", "mid"] if BOY else ["bob", "long", "pony"]  # 첫째가 기본 (미리보기·내 캐릭터)
CUR = HAIR_STYLES[STYLES[0]]
STYLE_OF = {}  # 머리 모양별 물체 이름 → 모양 (게임은 사람마다 하나만 그린다)


def end_height(az):
    end = CUR["end"]
    for (a0, z0), (a1, z1) in zip(end, end[1:]):
        if az <= a1:
            t = min(max((az - a0) / (a1 - a0), 0.0), 1.0)
            return z0 + (z1 - z0) * t
    return end[-1][1]


def hair_styles():
    global CUR
    for i, style in enumerate(STYLES):
        CUR = HAIR_STYLES[style]
        before = set(bpy.data.objects)
        hair()
        if CUR.get("tail"):
            pony_tail()
        for o in set(bpy.data.objects) - before:
            STYLE_OF[o.name] = style
            o.hide_render = i > 0  # 미리보기 그림에는 기본 머리만


def pony_tail():
    """뒤통수에서 묶어 내린 꼬리와 머리끈 (머리 단위 좌표, 뒤 = +y)"""
    c = Chains()
    c.chain([(0.0, 0.114, 0.032), (0.0, 0.134, 0.004), (0.0, 0.142, -0.065), (0.0, 0.137, -0.145), (0.0, 0.127, -0.205), (0.0, 0.119, -0.245)],
            [(0.02, 0.018), (0.03, 0.028), (0.034, 0.03), (0.028, 0.025), (0.017, 0.015), (0.004, 0.004)])
    tail = c.build("hair_tail", HAIR, outline=0.0022)
    tail.visible_shadow = False
    bm = bmesh.new()
    bmesh.ops.create_cone(bm, cap_ends=False, segments=24, radius1=0.021, radius2=0.021, depth=0.012,
                          matrix=Matrix.Translation((0.0, 0.122, 0.03)) @ Matrix.Rotation(math.radians(70), 4, "X"))
    me = bpy.data.meshes.new("hair_tie")
    bm.to_mesh(me)
    tie = link("hair_tie", me)
    th = tie.modifiers.new("thick", "SOLIDIFY")
    th.thickness = 0.008
    finish(tie, RIBBON, outline=0.0018, smooth=1)


def bob(az, el, end_el, r):
    """둥근 단발: 귀 아래로 내려갈수록 목 쪽으로 오므라든다 (높이는 그대로, 수평 거리만 줄인다).
    참고 모델은 끝에서 위로 약 20° 사이에 수평 거리가 25~30% 줄어든다. 앞머리는 그대로"""
    p = direction(az, el) * r
    w = smoothstep(50.0, 70.0, abs(az))
    t = min(max(1.0 - (el - end_el) / CUR["span"], 0.0), 1.1)
    k = 1.0 - CUR["taper"] * w * t * t
    if k < 1.0 and HAIR_HEAD is not None:
        # 얼굴·머리통은 뚫지 않게
        hr = sample(HAIR_HEAD, az, el)
        if hr is not None:
            h = math.hypot(p.x, p.y)
            floor = (hr + 0.011) * math.cos(math.radians(el))
            if h > 1e-6:
                k = max(k, min(1.0, floor / h))
    return Vector((p.x * k, p.y * k, p.z))


def hang_weight(az):
    """옆은 곧게 떨어지고, 뒤통수 쪽은 참고 모델처럼 목덜미로 감겨 들어간다 (앞에서 턱 밑으로 안 비치게)"""
    return 1.0 - CUR["nape"] * min(1.0, max(0.0, (abs(az) - 110.0) / 60.0))


HANG_EL = -22.0


def hair_locks(gg, bottom):
    """껍데기 위에 겹치는 머리 다발: 정수리에서 내려와 끝이 뾰족해진다. 끝선은 참고 모델 끝선을 따른다"""

    def lowf(az):
        fa = ((az + 180.0) / 360.0 * NAZ - 0.5) % NAZ
        a0 = int(fa)
        t = fa - a0
        return bottom[a0] * (1 - t) + bottom[(a0 + 1) % NAZ] * t

    bm = bmesh.new()
    rows, across = 26, 9
    step = 18.0
    for n in range(int(360 / step)):
        c = -180.0 + n * step + (2.0 if n % 2 else -1.0)
        front = abs(c) < 60
        hw = 11.0 if not front else 9.0
        extra = (0.0008 if n % 2 else 0.0016) * (0.6 if front else 1.0)
        bulge = 0.0012 if front else 0.002
        # 다발 끝은 참고 모델처럼 뾰족하게 갈라진다 (길이는 다발마다 다르게), 얼굴 앞은 짧게 (눈을 가리지 않게)
        tip = (4.0 + (n * 7 % 3) * 1.2) * (0.35 if abs(c) <= 40 else 0.75)
        top = 62.0 - (n * 5 % 3) * 5
        grid = []
        for k in range(across):
            t = -1.0 + 2.0 * k / (across - 1)
            az = c + hw * t
            end = lowf(az) - tip * (1.0 - abs(t)) ** 1.5
            col = []
            for j in range(rows):
                u = j / (rows - 1)
                el = top + (end - top) * (u**0.9)
                # 위쪽은 좁게 시작해 정수리로 모인다
                w = min(1.0, u * 4.0) ** 0.7
                a = c + hw * t * w
                r = hang(gg, a, max(el, lowf(a) + 1.0))
                r += extra + bulge * (1.0 - t * t)
                r -= (extra + bulge * (1.0 - t * t)) * max(0.0, 1.0 - u * 5.0)  # 위 끝은 껍데기 속으로 스며든다
                col.append(bm.verts.new(HEAD + bob(a, el, lowf(a), r)))
            grid.append(col)
        for k in range(across - 1):
            for j in range(rows - 1):
                bm.faces.new((grid[k][j], grid[k][j + 1], grid[k + 1][j + 1], grid[k + 1][j]))
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    me = bpy.data.meshes.new("hair_locks")
    bm.to_mesh(me)
    h = link("hair_locks", me)
    thick = h.modifiers.new("thick", "SOLIDIFY")
    thick.thickness = 0.003
    thick.offset = -1.0
    finish(h, HAIR, outline=0.0, smooth=1)
    h.visible_shadow = False

# ================================================================ 장면

for o in list(bpy.data.objects):
    bpy.data.objects.remove(o)

body()
clothes()
scarf_and_bag()
before = set(bpy.data.objects)
HEAD_OBJ = head()
face(HEAD_OBJ)
hair_styles()
glasses(HEAD_OBJ).hide_render = True
pivot = bpy.data.objects.new("head_pivot", None)
bpy.context.collection.objects.link(pivot)
pivot.location = HEAD_AT
pivot.scale = (K, K, K)
for o in set(bpy.data.objects) - before - {pivot}:
    o.parent = pivot

sc = bpy.context.scene
for eng in ("BLENDER_EEVEE", "BLENDER_EEVEE_NEXT"):
    try:
        sc.render.engine = eng
        break
    except TypeError:
        pass
sc.view_settings.view_transform = "Standard"
world = bpy.data.worlds.new("w")
sc.world = world
world.use_nodes = True
world.node_tree.nodes["Background"].inputs[0].default_value = lin((0.8, 0.84, 0.92))
world.node_tree.nodes["Background"].inputs[1].default_value = 0.25

sun = bpy.data.objects.new("sun", bpy.data.lights.new("sun", "SUN"))
sun.data.energy = 3.0
sun.data.angle = 0.02
sun.rotation_euler = Vector((-0.8, -0.5, 0.75)).to_track_quat("Z", "Y").to_euler()
bpy.context.collection.objects.link(sun)

cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam"))
bpy.context.collection.objects.link(cam)
sc.camera = cam


def show(expr):
    for e, o in FEATURES:
        o.hide_render = e != expr
        o.hide_viewport = e != expr


def shoot(name, target, dist, lens, yaw=-25, pitch=4, size=(900, 1200)):
    sc.render.resolution_x, sc.render.resolution_y = size
    cam.data.lens = lens
    y, p = math.radians(yaw), math.radians(pitch)
    cam.location = target + Vector((math.sin(y) * math.cos(p), -math.cos(y) * math.cos(p), math.sin(p))) * dist
    cam.rotation_euler = (target - cam.location).to_track_quat("-Z", "Y").to_euler()
    sc.render.filepath = os.path.join(OUT, name)
    bpy.ops.render.render(write_still=True)


ONLY = os.environ.get("SHOTS", "all")
show("neutral")
shoot("front.png", Vector((0, 0, 0.75)), 3.1, 50, yaw=-8)
shoot("side.png", Vector((0, 0, 0.75)), 3.1, 50, yaw=-90, pitch=2)
shoot("face.png", HEAD_AT + Vector((0, 0, -0.03)), 0.95, 85, yaw=-20, pitch=2)
if ONLY == "all":
    for e in EXPRESSIONS:
        show(e)
        shoot(f"face_{e}.png", HEAD_AT + Vector((0, 0, -0.04)), 0.77, 85, yaw=-12, pitch=2, size=(600, 600))
    show("neutral")
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(OUT, "anime_girl.blend"))


# ================================================================ 게임으로 내보내기 (EXPORT=경로.glb)
#
# 게임(Terrive)의 캐릭터는 뼈마다 붙은 딱딱한 조각으로 움직인다 (models.rs, skeleton.rs).
# - 팔을 T자에서 몸 옆으로 내린다 (어깨 근처는 부드럽게 휘게).
# - 조각을 뼈별로 나눈다: 머리(얼굴·머리카락·얼굴 그림), 가슴(몸통·셔츠·스카프), 위팔·아래팔(소매·손),
#   엉덩이(치마), 허벅지·정강이(다리·양말·구두).
# - 관절 둘레는 두 뼈 사이에서 살이 휜다: 조각 이름의 "bend_<뼈>"가 두 번째 뼈, 정점 색의 알파가 그 뼈 쪽
#   무게 (게임 셰이더가 두 뼈 행렬을 무게로 섞는다). 어깨·팔꿈치·허리·목·엉덩이·무릎, 그리고 치마 앞자락은
#   허벅지를 따라간다 (걸으면 살짝 흔들리고, 앉으면 허벅지 위로 눕는다).
# - 관절 자리는 "pivot__뼈" 빈 물체로 넣는다 (게임이 읽어 뼈 회전 중심으로 쓴다).
# - 색: 재질의 밝은 쪽 색을 조각 색으로. 세일러 깃처럼 위치로 색이 갈리는 재질은 경계선을 따라
#   면을 잘라(bisect) 면마다 정점 색을 굽는다 (그래야 줄무늬가 번지지 않는다).
# - 외곽선 껍데기 모디파이어는 끈다 (게임 셰이더가 외곽선을 그린다).

ARM_PIVOT_X, ARM_PIVOT_Z = 0.155, 1.1
# 게임 셀 셰이더는 햇빛 아래 색을 2배 넘게 밝힌다 (toon.wgsl toon_shade): 화면에 Blender와 비슷한 밝기로 보이게 낮춘다
GAME_GAIN = 0.5
ARM_DOWN = math.radians(80.0)  # 내린 팔이 몸에서 10도쯤 벌어진다


# 어깨뼈(쇄골) 안쪽 끝: 팔을 들면 여기를 중심으로 어깨가 따라 올라간다
SHOULDER_X, SHOULDER_Z = 0.03, 1.115
# 어깨선 (참고 모델 5번에 맞춘 값): 목 옆에서 어깨 끝까지 살짝만 내려오고 (거의 평평하게 높이),
# 팔은 몸 가까이 붙어 내려온다 (어깨가 넓게 벌어져 옷걸이처럼 보이지 않게)
SHOULDER_SLOPE = 0.015
ARM_IN = 0.03
CAP_IN = 0.01  # 어깨 끝(삼각근)이 옆으로 불룩 튀어나오지 않게
SHOULDER_LIFT = 0.02  # 목 옆에서 어깨 끝까지 윗선을 올린다 (목이 길어 보이지 않게, 윗선이 곧게)


def shape_shoulders(p, limb):
    """팔을 내린 자세 좌표에서 어깨선을 다듬는다. limb: 팔·아래팔·손 뼈에 붙은 점.
    팔은 몸 쪽으로 당기고, 몸통은 어깨 높이(가슴 옆은 그대로)만 같이 당겨 이음매가 벌어지지 않게"""
    ax = abs(p.x)
    s = 1.0 if p.x >= 0 else -1.0
    top = smoothstep(1.06, 1.12, p.z)
    z = p.z - SHOULDER_SLOPE * smoothstep(0.035, 0.16, ax) * smoothstep(1.02, 1.12, p.z)
    z += SHOULDER_LIFT * smoothstep(0.035, 0.075, ax) * (1.0 - smoothstep(0.14, 0.17, ax)) * top
    w = smoothstep(0.09, 0.16, ax)
    if not limb:
        # 가슴 옆(몸통 폭 안쪽)만 그대로 둔다. 그보다 바깥은 어느 뼈에 붙었든 팔과 함께 당긴다
        w *= max(smoothstep(1.02, 1.09, p.z), smoothstep(0.125, 0.15, ax))
    cap = smoothstep(0.12, 0.18, ax) * smoothstep(0.98, 1.05, p.z) * (1.0 - smoothstep(1.1, 1.15, p.z))
    return Vector(((ax - ARM_IN * w - CAP_IN * cap) * s, p.y, z))


def lower_arm(p):
    """T자 팔을 내린다: 어깨 관절 바깥쪽일수록 많이 돌아간다 (몸통·다리는 그대로).
    관절 안쪽은 돌리지 않는다 (안쪽 점이 돌면 위로 솟아 어깨 꼭대기가 각진다)"""
    w = smoothstep(0.14, 0.2, abs(p.x)) * smoothstep(0.95, 1.0, p.z)
    if w <= 0.0:
        return p
    s = 1.0 if p.x > 0 else -1.0
    pivot = Vector((ARM_PIVOT_X * s, 0.0, ARM_PIVOT_Z))
    rot = Matrix.Rotation(s * ARM_DOWN * w, 3, "Y")
    return pivot + rot @ (p - pivot)


def region_planes():
    """세일러 깃 색 경계 평면들 (sailor_regions와 같은 수치)"""
    planes = []
    for sd in (1, -1):
        planes.append(((0, 0, V_TIP), (sd, 0, -0.42)))
        for e in (0.0, 0.008, 0.0135, 0.0165, 0.019):
            planes.append(((0, 0, V_TIP - 0.012 + e), (sd, 0, -1.0)))
            planes.append(((sd * (BACK_W - e), 0, 0), (1, 0, 0)))
    for e in (0.0, 0.008, 0.0135, 0.0165, 0.019):
        planes.append(((0, 0, BACK_Z + e), (0, 0, 1)))
    for z in (V_TIP, V_TIP - 0.012, 1.122, 1.097, 1.104, 1.072, 1.079):
        planes.append(((0, 0, z), (0, 0, 1)))
    for y in (0.0, 0.02):
        planes.append(((0, y, 0), (0, 1, 0)))
    return planes


def region_color(mat_name, p):
    base, regions = REGIONS[mat_name]
    c = base[0]
    for mask, (lit, _) in regions(p.x, p.y, p.z):
        if mask > 0.5:
            c = lit
    return lin(c)[:3]


ELBOW_X = ARM[2][0]  # T자 자세에서 팔꿈치
WRIST_X = ARM[4][0]  # T자 자세에서 손목
KNEE_Z = LEG[2][2]
ANKLE_Z = LEG[5][2]


def part_bone(name, c):
    """조각(면 중심 c, T자 자세)이 붙을 뼈"""
    side = "l" if c.x > 0 else "r"
    if name.startswith(("head", "hair")) or name.split("_", 1)[0] in EXPRESSIONS:
        return "head"
    if name.startswith("hand"):
        return f"hand_{side}"
    if name.startswith("cuff"):
        return f"forearm_{side}"
    if name.startswith("sleeve"):
        return f"{'arm' if abs(c.x) < ELBOW_X else 'forearm'}_{side}"
    if name.startswith("shoe"):
        return f"foot_{side}"
    if name.startswith("sock"):
        return f"shin_{side}"
    if name.startswith("pants"):
        return "hips" if c.z >= 0.78 else f"{'thigh' if c.z > KNEE_Z else 'shin'}_{side}"
    if name.startswith("skirt"):
        return "hips"
    if name.startswith("body"):
        if c.z > 1.0 and abs(c.x) > 0.115:
            return f"{'arm' if abs(c.x) < ELBOW_X else 'forearm'}_{side}"
        if c.z < 0.78:
            return f"{'thigh' if c.z > KNEE_Z else 'shin'}_{side}"
    return "chest"


def pivots():
    """뼈 회전 중심 (팔을 내린 자세, Blender 좌표)"""
    out = {"hips": Vector((0, 0, 0.76)), "chest": Vector((0, -0.003, 0.88)), "head": Vector((0, 0.008, 1.17)),
           "shoulder_l": Vector((SHOULDER_X, 0, SHOULDER_Z)), "shoulder_r": Vector((-SHOULDER_X, 0, SHOULDER_Z)),
           # 용수철 뼈: 머리카락은 정수리에, 치마는 허리띠에 매달린다
           "hair": Vector((0, HEAD_AT.y, HEAD_AT.z + 0.1)), "skirt": Vector((0, 0, 0.88))}
    for s, side in ((1, "l"), (-1, "r")):
        out[f"arm_{side}"] = shape_shoulders(Vector((ARM_PIVOT_X * s, 0, ARM_PIVOT_Z)), True)
        out[f"forearm_{side}"] = shape_shoulders(lower_arm(Vector((ARM[2][0] * s, ARM[2][1], ARM[2][2]))), True)
        out[f"thigh_{side}"] = Vector((LEG[0][0] * s, LEG[0][1], LEG[0][2]))
        out[f"shin_{side}"] = Vector((LEG[2][0] * s, LEG[2][1], LEG[2][2]))
        out[f"foot_{side}"] = Vector((LEG[5][0] * s, LEG[5][1], LEG[5][2]))
        out[f"hand_{side}"] = shape_shoulders(lower_arm(Vector((WRIST_X * s, ARM[4][1], ARM[4][2]))), True)
    return out


def part_label(name, mat):
    label = _part_label(name, mat)
    if "acc_" in name:
        # 장신구 (사람마다 하나 또는 없음): acc_glasses / acc_scarf / acc_backpack
        label += "_" + "_".join(name[name.index("acc_"):].split(".")[0].split("_")[:2])
    if name in OUTFIT_OF:
        label += f"_opt_outfit_{OUTFIT_OF[name]}"  # 옷 한 벌 (게임이 사람마다 한 벌만 그린다)
    return label


def _part_label(name, mat):
    """게임이 읽는 이름 규칙: mat_skin/mat_hair(재질), blink(깜빡임), mouth_smile/mouth_open, noline"""
    expr = name.split("_", 1)[0]
    if expr in EXPRESSIONS:
        # 표정마다 얼굴 그림 한 벌: 게임이 상황에 맞는 표정 하나만 그린다 (expr_<표정>)
        what = name.split("_", 1)[1].split(".")[0]
        if what in ("mouth", "mouth_line", "tongue"):
            return f"expr_{expr}_mouth_noline"
        if what in ("nose", "brow", "blush", "hatch", "tear"):
            return f"expr_{expr}_face_mat_skin_noline"  # 볼터치 등은 피부처럼 따뜻한 그늘
        # 눈: 뜬 눈만 깜빡인다 (감은 눈·윙크는 그대로)
        blink = "_blink" if expr not in ("laugh", "wink") else ""
        return f"expr_{expr}_eye{blink}_noline"
    # tint_*: 마을 사람으로 쓸 때 사람마다 바꿔 칠하는 부위 (피부·머리카락·교복 상의·치마)
    if name.startswith("hand_"):
        return f"hand_{name.split('_')[1].split('.')[0]}_mat_skin_tint_skin"  # 손 모양 (게임이 하나만 그린다)
    if mat.startswith(("skin", "face")):
        return "mat_skin_tint_skin"
    if name in STYLE_OF:
        # 머리 모양 하나 (게임이 사람마다 하나만 그린다): opt_hair_<모양>
        opt = f"_opt_hair_{STYLE_OF[name]}"
        if mat.startswith("hair"):
            return ("mat_hair_noline_tint_hair" if name.startswith("hair_locks") else "mat_hair_tint_hair") + opt
        return "part" + opt
    if mat.startswith("hair"):
        return "mat_hair_noline_tint_hair" if name.startswith("hair_locks") else "mat_hair_tint_hair"
    if mat.startswith(("sailor", "shirt", "sweater", "hoodie")) and not mat.startswith("hoodie_string"):
        return "part_tint_outfit"
    if mat.startswith(("skirt", "pants")):
        return "part_tint_pants"
    return "part"


def influences(bone, bend, weight, p):
    """정점 하나가 따르는 뼈와 무게 {뼈: 무게}"""
    if weight is None:
        return {bone: 1.0}
    w = weight(p)
    if isinstance(w, dict):
        return w
    return {bone: 1.0 - w, bend: w}


# 게임의 뼈대 (부모 → 자식). 관절 자리는 pivots()
BONE_PARENT = {"hips": None, "chest": "hips", "head": "chest", "hair": "head", "skirt": "hips",
               "shoulder_l": "chest", "shoulder_r": "chest",
               "arm_l": "shoulder_l", "forearm_l": "arm_l", "arm_r": "shoulder_r", "forearm_r": "arm_r",
               "thigh_l": "hips", "shin_l": "thigh_l", "thigh_r": "hips", "shin_r": "thigh_r",
               "foot_l": "shin_l", "foot_r": "shin_r", "hand_l": "forearm_l", "hand_r": "forearm_r"}


def armature():
    """게임 뼈대와 같은 아마추어 (내보낼 때 glTF 스킨이 된다). 뼈 머리 = 관절 자리"""
    arm = bpy.data.armatures.new("rig")
    obj = bpy.data.objects.new("rig", arm)
    bpy.context.scene.collection.objects.link(obj)
    bpy.context.view_layer.objects.active = obj
    bpy.ops.object.mode_set(mode="EDIT")
    at = pivots()
    made = {}
    for name in BONE_PARENT:  # 부모가 먼저 나온다
        b = arm.edit_bones.new(name)
        b.head = at[name] * OUT_SCALE
        b.tail = b.head + Vector((0.0, 0.0, 0.05))
        if BONE_PARENT[name]:
            b.parent = made[BONE_PARENT[name]]
        made[name] = b
    bpy.ops.object.mode_set(mode="OBJECT")
    return obj


def bind(name, c):
    """조각(면 중심 c, T자 자세)의 (붙는 뼈, 휘는 쪽 뼈, 정점 위치 → 그 뼈 쪽 무게 또는 {뼈: 무게}).
    휘지 않으면 (뼈, None, None)"""
    side = "l" if c.x > 0 else "r"

    def joint(t, joints):
        # 가장 가까운 관절: (부모, 자식, 관절 자리, 반폭). 자식 쪽 무게는 관절 둘레에서 부드럽게 0→1
        parent, child, tj, h, coord = min(joints, key=lambda j: abs(j[4](c) - j[2]))
        return parent, child, lambda p: smoothstep(tj - h, tj + h, coord(p))

    ax = lambda p: abs(p.x)
    if name.startswith("hand"):
        # 손: 손목에서 아래팔과 이어진다 (손목이 꺾여도 끊기지 않게)
        return joint(c, [(f"forearm_{side}", f"hand_{side}", WRIST_X - 0.012, 0.018, ax)])
    arm = name.startswith(("sleeve", "cuff")) or (name.startswith("body") and c.z > 1.0 and abs(c.x) > 0.10)
    if arm:
        return joint(c, [("chest", f"shoulder_{side}", 0.075, 0.035, ax), (f"shoulder_{side}", f"arm_{side}", ARM_PIVOT_X + 0.01, 0.045, ax),
                         (f"arm_{side}", f"forearm_{side}", ELBOW_X, 0.03, ax),
                         (f"forearm_{side}", f"hand_{side}", WRIST_X - 0.012, 0.018, ax)])
    down = lambda p: -p.z  # 다리는 아래로 갈수록 자식
    if name.startswith(("sock", "shoe")) or (name.startswith(("body", "pants")) and c.z < 0.78):
        return joint(c, [("hips", f"thigh_{side}", -LEG[0][2], 0.04, down), (f"thigh_{side}", f"shin_{side}", -KNEE_Z, 0.035, down),
                         (f"shin_{side}", f"foot_{side}", -(ANKLE_Z + 0.03), 0.025, down)])
    if name.startswith("body"):
        up = lambda p: p.z
        return joint(c, [("hips", "chest", 0.86, 0.05, up), ("chest", "head", 1.17, 0.025, up)])
    if name.startswith("skirt"):
        # 치마는 용수철 뼈(펄럭임)에 붙고, 앞자락일수록·밑단일수록 허벅지를 따른다.
        # 가운데는 두 허벅지를 반씩 따라 (뼈 셋) 걸을 때 갈라지지 않고, 앉으면 함께 앞으로 덮인다
        def w(p):
            front = 0.25 + 0.75 * smoothstep(0.05, -0.05, p.y)
            # 허벅지 관절(0.72)보다 위에서 다 넘어가야 한다: 반반 섞인 정점은 90° 접힐 때 관절 쪽으로 쪼그라든다
            legs = smoothstep(0.86, 0.74, p.z) * front
            left = smoothstep(-0.04, 0.04, p.x)
            return {"skirt": 1.0 - legs, "thigh_l": legs * left, "thigh_r": legs * (1.0 - left)}
        return "skirt", "thighs", w
    if name.startswith("hair"):
        # 머리카락: 귀 높이부터 아래로 갈수록 용수철 뼈를 따라 출렁인다 (앞머리는 덜)
        def w(p):
            rel = p - HEAD_AT
            back = 0.35 + 0.65 * smoothstep(-0.08, -0.02, rel.y)
            return smoothstep(0.03, -0.11, rel.z) * back
        return "head", "hair", w
    bone = part_bone(name, c)
    if bone == "chest" and c.z > 1.0:
        # 윗옷의 어깨 부분은 어깨뼈를 따라 올라간다 (팔을 들 때 어깨선이 같이 움직이게)
        def w(p):
            s = smoothstep(0.05, 0.12, abs(p.x)) * smoothstep(1.0, 1.07, p.z)
            return {"chest": 1.0 - s, f"shoulder_{'l' if p.x > 0 else 'r'}": s}
        return "chest", "shoulders", w
    return bone, None, None


FACE_ROUND = 0.95  # 얼굴 법선을 앞쪽으로 펴는 정도


def export_game(path):
    keep = [o for o in bpy.data.objects if o.type == "MESH" and not o.name.endswith("_wrap")]
    for o in keep:
        o.hide_viewport = False
        for m in o.modifiers:
            # 외곽선은 게임이 그린다. 머리카락은 이미 촘촘해 매끈하게 나누지 않는다 (정점 수 줄이기)
            if m.name == "outline" or (m.name == "smooth" and o.name.startswith("hair")):
                m.show_viewport = False
    dg = bpy.context.evaluated_depsgraph_get()
    groups = {}  # (뼈, 이름표, 색 또는 None, 휘는 쪽 뼈) → [(정점 3개, 색, 무게 3개)]
    verts = 0
    for o in keep:
        mat = o.material_slots[0].material.name if o.material_slots else ""
        ev = o.evaluated_get(dg)
        me = ev.to_mesh()
        bm = bmesh.new()
        bm.from_mesh(me)
        ev.to_mesh_clear()
        bm.transform(o.matrix_world)
        regional = MAT_BASE.get(mat, (1.0, 1.0, 1.0)) is None
        if regional:
            for co, no in region_planes():
                geom = bm.verts[:] + bm.edges[:] + bm.faces[:]
                bmesh.ops.bisect_plane(bm, geom=geom, dist=1e-6, plane_co=co, plane_no=no)
        bmesh.ops.triangulate(bm, faces=bm.faces[:])
        bm.normal_update()
        label = part_label(o.name, mat) + "_fine"
        hairy = o.name.startswith("hair")
        for f in bm.faces:
            c = f.calc_center_median()
            bone, bend, weight = bind(o.name, c)
            ws = [influences(bone, bend, weight, v.co) for v in f.verts]
            color = region_color(mat, c) if regional else None
            if hairy:
                # 머리카락 안쪽 면(머리 쪽을 보는 면)은 그늘이 진다: 목 둘레에서 밝게 비치지 않게
                inner = f.normal.dot(c - HEAD_AT) < 0
                color = tuple(v * (0.42 if inner else 1.0) for v in MAT_BASE[mat])
            arm = o.name.startswith(("sleeve", "cuff", "body", "hand"))  # 팔은 몸·소매·끝동만 (머리카락은 그대로)
            # 팔을 내린 뒤, 머리 말고는 어깨선을 다듬는다
            lowered = [lower_arm(v.co.copy()) if arm else v.co.copy() for v in f.verts]
            limb = bone.startswith(("arm_", "forearm_", "hand_"))
            tri = [p if bone in ("head", "hair") else shape_shoulders(p, limb) for p in lowered]
            if o.name.split("_", 1)[0] in EXPRESSIONS:
                # 얼굴 그림은 한 장짜리라 게임이 뒷면을 버린다: 앞면이 얼굴 바깥을 보게
                n = (tri[1] - tri[0]).cross(tri[2] - tri[0])
                if n.dot(c - HEAD_AT) < 0:
                    tri.reverse()
                    ws.reverse()
            per_face = regional or hairy
            key = (bone, label, None if per_face else tuple(MAT_BASE.get(mat) or (1.0, 1.0, 1.0)), bend)
            groups.setdefault(key, []).append((tri, color, ws))
        bm.free()
    for o in list(bpy.data.objects):
        bpy.data.objects.remove(o, do_unlink=True)
    rig = armature()
    for bone, p in pivots().items():
        e = bpy.data.objects.new(f"pivot__{bone}", None)
        e.location = p * OUT_SCALE
        bpy.context.scene.collection.objects.link(e)
    for i, ((bone, label, color, bend), tris) in enumerate(sorted(groups.items(), key=lambda kv: str(kv[0]))):
        name = f"{bone}__{label}_{i}"
        mesh = bpy.data.meshes.new(name)
        vs, fs = [], []
        for tri, *_ in tris:
            b = len(vs)
            vs.extend(tuple(v * OUT_SCALE) for v in tri)
            fs.append((b, b + 1, b + 2))
        mesh.from_pydata(vs, [], fs)
        mesh.update()
        # 정점 색: 면마다 굽은 색 (없으면 흰색, 조각 색이 곱해진다)
        attr = mesh.color_attributes.new("Color", "FLOAT_COLOR", "CORNER")
        for poly, (_, c, _) in zip(mesh.polygons, tris):
            for li in poly.loop_indices:
                attr.data[li].color = (*(c or (1.0, 1.0, 1.0)), 1.0)
        mesh.color_attributes.active_color = attr
        obj = bpy.data.objects.new(name, mesh)
        # 정점 뼈 무게 (정점 그룹): 게임이 뼈 4개까지 무게대로 섞는다
        vgroups = {}
        for t, (_, _, ws) in enumerate(tris):
            for k, infl in enumerate(ws):
                for b, w in infl.items():
                    if w <= 1e-4:
                        continue
                    if b not in vgroups:
                        vgroups[b] = obj.vertex_groups.new(name=b)
                    vgroups[b].add([3 * t + k], w, "REPLACE")
        bm = bmesh.new()
        bm.from_mesh(mesh)
        bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-6)
        bm.to_mesh(mesh)
        bm.free()
        for poly in mesh.polygons:
            poly.use_smooth = True
        if bone == "head" and "mat_hair" not in label:
            # 만화풍 얼굴: 법선을 공 모양으로 펴서 코·볼 굴곡이 얼굴 한가운데 얼룩 그늘을 만들지 않게
            # (얼굴 그림도 같은 법선이어야 얼굴과 같은 밝기로 칠해진다)
            c0 = HEAD_AT * OUT_SCALE + Vector((0.0, 1.0, 0.12))  # 머리 뒤 먼 점: 얼굴은 한 면처럼 고르게 (애니 얼굴처럼 반으로 갈라지지 않게)
            mesh.normals_split_custom_set_from_vertices(
                [(v.normal * (1 - FACE_ROUND) + (v.co - c0).normalized() * FACE_ROUND).normalized() for v in mesh.vertices])
        m = bpy.data.materials.new(name)
        m.use_nodes = True
        m.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (*(c * GAME_GAIN for c in (color or (1.0, 1.0, 1.0))), 1.0)
        mesh.materials.append(m)
        bpy.context.scene.collection.objects.link(obj)
        obj.parent = rig
        mod = obj.modifiers.new("rig", "ARMATURE")
        mod.object = rig
        verts += len(mesh.vertices)
    bpy.ops.export_scene.gltf(filepath=path, export_format="GLB", export_apply=True, export_materials="EXPORT",
                              export_yup=True, export_vertex_color="ACTIVE", export_skins=True)
    print(f"[export] 조각 {len(groups)}개, 정점 {verts}개 → {path}")


if os.environ.get("EXPORT"):
    export_game(os.environ["EXPORT"])
