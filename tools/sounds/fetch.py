"""실제 녹음(CC0)을 내려받아 게임 소리로 만든다.

사용: python tools/sounds/fetch.py            (assets/sounds에 저장, ffmpeg 필요)
      python tools/sounds/fetch.py stone_walk  (그 소리만)

- 녹음은 연구용 모음 FSD50K에 든 Freesound 녹음 가운데 **파일마다 적힌 라이선스가 CC0인 것만** 쓴다.
  CC0이 아니면 이 도구가 멈춘다.
- 발소리처럼 여러 번 나는 소리는 한 걸음씩 잘라 같은 길이의 칸에 차례로 넣는다. 게임은 칸 수로 나눠 쓴다
  (칸 수는 crates/terrive_client/src/recordings.rs의 표와 같아야 한다).
- 모든 소리의 크기를 맞춘다: 가장 큰 0.1초(계속 도는 소리는 3초)의 세기가 같다. 게임에서는 크기만 정하면 된다.
- 결과와 출처는 assets/sounds/README.md에 적는다.

내려받은 파일은 tools/sounds/.cache에 두고 다시 받지 않는다 (git에 넣지 않음).
"""

import array
import json
import math
import os
import subprocess
import sys
import urllib.request
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", ".."))
OUT = os.path.join(ROOT, "assets", "sounds")
CACHE = os.path.join(HERE, ".cache")
BASE = "https://huggingface.co/datasets/Fhrozen/FSD50k/resolve/main/"
UA = {"User-Agent": "terrive-asset-tool"}
RATE = 44100
CC0 = "publicdomain/zero"
# 가장 큰 0.1초의 세기 (1이 최대)와 튀는 값의 한계
LOUD = 0.16
PEAK = 0.97
# 계속 도는 소리는 가장 큰 3초의 세기로 맞춘다
STEADY = 0.08


def steps(source, count, slot, low=70, high=16000, span=None, gap=0.3):
    """저절로 찾은 발걸음 가운데 깨끗한 것 count개"""
    return dict(kind="steps", source=source, count=count, slot=slot, low=low, high=high, span=span, gap=gap)


def cuts(source, times, slot, low=50, high=17000):
    """정한 시각(초)에서 자른 것들. (녹음, 시각)을 섞어 쓸 수 있다"""
    times = [(source, t) if not isinstance(t, tuple) else t for t in times]
    return dict(kind="cuts", times=times, slot=slot, low=low, high=high)


def loop(source, start=0.0, length=30.0, low=30, high=16000):
    """계속 도는 소리 (게임이 끝과 처음을 겹쳐 이음매를 없앤다)"""
    return dict(kind="loop", source=source, start=start, length=length, low=low, high=high)


