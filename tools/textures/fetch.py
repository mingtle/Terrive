"""Poly Haven(CC0)에서 재질 텍스처를 내려받아 게임용으로 바꾼다.

사용: python tools/textures/fetch.py            (assets/textures에 저장)

- 2k 원본을 받아 1024로 줄인다 (가까이서도 결이 보이게, 배포 크기는 적당히).
- 재질마다 세 장: <이름>_albedo.jpg(색), <이름>_normal.jpg(OpenGL 노멀), <이름>_arm.jpg(R: AO, G: 거칠기, B: 높이).
- "칠하는" 재질(벽, 지붕, 천)은 색을 빼고 밝기 무늬만 남긴다. 색은 게임이 건물·옷마다 칠한다.
- 결과와 출처는 assets/textures/README.md에 적는다.

내려받은 파일은 tools/textures/.cache에 두고 다시 받지 않는다 (git에 넣지 않음).
"""

import json
import os
import sys
import urllib.request

from PIL import Image, ImageOps, ImageStat

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
OUT = os.path.join(ROOT, "assets", "textures")
CACHE = os.path.join(os.path.dirname(__file__), ".cache")
SIZE = 1024
SOURCE = "2k"
UA = {"User-Agent": "terrive-asset-tool"}

# (게임 재질 이름, Poly Haven 에셋, 색을 빼고 게임이 칠하는지)
MATERIALS = [
    ("grass", "leafy_grass", False),
    ("dirt", "forrest_ground_01", False),
    ("cobble", "cobblestone_floor_08", False),
    ("plaster", "white_plaster_02", True),
    ("roof", "clay_roof_tiles_02", True),
    ("wood", "wood_planks", False),
    ("bark", "bark_willow_02", False),
    ("rock", "mossy_rock", False),
    ("sand", "dense_sand", False),
    ("concrete", "concrete_wall_008", True),
    ("cloth", "denim_fabric", True),
    ("knit", "knitted_fleece", True),
    ("asphalt", "asphalt_04", False),
    ("paving", "brick_pavement_02", False),
    ("brick", "brick_wall_02", False),
]


def get(url):
    os.makedirs(CACHE, exist_ok=True)
    path = os.path.join(CACHE, url.rsplit("/", 1)[1])
    if not os.path.exists(path):
        req = urllib.request.Request(url, headers=UA)
        with urllib.request.urlopen(req) as r, open(path, "wb") as f:
            f.write(r.read())
    return Image.open(path)


def files(asset):
    req = urllib.request.Request(f"https://api.polyhaven.com/files/{asset}", headers=UA)
    with urllib.request.urlopen(req) as r:
        return json.load(r)


def jpg(key, f):
    return f[key][SOURCE]["jpg"]["url"]


def height_map(f):
    """높이(Displacement): jpg가 없으면 png"""
    d = f["Displacement"][SOURCE]
    return ImageOps.grayscale(get((d.get("jpg") or d["png"])["url"]))


# 무늬 세기 (1: 사진 그대로). 칠한 벽은 얼룩이 너무 지저분해 보이지 않게 줄인다.
CONTRAST = {"plaster": 0.4, "concrete": 0.7}


def detail_only(img, contrast=1.0):
    """색을 빼고 밝기 무늬만 (평균 밝기 0.8 근처)"""
    grey = ImageOps.grayscale(img)
    mean = ImageStat.Stat(grey).mean[0] or 1.0
    target = 0.8 * 255.0
    grey = grey.point(lambda v: max(0, min(255, int(target + (v / mean * target - target) * contrast))))
    return Image.merge("RGB", (grey, grey, grey))


def save(img, name):
    img = img.convert("RGB").resize((SIZE, SIZE), Image.LANCZOS)
    img.save(os.path.join(OUT, name), quality=90, optimize=True)


def main():
    os.makedirs(OUT, exist_ok=True)
    rows = []
    only = sys.argv[1:]
    for name, asset, tinted in MATERIALS:
        if only and name not in only:
            continue
        f = files(asset)
        albedo = get(jpg("Diffuse", f)).convert("RGB")
        if tinted:
            albedo = detail_only(albedo, CONTRAST.get(name, 1.0))
        save(albedo, f"{name}_albedo.jpg")
        save(get(jpg("nor_gl", f)), f"{name}_normal.jpg")
        rough = ImageOps.grayscale(get(jpg("Rough", f)))
        ao = ImageOps.grayscale(get(jpg("AO", f))) if "AO" in f else Image.new("L", rough.size, 255)
        ao = ao.resize(rough.size)
        height = height_map(f).resize(rough.size) if "Displacement" in f else Image.new("L", rough.size, 128)
        height = ImageOps.autocontrast(height, cutoff=0.5)
        save(Image.merge("RGB", (ao, rough, height)), f"{name}_arm.jpg")
        rows.append((name, asset, tinted))
        print(f"[textures] {name} <- {asset}")
    if only:
        return
    with open(os.path.join(OUT, "README.md"), "w", encoding="utf-8") as out:
        out.write("# 재질 텍스처\n\n")
        out.write("모두 [Poly Haven](https://polyhaven.com)의 CC0 텍스처를 `tools/textures/fetch.py`로 1024 크기로 줄인 것이다.\n")
        out.write("CC0이므로 출처 표시 의무 없이 자유롭게 쓰고 배포할 수 있다 (고마움의 표시로 적어 둔다).\n\n")
        out.write("| 게임 재질 | Poly Haven 에셋 | 비고 |\n|---|---|---|\n")
        for name, asset, tinted in rows:
            note = "색을 빼고 무늬만 (게임이 칠함)" if tinted else ""
            out.write(f"| `{name}` | [{asset}](https://polyhaven.com/a/{asset}) | {note} |\n")
        out.write("\n파일: `<재질>_albedo.jpg`(색), `<재질>_normal.jpg`(OpenGL 노멀), `<재질>_arm.jpg`(R: AO, G: 거칠기, B: 높이).\n")


if __name__ == "__main__":
    main()
