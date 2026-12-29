// Terrive 셰이더: 물리 기반(PBR) 셰이딩 + 사진 재질 텍스처 + 해 그림자 + 하늘빛 + 공기원근
// + 구름 하늘 (+ 고르면 외곽선). 결과는 HDR이고 후처리(post.wgsl)가 화면에 맞춘다.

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
    quality: vec4<f32>,        // x: 세부(1 켬), y: 풀잎이 보이는 거리 (m)
};

@group(0) @binding(0) var<uniform> g: Globals;
// 캐릭터 뼈 변환 (팔레트): 스키닝 정점이 뼈 번호로 읽는다
@group(0) @binding(1) var<storage, read> bones: array<mat4x4<f32>>;
@group(1) @binding(0) var shadow_map: texture_depth_2d;
@group(1) @binding(1) var shadow_sampler: sampler_comparison;
// 재질 텍스처 배열 (칸 = 재질 번호): 색(sRGB), 노멀(OpenGL), R: AO · G: 거칠기
@group(1) @binding(2) var mat_albedo: texture_2d_array<f32>;
@group(1) @binding(3) var mat_normal: texture_2d_array<f32>;
@group(1) @binding(4) var mat_arm: texture_2d_array<f32>;
@group(1) @binding(5) var mat_sampler: sampler;
// 움직이는 것(사람 등)만 그린 그림자 지도: 큰 지도와 같은 투영
@group(1) @binding(6) var shadow_moving: texture_depth_2d;

struct VIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) smooth_normal: vec3<f32>,
    @location(3) m0: vec4<f32>,
    @location(4) m1: vec4<f32>,
    @location(5) m2: vec4<f32>,
    @location(6) m3: vec4<f32>,
    @location(7) color: vec4<f32>,
    @location(8) surface: vec4<f32>,   // x: 바람에 흔들림, y: 물, w: 재질 번호
    @location(9) vcolor: vec3<f32>,    // 정점 색 (물체 색에 곱함)
    @location(10) uv: vec2<f32>,       // 텍스처 좌표 (음수면 없음: 위치로 펼친다)
    @location(11) joints: vec4<f32>,   // 정점이 따르는 뼈 번호 4개 (팔레트 안 자리)
    @location(12) skin: vec4<f32>,     // x: 이 물체의 팔레트 시작 자리 (< 0이면 뼈 없음)
    @location(13) weights: vec4<f32>,  // 뼈 4개의 무게 (합 1)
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
    /// 재질 번호 (0: 텍스처 없음)
    @location(5) material: f32,
    /// 모델 좌표 위치와 법선 (몸에 붙어 다니는 옷 텍스처용)
    @location(6) local: vec3<f32>,
    @location(7) local_normal: vec3<f32>,
    @location(8) sway: f32,
    @location(9) uv: vec2<f32>,
    // 둥근 상자: xyz 늘린 크기, w 둥근 상자인지 (1이면)
    @location(10) box: vec4<f32>,
    // 상자의 세 축이 세상에서 향하는 방향
    @location(11) ax0: vec3<f32>,
    @location(12) ax1: vec3<f32>,
    @location(13) ax2: vec3<f32>,
    // 두 번째 색 (옷 무늬, 머리 끝). 빨강이 음수면 없음
    @location(14) @interpolate(flat) accent: vec3<f32>,
};

fn apply_fog(c: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    // 공기원근: 멀수록 하늘빛에 묻힌다 (가까운 곳은 또렷하게)
    let dist = distance(world, g.camera_pos.xyz);
    let d = max(dist - 25.0, 0.0) * g.params.x * 1.15;
    // 높은 곳(먼 산 꼭대기)은 공기가 옅어 덜 흐리다: 산이 푸른 실루엣으로 남는다
    let thin = mix(0.6, 1.0, exp(-max(world.y, 0.0) / 45.0));
    let f = (1.0 - exp(-d * d)) * thin;
    // 해 쪽을 볼 때는 안개가 햇빛을 받아 따뜻하게 빛난다
    let dir = normalize(world - g.camera_pos.xyz);
    let toward = pow(max(dot(dir, normalize(g.sun_dir.xyz)), 0.0), 6.0) * g.sun_dir.w;
    let haze = mix(g.sky_horizon.rgb, g.sun_color.rgb * 1.2, toward * 0.6);
    // 멀수록 푸른빛 (공기원근)
    let blue = mix(g.sky_horizon.rgb, g.sky_top.rgb, 0.35);
    let far = smoothstep(250.0, 1200.0, dist);
    // 먼 산은 겹겹이 푸른 실루엣으로 잠긴다
    let veil = max(f, smoothstep(160.0, 800.0, dist) * 0.8);
    return mix(c, mix(haze, blue, far * (1.0 - toward)), clamp(veil, 0.0, 1.0));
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
    return fbm_n(p0, 5);
}

/// 겹 수를 정한 fbm (큰 얼룩만 필요하면 적게)
fn fbm_n(p0: vec2<f32>, octaves: i32) -> f32 {
    var p = p0;
    var sum = 0.0;
    var amp = 0.5;
    for (var k = 0; k < octaves; k++) {
        sum += noise2(p) * amp;
        p = p * 2.03 + vec2<f32>(17.3, 9.1);
        amp *= 0.5;
    }
    return sum;
}

/// 바람: 메시 위쪽일수록 많이, 자리마다 조금씩 다르게 흔든다
fn sway(world: vec3<f32>, local_y: f32, amount: f32) -> vec3<f32> {
    return sway_from(world, clamp(local_y + 0.5, 0.0, 1.5), amount);
}

const BLADES: f32 = 101.0;

/// 풀잎: 뿌리는 그대로, 끝만 흔들리고, 멀어지면 땅속으로 잦아든다
fn blade_world(model: mat4x4<f32>, pos: vec3<f32>) -> vec3<f32> {
    let root = (model * vec4<f32>(0.0, 0.0, 0.0, 1.0)).xyz;
    let reach = g.quality.y;
    let fade = 1.0 - smoothstep(reach * 0.55, reach, distance(root, g.camera_pos.xyz));
    let p = vec3<f32>(pos.x, pos.y * fade, pos.z);
    let world = (model * vec4<f32>(p, 1.0)).xyz;
    // 사람이 지나가는 것처럼 바람 결이 땅 위를 흘러간다
    let wave = 0.6 + 0.4 * sin(g.extra.x * 0.9 - world.x * 0.18 - world.z * 0.11);
    return sway_from(world, pos.y * 3.2 * wave, 1.6);
}

// ───── 몸 빚기 ─────
// 캐릭터의 어깨·가슴·허리·팔·다리를 높이마다 정한 굵기 곡선대로 빚는다 (뼈를 입히기 전, 선 자세에서).
// 살과 옷이 같은 자리·같은 뼈 무게면 똑같이 움직이므로 속살이 옷을 뚫지 않는다. 숫자는 flesh.rs가 채운다.
const BODY_AT: u32 = 41u;      // 팔레트 안의 자리 (뼈 19, 얼굴 22 다음)
const HELP_AT: u32 = 48u;      // 관절 도우미 뼈 (bend.rs)

fn body_row(o: u32, i: u32) -> vec4<f32> {
    return bones[o + BODY_AT + (i >> 2u)][i & 3u];
}

struct Ring { v: vec3<f32>, d: vec3<f32> };

/// 고르게 놓인 굵기들을 잇는 매끈한 곡선 (3차 B-스플라인)과 그 기울기
fn ring(o: u32, first: u32, n: i32, top: f32, gap: f32, y: f32) -> Ring {
    let u = clamp((top - y) / gap, 0.0, f32(n - 1));
    let i = min(i32(u), n - 2);
    let f = u - f32(i);
    let a = body_row(o, first + u32(max(i - 1, 0))).xyz;
    let b = body_row(o, first + u32(i)).xyz;
    let c = body_row(o, first + u32(i + 1)).xyz;
    let d = body_row(o, first + u32(min(i + 2, n - 1))).xyz;
    let g = 1.0 - f;
    var r: Ring;
    r.v = (a * g * g * g + b * (3.0 * f * f * f - 6.0 * f * f + 4.0)
        + c * (3.0 * g * g * g - 6.0 * g * g + 4.0) + d * f * f * f) / 6.0;
    r.d = (a * -g * g + b * (3.0 * f * f - 4.0 * f) + c * (4.0 * g - 3.0 * g * g) + d * f * f) * 0.5 / -gap;
    if (u <= 0.0 || u >= f32(n - 1)) {
        r.d = vec3<f32>(0.0);
    }
    return r;
}