SOUNDS = {
    # 발소리: 걷기와 달리기를 따로 녹음한 것
    "stone_walk": steps(219673, 7, 0.42, low=90),
    "stone_run": steps(273115, 8, 0.34),
    "wood_walk": steps(405114, 5, 0.45),
    "wood_run": steps(273406, 8, 0.33),
    "grass_walk": steps(155920, 8, 0.40, low=120, span=(0, 16)),
    "grass_run": steps(362249, 8, 0.32, low=90),
    "sand_walk": steps(245686, 7, 0.45, low=160),
    "snow_walk": steps(262699, 7, 0.42, low=90),
    # 비 오는 날 젖은 바닥 (발소리 위에 얹는다)
    "wet_step": steps(404472, 8, 0.36, low=400),
    "land": cuts(422419, [0.232], 0.40, low=35),
    # 몸: 옷 스치는 소리, 앉을 때, 박수
    "cloth": cuts(13849, [0.10, 0.85, 1.55, 2.15], 0.55, low=150),
    "clap": cuts(399666, [0.86, 1.11, 1.36, 1.60, 1.83, 2.53, 2.78, 3.02], 0.20, low=120),
    # 물건
    "door_open": cuts(424160, [1.66], 1.25),
    "door_close": cuts(402523, [0.97], 0.75),
    "shop_bell": cuts(192761, [0.06], 0.85, low=300),
    "coins": cuts(400112, [0.0, (400113, 0.30), (400115, 0.17)], 0.48, low=200),
    "pick_up": cuts(416286, [0.39, 0.80, 1.98], 0.45, low=120),
    "put_down": cuts(406271, [0.0, (406272, 0.0), (406273, 0.0)], 0.35, low=60),
    "crunch": cuts(320675, [0.55, 1.82, 2.86], 0.60, low=100),
    "sip": cuts(320139, [0.08], 2.1, low=100),
    "pour": cuts(419738, [4.0], 1.8, low=120),
    "leaves": cuts(411070, [4.40, 5.55], 0.75, low=200),
    "paper": cuts(332112, [0.02, 2.10], 0.70, low=200),
    "wood_tap": cuts(406270, [0.0, (406278, 0.0)], 0.18, low=150),
    "glass_tap": cuts(427389, [0.08], 0.30, low=300),
    "ball": cuts(88499, [3.85, 8.90, 10.81, 17.37], 0.32, low=45),
    # 물
    "plop": cuts(398038, [0.02, (398039, 0.02)], 0.80, low=80),
    "splash": cuts(404829, [0.03, (391966, 0.24)], 0.75, low=80),
    "reel_in": cuts(316579, [0.0], 1.6, low=80),
    # 새와 매미
    "tit": cuts(429156, [0.0], 1.55, low=1200),
    "blackbird": cuts(189541, [0.0, (189528, 0.0)], 3.3, low=900),
    "titmouse": cuts(271150, [0.0], 1.25, low=1000),
    "songbird": cuts(344678, [6.95, 13.9], 2.9, low=1000),
    "gull": cuts(166703, [0.0, 1.0], 2.6, low=500),
    # 계속 도는 소리
    "wind": loop(371719, 0.3, 13.5, low=80),
    "rain": loop(395937, 2.0, 15.5, low=250),
    "rain_window": loop(243774, 0.2, 19.0, low=90, high=5000),
    "sea": loop(392647, 0.2, 27.5, low=40),
    "lapping": loop(431627, 0.5, 25.0, low=120),
    "night_insects": loop(129678, 0.1, 15.3, low=700),
    "cicadas": loop(321590, 0.2, 29.0, low=1500),
    "birds": loop(427085, 0.2, 23.5, low=1000),
    "crowd": loop(260123, 0.1, 21.8, low=120),
    "city": loop(319184, 0.2, 28.5, low=45, high=2500),
    "typing": loop(387930, 0.3, 22.0, low=200),
    "hum": loop(413566, 0.1, 15.5, low=50, high=3000),
    "clock": loop(370337, 4.0, 23.0, low=200),
    # 악기: 오래된 독일 업라이트 피아노 (이름의 수는 음 번호, 가운데 도가 60), 글로켄슈필(96), 북
    "piano_42": cuts(83131, [0.0], 6.0, low=28),
    "piano_51": cuts(83127, [0.0], 6.0, low=28),
    "piano_57": cuts(83116, [0.0], 6.0, low=28),
    "piano_60": cuts(83122, [0.0], 6.0, low=28),
    "piano_66": cuts(83133, [0.0], 6.0, low=28),
    "piano_75": cuts(83129, [0.0], 5.5, low=28),
    "piano_81": cuts(83118, [0.0], 5.0, low=28),
    "piano_84": cuts(83124, [0.0], 4.5, low=28),
    "glockenspiel": cuts(348911, [0.0], 3.4, low=200),
    "hand_drum": cuts(422315, [0.0], 0.75, low=35),
}


def fetch(path):
    os.makedirs(CACHE, exist_ok=True)
    at = os.path.join(CACHE, path.replace("/", "_"))
    if not os.path.exists(at):
        with urllib.request.urlopen(urllib.request.Request(BASE + path, headers=UA), timeout=120) as r:
            data = r.read()
        with open(at, "wb") as f:
            f.write(data)
    return at


def catalog():
    info = {}
    for part in ("dev", "eval"):
        with open(fetch(f"metadata/{part}_clips_info_FSD50K.json"), encoding="utf8") as f:
            for k, v in json.load(f).items():
                info[int(k)] = dict(v, part=part)
    return info


def read(info, source, low, high):
    """한 줄로 모아 필요한 높이만 남긴 녹음"""
    clip = info[source]
    if CC0 not in clip["license"]:
        sys.exit(f"{source}은 CC0이 아니다: {clip['license']}")
    wav = fetch(f"clips/{clip['part']}/{source}.wav")
    raw = subprocess.run(
        ["ffmpeg", "-v", "error", "-i", wav, "-af", f"highpass=f={low},highpass=f={low},lowpass=f={high}",
         "-ac", "1", "-ar", str(RATE), "-f", "f32le", "-"],
        check=True, capture_output=True).stdout
    return array.array("f", raw)


