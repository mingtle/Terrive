// Terrive 툰 셰이더: 셀 셰이딩 + 림 라이트 + 반구 환경광 + 거리 안개 + 외곽선 + 하늘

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
};

struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    /// 스스로 빛나는 정도
    @location(3) glow: f32,
};

fn apply_fog(c: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    let d = distance(world, g.camera_pos.xyz) * g.params.x;
    let f = 1.0 - exp(-d * d);
    return mix(c, g.sky_horizon.rgb, clamp(f, 0.0, 1.0));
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
                shadow_map, shadow_sampler, uv + vec2<f32>(f32(x), f32(y)) * texel, ndc.z);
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
    let model = mat4x4<f32>(v.m0, v.m1, v.m2, v.m3);
    return g.light_view_proj * model * vec4<f32>(v.pos, 1.0);
}

@vertex
fn vs_main(v: VIn) -> VOut {
    let model = mat4x4<f32>(v.m0, v.m1, v.m2, v.m3);
    let world = model * vec4<f32>(v.pos, 1.0);
    var o: VOut;
    o.clip = g.view_proj * world;
    o.world = world.xyz;
    o.normal = normalize((model * vec4<f32>(v.normal, 0.0)).xyz);
    o.color = v.color.rgb;
    o.glow = v.color.a;
    return o;
}

@fragment
fn fs_main(i: VOut) -> @location(0) vec4<f32> {
    let n = normalize(i.normal);
    let l = normalize(g.sun_dir.xyz);

    // 셀 셰이딩: 밝은 면/그림자 면 두 단계, 경계만 살짝 부드럽게
    let ndl = dot(n, l);
    let shade = mix(1.0, sun_visibility(i.world, n), g.params.w);
    let lit = smoothstep(0.0, 0.06, ndl) * g.sun_dir.w * shade;
    var light = mix(g.shadow_color.rgb, g.sun_color.rgb, lit);

    // 반구 환경광: 위쪽 면은 하늘색, 아래쪽 면은 땅색을 받는다
    let hemi = mix(g.ground_ambient.rgb, g.sky_top.rgb, n.y * 0.5 + 0.5);
    light += hemi * 0.35;

    var c = i.color * light;

    // 림 라이트: 가장자리를 밝게 띄워 캐릭터가 배경에서 도드라지게
    let view = normalize(g.camera_pos.xyz - i.world);
    let rim = 1.0 - max(dot(n, view), 0.0);
    c += smoothstep(0.62, 0.78, rim) * 0.22 * g.sun_color.rgb * max(lit, 0.35);
    // 빛나는 물체: 빛과 상관없이 제 색 (가운데가 더 밝게)
    c = mix(c, i.color * (1.0 + 0.25 * (1.0 - rim)), i.glow);

    return vec4<f32>(apply_fog(c, i.world), 1.0);
}

// 외곽선: 앞면을 잘라내고 법선 방향으로 부풀린 메시를 그린다 (inverted hull)
@vertex
fn vs_outline(v: VIn) -> VOut {
    let model = mat4x4<f32>(v.m0, v.m1, v.m2, v.m3);
    var world = model * vec4<f32>(v.pos, 1.0);
    let n = normalize((model * vec4<f32>(v.smooth_normal, 0.0)).xyz);
    let dist = clamp(distance(world.xyz, g.camera_pos.xyz), 2.0, 60.0);
    world = vec4<f32>(world.xyz + n * g.params.y * dist, 1.0);
    var o: VOut;
    o.clip = g.view_proj * world;
    o.world = world.xyz;
    o.normal = n;
    o.color = v.color.rgb;
    o.glow = v.color.a;
    return o;
}

@fragment
fn fs_outline(i: VOut) -> @location(0) vec4<f32> {
    // 외곽선 색에 물체 색을 조금 섞어 너무 새까맣지 않게
    let c = mix(g.outline_color.rgb, i.color * 0.25, 0.35);
    return vec4<f32>(apply_fog(c, i.world), 1.0);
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
fn fs_sky(i: SkyOut) -> @location(0) vec4<f32> {
    let p = g.inv_view_proj * vec4<f32>(i.ndc, 1.0, 1.0);
    let dir = normalize(p.xyz / p.w - g.camera_pos.xyz);

    let up = clamp(dir.y, 0.0, 1.0);
    var c = mix(g.sky_horizon.rgb, g.sky_top.rgb, pow(up, 0.55));
    // 지평선 아래는 땅 쪽 색으로
    c = mix(c, mix(g.sky_horizon.rgb, g.ground_ambient.rgb, 0.5), 1.0 - smoothstep(-0.25, 0.0, dir.y));

    // 해(또는 달) 원반과 주변 빛번짐
    let l = normalize(g.sun_dir.xyz);
    let s = max(dot(dir, l), 0.0);
    c += g.sun_color.rgb * pow(s, 48.0) * 0.35 * g.sun_dir.w;
    c = mix(c, g.sun_color.rgb * 1.4, smoothstep(0.9975, 0.9985, s) * g.params.z);
    return vec4<f32>(c, 1.0);
}