fn sculpted(v: VIn, normals: bool) -> VIn {
    if (v.skin.x < 0.0) {
        return v;
    }
    let o = u32(v.skin.x + 0.5);
    let head = body_row(o, 0u);
    if (head.x < 0.5) {
        return v;
    }
    // 이 정점이 몸통·목·팔·다리에 붙은 정도
    var chest = 0.0; var hips = 0.0; var neck = 0.0; var arm = 0.0; var leg = 0.0;
    for (var i = 0; i < 4; i++) {
        let j = u32(v.joints[i] + 0.5);
        let w = v.weights[i];
        if (j == 0u) { hips += w; }
        else if (j == 1u || j == 3u || j == 4u) { chest += w; }
        else if (j == 2u) { neck += w; }
        else if ((j >= 5u && j <= 8u) || j == 17u || j == 18u) { arm += w; }
        else if ((j >= 9u && j <= 12u) || j == 15u || j == 16u) { leg += w; }
        else if (j >= HELP_AT && j < HELP_AT + 20u) {
            // 도우미 뼈: 이웃한 두 부위에 반씩
            let h = j - HELP_AT;
            if (h == 0u) { hips += w * 0.5; chest += w * 0.5; }
            else if (h == 1u) { chest += w * 0.5; neck += w * 0.5; }
            else if (h <= 3u) { chest += w * 0.5; arm += w * 0.5; }
            else if (h <= 7u || (h >= 14u && h <= 17u)) { arm += w; }
            else if (h <= 9u) { hips += w * 0.5; leg += w * 0.5; }
            else { leg += w; }
        }
    }
    let p = v.pos / head.y;
    neck *= smoothstep(1.203, 1.168, p.y) * smoothstep(0.065, 0.045, length(p.xz));
    let trunk = chest + hips + neck;
    if (trunk + arm + leg <= 0.0) {
        return v;
    }
    let front = smoothstep(-0.02, 0.02, p.z);
    let side = sign(p.x);
    // 옆·앞뒤 배율에서 1을 뺀 것, 옮긴 거리, 높이에 따른 기울기
    var grow = vec2<f32>(0.0);
    var off = vec3<f32>(0.0);
    var lean = vec2<f32>(0.0);
    if (trunk > 0.0) {
        let r = ring(o, 3u, 9, 1.195, 0.054, p.y);
        let bone = body_row(o, 1u);
        let skull = body_row(o, 2u).x;
        // 몸통의 숫자는 마지막 굵기다: 뼈에 이미 든 배율을 나눈다
        let own = vec2<f32>(bone.x * chest + bone.y * hips + skull * neck,
                            bone.z * chest + bone.w * hips + skull * neck) / trunk;
        let s = vec2<f32>(r.v.x, mix(r.v.z, r.v.y, front)) / own - 1.0;
        let d = vec2<f32>(r.d.x, mix(r.d.z, r.d.y, front)) / own;
        grow += s * trunk;
        off += vec3<f32>(s.x * p.x, 0.0, s.y * p.z) * trunk;
        lean += d * p.xz * trunk;
        let x = abs(p.x);
        off.y += trunk * (head.z * smoothstep(0.03, 0.12, x) * smoothstep(0.97, 1.10, p.y)
            + head.w * exp(-pow((x - 0.055) / 0.03, 2.0)) * smoothstep(1.07, 1.14, p.y));
    }
    if (arm > 0.0) {
        let r = ring(o, 12u, 8, 1.13, 0.05, p.y);
        let s = vec2<f32>(r.v.x, mix(r.v.z, r.v.y, front)) - 1.0;
        let q = vec2<f32>(p.x - side * (0.131 + (1.035 - p.y) * 0.17), p.z);
        grow += s * arm;
        off += vec3<f32>(s.x * q.x, head.z, s.y * q.y) * arm;
        lean += vec2<f32>(r.d.x, mix(r.d.z, r.d.y, front)) * q * arm;
    }
    if (leg > 0.0) {
        let on = leg * smoothstep(0.045, 0.075, p.y);
        let r = ring(o, 20u, 8, 0.74, 0.095, p.y);
        let s = vec2<f32>(r.v.x, mix(r.v.z, r.v.y, front)) - 1.0;
        let q = vec2<f32>(p.x - side * (0.052 + (p.y - 0.073) * 0.034), p.z);
        grow += s * on;
        off += vec3<f32>(s.x * q.x, 0.0, s.y * q.y) * on;
        lean += vec2<f32>(r.d.x, mix(r.d.z, r.d.y, front)) * q * on;
    }
    var out = v;
    out.pos = v.pos + off * head.y;
    if (normals) {
        let g = max(1.0 + grow, vec2<f32>(0.3));
        let a = v.normal.xz / g;
        let b = v.smooth_normal.xz / g;
        out.normal = normalize(vec3<f32>(a.x, v.normal.y - dot(lean, a), a.y));
        out.smooth_normal = normalize(vec3<f32>(b.x, v.smooth_normal.y - dot(lean, b), b.y));
    }
    return out;
}

fn place(v: VIn) -> vec3<f32> {
    return placed(sculpted(v, false));
}

/// 이미 빚은 정점의 자리
fn placed(v: VIn) -> vec3<f32> {
    let model = model_of(v);
    if (v.surface.w > BLADES - 0.5 && v.surface.w < BLADES + 0.5) {
        return blade_world(model, v.pos);
    }
    return sway((model * vec4<f32>(v.pos, 1.0)).xyz, v.pos.y, v.surface.x);
}

fn sway_from(world: vec3<f32>, h: f32, amount: f32) -> vec3<f32> {
    if (amount <= 0.0) {
        return world;
    }
    let t = g.extra.x;
    let wind = 0.25 + g.extra.z;
    let phase = world.x * 0.35 + world.z * 0.27;
    let gust = 0.65 + 0.35 * sin(t * 0.37 + phase * 0.15);
    let dx = sin(t * 1.55 + phase) * 0.07 + sin(t * 3.9 + phase * 2.3) * 0.02;
    let dz = cos(t * 1.25 + phase * 1.3) * 0.05;
    let dy = sin(t * 4.3 + world.x * 2.1 + world.z * 1.7) * 0.015;
    return world + vec3<f32>(dx, dy, dz) * h * amount * wind * gust;
}

/// 정점의 변환. 캐릭터는 뼈 4개까지의 변환을 무게로 섞는다 (선형 블렌드 스키닝)
fn model_of(v: VIn) -> mat4x4<f32> {
    let a = mat4x4<f32>(v.m0, v.m1, v.m2, v.m3);
    if (v.skin.x < 0.0) {
        return a;
    }
    let o = u32(v.skin.x + 0.5);
    let j = vec4<u32>(v.joints + vec4<f32>(0.5));
    let w = v.weights;
    let m = bones[o + j.x] * w.x + bones[o + j.y] * w.y + bones[o + j.z] * w.z + bones[o + j.w] * w.w;
    return m * a;
}

/// 해를 받는 정도 (1 밝음, 0 그림자). 3x3 PCF로 가장자리를 부드럽게.
fn sun_visibility(world: vec3<f32>, n: vec3<f32>) -> f32 {
    let p = g.light_view_proj * vec4<f32>(world + n * 0.04, 1.0);
    let ndc = p.xyz / p.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    let texel = 1.0 / f32(textureDimensions(shadow_map).x);
    // 그림자 지도 밖은 그림자 없음 (가장자리로 갈수록 옅게): 읽지 않고 끝낸다
    let edge = max(abs(ndc.x), abs(ndc.y));
    if (edge >= 1.0 || ndc.z > 1.0 || ndc.z < 0.0) {
        return 1.0;
    }
    // 멀리서는 고운 가장자리가 보이지 않으므로 가볍게 읽는다
    let away = distance(world, g.camera_pos.xyz);
    let soft = g.quality.z > 0.5 && away < 22.0;
    var sum = 0.0;
    // 움직이는 것: 텍셀이 두 배 크므로 같은 넓이를 네 번 (하드웨어가 2x2씩 섞는다)
    let mt = texel * 2.0;
    if (soft) {
        for (var x = -1; x <= 1; x++) {
            for (var y = -1; y <= 1; y++) {
                let o = vec2<f32>(f32(x), f32(y));
                sum += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + o * texel * 1.25, ndc.z);
            }
        }
    } else {
        // 가볍게: 대각선 네 곳만
        for (var k = 0; k < 4; k++) {
            let o = vec2<f32>(f32(k & 1) - 0.5, f32(k >> 1) - 0.5);
            sum += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + o * texel * 1.5, ndc.z) * 2.25;
        }
    }
    var moving = 0.0;
    if (away > 30.0) {
        moving = textureSampleCompareLevel(shadow_moving, shadow_sampler, uv, ndc.z) * 4.0;
    }
    for (var k = 0; k < 4 && away <= 30.0; k++) {
        let o = vec2<f32>(f32(k & 1) - 0.5, f32(k >> 1) - 0.5);
        moving += textureSampleCompareLevel(shadow_moving, shadow_sampler, uv + o * mt * 1.25, ndc.z);
    }
    // 두 그림자 중 더 어두운 쪽
    sum = min(sum, moving / 4.0 * 9.0);
    let inside = 1.0 - smoothstep(0.85, 1.0, edge);
    return mix(1.0, sum / 9.0, inside);
}

struct ShadowOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) material: f32,
};

@vertex
fn vs_shadow(v: VIn) -> ShadowOut {
    let world = place(v);
    var o: ShadowOut;
    o.clip = g.light_view_proj * vec4<f32>(world, 1.0);
    o.uv = v.uv;
    o.material = v.surface.w;
    return o;
}

/// 잎 카드는 잎 모양대로만 그림자를 드리운다
@fragment
fn fs_shadow(i: ShadowOut) {
    if (foliage_cut(i.material, i.uv)) {
        discard;
    }
}

// 늘린 모델의 법선: 축마다 늘린 만큼 나눠 준다 (회전·크기 행렬의 역전치와 같다)
fn model_normal(model: mat4x4<f32>, n: vec3<f32>) -> vec3<f32> {
    let s = vec3<f32>(dot(model[0].xyz, model[0].xyz), dot(model[1].xyz, model[1].xyz),
                      dot(model[2].xyz, model[2].xyz));
    return normalize((model * vec4<f32>(n / max(s, vec3<f32>(1e-8)), 0.0)).xyz);
}

/// 물가까지 거리를 담은 물 (water.rs): uv.y 6 호수·연못, 7 바다. 아니면 음수
fn shore_of(water: f32, uv: vec2<f32>) -> f32 {
    return select(-1.0, uv.x, water > 0.0 && uv.y > 5.5);
}

/// 바다 너울 높이: 물가로 밀려오는 긴 파도 (물가 바로 앞은 잦아들어 모래와 틈이 나지 않게)
fn sea_swell(p: vec2<f32>, shore: f32, t: f32) -> f32 {
    let roll = sin(shore * 0.42 + t * 1.25 + sin(p.x * 0.05) * 1.5) * 0.09;
    let cross_sea = sin(p.x * 0.11 + p.y * 0.07 - t * 0.7) * 0.05 + sin(p.x * 0.23 - p.y * 0.17 + t * 0.9) * 0.03;
    return (roll + cross_sea) * smoothstep(0.5, 6.0, shore);
}

@vertex
fn vs_main(v0: VIn) -> VOut {
    let v = sculpted(v0, true);
    let model = model_of(v);
    var world = placed(v);
    let shore0 = shore_of(v.surface.y, v.uv);
    if (shore0 >= 0.0 && v.uv.y > 6.5) {
        world.y += sea_swell(world.xz, shore0, g.extra.x);
    }
    var o: VOut;
    o.clip = g.view_proj * vec4<f32>(world, 1.0);
    o.world = world;
    o.normal = model_normal(model, v.normal);
    o.color = v.color.rgb * v.vcolor;
    o.glow = v.color.a;
    o.water = v.surface.y;
    o.material = v.surface.w;
    o.local = v.pos;
    o.local_normal = v.normal;
    o.sway = v.surface.x;
    o.uv = v.uv;
    o.accent = v.skin.yzw;
    if (v.uv.x < -1.5) {
        o.box = vec4<f32>(length(model[0].xyz), length(model[1].xyz), length(model[2].xyz), 1.0);
        o.ax0 = normalize(model[0].xyz);
        o.ax1 = normalize(model[1].xyz);
        o.ax2 = normalize(model[2].xyz);
    }
    return o;
}

// ---------------------------------------------------------------- 재질 텍스처

struct Surf {
    albedo: vec3<f32>,
    n: vec3<f32>,
    rough: f32,
    ao: f32,
};