def loudest(s, secs=0.1):
    """가장 큰 구간의 세기"""
    n = max(1, min(len(s), int(secs * RATE)))
    hop = max(1, n // 4)
    parts = [sum(v * v for v in s[k:k + hop]) for k in range(0, len(s), hop)]
    return math.sqrt(max(sum(parts[k:k + 4]) for k in range(len(parts))) / n)


def level(s, keep=0.0, reference=None, secs=0.1, want=LOUD):
    """크기를 맞춘다. keep: 원래 크기 차이를 얼마나 남길까"""
    own = max(loudest(s, secs), 1e-6)
    gain = want / own * ((own / reference) ** keep if reference else 1.0)
    top = max(abs(v) for v in s) * gain
    if top > PEAK:
        gain *= PEAK / top
    return [v * gain for v in s]


def piece(s, start, slot, tail=0.35):
    """start초부터 slot초: 앞은 아주 짧게, 뒤는 천천히 닫는다"""
    n = int(slot * RATE)
    a = int(start * RATE)
    out = list(s[a:a + n])
    out += [0.0] * (n - len(out))
    rise, fall = int(0.003 * RATE), int(tail * n)
    for k in range(rise):
        out[k] *= k / rise
    for k in range(fall):
        out[n - 1 - k] *= (0.5 - 0.5 * math.cos(math.pi * k / fall)) ** 1.3
    return out


def find_steps(s, d):
    """발이 닿는 순간들 (초): 앞이 조용하고 충분히 큰 것부터 고른다"""
    hop = RATE // 200
    env = [math.sqrt(sum(v * v for v in s[k:k + hop]) / hop) for k in range(0, len(s) - hop, hop)]
    top = sorted(env)[int(len(env) * 0.995)]
    hits, last = [], -999
    for k in range(6, len(env) - 1):
        t = k / 200
        if d["span"] and not d["span"][0] <= t <= d["span"][1]:
            continue
        before = max(min(env[k - 6:k]), 1e-6)
        if env[k] > 0.16 * top and env[k] > 2.0 * before and (k - last) / 200 > d["gap"]:
            peak = max(env[k:k + 24])
            # 발이 닿는 순간이 가장 커야 박자가 맞는다
            late = max(env[k + 24:k + 70], default=0.0)
            if late > peak * 0.9:
                continue
            quiet = sum(env[max(0, k - 16):k - 2]) / max(1, min(16, k) - 2)
            hits.append((quiet / peak, t, peak))
            last = k
    room = len(s) / RATE - d["slot"] * 0.75
    hits = [h for h in hits if h[1] < room]
    middle = sorted(h[2] for h in hits)[len(hits) // 2]
    # 유난히 크거나 작은 걸음은 뺀다
    even = [h for h in hits if 0.4 * middle < h[2] < 2.5 * middle]
    best = sorted(even)[:d["count"]]
    if len(best) < d["count"]:
        sys.exit(f"발걸음이 모자란다: {len(best)} < {d['count']}")
    return sorted(h[1] for h in best)


def make(info, name, d):
    used = []
    if d["kind"] == "loop":
        s = read(info, d["source"], d["low"], d["high"])
        a = int(d["start"] * RATE)
        s = level(s[a:a + int(d["length"] * RATE)], secs=3.0, want=STEADY)
        used, slots = [d["source"]], 1
    else:
        if d["kind"] == "steps":
            s = read(info, d["source"], d["low"], d["high"])
            parts = [piece(s, max(0.0, t - 0.012), d["slot"]) for t in find_steps(s, d)]
            used = [d["source"]]
        else:
            parts = []
            for source, t in d["times"]:
                parts.append(piece(read(info, source, d["low"], d["high"]), t, d["slot"]))
                if source not in used:
                    used.append(source)
        loud = [max(loudest(p), 1e-6) for p in parts]
        middle = sorted(loud)[len(loud) // 2]
        # 걸음마다 조금씩 다른 크기는 남긴다 (모두 같으면 기계 같다)
        s = [v for p in parts for v in level(p, 0.15, middle)]
        slots = len(parts)
    data = array.array("f", s).tobytes()
    path = os.path.join(OUT, name + ".ogg")
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "f32le", "-ar", str(RATE), "-ac", "1", "-i", "-",
                    "-map_metadata", "-1", "-fflags", "+bitexact", "-flags:a", "+bitexact",
                    "-c:a", "libvorbis", "-q:a", "5", path], input=data, check=True)
    return name, slots, len(s) / RATE, used, os.path.getsize(path)


def main():
    os.makedirs(OUT, exist_ok=True)
    info = catalog()
    names = sys.argv[1:] or list(SOUNDS)
    with ThreadPoolExecutor(8) as pool:
        done = list(pool.map(lambda n: make(info, n, SOUNDS[n]), names))
    for name, slots, secs, used, size in done:
        print(f"{name:14} {slots}칸 {secs:5.1f}초 {size // 1024:4}KB  {used}")
    print(f"모두 {sum(d[4] for d in done) / 1e6:.1f}MB")
    if len(names) < len(SOUNDS):
        return
    rows = []
    for name, slots, secs, used, _ in done:
        links = ", ".join(
            f"[{info[u]['title'].replace('|', '/').replace('[', '(').replace(']', ')')}]"
            f"(https://freesound.org/s/{u}/) ({info[u]['uploader'].split('@')[0]})" for u in used)
        rows.append(f"| `{name}` | {slots} | {links} |")
    with open(os.path.join(OUT, "README.md"), "w", encoding="utf8", newline="\n") as f:
        f.write(README.format(rows="\n".join(rows)))


README = """# 소리

실제로 녹음한 소리들이다. 모두 [Freesound](https://freesound.org)에 **CC0 1.0**으로 올라온 녹음이고,
연구용 모음 [FSD50K](https://huggingface.co/datasets/Fhrozen/FSD50k)에 든 사본과 파일마다 적힌 라이선스를 써서
`tools/sounds/fetch.py`가 골라 자르고 크기를 맞췄다. CC0이므로 출처 표시 의무 없이 쓰고 배포할 수 있다
(고마움의 표시로 적어 둔다).

칸: 한 파일에 같은 길이로 이어 붙인 변주의 수.

| 소리 | 칸 | 녹음 (만든 사람) |
|---|---|---|
{rows}
"""

if __name__ == "__main__":
    main()
