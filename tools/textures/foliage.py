"""잎 카드 텍스처: Poly Haven(CC0) 나무의 잎 사진을 오려 잔가지 넷을 그린다.

사용: python tools/textures/foliage.py      (assets/textures/foliage_*.jpg)

- 원본: island_tree_02의 잎 텍스처 (검은 바탕에 잎 여덟 장).
- 결과는 1024 네모에 잔가지 네 개 (2x2 칸). 나무 메시의 잎 카드가 칸 하나씩 골라 쓴다.
- foliage_albedo.jpg: 잎 색. 잎 밖은 잎의 평균 색으로 채워 멀리서(작은 밉맵) 검게 번지지 않게 한다.
- foliage_arm.jpg: R AO(잎이 겹친 아래쪽은 조금 어둡게), G 거칠기, B 잎 모양 (255 잎, 0 뚫림).
- foliage_normal.jpg: 평평한 면 (잎맥만 살짝).

같은 결과가 나오도록 난수 씨앗을 고정한다.
"""

import math
import os
import random

from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageStat

from fetch import OUT, files, get

SIZE = 1024
CELL = SIZE // 2
SOURCE = "island_tree_02"


def leaf_images():
    """원본에서 잎을 한 장씩 오린다: (RGB, 잎 모양 L) 목록"""
    f = files(SOURCE)
    url = f["gltf"]["2k"]["gltf"]["include"][f"textures/{SOURCE}_leaves_diff_2k.jpg"]["url"]
    src = get(url).convert("RGB")
    lum = src.convert("L")
    mask = lum.point(lambda v: 255 if v > 20 else 0).filter(ImageFilter.MedianFilter(5))
    w, h = src.size
    leaves = []
    # 원본은 잎이 위·아래 두 줄로 놓여 있다: 줄마다 세로로 비어 있는 틈으로 나눈다
    for top, bottom in ((0, h // 2), (h // 2, h)):
        band = mask.crop((0, top, w, bottom))
        cols = [band.crop((x, 0, x + 1, band.height)).getbbox() is not None for x in range(w)]
        x = 0
        while x < w:
            if not cols[x]:
                x += 1
                continue
            start = x
            while x < w and cols[x]:
                x += 1
            if x - start < w * 0.04:
                continue
            box = band.crop((start, 0, x, band.height)).getbbox()
            if box is None:
                continue
            l, t, r, b = box
            region = (start + l, top + t, start + r, top + b)
            leaves.append((src.crop(region), mask.crop(region)))
    return leaves


def paste_leaf(canvas, shape, ao, leaf, at, angle, length, shade):
    """잎자루가 at에 오도록 잎을 돌려 붙인다. angle: 잎끝 방향 (도, 0은 위)"""
    rgb, m = leaf
    scale = length / rgb.height
    size = (max(1, int(rgb.width * scale)), max(1, int(rgb.height * scale)))
    rgb = rgb.resize(size, Image.LANCZOS)
    m = m.resize(size, Image.LANCZOS)
    if shade != 1.0:
        rgb = rgb.point(lambda v: min(255, int(v * shade)))
    rgb = rgb.rotate(-angle, resample=Image.BICUBIC, expand=True)
    m = m.rotate(-angle, resample=Image.BICUBIC, expand=True)
    # 잎자루(원본 아래 가운데)가 돌아간 뒤 놓이는 곳
    a = math.radians(angle)
    stem = (m.width / 2 - math.sin(a) * size[1] / 2, m.height / 2 + math.cos(a) * size[1] / 2)
    pos = (int(at[0] - stem[0]), int(at[1] - stem[1]))
    canvas.paste(rgb, pos, m)
    shape.paste(255, pos, m)
    # 새 잎이 덮은 아래 잎은 그늘진다
    dark = Image.new("L", canvas.size, 0)
    dark.paste(m, pos)
    ao.paste(ImageChops.multiply(ao, Image.new("L", ao.size, 205)), (0, 0), dark.filter(ImageFilter.GaussianBlur(10)))
    ao.paste(255, pos, m)


def twig(leaves, rng):
    """칸 하나: 아래에서 위로 휜 잔가지에 잎이 엇갈려 달린다"""
    avg = [0, 0, 0]
    canvas = Image.new("RGB", (CELL, CELL), (0, 0, 0))
    shape = Image.new("L", (CELL, CELL), 0)
    ao = Image.new("L", (CELL, CELL), 255)
    draw_c = ImageDraw.Draw(canvas)
    draw_s = ImageDraw.Draw(shape)
    bend = rng.uniform(-70, 70)
    pts = []
    for k in range(13):
        t = k / 12
        pts.append((CELL / 2 + bend * t * t + rng.uniform(-3, 3), CELL - 10 - t * (CELL - 110)))
    for a, b in zip(pts, pts[1:]):
        width = int(7 - 4 * (a[1] < CELL / 2))
        draw_c.line([a, b], fill=(78, 62, 44), width=width)
        draw_s.line([a, b], fill=255, width=width)
    count = rng.randint(14, 18)
    for k in range(count):
        t = 0.12 + 0.88 * k / (count - 1)
        i = min(int(t * 12), 11)
        f = t * 12 - i
        x = pts[i][0] + (pts[i + 1][0] - pts[i][0]) * f
        y = pts[i][1] + (pts[i + 1][1] - pts[i][1]) * f
        side = -1 if k % 2 else 1
        angle = side * rng.uniform(50, 85) * (1.0 - 0.5 * t) + bend * 0.25
        length = rng.uniform(135, 190) * (1.0 - 0.3 * t)
        paste_leaf(canvas, shape, ao, rng.choice(leaves), (x, y), angle, length, rng.uniform(0.85, 1.12))
    # 끝잎
    paste_leaf(canvas, shape, ao, rng.choice(leaves), pts[-1], bend * 0.3, 150, 1.05)
    return canvas, shape, ao


def main():
    rng = random.Random(0x1eaf)
    leaves = leaf_images()
    print(f"[foliage] 잎 {len(leaves)}장")
    albedo = Image.new("RGB", (SIZE, SIZE))
    shape = Image.new("L", (SIZE, SIZE))
    ao = Image.new("L", (SIZE, SIZE))
    for cy in range(2):
        for cx in range(2):
            c, s, a = twig(leaves, rng)
            albedo.paste(c, (cx * CELL, cy * CELL))
            shape.paste(s, (cx * CELL, cy * CELL))
            ao.paste(a, (cx * CELL, cy * CELL))
    # 잎 밖은 잎의 평균 색 (멀리서 잎 가장자리가 검게 번지지 않게)
    mean = tuple(int(v) for v in ImageStat.Stat(albedo, mask=shape).mean)
    fill = Image.new("RGB", albedo.size, mean)
    fill.paste(albedo, (0, 0), shape)
    fill.save(os.path.join(OUT, "foliage_albedo.jpg"), quality=92, optimize=True)
    rough = Image.new("L", albedo.size, 150)
    Image.merge("RGB", (ao, rough, shape)).save(os.path.join(OUT, "foliage_arm.jpg"), quality=95, optimize=True)
    Image.new("RGB", albedo.size, (128, 128, 255)).save(os.path.join(OUT, "foliage_normal.jpg"), quality=95)
    print("[foliage] assets/textures/foliage_*.jpg")


if __name__ == "__main__":
    main()