// 재질마다: x 텍스처 한 장의 크기(m), y 펼치는 방식
// (0: 위에서 내려다본 땅, 1: 면을 따라, 2: 세 방향 월드, 3: 세 방향 모델 좌표),
// z 시차 매핑 깊이(m, 0이면 안 함: 높이 텍스처로 돌 사이 틈이 실제로 파여 보이게)
const MAT_COUNT: i32 = 17;
const FOLIAGE: i32 = 15;
const MATS = array<vec3<f32>, 17>(
    vec3<f32>(1.0, 0.0, 0.0),
    vec3<f32>(2.6, 0.0, 0.0),     // 1 잔디 땅
    vec3<f32>(2.6, 0.0, 0.025),   // 2 흙
    vec3<f32>(2.2, 0.0, 0.03),    // 3 돌길
    vec3<f32>(2.2, 1.0, 0.0),     // 4 칠한 벽
    vec3<f32>(2.8, 1.0, 0.05),    // 5 기와
    vec3<f32>(1.4, 1.0, 0.008),   // 6 나무판
    vec3<f32>(1.2, 2.0, 0.0),     // 7 나무껍질
    vec3<f32>(2.0, 2.0, 0.0),     // 8 바위
    vec3<f32>(2.6, 0.0, 0.012),   // 9 모래
    vec3<f32>(2.6, 1.0, 0.0),     // 10 콘크리트
    vec3<f32>(0.16, 3.0, 0.0),    // 11 옷감
    vec3<f32>(0.10, 3.0, 0.0),    // 12 뜨개
    vec3<f32>(3.0, 0.0, 0.006),   // 13 아스팔트
    vec3<f32>(2.0, 0.0, 0.02),    // 14 보도블록
    vec3<f32>(1.0, 4.0, 0.0),     // 15 잎 카드 (정점 텍스처 좌표)
    vec3<f32>(2.0, 1.0, 0.012),   // 16 벽돌
);

/// 잎 카드의 뚫린 곳 (잎 모양 밖)
fn foliage_cut(material: f32, uv: vec2<f32>) -> bool {
    if (i32(round(material)) != FOLIAGE) {
        return false;
    }
    return textureSampleLevel(mat_arm, mat_sampler, uv, FOLIAGE, 0.0).b < 0.5;
}

/// 시차 가림 매핑: 높이 텍스처(arm.b) 위를 시선 방향으로 걸어 들어가 실제로 보이는 텍스처 좌표를 찾는다.
/// vt: 접선 공간 시선(표면 → 카메라, z가 면의 바깥), depth: 텍스처 좌표 단위 깊이
fn parallax(uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, layer: i32, vt: vec3<f32>, depth: f32) -> vec2<f32> {
    let z = max(vt.z, 0.25);
    let steps = mix(18.0, 6.0, z);
    let shift = vt.xy / z * depth;
    let delta = shift / steps;
    let step_d = 1.0 / steps;
    var cur = uv;
    var d = 0.0;
    var surf = 1.0 - textureSampleGrad(mat_arm, mat_sampler, cur, layer, dx, dy).b;
    var prev_surf = surf;
    for (var k = 0; k < 18; k++) {
        if (d >= surf || f32(k) >= steps) {
            break;
        }
        prev_surf = surf;
        cur -= delta;
        d += step_d;
        surf = 1.0 - textureSampleGrad(mat_arm, mat_sampler, cur, layer, dx, dy).b;
    }
    // 마지막 두 칸 사이를 직선으로 이어 정확한 만나는 곳을 찾는다 (계단 무늬 없애기)
    let after = surf - d;
    let before = prev_surf - (d - step_d);
    let w = clamp(after / (after - before + 1e-5), 0.0, 1.0);
    return mix(cur, cur + delta, w);
}

/// 카메라에서 멀면 시차 매핑을 끈다 (멀리선 차이가 안 보이고 비싸다)
fn parallax_depth(info: vec3<f32>, world: vec3<f32>) -> f32 {
    if (g.quality.x < 0.5) {
        return 0.0;
    }
    let fade = 1.0 - smoothstep(18.0, 35.0, distance(world, g.camera_pos.xyz));
    return info.z / info.x * fade;
}

struct Tex {
    albedo: vec3<f32>,
    tn: vec3<f32>,   // 접선 공간 노멀
    arm: vec2<f32>,  // AO, 거칠기
};

// 화면 한 칸만큼 움직일 때 위치 변화 (분기 안에서도 밉맵을 고를 수 있게 미리 구해 둔다)
struct Grad {
    wx: vec3<f32>,
    wy: vec3<f32>,
    lx: vec3<f32>,
    ly: vec3<f32>,
    ux: vec2<f32>,
    uy: vec2<f32>,
};

fn tex_at(uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, layer: i32) -> Tex {
    var t: Tex;
    t.albedo = textureSampleGrad(mat_albedo, mat_sampler, uv, layer, dx, dy).rgb;
    t.tn = textureSampleGrad(mat_normal, mat_sampler, uv, layer, dx, dy).xyz * 2.0 - 1.0;
    t.arm = textureSampleGrad(mat_arm, mat_sampler, uv, layer, dx, dy).rg;
    return t;
}

fn mix_tex(a: Tex, b: Tex, k: f32) -> Tex {
    var t: Tex;
    t.albedo = mix(a.albedo, b.albedo, k);
    t.tn = normalize(mix(a.tn, b.tn, k));
    t.arm = mix(a.arm, b.arm, k);
    return t;
}

/// 접선 공간 노멀 → 월드 (t: 텍스처 u 방향)
fn to_world(tn: vec3<f32>, n: vec3<f32>, t0: vec3<f32>) -> vec3<f32> {
    let t = normalize(t0 - n * dot(n, t0));
    let b = cross(n, t);
    return normalize(t * tn.x + b * tn.y + n * tn.z);
}

/// 재질마다 사진 무늬를 남기는 정도 (나머지는 평균 색으로 칠해 그림처럼 맑게)
const DETAIL = array<f32, 17>(1.0, 0.3, 0.45, 0.5, 0.25, 0.6, 0.55, 0.5, 0.45, 0.35, 0.3, 0.6, 0.8, 0.3, 0.5, 0.4, 0.55);

/// 화면 한 점이 덮는 텍스처 좌표의 크기
fn fwidth_of(dx: vec2<f32>, dy: vec2<f32>) -> vec2<f32> {
    return abs(dx) + abs(dy);
}

/// 풀밭의 색: 땅과 풀잎이 함께 써서 한 덩어리로 보인다. 넓은 붓 자국처럼 세 가지 초록이 번진다
fn meadow(p: vec2<f32>) -> vec3<f32> {
    let a = noise2(p * 0.045);
    let b = noise2(p * 0.19 + vec2<f32>(31.0, 7.0));
    let k = a * 0.7 + b * 0.3;
    let deep = vec3<f32>(0.105, 0.285, 0.085);
    let fresh = vec3<f32>(0.175, 0.375, 0.085);
    let sunny = vec3<f32>(0.295, 0.445, 0.110);
    return mix(mix(deep, fresh, smoothstep(0.2, 0.5, k)), sunny, smoothstep(0.52, 0.8, k));
}

fn surface_of(i: VOut, n0: vec3<f32>, gr: Grad) -> Surf {
    var s = photo_surface(i, n0, gr);
    let id = i32(round(i.material));
    if (id <= 0 || id >= MAT_COUNT) {
        return s;
    }
    let mean = textureSampleLevel(mat_albedo, mat_sampler, vec2<f32>(0.5), id, 9.0).rgb;
    if (id == 1) {
        let lum = vec3<f32>(0.3, 0.6, 0.1);
        let grain = dot(s.albedo, lum) / max(dot(i.color * mean, lum), 1e-3);
        // 1 / 잔디 색: 보통 잔디는 풀밭 색 그대로, 축구장·언덕은 제 색을 띤다
        s.albedo = meadow(i.world.xz) * i.color * vec3<f32>(1.28, 1.0, 1.8) * mix(1.0, clamp(grain, 0.4, 1.8), DETAIL[id]);
        s.n = normalize(mix(n0, s.n, 0.35));
        s.ao = mix(1.0, s.ao, 0.4);
        s.rough = max(s.rough, 0.85);
        return s;
    }
    if (id == FOLIAGE) {
        // 잎: 갓 위쪽은 햇빛에 물든 연두, 아래쪽은 푸른 초록
        let grain = clamp(dot(s.albedo, vec3<f32>(3.0, 6.0, 1.0)), 0.55, 1.5);
        let up = smoothstep(-0.5, 0.9, n0.y);
        var leaf = mix(vec3<f32>(0.055, 0.235, 0.115), vec3<f32>(0.30, 0.52, 0.085), up);
        if (i.color.r > i.color.g * 1.15) {
            // 꽃이 만발한 나무
            leaf = mix(vec3<f32>(0.62, 0.27, 0.42), vec3<f32>(0.98, 0.64, 0.72), up);
        }
        s.albedo = leaf * i.color * mix(1.0, grain, 0.45);
        s.rough = 0.85;
        return s;
    }
    let k = DETAIL[id];
    s.albedo = mix(i.color * mean, s.albedo, k);
    // 바랜 사진 색을 조금 되살린다
    let gray = dot(s.albedo, vec3<f32>(0.2126, 0.7152, 0.0722));
    s.albedo = max(mix(vec3<f32>(gray), s.albedo, 1.25), vec3<f32>(0.0)) * 1.12;
    s.n = normalize(mix(n0, s.n, 0.35 + k * 0.5));
    s.ao = mix(1.0, s.ao, 0.7);
    return s;
}

