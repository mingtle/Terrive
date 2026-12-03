// Terrive 툰 셰이더: 부드러운 셀 셰이딩 + 림 라이트 + 반구 환경광 + 접지 그늘 + 거리 안개
// + 외곽선 + 구름 하늘. 결과는 HDR(1보다 밝을 수 있음)이고 후처리(post.wgsl)가 화면에 맞춘다.

struct Globals {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun_dir: vec4<f32>,        // xyz: 빛이 오는 방향, w: 세기
    sun_color: vec4<f32>,
    shadow_color: vec4<f32>,
    sky_top: vec4<f32>,
    sky_horizon: vec4<f32>,
    ground_ambient: vec4<f32>,
    params: vec4<f32>,         // x: 안개 밀도, y: 외곽선 두께, z: 해 원반 보이기(0/1), w: 그림자 진하기
    outline_color: vec4<f32>,
    extra: vec4<f32>,          // x: 시간(초), y: 구름 양, z: 바람 세기
};

@group(0) @binding(0) var<uniform> g: Globals;
@group(1) @binding(0) var shadow_map: texture_depth_2d;
@group(1) @binding(1) var shadow_sampler: sampler_comparison;

struct VIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) smooth_normal: vec3<f32>,
    @location(3) m0: vec4<f32>,
    @location(4) m1: vec4<f32>,
    @location(5) m2: vec4<f32>,
    @location(6) m3: vec4<f32>,
    @location(7) color: vec4<f32>,
    @location(8) surface: vec4<f32>,   // x: 바람에 흔들림, y: 물, z: 돌길
};

// 장면 색과 함께 법선(xyz)·카메라까지 거리(w)를 적는다 (후처리의 구석 그늘·햇살·흐림용)
struct FOut {
    @location(0) color: vec4<f32>,
    @location(1) gbuf: vec4<f32>,
};

const SKY_DISTANCE: f32 = 10000.0;

struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    /// 스스로 빛나는 정도
    @location(3) glow: f32,
    @location(4) water: f32,
    @location(5) paving: f32,
};

fn apply_fog(c: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    // 가까운 곳(카메라에서 30m 안)은 또렷하게, 그 뒤로 서서히 흐려진다
    let d = max(distance(world, g.camera_pos.xyz) - 30.0, 0.0) * g.params.x * 1.15;
    let f = 1.0 - exp(-d * d);
    return mix(c, g.sky_horizon.rgb, clamp(f, 0.0, 1.0));
}

