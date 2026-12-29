// 후처리: HDR 장면 → 구석 그늘(SSAO)·햇살 줄기·먼 곳 흐림·블룸 → 톤 커브 → 색 보정 → 화면

struct Params {
    bloom: vec4<f32>,   // x: 밝기 문턱, y: 부드러운 무릎, z: 블룸 세기, w: 노출
    grade: vec4<f32>,   // x: 채도, y: 비네트, z: 대비, w: 따뜻함
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    camera: vec4<f32>,  // xyz: 카메라 위치, w: 초점 거리
    effects: vec4<f32>, // x: 구석 그늘, y: 먼 곳 흐림, z: 햇살 줄기, w: 또렷하게
    sun: vec4<f32>,     // xy: 해의 화면 위치, z: 보이는 정도, w: 화면 밝기
    sun_color: vec4<f32>,
};

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var<uniform> p: Params;
@group(0) @binding(3) var bloom_tex: texture_2d<f32>;
// 법선(xyz)과 카메라까지 거리(w)
@group(0) @binding(4) var gbuf_tex: texture_2d<f32>;
@group(0) @binding(5) var ao_tex: texture_2d<f32>;
@group(0) @binding(6) var blur_tex: texture_2d<f32>;
@group(0) @binding(7) var rays_tex: texture_2d<f32>;

const SKY: f32 = 9000.0;

struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_full(@builtin(vertex_index) idx: u32) -> VOut {
    let x = f32((idx << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(idx & 2u) * 2.0 - 1.0;
    var o: VOut;
    o.clip = vec4<f32>(x, y, 0.0, 1.0);
    o.uv = vec2<f32>(x * 0.5 + 0.5, 0.5 - y * 0.5);
    return o;
}

fn texel() -> vec2<f32> {
    return 1.0 / vec2<f32>(textureDimensions(src));
}

/// 4x4 텍셀 평균 (쌍선형 표본 네 개)
fn box4(uv: vec2<f32>) -> vec3<f32> {
    let t = texel();
    var c = textureSampleLevel(src, samp, uv + vec2<f32>(-t.x, -t.y), 0.0).rgb;
    c += textureSampleLevel(src, samp, uv + vec2<f32>(t.x, -t.y), 0.0).rgb;
    c += textureSampleLevel(src, samp, uv + vec2<f32>(-t.x, t.y), 0.0).rgb;
    c += textureSampleLevel(src, samp, uv + vec2<f32>(t.x, t.y), 0.0).rgb;
    return c * 0.25;
}

// 밝은 부분만 남긴다 (문턱 근처는 부드럽게)
@fragment
fn fs_bright(i: VOut) -> @location(0) vec4<f32> {
    let c = box4(i.uv) * p.bloom.w;
    let br = max(c.r, max(c.g, c.b));
    let knee = p.bloom.y;
    var soft = clamp(br - p.bloom.x + knee, 0.0, 2.0 * knee);
    soft = soft * soft / (4.0 * knee + 1e-4);
    let k = max(soft, br - p.bloom.x) / max(br, 1e-4);
    // 너무 밝은 점 하나가 번쩍이지 않게 상한
    return vec4<f32>(min(c * k, vec3<f32>(16.0)), 1.0);
}

@fragment
fn fs_down(i: VOut) -> @location(0) vec4<f32> {
    return vec4<f32>(box4(i.uv), 1.0);
}

// 한 단계 작은 그림을 텐트 필터로 키워 더한다 (합성은 더하기 블렌드)
@fragment
fn fs_up(i: VOut) -> @location(0) vec4<f32> {
    let t = texel();
    var c = textureSampleLevel(src, samp, i.uv, 0.0).rgb * 4.0;
    c += textureSampleLevel(src, samp, i.uv + vec2<f32>(t.x, 0.0), 0.0).rgb * 2.0;
    c += textureSampleLevel(src, samp, i.uv - vec2<f32>(t.x, 0.0), 0.0).rgb * 2.0;
    c += textureSampleLevel(src, samp, i.uv + vec2<f32>(0.0, t.y), 0.0).rgb * 2.0;
    c += textureSampleLevel(src, samp, i.uv - vec2<f32>(0.0, t.y), 0.0).rgb * 2.0;
    c += textureSampleLevel(src, samp, i.uv + t, 0.0).rgb;
    c += textureSampleLevel(src, samp, i.uv - t, 0.0).rgb;
    c += textureSampleLevel(src, samp, i.uv + vec2<f32>(t.x, -t.y), 0.0).rgb;
    c += textureSampleLevel(src, samp, i.uv + vec2<f32>(-t.x, t.y), 0.0).rgb;
    return vec4<f32>(c / 16.0, 1.0);
}

/// 그림 같은 톤 매핑: 중간 밝기까지는 칠한 색 그대로 두고, 밝은 곳만 부드럽게 누른다
/// (영화식 곡선은 색을 바래게 해 만화풍 색이 잿빛이 된다)
fn tonemap(c: vec3<f32>) -> vec3<f32> {
    let knee = 0.62;
    let over = max(c - vec3<f32>(knee), vec3<f32>(0.0)) / (1.0 - knee);
    let soft = min(c, vec3<f32>(knee)) + (1.0 - knee) * (vec3<f32>(1.0) - exp(-over));
    // 아주 밝은 색은 흰색 쪽으로 (햇빛·불빛)
    let peak = max(c.r, max(c.g, c.b));
    return clamp(mix(soft, vec3<f32>(max(soft.r, max(soft.g, soft.b))), smoothstep(1.2, 5.0, peak) * 0.7), vec3<f32>(0.0), vec3<f32>(1.0));
}

// 작은 무늬 노이즈: 색 띠(밴딩)를 없앤다
fn dither(uv: vec2<f32>) -> f32 {
    return fract(sin(dot(uv * vec2<f32>(textureDimensions(src)), vec2<f32>(12.9898, 78.233))) * 43758.547) - 0.5;
}

// ---------------------------------------------------------------- 구석 그늘 (SSAO)

/// 화면 위치와 거리로 월드 위치를 되살린다
fn world_at(uv: vec2<f32>, dist: f32) -> vec3<f32> {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let far = p.inv_view_proj * vec4<f32>(ndc, 1.0, 1.0);
    let dir = normalize(far.xyz / far.w - p.camera.xyz);
    return p.camera.xyz + dir * dist;
}

/// 월드 위치 → 화면 위치 (화면 밖이면 범위를 벗어난 값)
fn screen_of(world: vec3<f32>) -> vec2<f32> {
    let c = p.view_proj * vec4<f32>(world, 1.0);
    let ndc = c.xy / max(c.w, 1e-4);
    return vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
}

// 화소마다 다른 회전 (줄무늬 없이 고르게 흩어진 잡음)
fn ign(px: vec2<f32>) -> f32 {
    return fract(52.982919 * fract(dot(px, vec2<f32>(0.06711056, 0.00583715))));
}

// 반구 안의 표본 방향 12개 (가까운 것이 많게)
const KERNEL = array<vec3<f32>, 12>(
    vec3<f32>(0.53, 0.29, 0.40), vec3<f32>(-0.41, 0.62, 0.21), vec3<f32>(0.12, -0.55, 0.35),
    vec3<f32>(-0.33, -0.21, 0.58), vec3<f32>(0.71, -0.12, 0.28), vec3<f32>(-0.15, 0.36, 0.83),
    vec3<f32>(0.05, 0.12, 0.24), vec3<f32>(-0.22, -0.05, 0.14), vec3<f32>(0.18, -0.2, 0.1),
    vec3<f32>(-0.62, 0.48, 0.45), vec3<f32>(0.36, 0.76, 0.52), vec3<f32>(-0.04, -0.82, 0.48),
);

@fragment
fn fs_ao(i: VOut) -> @location(0) vec4<f32> {
    let g = textureSampleLevel(src, samp, i.uv, 0.0);
    let dist = g.w;
    if (dist > SKY || dot(g.xyz, g.xyz) < 0.01) {
        return vec4<f32>(1.0);
    }
    let n = normalize(g.xyz);
    let pos = world_at(i.uv, dist) + n * 0.02;
    // 법선을 축으로 화소마다 돌린 바탕
    let a = ign(i.clip.xy) * 6.2831853;
    let r = vec3<f32>(cos(a), sin(a), 0.0);
    let up = select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(1.0, 0.0, 0.0), abs(n.z) > 0.9);
    var t = normalize(cross(up, n));
    var b = cross(n, t);
    let t2 = t * r.x + b * r.y;
    let b2 = cross(n, t2);
    // 가까이서는 0.7m, 멀어질수록 조금 넓게
    let radius = 0.55 + dist * 0.01;
    var occlusion = 0.0;
    for (var k = 0; k < 12; k++) {
        let kv = KERNEL[k];
        let s = pos + (t2 * kv.x + b2 * kv.y + n * kv.z) * radius;
        let uv = screen_of(s);
        if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0))) {
            continue;
        }
        let scene = textureSampleLevel(src, samp, uv, 0.0).w;
        let sample_dist = distance(s, p.camera.xyz);
        // 표본 앞을 무언가가 가리면 그늘 (너무 멀리 떨어진 것은 무시)
        let blocked = select(0.0, 1.0, scene < sample_dist - 0.03);
        let range = smoothstep(0.0, 1.0, radius / max(abs(dist - scene), 1e-3));
        occlusion += blocked * range;
    }
    var ao = 1.0 - occlusion / 12.0;
    // 멀리서는 줄인다
    ao = mix(ao, 1.0, smoothstep(35.0, 70.0, dist));
    return vec4<f32>(ao, ao, ao, 1.0);
}