fn photo_surface(i: VOut, n0: vec3<f32>, gr: Grad) -> Surf {
    var s: Surf;
    s.albedo = i.color;
    s.n = n0;
    s.rough = 0.6;
    s.ao = 1.0;
    let id = i32(round(i.material));
    if (id <= 0 || id >= MAT_COUNT) {
        return s;
    }
    let info = MATS[id];
    let mode = i32(info.y);
    let p = i.world / info.x;
    let px = gr.wx / info.x;
    let py = gr.wy / info.x;
    let pdepth = parallax_depth(info, i.world);
    let view = normalize(g.camera_pos.xyz - i.world);
    var tx: Tex;
    if (mode == 4) {
        // 그림을 오려 붙인 카드: 정점의 텍스처 좌표 그대로
        tx = tex_at(i.uv, gr.ux, gr.uy, id);
        s.albedo = i.color * tx.albedo;
        s.ao = tx.arm.x;
        s.rough = clamp(tx.arm.y, 0.08, 1.0);
        return s;
    }
    if (mode == 0) {
        // 땅: 위에서 펼치고, 같은 무늬가 반복돼 보이지 않게 크게 돌린 두 번째 무늬와 섞는다
        var uv = vec2<f32>(p.x, -p.z);
        if (pdepth > 0.0 && n0.y > 0.5) {
            uv = parallax(uv, vec2<f32>(px.x, -px.z), vec2<f32>(py.x, -py.z), id,
                          vec3<f32>(view.x, -view.z, view.y), pdepth);
        }
        let dx = vec2<f32>(px.x, -px.z);
        let dy = vec2<f32>(py.x, -py.z);
        let a = tex_at(uv, dx, dy, id);
        let r = mat2x2<f32>(0.8, -0.6, 0.6, 0.8);
        let b = tex_at(r * uv * 0.43 + vec2<f32>(0.37, 0.71), r * dx * 0.43, r * dy * 0.43, id);
        let k = smoothstep(0.3, 0.7, noise2(i.world.xz * 0.06));
        tx = mix_tex(a, b, k);
        s.n = to_world(tx.tn, n0, vec3<f32>(1.0, 0.0, 0.0));
    } else if (mode == 1) {
        // 면을 따라: 가로는 수평, 세로는 면의 위쪽 (지붕은 비탈 방향)
        var t = vec3<f32>(1.0, 0.0, 0.0);
        if (abs(n0.y) < 0.999) {
            t = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), n0));
        }
        let b = cross(n0, t);
        var uv = vec2<f32>(dot(p, t), dot(p, b));
        let dx = vec2<f32>(dot(px, t), dot(px, b));
        let dy = vec2<f32>(dot(py, t), dot(py, b));
        if (pdepth > 0.0) {
            uv = parallax(uv, dx, dy, id, vec3<f32>(dot(view, t), dot(view, b), dot(view, n0)), pdepth);
        }
        tx = tex_at(uv, dx, dy, id);
        s.n = to_world(tx.tn, n0, t);
    } else {
        // 세 방향에서 비춰 섞는다 (둥근 것)
        var q = p;
        var qx = px;
        var qy = py;
        var wn = n0;
        if (mode == 3) {
            q = i.local / info.x;
            qx = gr.lx / info.x;
            qy = gr.ly / info.x;
            wn = normalize(i.local_normal);
        }
        var w = pow(abs(wn), vec3<f32>(4.0));
        w = w / (w.x + w.y + w.z);
        let tx_x = tex_at(q.zy, qx.zy, qy.zy, id);
        let tx_y = tex_at(q.xz, qx.xz, qy.xz, id);
        let tx_z = tex_at(q.xy, qx.xy, qy.xy, id);
        tx.albedo = tx_x.albedo * w.x + tx_y.albedo * w.y + tx_z.albedo * w.z;
        tx.arm = tx_x.arm * w.x + tx_y.arm * w.y + tx_z.arm * w.z;
        let bump = vec3<f32>(0.0, tx_x.tn.y, tx_x.tn.x) * w.x
            + vec3<f32>(tx_y.tn.x, 0.0, tx_y.tn.y) * w.y
            + vec3<f32>(tx_z.tn.x, tx_z.tn.y, 0.0) * w.z;
        let k = select(1.0, 1.3, mode == 3);
        s.n = normalize(n0 + bump * k);
    }
    s.albedo = i.color * tx.albedo;
    s.ao = tx.arm.x;
    s.rough = clamp(tx.arm.y, 0.08, 1.0);
    return s;
}

// ---------------------------------------------------------------- 만화풍 (셀) 셰이딩

const TOON_SKIN: i32 = 110;
const TOON_HAIR: i32 = 111;
const TOON_CLOTH: i32 = 112;
const TOON_STRIPE: i32 = 113;
const TOON_PINSTRIPE: i32 = 114;
const TOON_CHECK: i32 = 115;
const TOON_DOT: i32 = 116;
const TOON_DIP: i32 = 117;
const TOON_STAR: i32 = 118;
const TOON_HEART: i32 = 119;
const TOON_ARGYLE: i32 = 120;
const TOON_CAMO: i32 = 121;
const TOON_PLAID: i32 = 122;
const TOON_FLORAL: i32 = 123;

/// 주기 1인 띠: 가운데 폭 w만큼 1. 경계는 화면에서 한 점쯤 부드럽게 (soft)
fn cloth_band(x: f32, w: f32, soft: f32) -> f32 {
    let d = abs(fract(x) - 0.5);
    return 1.0 - smoothstep(w * 0.5 - soft, w * 0.5 + soft, d);
}

/// 옷 무늬: 옷 색에서 만든 짝 색을 섞는다 (밝은 옷은 짙은 무늬, 짙은 옷은 밝은 무늬)
fn cloth_pattern(i: VOut, kind: i32) -> vec3<f32> {
    let base = i.color;
    let p = i.local;
    let n = abs(i.local_normal);
    let lum = dot(base, vec3<f32>(0.2126, 0.7152, 0.0722));
    let own = select(base * vec3<f32>(0.36, 0.38, 0.46), mix(base, vec3<f32>(0.5), 0.55), lum < 0.1);
    let ink = select(own, i.accent, i.accent.x >= 0.0);
    let u = select(p.x, p.z, n.x > n.z);
    // 멀면 무늬를 평균 색으로 (자글거리지 않게)
    let px = distance(i.world, g.camera_pos.xyz) * 0.0011;
    var k = 0.0;
    if (kind == TOON_STRIPE) {
        k = cloth_band(p.y / 0.042, 0.42, px / 0.042);
    } else if (kind == TOON_PINSTRIPE) {
        k = cloth_band(u / 0.026, 0.28, px / 0.026);
    } else if (kind == TOON_CHECK) {
        k = (cloth_band(p.y / 0.052, 0.46, px / 0.052) + cloth_band(u / 0.052, 0.46, px / 0.052)) * 0.5;
    } else if (kind == TOON_DOT) {
        let q = vec2<f32>(u, p.y) / 0.036;
        let row = floor(q.y);
        let c = vec2<f32>(fract(q.x + 0.5 * (row - 2.0 * floor(row * 0.5))), fract(q.y)) - 0.5;
        let s = px / 0.036;
        k = 1.0 - smoothstep(0.24 - s, 0.24 + s, length(c));
    } else if (kind == TOON_STAR || kind == TOON_HEART || kind == TOON_FLORAL) {
        // 엇갈려 놓은 작은 그림
        let size = 0.05;
        let q = vec2<f32>(u, p.y) / size;
        let row = floor(q.y);
        let c = vec2<f32>(fract(q.x + 0.5 * (row - 2.0 * floor(row * 0.5))), fract(q.y)) - 0.5;
        let s = px / size + 0.01;
        let a = atan2(c.x, c.y);
        let r = length(c);
        if (kind == TOON_STAR) {
            let t = abs(fract(a / 1.2566371 + 0.5) - 0.5) * 2.0;
            let rim = mix(0.33, 0.14, smoothstep(0.0, 1.0, t));
            k = 1.0 - smoothstep(rim - s, rim + s, r);
        } else if (kind == TOON_HEART) {
            let h = vec2<f32>(abs(c.x), c.y + 0.03) * 3.3;
            let y = h.y - sqrt(h.x) * 0.62;
            k = 1.0 - smoothstep(1.0 - s * 4.0, 1.0 + s * 4.0, h.x * h.x + y * y * 1.25);
        } else {
            let rim = 0.13 + 0.2 * sqrt(abs(cos(a * 2.5)));
            let petals = 1.0 - smoothstep(rim - s, rim + s, r);
            let heart = 1.0 - smoothstep(0.08 - s, 0.08 + s, r);
            return mix(mix(base, ink, petals), vec3<f32>(0.5, 0.36, 0.06), heart);
        }
    } else if (kind == TOON_ARGYLE) {
        let q = vec2<f32>(u / 0.05, p.y / 0.08);
        let a = fract(q.x + q.y);
        let b = fract(q.x - q.y);
        let s = px / 0.05 + 0.01;
        let da = smoothstep(0.0, s, a) * (1.0 - smoothstep(0.5, 0.5 + s, a));
        let db = smoothstep(0.0, s, b) * (1.0 - smoothstep(0.5, 0.5 + s, b));
        let line = max(cloth_band(q.x + q.y + 0.25, 0.05, s), cloth_band(q.x - q.y + 0.25, 0.05, s));
        k = max(da * db, line * 0.5);
    } else if (kind == TOON_CAMO) {
        let q = p * vec3<f32>(17.0, 26.0, 17.0);
        let a = noise3(q);
        let b = noise3(q * 1.3 + vec3<f32>(9.0, 3.0, 5.0));
        let one = smoothstep(0.53, 0.55, a);
        let two = smoothstep(0.58, 0.60, b);
        return mix(mix(base, ink, one), mix(base, ink, 0.5) * 0.62, two);
    } else if (kind == TOON_PLAID) {
        // 굵은 띠와 가는 줄이 겹친 큰 체크
        let q = vec2<f32>(u, p.y) / 0.085;
        let s = px / 0.085;
        let wide = (cloth_band(q.x, 0.4, s) + cloth_band(q.y, 0.4, s)) * 0.42;
        let thin = max(cloth_band(q.x + 0.5, 0.07, s), cloth_band(q.y + 0.5, 0.07, s)) * 0.6;
        k = min(max(wide, thin), 1.0);
    } else {
        // 물들임: 옷자락으로 갈수록 두 번에 걸쳐 짙어진다 (윗옷은 허리, 아래옷은 밑단)
        let top = smoothstep(0.985, 0.98, p.y) * 0.5 + smoothstep(0.935, 0.93, p.y) * 0.5;
        let bottom = smoothstep(0.665, 0.66, p.y) * 0.5 + smoothstep(0.575, 0.57, p.y) * 0.5;
        k = select(bottom, top, p.y > 0.8);
    }
    return mix(base, ink, k);
}