// sin을 쓰지 않는 해시 (GPU에서 큰 값의 sin은 정밀도가 떨어져 무늬가 네모나게 깨진다)
fn hash2(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

fn noise2(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash2(i);
    let b = hash2(i + vec2<f32>(1.0, 0.0));
    let c = hash2(i + vec2<f32>(0.0, 1.0));
    let d = hash2(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn fbm(p0: vec2<f32>) -> f32 {
    var p = p0;
    var sum = 0.0;
    var amp = 0.5;
    for (var k = 0; k < 5; k++) {
        sum += noise2(p) * amp;
        p = p * 2.03 + vec2<f32>(17.3, 9.1);
        amp *= 0.5;
    }
    return sum;
}

/// 바람: 메시 위쪽일수록 많이, 자리마다 조금씩 다르게 흔든다
fn sway(world: vec3<f32>, local_y: f32, amount: f32) -> vec3<f32> {
    if (amount <= 0.0) {
        return world;
    }
    let t = g.extra.x;
    let wind = 0.25 + g.extra.z;
    let h = clamp(local_y + 0.5, 0.0, 1.5);
    let phase = world.x * 0.35 + world.z * 0.27;
    let gust = 0.65 + 0.35 * sin(t * 0.37 + phase * 0.15);
    let dx = sin(t * 1.55 + phase) * 0.07 + sin(t * 3.9 + phase * 2.3) * 0.02;
    let dz = cos(t * 1.25 + phase * 1.3) * 0.05;
    let dy = sin(t * 4.3 + world.x * 2.1 + world.z * 1.7) * 0.015;
    return world + vec3<f32>(dx, dy, dz) * h * amount * wind * gust;
}

fn model_of(v: VIn) -> mat4x4<f32> {
    return mat4x4<f32>(v.m0, v.m1, v.m2, v.m3);
}

/// 해를 받는 정도 (1 밝음, 0 그림자). 3x3 PCF로 가장자리를 부드럽게.
fn sun_visibility(world: vec3<f32>, n: vec3<f32>) -> f32 {
    let p = g.light_view_proj * vec4<f32>(world + n * 0.04, 1.0);
    let ndc = p.xyz / p.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    let texel = 1.0 / f32(textureDimensions(shadow_map).x);
    var sum = 0.0;
    for (var x = -1; x <= 1; x++) {
        for (var y = -1; y <= 1; y++) {
            sum += textureSampleCompareLevel(
                shadow_map, shadow_sampler, uv + vec2<f32>(f32(x), f32(y)) * texel * 1.25, ndc.z);
        }
    }
    // 그림자 지도 밖은 그림자 없음 (가장자리로 갈수록 옅게)
    let edge = max(abs(ndc.x), abs(ndc.y));
    let inside = 1.0 - smoothstep(0.85, 1.0, edge);
    let out_of_range = select(0.0, 1.0, ndc.z > 1.0 || ndc.z < 0.0);
    return mix(1.0, sum / 9.0, inside * (1.0 - out_of_range));
}

@vertex
fn vs_shadow(v: VIn) -> @builtin(position) vec4<f32> {
    let world = sway((model_of(v) * vec4<f32>(v.pos, 1.0)).xyz, v.pos.y, v.surface.x);
    return g.light_view_proj * vec4<f32>(world, 1.0);
}

// 늘린 모델의 법선: 축마다 늘린 만큼 나눠 준다 (회전·크기 행렬의 역전치와 같다)
fn model_normal(model: mat4x4<f32>, n: vec3<f32>) -> vec3<f32> {
    let s = vec3<f32>(dot(model[0].xyz, model[0].xyz), dot(model[1].xyz, model[1].xyz),
                      dot(model[2].xyz, model[2].xyz));
    return normalize((model * vec4<f32>(n / max(s, vec3<f32>(1e-8)), 0.0)).xyz);
}

@vertex
fn vs_main(v: VIn) -> VOut {
    let model = model_of(v);
    let world = sway((model * vec4<f32>(v.pos, 1.0)).xyz, v.pos.y, v.surface.x);
    var o: VOut;
    o.clip = g.view_proj * vec4<f32>(world, 1.0);
    o.world = world;
    o.normal = model_normal(model, v.normal);
    o.color = v.color.rgb;
    o.glow = v.color.a;
    o.water = v.surface.y;
    o.paving = v.surface.z;
    return o;
}

@fragment
fn fs_main(i: VOut) -> FOut {
    var n = normalize(i.normal);
    let l = normalize(g.sun_dir.xyz);
    let view = normalize(g.camera_pos.xyz - i.world);
    let t = g.extra.x;

    // 물: 잔물결로 법선을 흔든다
    if (i.water > 0.0) {
        let p = i.world.xz;
        let wx = sin(p.x * 1.9 + t * 1.3) * 0.5 + sin(p.x * 4.3 - p.y * 2.1 + t * 2.2) * 0.3;
        let wz = cos(p.y * 2.3 - t * 1.1) * 0.5 + cos(p.y * 3.7 + p.x * 1.7 + t * 1.9) * 0.3;
        n = normalize(n + vec3<f32>(wx, 0.0, wz) * 0.12 * i.water);
    }

    // 부드러운 셀 셰이딩: 밝은 면/그림자 면 두 단계, 경계는 그림처럼 번지게
    let ndl = dot(n, l);
    let shade = mix(1.0, sun_visibility(i.world, n), g.params.w);
    let band = smoothstep(-0.04, 0.22, ndl);
    let lit = band * g.sun_dir.w * shade;
    var light = mix(g.shadow_color.rgb, g.sun_color.rgb, lit);
    // 명암 경계에 도는 따뜻한 빛 (피부·천이 살아 보이게)
    let terminator = band * (1.0 - band) * 4.0 * shade;
    light += g.sun_color.rgb * vec3<f32>(1.0, 0.55, 0.35) * terminator * 0.12 * g.sun_dir.w;

    // 반구 환경광: 위쪽 면은 하늘색, 아래쪽 면은 땅색을 받는다
    let hemi = mix(g.ground_ambient.rgb, g.sky_top.rgb, n.y * 0.5 + 0.5);
    light += hemi * 0.3;

    // 접지 그늘: 벽·줄기·사람 발치가 땅에 닿는 곳을 살짝 어둡게 (바닥면은 그대로)
    let upright = 1.0 - smoothstep(0.5, 0.85, n.y);
    let contact = mix(0.68, 1.0, smoothstep(0.0, 0.8, i.world.y));
    light *= mix(1.0, contact, upright);

    // 땅: 넓은 면이 단색으로 보이지 않게 물감 얼룩 같은 색 변화
    var base = i.color;
    if (n.y > 0.8 && i.world.y < 0.08 && i.water <= 0.0) {
        let q = i.world.xz;
        let big = fbm(q * 0.045);
        let small = noise2(q * 0.6);
        base *= 0.86 + big * 0.26 + small * 0.06;
        base = mix(base, base * vec3<f32>(1.12, 1.05, 0.7), smoothstep(0.55, 0.75, big) * 0.5);
    }
    // 돌길: 줄마다 반 칸씩 엇갈린 돌, 돌마다 조금 다른 색, 어두운 줄눈과 밝은 모서리
    if (i.paving > 0.0) {
        let size = vec2<f32>(0.9, 0.6);
        var q = i.world.xz / size;
        let row = floor(q.y);
        q.x += fract(row * 0.5) * 1.0;
        let cell = floor(q);
        let f = fract(q) - 0.5;
        // 돌 가장자리까지 거리 (미터)
        let edge = min((0.5 - abs(f.x)) * size.x, (0.5 - abs(f.y)) * size.y);
        let px = length(fwidth(i.world.xz));
        let grout = 1.0 - smoothstep(0.008, 0.026 + px, edge);
        let tone = hash2(cell + vec2<f32>(17.0, 3.0));
        let warm = hash2(cell * 1.7 + vec2<f32>(5.0, 11.0));
        var stone = base * (0.9 + tone * 0.16);
        stone = mix(stone, stone * vec3<f32>(1.05, 1.0, 0.9), warm * 0.5);
        // 돌 윗면 가장자리가 해 쪽으로 살짝 밝다 (둥글게 깎인 느낌)
        let bevel = smoothstep(0.04, 0.09, edge) * (1.0 - smoothstep(0.09, 0.16, edge));
        stone *= 1.0 + bevel * 0.05;
        // 멀리서는 무늬가 반짝이지 않게 줄인다
        let near = 1.0 - smoothstep(0.05, 0.14, px);
        base = mix(base, mix(stone, base * 0.8, grout), i.paving * near);
    }
    var c = base * light;

    // 부드러운 하이라이트
    let h = normalize(l + view);
    c += g.sun_color.rgb * smoothstep(0.94, 0.99, dot(n, h)) * 0.07 * lit;

    // 림 라이트: 가장자리를 밝게 띄워 캐릭터가 배경에서 도드라지게
    let rim = 1.0 - max(dot(n, view), 0.0);
    c += smoothstep(0.6, 0.8, rim) * 0.25 * mix(g.sky_horizon.rgb, g.sun_color.rgb, 0.6) * max(lit, 0.35);

    // 물: 하늘이 비치고, 햇빛이 반짝인다
    if (i.water > 0.0) {
        let fres = pow(rim, 3.0);
        c = mix(c, g.sky_horizon.rgb * 1.05, fres * 0.55 * i.water);
        let spec = pow(max(dot(n, h), 0.0), 220.0);
        c += g.sun_color.rgb * spec * 3.5 * lit * i.water;
    }

    // 빛나는 물체: 빛과 상관없이 제 색보다 밝게 (후처리에서 빛이 번진다)
    c = mix(c, i.color * (1.7 + 0.9 * (1.0 - rim)), i.glow);

    // 빛나는 것은 구석 그늘을 받지 않게 법선을 비운다
    let gn = select(n, vec3<f32>(0.0), i.glow > 0.5);
    return FOut(vec4<f32>(apply_fog(c, i.world), 1.0),
                vec4<f32>(gn, distance(i.world, g.camera_pos.xyz)));
}

// 외곽선: 앞면을 잘라내고 법선 방향으로 부풀린 메시를 그린다 (inverted hull)
@vertex
fn vs_outline(v: VIn) -> VOut {
    let model = model_of(v);
    var world = vec4<f32>(sway((model * vec4<f32>(v.pos, 1.0)).xyz, v.pos.y, v.surface.x), 1.0);
    let n = model_normal(model, v.smooth_normal);
    let dist = clamp(distance(world.xyz, g.camera_pos.xyz), 2.0, 60.0);
    world = vec4<f32>(world.xyz + n * g.params.y * dist, 1.0);
    var o: VOut;
    o.clip = g.view_proj * world;
    o.world = world.xyz;
    o.normal = n;
    o.color = v.color.rgb;
    o.glow = v.color.a;
    o.water = 0.0;
    o.paving = 0.0;
    return o;
}

@fragment
fn fs_outline(i: VOut) -> FOut {
    // 외곽선 색에 물체 색을 조금 섞어 너무 새까맣지 않게
    let c = mix(g.outline_color.rgb, i.color * 0.25, 0.35);
    return FOut(vec4<f32>(apply_fog(c, i.world), 1.0),
                vec4<f32>(normalize(i.normal), distance(i.world, g.camera_pos.xyz)));
}

struct SkyOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn vs_sky(@builtin(vertex_index) idx: u32) -> SkyOut {
    // 화면 전체를 덮는 삼각형 하나
    let x = f32((idx << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(idx & 2u) * 2.0 - 1.0;
    var o: SkyOut;
    o.clip = vec4<f32>(x, y, 1.0, 1.0);
    o.ndc = vec2<f32>(x, y);
    return o;
}

@fragment
fn fs_sky(i: SkyOut) -> FOut {
    let p = g.inv_view_proj * vec4<f32>(i.ndc, 1.0, 1.0);
    let dir = normalize(p.xyz / p.w - g.camera_pos.xyz);
    let t = g.extra.x;
    let l = normalize(g.sun_dir.xyz);

    let up = clamp(dir.y, 0.0, 1.0);
    var c = mix(g.sky_horizon.rgb, g.sky_top.rgb, pow(up, 0.55));

    // 해(또는 달) 주변 빛번짐과 원반 (원반은 아주 밝아 후처리에서 빛이 번진다)
    let s = max(dot(dir, l), 0.0);
    c += g.sun_color.rgb * (pow(s, 48.0) * 0.4 + pow(s, 6.0) * 0.12) * g.sun_dir.w;
    c = mix(c, g.sun_color.rgb * 4.0, smoothstep(0.9975, 0.9985, s) * g.params.z);

    // 별: 하늘이 어두울 때만
    let dark = 1.0 - smoothstep(0.02, 0.12, dot(g.sky_top.rgb, vec3<f32>(0.33)));
    if (dark > 0.0 && dir.y > 0.0) {
        let cell = floor(dir.xz / (dir.y + 0.35) * 160.0);
        let star = step(0.9965, hash2(cell)) * (0.6 + 0.4 * sin(t * 2.0 + hash2(cell + 3.1) * 40.0));
        c += vec3<f32>(0.9, 0.92, 1.0) * star * dark * smoothstep(0.05, 0.3, dir.y) * 1.6;
    }

    // 뭉게구름: 하늘 높이에 깔린 판에 노이즈를 그리고 천천히 흘려보낸다
    var open = 1.0;
    if (dir.y > 0.0) {
        let uv = dir.xz / (dir.y + 0.35) * 1.1 + vec2<f32>(t * 0.010, t * 0.004);
        let dens_raw = fbm(uv);
        let cover = mix(0.5, 0.92, g.extra.y);
        var dens = smoothstep(1.0 - cover, 1.0 - cover + 0.22, dens_raw);
        dens *= smoothstep(0.03, 0.3, dir.y);
        // 해 쪽이 더 얇으면 밝게: 구름 속 그림자 흉내
        let toward = fbm(uv + l.xz * 0.06);
        let bright = clamp(0.55 + (dens_raw - toward) * 6.0, 0.0, 1.0);
        let shadow = mix(g.shadow_color.rgb, g.sky_top.rgb, 0.35) * 1.1;
        let sunny = g.sun_color.rgb * (1.05 + 0.25 * g.sun_dir.w);
        var cloud = mix(shadow, sunny, bright * (0.35 + 0.65 * g.sun_dir.w));
        // 해 가까운 구름 가장자리가 빛난다
        cloud += g.sun_color.rgb * pow(s, 12.0) * (1.0 - dens) * 1.5 * g.sun_dir.w;
        // 흐리면 전체가 회색에 가깝게
        cloud = mix(cloud, vec3<f32>(dot(cloud, vec3<f32>(0.3333))), g.extra.y * 0.5);
        c = mix(c, cloud, dens * 0.92);
        open = 1.0 - dens * 0.85;
    }

    // 지평선 아래는 땅 쪽 색으로
    c = mix(c, mix(g.sky_horizon.rgb, g.ground_ambient.rgb, 0.5), 1.0 - smoothstep(-0.25, 0.0, dir.y));
    // 하늘의 gbuf: x에 구름 없이 트인 정도 (햇살 줄기가 구름에 가려지게)
    return FOut(vec4<f32>(c, 1.0), vec4<f32>(open, 0.0, 0.0, SKY_DISTANCE));
}
