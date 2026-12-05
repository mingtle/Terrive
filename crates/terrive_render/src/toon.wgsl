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
    return mix(c, mix(haze, blue, far * (1.0 - toward)), clamp(f, 0.0, 1.0));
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

fn place(v: VIn) -> vec3<f32> {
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
    var sum = 0.0;
    // 움직이는 것: 텍셀이 두 배 크므로 같은 넓이를 네 번 (하드웨어가 2x2씩 섞는다)
    let mt = texel * 2.0;
    for (var x = -1; x <= 1; x++) {
        for (var y = -1; y <= 1; y++) {
            let o = vec2<f32>(f32(x), f32(y));
            sum += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + o * texel * 1.25, ndc.z);
        }
    }
    var moving = 0.0;
    for (var k = 0; k < 4; k++) {
        let o = vec2<f32>(f32(k & 1) - 0.5, f32(k >> 1) - 0.5);
        moving += textureSampleCompareLevel(shadow_moving, shadow_sampler, uv + o * mt * 1.25, ndc.z);
    }
    // 두 그림자 중 더 어두운 쪽
    sum = min(sum, moving / 4.0 * 9.0);
    // 그림자 지도 밖은 그림자 없음 (가장자리로 갈수록 옅게)
    let edge = max(abs(ndc.x), abs(ndc.y));
    let inside = 1.0 - smoothstep(0.85, 1.0, edge);
    let out_of_range = select(0.0, 1.0, ndc.z > 1.0 || ndc.z < 0.0);
    return mix(1.0, sum / 9.0, inside * (1.0 - out_of_range));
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
fn vs_main(v: VIn) -> VOut {
    let model = model_of(v);
    var world = place(v);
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

fn surface_of(i: VOut, n0: vec3<f32>, gr: Grad) -> Surf {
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

/// 애니메이션 작화 같은 명암: 빛과 그늘이 딱 끊기는 두 단(가장 밝은 곳은 세 번째 단),
/// 그늘은 푸른 보랏빛(피부는 붉은 기), 머리카락에는 천사 고리 같은 띠 윤기, 실루엣 가장자리에 얇은 빛.
/// 그림자 지도도 같은 경계로 끊어 배경의 실사 빛과 한 화면에 어울리게 한다.
fn toon_shade(i: VOut, n: vec3<f32>, l: vec3<f32>, view: vec3<f32>, kind: i32) -> vec3<f32> {
    let base = i.color;
    let sun = g.sun_color.rgb * g.sun_dir.w;
    let amb = sky_light(vec3<f32>(0.0, 1.0, 0.0));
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
    let lit = smoothstep(edge, edge + soft, ndl) * smoothstep(0.4, 0.6, vis_k);
    let shade_tint = select(vec3<f32>(0.66, 0.67, 0.8), vec3<f32>(1.0, 0.84, 0.8), kind == TOON_SKIN);
    // 하늘빛은 밝기 위주로 받는다 (푸른 하늘 아래 그늘이 차갑게 질리지 않게)
    let amb_soft = mix(vec3<f32>(dot(amb, vec3<f32>(0.2126, 0.7152, 0.0722))), amb, 0.35);
    let light_c = base * (sun * 2.1 + amb_soft * 0.45);
    // 피부 그늘은 밝고 따뜻하게 (잿빛으로 가라앉으면 창백하고 무섭게 보인다)
    let shadow_c = base * shade_tint * (amb_soft * 1.05 + sun * select(0.45, 0.9, kind == TOON_SKIN));
    var c = mix(shadow_c, light_c, lit);
    // 세 번째 단: 빛을 정면으로 받는 곳
    c += base * sun * 0.25 * smoothstep(0.82, 0.86, ndl) * lit;
    if (kind == TOON_HAIR) {
        // 천사 고리: 결과 수직인 띠를 딱 끊어 그린다
        let tdir = normalize(cross(n, vec3<f32>(0.0, 1.0, 0.0)) + vec3<f32>(0.0, 0.001, 0.0));
        let along = cross(n, tdir);
        let th = dot(along, normalize(l + view));
        let band = smoothstep(0.972, 0.98, sqrt(max(1.0 - th * th, 0.0)));
        // 머리색이 밝아진 고리 (하얀 띠면 은발처럼 보인다)
        c += mix(base, vec3<f32>(1.0), 0.22) * band * (0.2 + 0.8 * lit) * (sun * 0.55 + amb * 0.2);
    }
    // 림 라이트: 실루엣 가장자리 (해 쪽은 더 밝게)
    let rim = smoothstep(0.66, 0.7, 1.0 - max(dot(n, view), 0.0));
    let rim_side = 0.35 + 0.65 * max(dot(n, l), 0.0);
    // 머리카락은 머리색으로 옅게 (하얗게 빛나면 끝이 주름 장식처럼 보인다)
    let rim_tint = select(vec3<f32>(1.0), mix(base, vec3<f32>(1.0), 0.15), kind == TOON_HAIR);
    let rim_k = select(select(0.45, 0.25, kind == TOON_SKIN), 0.18, kind == TOON_HAIR);
    c += (sun * 0.8 + amb * 0.35) * rim_tint * rim * rim_side * rim_k;
    return c;
}

// ---------------------------------------------------------------- 빛 (PBR)

/// 실사 질감 위에 얹는 그림 같은 화풍의 세기 (0 사실적 ~ 1 그림 같은)
const STYLIZE: f32 = 0.7;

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
    if (mid >= TOON_SKIN && mid <= TOON_CLOTH) {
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
    if (n.y > 0.8 && i.world.y < 0.3 && i.water <= 0.0 && g.quality.x > 0.5) {
        let big = fbm_n(i.world.xz * 0.035, 3) / 0.875 * 0.97;
        s.albedo *= 0.82 + big * 0.36;
        s.albedo = mix(s.albedo, s.albedo * vec3<f32>(1.1, 1.04, 0.78), smoothstep(0.55, 0.75, big) * 0.45);
    }
    let blades = i.material > BLADES - 0.5 && i.material < BLADES + 0.5;
    let facade = i.material > 103.5 && i.material < 104.5;
    let skin = mid == 100;
    let metal = mid == 105;
    // 빌딩 유리창: 벽면에 층·칸 격자. glass: 유리인 정도, lit: 밤에 켜진 창
    var glass = 0.0;
    var lit = 0.0;
    var room = vec3<f32>(0.0);
    if (facade && abs(n.y) < 0.5) {
        let tw = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), n));
        // 1층은 넓은 상점 유리, 위층은 사무실 창 (칸 3m x 층 3.6m)
        let shop = i.world.y < 3.6;
        let cw = select(3.0, 6.0, shop);
        let u = dot(i.world, tw) / cw;
        let v = i.world.y / 3.6;
        let cu = fract(u);
        let cv = fract(v);
        // 창틀은 화면에서 너무 가늘어지지 않게 멀리서 흐리게
        let aa = clamp(length(gr.wx) * 0.6, 0.002, 0.08);
        let u0 = select(0.08, 0.04, shop);
        let v0 = select(0.22, 0.03, shop);
        let v1 = select(0.94, 0.82, shop);
        let wu = smoothstep(u0 - aa, u0 + aa, cu) * (1.0 - smoothstep(1.0 - u0 - aa, 1.0 - u0 + aa, cu));
        let wv = smoothstep(v0 - aa, v0 + aa, cv) * (1.0 - smoothstep(v1 - aa, v1 + aa, cv));
        glass = wu * wv * step(0.1, i.world.y);
        let cell = vec2<f32>(floor(u), floor(v));
        let h = hash2(cell + floor(i.world.xz * 0.02) * 7.0);
        lit = glass * select(step(h, 0.45), 1.0, shop);
        // 벽: 콘크리트 결 (창틀·벽 색은 게임이)
        let wuv = vec2<f32>(dot(i.world, tw), i.world.y) / 2.6;
        let wt = tex_at(wuv, vec2<f32>(dot(gr.wx, tw), gr.wx.y) / 2.6, vec2<f32>(dot(gr.wy, tw), gr.wy.y) / 2.6, 10);
        s.albedo *= mix(wt.albedo * 1.15, vec3<f32>(1.0), glass);
        s.n = normalize(mix(to_world(wt.tn, n, tw), n, glass));
        // 창틀 안쪽 모서리 그늘 (유리가 벽보다 안으로 들어가 있다)
        let edge = min(min(cu - u0, 1.0 - u0 - cu), min(cv - v0, v1 - cv));
        s.ao *= mix(1.0, mix(0.55, 1.0, smoothstep(0.0, 0.05, edge)), glass);
        // 유리 너머 방 (인테리어 매핑): 시선을 방 상자(폭 cw, 높이 3.6, 깊이 5m) 안으로 쏘아 벽·바닥·천장을 찾는다
        let into = -normalize(g.camera_pos.xyz - i.world);
        let r = vec3<f32>(dot(into, tw), into.y, max(dot(into, -n), 0.05));
        let p0 = vec3<f32>(cu * cw, cv * 3.6, 0.0);
        let room_size = vec3<f32>(cw, 3.6, 5.0);
        let tx = select(-p0.x / min(r.x, -1e-4), (room_size.x - p0.x) / max(r.x, 1e-4), r.x > 0.0);
        let ty = select(-p0.y / min(r.y, -1e-4), (room_size.y - p0.y) / max(r.y, 1e-4), r.y > 0.0);
        let tz = room_size.z / r.z;
        let t_hit = min(tx, min(ty, tz));
        let hit = p0 + r * t_hit;
        let tone = 0.75 + 0.5 * hash2(cell * 3.3 + 1.7);
        var wall_c = vec3<f32>(0.78, 0.76, 0.72) * tone;
        if (t_hit == ty) {
            // 천장은 밝고 (형광등 줄), 바닥은 어둡다
            wall_c = select(vec3<f32>(0.32, 0.29, 0.26) * tone, vec3<f32>(0.92, 0.92, 0.9), r.y > 0.0);
            if (r.y > 0.0) {
                wall_c += vec3<f32>(0.6) * step(0.8, fract(hit.z * 0.6));
            }
        } else if (t_hit == tz) {
            // 안쪽 벽: 칸막이·책장 같은 가로 띠
            wall_c = vec3<f32>(0.66, 0.64, 0.6) * tone;
            wall_c *= 0.75 + 0.25 * step(0.4, fract(hit.y * 0.9 + hash2(cell) * 3.0));
        }
        // 깊을수록 바깥빛이 덜 닿는다
        let reach = mix(1.0, 0.35, clamp(hit.z / room_size.z, 0.0, 1.0));
        // 방 안은 창으로 든 하늘빛이 흰 벽에 퍼져 거의 무채색
        let sky_in = sky_light(n);
        let day_in = mix(vec3<f32>(dot(sky_in, vec3<f32>(0.3, 0.55, 0.15))), sky_in, 0.2) * 0.3 * reach;
        // 밤: 하늘이 어두운 정도 (달빛도 sun_dir.w로 오므로 하늘 밝기로 본다)
        let night = 1.0 - smoothstep(0.06, 0.2, dot(g.sky_top.rgb, vec3<f32>(0.3333)));
        let lamp = vec3<f32>(1.0, 0.82, 0.58) * lit * night * select(0.5, 0.9, shop) * (0.6 + 0.4 * reach);
        // 블라인드: 창마다 내려온 높이가 다르다 (상점은 없음)
        let blind_y = select(1.0 - hash2(cell + 9.0) * 0.45, 1.0, shop);
        let blind = step(blind_y, (cv - v0) / (v1 - v0));
        room = mix(wall_c * (day_in + lamp), vec3<f32>(0.75, 0.74, 0.7) * (day_in * 0.9 + lamp * 0.7), blind);
        s.albedo = mix(s.albedo, vec3<f32>(0.0), glass);
        s.rough = mix(s.rough, 0.04, glass);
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
        s.albedo *= mix(0.32, 1.0, up);
        s.albedo = mix(s.albedo, s.albedo * vec3<f32>(1.25, 1.2, 0.8), smoothstep(0.25, 0.5, i.local.y));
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
    let shadow = mix(1.0, sun_visibility(i.world, i.normal), g.params.w);
    let sun = g.sun_color.rgb * g.sun_dir.w * 2.6;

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
    let ambient = sky_light(n) * 1.15;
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
        let pane = 0.75 + 0.4 * hash2(floor(i.world.xz * 0.33) + floor(i.world.y / 3.6) * 5.1);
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
fn vs_outline(v: VIn) -> VOut {
    let model = model_of(v);
    var world = vec4<f32>(sway((model * vec4<f32>(v.pos, 1.0)).xyz, v.pos.y, v.surface.x), 1.0);
    let n = model_normal(model, v.smooth_normal);
    let dist = clamp(distance(world.xyz, g.camera_pos.xyz), 2.0, 60.0);
    // 만화풍 사람은 선이 또렷하게 두 배 굵다 (섬세한 인물은 조금 가늘게)
    let width = select(1.0, select(2.2, 1.1, v.surface.z > 0.5), v.surface.w > 109.5);
    world = vec4<f32>(world.xyz + n * g.params.y * width * dist, 1.0);
    var o: VOut;
    o.clip = g.view_proj * world;
    o.world = world.xyz;
    o.normal = n;
    o.color = v.color.rgb;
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