/// 애니메이션 작화 같은 명암: 빛과 그늘이 딱 끊기는 두 단(가장 밝은 곳은 세 번째 단),
/// 그늘은 푸른 보랏빛(피부는 붉은 기), 머리카락에는 천사 고리 같은 띠 윤기, 실루엣 가장자리에 얇은 빛.
/// 그림자 지도도 같은 경계로 끊어 배경의 실사 빛과 한 화면에 어울리게 한다.
fn toon_shade(i: VOut, n: vec3<f32>, l: vec3<f32>, view: vec3<f32>, kind: i32) -> vec3<f32> {
    var base = i.color;
    if (kind > TOON_CLOTH) {
        base = cloth_pattern(i, kind);
    }
    if (kind == TOON_HAIR && i.accent.x >= 0.0) {
        // 끝 물들임: 끝 자리(uv.x에 담긴 0 뿌리 ~ 1 끝)로 갈수록 짙어진다
        let ripple = sin(i.local.x * 90.0 + i.local.z * 60.0) * 0.04;
        base = mix(base, i.accent, smoothstep(0.42, 0.78, i.uv.x + ripple));
    }
    let sun = g.sun_color.rgb * g.sun_dir.w;
    let amb = mix(g.sky_horizon.rgb, g.sky_top.rgb, 0.3);
    let ndl = dot(n, l);
    // 그림자 지도는 빛 쪽으로 띄워 읽는다: 제 머리·팔이 얼굴에 지저분한 그림자 줄을 긋지 않게
    // (나무·건물 그늘처럼 큰 그림자는 그대로 받는다)
    let vis = mix(1.0, sun_visibility(i.world + l * 0.45, i.normal), g.params.w);
    // 피부는 경계가 아주 조금 부드럽다
    let soft = select(0.03, 0.12, kind == TOON_SKIN);
    // 피부(얼굴)는 남이 드리운 그림자를 거의 받지 않는다: 머리카락 그림자가 멍처럼 얼룩지지 않게
    let vis_k = select(vis, mix(vis, 1.0, 0.75), kind == TOON_SKIN);
    // 피부 그늘은 가장자리로 물린다: 얼굴 한가운데 큰 그늘 덩어리가 지지 않게
    let edge = select(0.0, -0.3, kind == TOON_SKIN);
    let lit = smoothstep(edge, edge + soft, ndl) * smoothstep(0.22, 0.78, vis_k);
    let shade_tint = select(vec3<f32>(0.70, 0.71, 0.88), vec3<f32>(1.0, 0.86, 0.81), kind == TOON_SKIN);
    // 하늘빛은 밝기 위주로 받는다 (푸른 하늘 아래 그늘이 차갑게 질리지 않게)
    let amb_soft = mix(vec3<f32>(dot(amb, vec3<f32>(0.2126, 0.7152, 0.0722))), amb, 0.35);
    let light_c = base * (sun * 0.9 + amb_soft * 0.3);
    // 피부 그늘은 밝고 따뜻하게 (잿빛으로 가라앉으면 창백하고 무섭게 보인다)
    let shadow_c = base * shade_tint * (amb_soft * 0.7 + sun * select(0.46, 0.72, kind == TOON_SKIN));
    var c = mix(shadow_c, light_c, lit);
    // 세 번째 단: 빛을 정면으로 받는 곳
    c += base * sun * 0.1 * smoothstep(0.78, 0.9, ndl) * lit;
    if (kind == TOON_HAIR) {
        // 머리통 쪽을 보는 안쪽 면: 빛이 들지 않는다
        let out_dir = normalize(i.local - vec3<f32>(0.0, 1.30, -0.01));
        let inner = smoothstep(0.05, -0.35, dot(normalize(i.local_normal), out_dir));
        c *= 1.0 - 0.5 * inner;
        // 결: 뭉치를 따라 흐르는 가는 줄 (uv.y: 뭉치를 가로지르는 자리, 0이면 결이 없는 머리)
        if (i.uv.y > 0.02) {
            var ink = 0.0;
            for (var s = 0; s < 3; s++) {
                let at = 0.24 + 0.25 * f32(s);
                // 줄마다 자리를 달리해 굵어졌다가 끊긴다
                let run = sin(i.local.y * 34.0 + f32(s) * 2.3 + i.local.x * 15.0 + i.local.z * 9.0);
                let wide = 0.045 * smoothstep(-0.35, 0.8, run);
                ink = max(ink, 1.0 - smoothstep(wide * 0.5, wide + 0.012, abs(i.uv.y - at)));
            }
            c *= 1.0 - 0.26 * ink;
        }
        // 천사 고리: 결과 수직인 띠를 딱 끊어 그린다
        let tdir = normalize(cross(n, vec3<f32>(0.0, 1.0, 0.0)) + vec3<f32>(0.0, 0.001, 0.0));
        let along = cross(n, tdir);
        // 빚은 머리는 뭉치마다 띠가 휘어 톱니처럼 끊긴다 (한 줄로 이어지면 투구 같다)
        let zig = select(0.0, (abs(i.uv.y - 0.5) - 0.20) * 0.42, i.uv.y > 0.02);
        let th = clamp(dot(along, normalize(l + view)) + zig, -1.0, 1.0);
        let band = smoothstep(0.984, 0.990, sqrt(max(1.0 - th * th, 0.0)))
            * smoothstep(1.17, 1.25, i.local.y) * (1.0 - inner);
        // 머리색이 밝아진 고리 (하얀 띠면 헬멧처럼 보인다)
        c += (base * 1.5 + vec3<f32>(0.055, 0.050, 0.060)) * band * (0.2 + 0.8 * lit) * (sun * 0.42 + amb * 0.16);
        // 끝으로 갈수록 빛이 비쳐 색이 맑아진다
        c += base * (sun * 0.25 + amb_soft * 0.1) * smoothstep(1.28, 1.02, i.local.y);
    }
    // 림 라이트: 실루엣 가장자리 (해 쪽은 더 밝게)
    // 앉은 허벅지처럼 눕힌 면은 비스듬히 보여도 테두리가 아니다 (면 전체가 하얗게 뜬다)
    let flat_top = select(smoothstep(0.2, 0.55, n.y), 0.0, kind == TOON_HAIR);
    let rim = smoothstep(0.66, 0.7, 1.0 - max(dot(n, view), 0.0)) * (1.0 - flat_top);
    let rim_side = 0.35 + 0.65 * max(dot(n, l), 0.0);
    // 머리카락은 머리색으로 옅게 (하얗게 빛나면 끝이 주름 장식처럼 보인다)
    // 옷은 제 색을 띤 빛으로 (하얀 빛은 어두운 바지와 치마 주름에서 흰 실처럼 보인다)
    let rim_tint = mix(base * 1.3 + 0.03, vec3<f32>(1.0), select(0.10, 0.15, kind == TOON_HAIR));
    let rim_k = select(select(0.45, 0.25, kind == TOON_SKIN), 0.18, kind == TOON_HAIR);
    c += (sun * 0.55 + amb * 0.25) * rim_tint * rim * rim_side * rim_k;
    // 사람은 배경보다 한 단 밝게 (그늘에 서도 화면에서 가장 먼저 보이게)
    return c * select(vec3<f32>(1.16), vec3<f32>(1.38, 1.26, 1.25), kind == TOON_SKIN);
}

// ---------------------------------------------------------------- 빛 (PBR)

/// 실사 질감 위에 얹는 그림 같은 화풍의 세기 (0 사실적 ~ 1 그림 같은)
const STYLIZE: f32 = 1.0;

fn ggx(ndh: f32, rough: f32) -> f32 {
    let a = rough * rough;
    let a2 = a * a;
    let d = ndh * ndh * (a2 - 1.0) + 1.0;
    return a2 / (3.14159 * d * d + 1e-5);
}

fn smith(ndv: f32, ndl: f32, rough: f32) -> f32 {
    let k = (rough + 1.0) * (rough + 1.0) / 8.0;
    let gv = ndv / (ndv * (1.0 - k) + k);
    let gl = ndl / (ndl * (1.0 - k) + k);
    return gv * gl;
}

fn fresnel(cos_t: f32, f0: vec3<f32>) -> vec3<f32> {
    return f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - cos_t, 5.0);
}

/// 하늘에서 오는 빛 (방향별): 위는 하늘색, 아래는 땅에서 튄 빛
fn sky_light(dir: vec3<f32>) -> vec3<f32> {
    let up = dir.y * 0.5 + 0.5;
    return mix(g.ground_ambient.rgb, mix(g.sky_horizon.rgb, g.sky_top.rgb, smoothstep(0.5, 1.0, up)), smoothstep(0.2, 0.65, up));
}