// 그늘을 부드럽게 (거리가 많이 다른 이웃은 섞지 않아 테두리가 번지지 않게)
@fragment
fn fs_ao_blur(i: VOut) -> @location(0) vec4<f32> {
    let t = texel();
    let center = textureSampleLevel(gbuf_tex, samp, i.uv, 0.0).w;
    var sum = 0.0;
    var weight = 0.0;
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            let uv = i.uv + vec2<f32>(f32(x), f32(y)) * t;
            let d = textureSampleLevel(gbuf_tex, samp, uv, 0.0).w;
            let w = 1.0 / (1.0 + abs(d - center) * 4.0 / max(center * 0.05, 0.05));
            sum += textureSampleLevel(src, samp, uv, 0.0).r * w;
            weight += w;
        }
    }
    let ao = sum / max(weight, 1e-4);
    return vec4<f32>(ao, ao, ao, 1.0);
}

// ---------------------------------------------------------------- 먼 곳 흐림

// 반 크기로 줄이며 둥글게 흐린다 (원본 화소 반지름 약 4)
@fragment
fn fs_blur(i: VOut) -> @location(0) vec4<f32> {
    let t = texel();
    var c = textureSampleLevel(src, samp, i.uv, 0.0).rgb * 2.0;
    var w = 2.0;
    for (var k = 0; k < 8; k++) {
        let a = f32(k) * 0.785398 + 0.3;
        let o = vec2<f32>(cos(a), sin(a)) * t;
        c += textureSampleLevel(src, samp, i.uv + o * 2.0, 0.0).rgb;
        c += textureSampleLevel(src, samp, i.uv + o * 4.0, 0.0).rgb * 0.7;
        w += 1.7;
    }
    return vec4<f32>(c / w, 1.0);
}

// ---------------------------------------------------------------- 햇살 줄기

// 해 쪽으로 걸어가며 하늘이 보이는 만큼 모은다 (건물·나무 틈으로 빛이 새어 나온다)
@fragment
fn fs_rays(i: VOut) -> @location(0) vec4<f32> {
    let steps = 28;
    let to_sun = p.sun.xy - i.uv;
    let step = to_sun * (0.75 / f32(steps));
    var uv = i.uv + step * ign(i.clip.xy);
    var light = 0.0;
    var decay = 1.0;
    for (var k = 0; k < steps; k++) {
        if (all(uv >= vec2<f32>(0.0)) && all(uv <= vec2<f32>(1.0))) {
            let g = textureSampleLevel(src, samp, uv, 0.0);
            light += select(0.0, g.x, g.w > SKY) * decay;
        }
        decay *= 0.96;
        uv += step;
    }
    let v = light / f32(steps);
    return vec4<f32>(v, v, v, 1.0);
}

// ---------------------------------------------------------------- 마무리