@fragment
fn fs_main(i: VOut) -> FOut {
    // 잎 카드는 잎 모양 밖을 뚫는다 (밉맵과 미분이 흐트러지지 않게 맨 앞에서)
    let cut = foliage_cut(i.material, i.uv);
    var gr: Grad;
    gr.wx = dpdx(i.world);
    gr.wy = dpdy(i.world);
    gr.lx = dpdx(i.local);
    gr.ly = dpdy(i.local);
    gr.ux = dpdx(i.uv);
    gr.uy = dpdy(i.uv);
    // 미분을 다 구했으니 버릴 곳은 일찍 버린다 (뒤의 텍스처는 모두 미분을 넘겨 읽는다)
    if (cut) {
        discard;
    }
    if (i32(round(i.material)) == FOLIAGE) {
        // 카메라 바로 앞의 잎은 비워 시야를 가리지 않게 한다 (경계는 4x4 규칙 무늬로 부드럽게)
        let near = smoothstep(2.5, 5.0, distance(i.world, g.camera_pos.xyz));
        let q = vec2<u32>(vec2<f32>(i.clip.xy)) % vec2<u32>(4u);
        let bayer = array<f32, 16>(0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0);
        if ((bayer[q.y * 4u + q.x] + 0.5) / 16.0 > near) {
            discard;
        }
    }
    var n = normalize(i.normal);
    let l = normalize(g.sun_dir.xyz);
    let view = normalize(g.camera_pos.xyz - i.world);
    let t = g.extra.x;
    let mid = i32(round(i.material));

    // 만화풍 사람: 실사 빛 대신 셀 셰이딩 (구석 그늘을 받지 않게 법선을 비운다)
    if (mid >= TOON_SKIN && mid <= TOON_FLORAL) {
        let tc = toon_shade(i, n, l, view, mid);
        return FOut(vec4<f32>(apply_fog(tc, i.world), 1.0),
                    vec4<f32>(vec3<f32>(0.0), distance(i.world, g.camera_pos.xyz)));
    }

    // 물: 잔물결로 법선을 흔든다
    if (i.water > 0.0) {
        let p = i.world.xz;
        // 큰 너울 + 잔물결 (멀수록 잔물결은 흐려져 반짝이지 않게)
        let far = smoothstep(25.0, 250.0, distance(i.world, g.camera_pos.xyz));
        let swell_x = sin(p.x * 0.23 + p.y * 0.11 + t * 0.8) * 0.6 + sin(p.x * 0.57 - p.y * 0.31 + t * 1.1) * 0.35;
        let swell_z = cos(p.y * 0.19 - p.x * 0.07 + t * 0.6) * 0.6 + cos(p.y * 0.61 + p.x * 0.27 + t * 1.3) * 0.35;
        let wx = sin(p.x * 1.9 + t * 1.3) * 0.5 + sin(p.x * 4.3 - p.y * 2.1 + t * 2.2) * 0.3;
        let wz = cos(p.y * 2.3 - t * 1.1) * 0.5 + cos(p.y * 3.7 + p.x * 1.7 + t * 1.9) * 0.3;
        var bump = vec3<f32>(swell_x, 0.0, swell_z) * 0.1 + vec3<f32>(wx, 0.0, wz) * 0.1 * (1.0 - far);
        let shore = shore_of(i.water, i.uv);
        if (shore >= 0.0) {
            // 호수는 잔잔하게, 바다는 밀려오는 파도의 기울기를 법선에 (멀리서도 물결이 보이게 조금 세게)
            let sea = step(6.5, i.uv.y);
            let e = 0.25;
            let h0 = sea_swell(p, shore, t);
            let hx = sea_swell(p + vec2<f32>(e, 0.0), shore, t);
            let hz = sea_swell(p + vec2<f32>(0.0, e), shore + e, t);
            bump = mix(bump * 0.6, bump + vec3<f32>(h0 - hx, 0.0, h0 - hz) / e * 0.8, sea);
            bump *= mix(1.0, 1.8, far * sea);
        }
        n = normalize(n + bump * i.water);
    }

    var s = surface_of(i, n, gr);
    // 땅: 넓은 면의 큰 얼룩 (멀리서 같은 무늬가 반복돼 보이지 않게)
    if (n.y > 0.8 && i.world.y < 0.3 && i.water <= 0.0 && g.quality.x > 0.5 && mid != 1 && mid != 101) {
        let big = fbm_n(i.world.xz * 0.035, 3) / 0.875 * 0.97;
        s.albedo *= 0.82 + big * 0.36;
        s.albedo = mix(s.albedo, s.albedo * vec3<f32>(1.1, 1.04, 0.78), smoothstep(0.55, 0.75, big) * 0.45);
    }
    let blades = i.material > BLADES - 0.5 && i.material < BLADES + 0.5;
    let facade = i.material > 103.5 && i.material < 104.5;
    let skin = mid == 100;
    let metal = mid == 105;
    // 유리창 너머의 방. glass: 유리인 정도, lit: 밤에 켜진 창
    var glass = 0.0;
    var lit = 0.0;
    var room = vec3<f32>(0.0);
    if (facade) {
        // 유리창: 텍스처 좌표가 칸 번호와 칸 안의 자리. 정점 색에 (쓰임 + 씨앗, 칸 너비 m, 칸 높이 m)
        // 쓰임 0 집 (커튼), 1 가게 (진열장), 2 사무실 (블라인드, 가는 창살)
        let kind = floor(i.color.r + 0.001);
        let seed = i.color.r - kind;
        let shop = kind > 0.5 && kind < 1.5;
        let office = kind > 1.5;
        let tw = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), n));
        let cw = i.color.g;
        let ch = i.color.b;
        let cell = floor(i.uv) + vec2<f32>(seed * 91.0, seed * 37.0);
        let cu = fract(i.uv.x);
        let cv = fract(i.uv.y);
        let h = hash2(cell);
        glass = 1.0;
        // 사무실 창살: 칸 둘레와 아래쪽 가로 살 (멀리서는 흐리게)
        if (office) {
            let bar = vec2<f32>(0.045 / cw, 0.045 / ch);
            let aa = max(fwidth_of(gr.ux, gr.uy), vec2<f32>(0.002)) * 0.7;
            let ex = min(cu, 1.0 - cu);
            let ey = min(min(cv, 1.0 - cv), abs(cv - 0.36));
            glass = smoothstep(bar.x - aa.x, bar.x + aa.x, ex) * smoothstep(bar.y - aa.y, bar.y + aa.y, ey);
            glass = max(glass, 0.35 * smoothstep(0.1, 0.3, aa.x));
        }
        s.albedo = vec3<f32>(0.075, 0.08, 0.09);
        s.n = n;
        s.ao = 1.0;
        s.rough = mix(0.4, 0.04, glass);
        lit = select(step(h, select(0.62, 0.45, office)), 1.0, shop);
        // 유리 너머 방 (인테리어 매핑): 시선을 방 상자 안으로 쏘아 벽·바닥·천장을 찾는다
        let into = -view;
        let r = vec3<f32>(dot(into, tw), into.y, max(dot(into, -n), 0.05));
        let p0 = vec3<f32>(cu * cw, cv * ch, 0.0);
        // 집의 방은 창보다 넓다: 창 둘레로 여유를 둔다
        let pad = select(vec2<f32>(0.0), vec2<f32>(1.1, 0.8), kind < 0.5);
        let lo = vec2<f32>(-pad.x, -pad.y);
        let hi = vec2<f32>(cw + pad.x, ch + pad.y * 0.4);
        let deep = select(4.5, 3.2, shop);
        let tx = select((lo.x - p0.x) / min(r.x, -1e-4), (hi.x - p0.x) / max(r.x, 1e-4), r.x > 0.0);
        let ty = select((lo.y - p0.y) / min(r.y, -1e-4), (hi.y - p0.y) / max(r.y, 1e-4), r.y > 0.0);
        let tz = deep / r.z;
        let t_hit = min(tx, min(ty, tz));
        let hit = p0 + r * t_hit;
        let tone = 0.75 + 0.5 * hash2(cell * 3.3 + 1.7);
        var wall_c = mix(vec3<f32>(0.80, 0.77, 0.70), vec3<f32>(0.62, 0.70, 0.74), hash2(cell + 4.0)) * tone;
        if (t_hit == ty) {
            // 천장은 밝고 (사무실은 형광등 줄), 바닥은 나무나 타일
            wall_c = select(vec3<f32>(0.40, 0.29, 0.20) * tone, vec3<f32>(0.92, 0.92, 0.9), r.y > 0.0);
            if (r.y > 0.0 && !(kind < 0.5)) {
                wall_c += vec3<f32>(0.7) * step(0.78, fract(hit.z * 0.7));
            }
            if (r.y < 0.0) {
                wall_c *= 0.85 + 0.15 * step(0.06, fract(hit.x * 2.2));
            }
        } else {
            let along = select(hit.z, hit.x, t_hit == tz);
            if (shop) {
                // 진열장: 선반마다 갖가지 색 물건
                let shelf = hit.y / 0.52;
                let slot = along / 0.24;
                let hs = hash2(vec2<f32>(floor(slot), floor(shelf)) + cell * 7.0);
                let hh = hash2(vec2<f32>(floor(slot) + 5.0, floor(shelf)) + cell * 3.0);
                let tall = 0.35 + 0.5 * hh;
                let on = step(fract(shelf), tall) * step(0.1, fract(slot)) * step(hit.y, 2.2) * step(0.12, fract(shelf));
                let hue = vec3<f32>(0.5) + 0.42 * cos(6.283 * (hs + vec3<f32>(0.0, 0.33, 0.67)));
                wall_c = mix(vec3<f32>(0.86, 0.80, 0.70), hue, on * 0.85);
                wall_c = mix(wall_c, vec3<f32>(0.42, 0.28, 0.17), 1.0 - step(0.12, fract(shelf)));
            } else if (office) {
                // 안쪽 벽: 칸막이·책장 같은 가로 띠
                wall_c *= 0.78 + 0.22 * step(0.4, fract(hit.y * 0.9 + h * 3.0));
            } else {
                // 집: 벽에 걸린 액자와 낮은 가구
                let q = vec2<f32>(fract(along * 0.55 + h) - 0.5, hit.y - 1.0);
                let pic = step(abs(q.x), 0.16) * step(abs(q.y), 0.22);
                let inner = step(abs(q.x), 0.13) * step(abs(q.y), 0.17);
                let art = vec3<f32>(0.5) + 0.35 * cos(6.283 * (h + vec3<f32>(0.1, 0.4, 0.75)) + hit.y * 6.0);
                wall_c = mix(wall_c, vec3<f32>(0.30, 0.20, 0.13), pic);
                wall_c = mix(wall_c, art, inner);
                wall_c = mix(wall_c, vec3<f32>(0.36, 0.24, 0.15) * tone, step(hit.y, 0.25));
            }
        }
        // 깊을수록 바깥빛이 덜 닿는다
        let reach = mix(1.0, 0.35, clamp(hit.z / deep, 0.0, 1.0));
        // 방 안은 창으로 든 하늘빛이 흰 벽에 퍼져 거의 무채색
        let sky_in = sky_light(n);
        var day_in = mix(vec3<f32>(dot(sky_in, vec3<f32>(0.3, 0.55, 0.15))), sky_in, 0.2) * select(0.34, 0.62, kind < 0.5) * reach;
        // 밤: 하늘이 어두운 정도 (달빛도 sun_dir.w로 오므로 하늘 밝기로 본다)
        let night = 1.0 - smoothstep(0.06, 0.2, dot(g.sky_top.rgb, vec3<f32>(0.3333)));
        let warm = vec3<f32>(1.0, 0.82, 0.58);
        let lamp = warm * lit * night * select(0.55, 0.9, shop) * (0.6 + 0.4 * reach);
        // 가게는 낮에도 불을 켜 둔다
        day_in += warm * select(0.0, 0.32, shop) * (1.0 - night);
        room = wall_c * (day_in + lamp);
        if (office) {
            // 블라인드: 창마다 내려온 높이가 다르다
            let blind = step(1.0 - hash2(cell + 9.0) * 0.45, cv);
            let slat = 0.85 + 0.15 * step(0.25, fract(cv * ch * 14.0));
            room = mix(room, vec3<f32>(0.75, 0.74, 0.7) * slat * (day_in * 0.9 + lamp * 0.7), blind);
        } else if (!shop) {
            // 커튼: 유리 바로 안쪽에서 양옆으로 걷혀 있다
            let q = p0 + r * (0.12 / r.z);
            let off = abs(q.x / cw - 0.5) * 2.0;
            let open = 0.50 + 0.35 * hash2(cell + 2.0) + 0.05 * sin(q.y * 3.0);
            let fold = 0.80 + 0.20 * sin(q.x * 58.0 + sin(q.y * 2.0));
            let tint = mix(vec3<f32>(0.93, 0.89, 0.80), vec3<f32>(0.5) + 0.3 * cos(6.283 * (h + vec3<f32>(0.0, 0.3, 0.6))), 0.35);
            let cloth = max(step(open, off), step(ch * 0.9, q.y));
            room = mix(room, tint * fold * (day_in * 1.9 + lamp * 0.9), cloth);
        }
        s.albedo = mix(s.albedo, vec3<f32>(0.0), glass);
    }
    let foliage = i.sway > 0.5;
    if (skin) {
        s.rough = 0.5;
    }
    if (metal) {
        // 칠한 금속: 매끈하고, 반사에 제 색이 묻어난다
        s.rough = 0.32;
    }
    if (foliage) {
        s.rough = 0.7;
    }
    if (i.material > 101.5 && i.material < 102.5) {
        // 잎 갓: 겉 잎은 밝고, 속은 잎에 가려 어둡다. 잎마다 조금씩 다른 색.
        let depth = smoothstep(0.36, 0.52, length(i.local));
        s.ao *= mix(0.35, 1.0, depth);
        s.albedo *= 0.8 + 0.4 * hash2(floor(i.local.xz * 40.0) + floor(i.local.y * 40.0));
        s.rough = 0.65;
    }
    if (i.material > 11.5 && i.material < 12.5) {
        // 뜨개: 머리 둘레로 늘어선 V자 코 (세로 줄마다 한 코씩)
        let u = atan2(i.local.x, i.local.z) * 7.6;
        let col = fract(u) - 0.5;
        let row = fract(i.local.y * 42.0 + abs(col) * 1.1);
        let stitch = smoothstep(0.0, 0.3, row) * (1.0 - smoothstep(0.7, 1.0, row))
            * (1.0 - smoothstep(0.32, 0.5, abs(col)));
        s.albedo *= 0.68 + 0.42 * stitch;
        s.ao *= 0.75 + 0.25 * stitch;
        s.rough = 0.9;
    }
    let hair = i.material > 102.5 && i.material < 103.5;
    if (hair) {
        // 결: 머리 둘레를 따라 가는 줄무늬
        let around = atan2(i.local.x, i.local.z);
        let strands = noise2(vec2<f32>(around * 70.0, i.local.y * 6.0)) * 0.6
            + noise2(vec2<f32>(around * 150.0, i.local.y * 9.0)) * 0.4;
        s.albedo *= 0.75 + 0.5 * strands;
        s.rough = 0.45;
    }
    if (i.material > 99.5 && i.material < 100.5) {
        // 피부: 볼과 코끝이 살짝 붉다 (빛을 받는 둥근 곳)
        // 너무 붉거나 짙지 않게 살짝 맑게
        let lum = dot(s.albedo, vec3<f32>(0.3, 0.55, 0.15));
        s.albedo = mix(vec3<f32>(lum), s.albedo, 0.8) * 1.05;
    }
    if (blades) {
        // 뿌리 쪽은 잎에 가려 어둡고, 끝은 햇빛에 바랜다
        let up = smoothstep(0.0, 0.32, i.local.y);
        if (i.color.g >= i.color.r && i.color.b < 0.2) {
            // 풀잎: 뿌리는 땅 색 그대로라 땅에서 솟은 것처럼 이어지고, 끝은 햇빛을 머금은 연두
            let field = meadow(i.world.xz);
            // 바람 결이 지나가는 자리는 잎이 누워 은빛으로 빛난다
            let gust = smoothstep(0.62, 0.95, sin(t * 0.9 - i.world.x * 0.18 - i.world.z * 0.11 + noise2(i.world.xz * 0.15) * 2.5));
            let tip = field * vec3<f32>(1.45, 1.32, 1.05) + vec3<f32>(0.05, 0.055, 0.02) * (1.0 + gust * 1.6);
            s.albedo = mix(field * 0.8, tip, smoothstep(0.02, 0.24, i.local.y));
        } else {
            // 들꽃: 줄기는 초록, 꽃잎은 제 색
            s.albedo = mix(vec3<f32>(0.12, 0.33, 0.07), i.color * 1.15, smoothstep(0.1, 0.15, i.local.y));
        }
        // 풀밭은 땅과 같은 빛을 받는다
        s.n = normalize(mix(n, vec3<f32>(0.0, 1.0, 0.0), 0.8));
        s.rough = 0.75;
    }
    if (i.water > 0.0) {
        s.rough = 0.06;
        let shore = shore_of(i.water, i.uv);
        if (shore >= 0.0) {
            // 얕은 물: 바닥 모래가 비쳐 밝은 청록, 깊어질수록 물체 색(짙은 물빛)
            // 물은 빛을 거의 되돌리지 않아 어둡다 (색은 대부분 비친 하늘에서 온다)
            let shallow = vec3<f32>(0.2, 0.34, 0.3);
            let reach = select(3.0, 9.0, i.uv.y > 6.5);
            s.albedo = mix(shallow, s.albedo * 0.45, 1.0 - exp(-shore / reach));
        }
    }
    n = s.n;
    // 둥근 상자: 모서리 가까이에서 법선을 바깥으로 휘어 모서리가 둥글게 빛을 받는다.
    // 반지름은 가장 짧은 변에 비례하고, 화면에서 몇 픽셀도 안 되면 반짝이지 않게 끈다
    if (i.box.w > 0.5 && i.glow < 0.5) {
        let sc = i.box.xyz;
        let r = clamp(min(sc.x, min(sc.y, sc.z)) * 0.24, 0.012, 0.45);
        let d = (vec3<f32>(0.5) - abs(i.local)) * sc;
        let q = max(vec3<f32>(r) - d, vec3<f32>(0.0)) * sign(i.local) / r;
        let nb = normalize(i.ax0 * q.x + i.ax1 * q.y + i.ax2 * q.z);
        let px = max(length(gr.wx), length(gr.wy));
        let fade = smoothstep(px * 1.5, px * 4.0, r);
        n = normalize(n + (nb - normalize(i.normal)) * fade);
    }

    let ndl_raw = dot(n, l);
    let ndl = max(ndl_raw, 0.0);
    let ndv = max(dot(n, view), 1e-3);
    let h = normalize(l + view);
    let ndh = max(dot(n, h), 0.0);
    // 해를 완전히 등진 곳은 그림자를 읽을 까닭이 없다
    var shadow = 1.0;
    if ((ndl_raw > -0.45 || foliage) && g.params.w > 0.0) {
        shadow = mix(1.0, sun_visibility(i.world, i.normal), g.params.w);
    }
    let sun = g.sun_color.rgb * g.sun_dir.w * 1.5;

    // 해: 퍼지는 빛(램버트)과 반사광(GGX).
    // 그림 같은 화풍: 빛이 물체를 감싸 돌아 경계가 부드럽고(둥글게 보인다), 명암이 살짝 계단처럼 나뉜다
    let wrap = max((ndl_raw + 0.3) / 1.3, 0.0);
    let painted = smoothstep(-0.02, 0.12, ndl_raw) * 0.7 + smoothstep(0.45, 0.6, ndl_raw) * 0.3;
    var diffuse_ndl = mix(wrap, painted, STYLIZE * 0.45);
    if (skin) {
        // 피부: 빛이 살 속으로 스며 경계가 부드럽고 살짝 붉다
        diffuse_ndl = max((ndl_raw + 0.45) / 1.45, 0.0);
    }
    // 금속은 반사가 제 색이고 퍼지는 빛이 거의 없다 (반쯤 금속: 칠이 얇게 덮인 것)
    let f0 = select(vec3<f32>(0.04), s.albedo * 0.6 + 0.04, metal);
    let diffuse_k = select(1.0, 0.45, metal);
    let f = fresnel(max(dot(h, view), 0.0), f0);
    let spec = ggx(ndh, s.rough) * smith(ndv, ndl, s.rough) * f / (4.0 * ndv * max(ndl, 1e-3) + 1e-3);
    var c = (s.albedo * diffuse_k * (1.0 - f) / 3.14159 * diffuse_ndl * 3.14159 + spec * ndl) * sun * shadow;
    if (skin) {
        let scatter = max(diffuse_ndl - ndl, 0.0);
        c += s.albedo * vec3<f32>(1.0, 0.5, 0.4) * scatter * sun * 0.15 * shadow;
    }
    // 잎: 해를 등지면 빛이 비쳐 보인다
    if (foliage) {
        c += s.albedo * vec3<f32>(1.1, 1.2, 0.6) * max(-ndl_raw, 0.0) * sun * 0.3 * shadow;
    }

    // 머리카락 윤기: 결과 수직인 띠 모양 반사 (Kajiya-Kay 근사)
    if (hair) {
        let tdir = normalize(cross(n, vec3<f32>(0.0, 1.0, 0.0)) + vec3<f32>(0.0, 0.001, 0.0));
        let along = cross(n, tdir);
        let th = dot(along, h);
        let band = pow(sqrt(max(1.0 - th * th, 0.0)), 60.0);
        c += mix(s.albedo, vec3<f32>(1.0), 0.4) * band * 0.35 * sun * shadow * smoothstep(0.0, 0.2, ndl_raw + 0.1);
    }

    // 하늘빛: 퍼지는 빛은 법선 방향의 하늘색, 반사는 비친 방향의 하늘색
    // 그늘은 잿빛이 아니라 맑은 푸른 보랏빛
    let ambient = mix(sky_light(n), g.shadow_color.rgb * 1.6, 0.4) * 1.12;
    var ao = s.ao;
    // 접지 그늘: 벽·줄기·사람 발치가 땅에 닿는 곳
    let upright = 1.0 - smoothstep(0.5, 0.85, n.y);
    ao *= mix(1.0, mix(0.72, 1.0, smoothstep(0.0, 0.7, i.world.y)), upright);
    c += s.albedo * diffuse_k * ambient * ao;
    let r = reflect(-view, n);
    let fr = fresnel(ndv, f0) * (1.0 - s.rough) * (1.0 - s.rough);
    c += sky_light(r) * fr * ao * 0.9;
    // 유리: 하늘과 해가 비친다 (금속처럼 반사가 세다), 밤에는 켜진 창이 따뜻하게 빛난다
    if (glass > 0.0) {
        // 유리: 방이 비쳐 보이고, 비스듬히 볼수록 하늘이 거울처럼 비친다
        c = mix(c, room, glass);
        // 창마다 유리 기울기가 조금씩 달라 비친 하늘 밝기가 다르다
        let pane = 0.75 + 0.4 * hash2(floor(i.uv) + i.color.r * 5.1);
        let gf = mix(0.12, 0.85, pow(1.0 - ndv, 4.0));
        c = mix(c, sky_light(r) * 0.9 * pane + g.sun_color.rgb * ggx(ndh, 0.08) * 0.02 * ndl * shadow * g.sun_dir.w, gf * glass);
    }
    // 둥근 테두리 빛: 모든 물체 가장자리가 하늘빛으로 은은하게 밝다 (덩어리가 둥글고 또렷해 보인다)
    c += s.albedo * sky_light(n) * pow(1.0 - ndv, 4.0) * STYLIZE * 0.6 * ao;
    // 옷감: 가장자리가 부드럽게 빛난다
    if (i.material > 10.5 && i.material < 12.5) {
        c += s.albedo * sky_light(n) * pow(1.0 - ndv, 3.0) * 0.5;
    }

    // 물: 하늘이 비치고, 햇빛이 반짝인다
    if (i.water > 0.0) {
        // 물의 프레넬: 내려다보면 물빛, 멀리 비스듬히 보면 하늘이 거울처럼
        let fres = 0.02 + 0.98 * pow(1.0 - ndv, 5.0);
        // 비친 하늘은 물빛이 살짝 묻어 조금 짙다 (하늘이 그대로 하얗게 비치면 물이 종이처럼 보인다)
        let tint = select(vec3<f32>(1.0), vec3<f32>(0.78, 0.88, 0.92), shore_of(i.water, i.uv) >= 0.0);
        c = mix(c, sky_light(r) * 1.05 * tint, clamp(fres * 0.8 + 0.04, 0.0, 1.0) * i.water);
        c += g.sun_color.rgb * pow(ndh, 400.0) * 6.0 * shadow * g.sun_dir.w * i.water;
        let shore = shore_of(i.water, i.uv);
        if (shore >= 0.0) {
            let sea = i.uv.y > 6.5;
            let q = i.world.xz;
            let lump = fbm(q * 0.45 + vec2<f32>(t * 0.05, -t * 0.03));
            // 물가에 밀려왔다 빠지는 물거품 (바다는 크게, 호수는 잔잔히 찰랑)
            let swash = select(0.35 + 0.15 * sin(t * 0.9 + q.x * 0.3 + q.y * 0.3),
                               0.9 + 0.7 * sin(t * 0.55 + sin(q.x * 0.04) * 2.0), sea);
            var foam = 1.0 - smoothstep(swash * 0.4, swash + 0.15, shore + (lump - 0.5) * 0.5);
            // 바다: 물가로 밀려오는 파도 마루마다 부서지는 하얀 띠 (가까울수록 진하다)
            if (sea) {
                let crest = fract(shore * 0.42 / 6.2832 + t * 1.25 / 6.2832 + sin(q.x * 0.05) * 0.24 + 0.25);
                let band = smoothstep(0.86, 0.95, crest) * (1.0 - smoothstep(0.95, 1.0, crest));
                foam = max(foam, band * smoothstep(0.35, 0.6, lump) * (1.0 - smoothstep(3.0, 16.0, shore)));
            }
            foam = clamp(foam, 0.0, 1.0) * select(0.6, 0.95, sea);
            let lit = sky_light(vec3<f32>(0.0, 1.0, 0.0)) * 1.1 + g.sun_color.rgb * g.sun_dir.w * 1.6 * mix(0.35, 1.0, shadow);
            c = mix(c, vec3<f32>(0.93, 0.95, 0.96) * lit, foam);
        }
    }

    // 빛나는 물체: 빛과 상관없이 제 색보다 밝게 (후처리에서 빛이 번진다)
    c = mix(c, i.color * (1.7 + 0.9 * ndv), i.glow);

    // 빛나는 것은 구석 그늘을 받지 않게 법선을 비운다
    let gn = select(i.normal, vec3<f32>(0.0), i.glow > 0.5);
    return FOut(vec4<f32>(apply_fog(c, i.world), 1.0),
                vec4<f32>(gn, distance(i.world, g.camera_pos.xyz)));
}

// 외곽선: 앞면을 잘라내고 법선 방향으로 부풀린 메시를 그린다 (inverted hull)
@vertex
fn vs_outline(v0: VIn) -> VOut {
    let v = sculpted(v0, true);
    let model = model_of(v);
    var world = vec4<f32>(sway((model * vec4<f32>(v.pos, 1.0)).xyz, v.pos.y, v.surface.x), 1.0);
    let n = model_normal(model, v.smooth_normal);
    let dist = clamp(distance(world.xyz, g.camera_pos.xyz), 2.0, 60.0);
    // 만화풍 사람은 선이 또렷하게 두 배 굵다 (섬세한 인물은 조금 가늘게)
    // (멀어지면 얇아져 작은 사람이 새까맣게 뭉치지 않는다)
    let width = select(1.0, select(1.5, 0.7, v.surface.z > 0.5) * mix(1.0, 0.55, smoothstep(4.0, 30.0, dist)), v.surface.w > 109.5);
    world = vec4<f32>(world.xyz + n * g.params.y * width * dist, 1.0);
    var o: VOut;
    o.clip = g.view_proj * world;
    o.world = world.xyz;
    o.normal = n;
    o.color = v.color.rgb * v.vcolor;
    o.glow = v.color.a;
    o.water = 0.0;
    o.material = 0.0;
    o.local = v.pos;
    o.local_normal = v.normal;
    o.sway = 0.0;
    o.uv = v.uv;
    return o;
}