@fragment
fn fs_final(i: VOut) -> @location(0) vec4<f32> {
    var c = textureSampleLevel(src, samp, i.uv, 0.0).rgb;
    let dist = textureSampleLevel(gbuf_tex, samp, i.uv, 0.0).w;

    // 또렷하게: 이웃 평균과의 차이를 키운다 (이웃의 밝기 범위는 넘지 않아 테가 지지 않게)
    if (p.effects.w > 0.0) {
        let t = texel();
        let n0 = textureSampleLevel(src, samp, i.uv + vec2<f32>(t.x, 0.0), 0.0).rgb;
        let n1 = textureSampleLevel(src, samp, i.uv - vec2<f32>(t.x, 0.0), 0.0).rgb;
        let n2 = textureSampleLevel(src, samp, i.uv + vec2<f32>(0.0, t.y), 0.0).rgb;
        let n3 = textureSampleLevel(src, samp, i.uv - vec2<f32>(0.0, t.y), 0.0).rgb;
        let lo = min(c, min(min(n0, n1), min(n2, n3)));
        let hi = max(c, max(max(n0, n1), max(n2, n3)));
        c = clamp(c + (c - (n0 + n1 + n2 + n3) * 0.25) * p.effects.w * 1.2, lo, hi);
    }
    // 구석 그늘: 장면 색에 곱한다
    if (p.effects.x > 0.0) {
        let ao = textureSampleLevel(ao_tex, samp, i.uv, 0.0).r;
        c *= mix(1.0, ao, p.effects.x);
    }
    // 먼 곳 흐림: 초점보다 한참 먼 곳(하늘 포함)을 흐린 그림과 섞는다
    if (p.effects.y > 0.0) {
        let focus = p.camera.w;
        let far = smoothstep(focus + 18.0, focus + 70.0, min(dist, 200.0));
        let blurred = textureSampleLevel(blur_tex, samp, i.uv, 0.0).rgb;
        var b = blurred;
        if (p.effects.x > 0.0) {
            b *= mix(1.0, textureSampleLevel(ao_tex, samp, i.uv, 0.0).r, p.effects.x);
        }
        c = mix(c, b, far * p.effects.y);
    }
    c += textureSampleLevel(bloom_tex, samp, i.uv, 0.0).rgb * p.bloom.z;
    // 햇살 줄기: 해에 가까울수록 진하게
    if (p.effects.z > 0.0 && p.sun.z > 0.0) {
        let rays = textureSampleLevel(rays_tex, samp, i.uv, 0.0).r;
        let aspect = f32(textureDimensions(src).x) / f32(textureDimensions(src).y);
        let off = (i.uv - p.sun.xy) * vec2<f32>(aspect, 1.0);
        let near_sun = pow(1.0 - smoothstep(0.0, 0.85, length(off)), 2.0);
        // 빛은 공기 속에서 보이므로 가까운 땅·벽 위에는 옅게
        let air = smoothstep(4.0, 45.0, min(dist, 200.0));
        c += p.sun_color.rgb * rays * near_sun * air * p.effects.z * p.sun.z;
    }
    c *= p.bloom.w;
    c = pow(tonemap(c), vec3<f32>(1.0 / p.sun.w));

    // 대비: 중간 회색을 기준으로 살짝
    // (눈에 보이는 밝기에서 한다: 빛의 양으로 하면 어두운 곳이 뿌옇게 뜬다)
    let seen = pow(c, vec3<f32>(1.0 / 2.2));
    c = pow(clamp((seen - 0.5) * p.grade.z + 0.5, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(2.2));
    // 채도
    let l = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    c = max(mix(vec3<f32>(l), c, p.grade.x), vec3<f32>(0.0));
    // 따뜻함: 밝은 곳은 살짝 노랗게, 어두운 곳은 살짝 푸르게 (그림 같은 색 분리)
    let warm = p.grade.w;
    c += vec3<f32>(0.6, 0.3, -0.5) * warm * smoothstep(0.4, 1.0, l) * 0.1;
    c += vec3<f32>(-0.2, 0.0, 0.5) * warm * (1.0 - smoothstep(0.0, 0.4, l)) * 0.06;
    // 비네트: 가장자리를 살짝 어둡게
    let d = distance(i.uv, vec2<f32>(0.5));
    c *= 1.0 - p.grade.y * smoothstep(0.4, 0.9, d);
    c += dither(i.uv) / 255.0;
    return vec4<f32>(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