@fragment
fn fs_outline(i: VOut) -> FOut {
    // 외곽선 색에 물체 색을 조금 섞어 너무 새까맣지 않게
    // 만화풍: 새까만 선 대신 제 색을 짙고 맑게 가라앉힌 선 (피부는 붉은 갈색, 흰옷은 푸른 회색)
    let base = i.color;
    let peak = max(max(base.r, max(base.g, base.b)), 0.05);
    let hue = base / peak;
    let ink = hue * hue * mix(vec3<f32>(0.13, 0.105, 0.17), vec3<f32>(0.24, 0.12, 0.10), smoothstep(0.1, 0.45, hue.r - hue.b));
    let day = clamp(dot(g.sky_horizon.rgb, vec3<f32>(0.4)) + 0.25, 0.25, 1.0);
    let drawn = ink * min(peak * 1.4 + 0.25, 1.0) + g.outline_color.rgb * 0.15;
    // 어두운 머리카락과 옷에서는 선이 바탕보다 밝아지지 않게 (보랏빛 철사처럼 보인다)
    let c = min(drawn, base * 0.45 + 0.004) * day;
    return FOut(vec4<f32>(apply_fog(c, i.world), 1.0),
                vec4<f32>(normalize(i.normal), distance(i.world, g.camera_pos.xyz)));
}

fn hash3(p: vec3<f32>) -> f32 {
    var q = fract(p * 0.1031);
    q += dot(q, q.zyx + 31.32);
    return fract((q.x + q.y) * q.z);
}

fn noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let e = vec2<f32>(0.0, 1.0);
    let a = mix(mix(hash3(i), hash3(i + e.yxx), u.x), mix(hash3(i + e.xyx), hash3(i + e.yyx), u.x), u.y);
    let b = mix(mix(hash3(i + e.xxy), hash3(i + e.yxy), u.x), mix(hash3(i + e.xyy), hash3(i + e.yyy), u.x), u.y);
    return mix(a, b, u.z);
}

/// 구름의 짙기 (0보다 크면 구름): 큰 덩어리에 몽글몽글한 봉우리를 겹친다
fn cloud_at(q: vec3<f32>, height: f32) -> f32 {
    let mass = noise3(q * 0.9 + vec3<f32>(5.0, 0.0, 9.0));
    var puff = 0.0;
    var amp = 0.5;
    var p = q * 2.0;
    for (var k = 0; k < 4; k++) {
        // 뒤집은 골: 둥근 봉우리가 맞닿은 모양
        let v = 1.0 - abs(noise3(p) * 2.0 - 1.0);
        puff += v * v * amp;
        p = p * 2.07 + vec3<f32>(13.1, 7.7, 3.3);
        amp *= 0.5;
    }
    // 맑은 날: 지평선 가까이에만 모인다. 흐리면 온 하늘을 덮는다
    let need = mix(0.60 + 0.34 * smoothstep(0.08, 0.6, height), 0.32, g.extra.y);
    return mass * 0.66 + puff * 0.42 - need;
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
    var c = mix(g.sky_horizon.rgb, g.sky_top.rgb, 1.0 - pow(1.0 - up, 2.4));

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

    // 뭉게구름: 방향을 3차원 잡음에 넣어 이음매가 없고, 지평선에서는 탑처럼 서고 머리 위는 트인다
    var open = 1.0;
    if (dir.y > 0.0) {
        let q = vec3<f32>(dir.x, dir.y * 1.9, dir.z) * 3.1 + vec3<f32>(t * 0.006, 0.0, t * 0.0025);
        let d0 = cloud_at(q, dir.y);
        let edge = mix(0.045, 0.16, g.extra.y);
        let dens = smoothstep(0.0, edge, d0) * smoothstep(0.0, 0.05, dir.y);
        if (dens > 0.0) {
            // 해 쪽과 위쪽이 비어 있을수록 환하다: 봉우리는 희고 배는 푸른 그늘
            let d1 = cloud_at(q + normalize(l + vec3<f32>(0.0, 0.9, 0.0)) * 0.2, dir.y);
            let bright = smoothstep(-0.10, 0.12, d0 - d1);
            let shade = mix(mix(g.sky_top.rgb, g.sky_horizon.rgb, 0.68), g.sun_color.rgb * 0.8, 0.18 * g.sun_dir.w);
            let sunny = mix(g.sky_horizon.rgb, g.sun_color.rgb, 0.8) * (0.55 + 0.5 * g.sun_dir.w);
            var cloud = mix(shade, sunny, bright * (0.2 + 0.8 * min(g.sun_dir.w * 1.2, 1.0)));
            // 해 가까운 구름 가장자리가 빛난다
            cloud += g.sun_color.rgb * pow(s, 14.0) * (1.0 - smoothstep(0.0, 0.25, d0)) * 0.9 * g.sun_dir.w;
            cloud = mix(cloud, vec3<f32>(dot(cloud, vec3<f32>(0.3333))), g.extra.y * 0.4);
            // 지평선 가까운 구름은 공기에 잠긴다
            cloud = mix(g.sky_horizon.rgb, cloud, smoothstep(0.0, 0.16, dir.y) * 0.75 + 0.25);
            c = mix(c, cloud, dens * 0.96);
            open = 1.0 - dens * 0.85;
        }
        // 높은 새털구름: 옅은 붓 자국
        let hi = dir.xz / (dir.y + 0.25);
        let wisp = fbm_n(vec2<f32>(hi.x * 0.9 + hi.y * 0.5, hi.y * 3.4 - hi.x * 1.2) + t * 0.003, 4);
        c += g.sun_color.rgb * smoothstep(0.52, 0.8, wisp) * (1.0 - dens) * smoothstep(0.12, 0.4, dir.y) * 0.16 * g.sun_dir.w * (1.0 - g.extra.y);
    }

    // 지평선 아래는 땅 쪽 색으로
    c = mix(c, mix(g.sky_horizon.rgb, g.ground_ambient.rgb, 0.5), 1.0 - smoothstep(-0.25, 0.0, dir.y));
    // 하늘의 gbuf: x에 구름 없이 트인 정도 (햇살 줄기가 구름에 가려지게)
    return FOut(vec4<f32>(c, 1.0), vec4<f32>(open, 0.0, 0.0, SKY_DISTANCE));
}
