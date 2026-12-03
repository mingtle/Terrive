// 후처리: HDR 장면 → 블룸(밝은 곳이 번지는 빛) → 톤 커브 → 색 보정 → 화면

struct Params {
    bloom: vec4<f32>,   // x: 밝기 문턱, y: 부드러운 무릎, z: 블룸 세기, w: 노출
    grade: vec4<f32>,   // x: 채도, y: 비네트, z: 대비, w: 따뜻함
};

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var<uniform> p: Params;
@group(0) @binding(3) var bloom_tex: texture_2d<f32>;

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

/// 밝은 곳만 부드럽게 눌러 하얗게 날아가지 않게 한다 (어두운 곳·중간은 그대로)
fn shoulder(x: f32) -> f32 {
    let k = 0.8;
    if (x <= k) {
        return x;
    }
    return k + (1.0 - k) * (1.0 - exp(-(x - k) / (1.0 - k)));
}

fn tonemap(c: vec3<f32>) -> vec3<f32> {
    // 휘도로 누르고 색 비율은 살린다 (밝은 색이 회색으로 바래지 않게), 채널별 상한도 함께
    let l = max(dot(c, vec3<f32>(0.2126, 0.7152, 0.0722)), 1e-5);
    let by_lum = c * (shoulder(l) / l);
    let by_channel = vec3<f32>(shoulder(c.r), shoulder(c.g), shoulder(c.b));
    return min(mix(by_channel, by_lum, 0.6), vec3<f32>(1.0));
}

// 작은 무늬 노이즈: 색 띠(밴딩)를 없앤다
fn dither(uv: vec2<f32>) -> f32 {
    return fract(sin(dot(uv * vec2<f32>(textureDimensions(src)), vec2<f32>(12.9898, 78.233))) * 43758.547) - 0.5;
}

@fragment
fn fs_final(i: VOut) -> @location(0) vec4<f32> {
    var c = textureSampleLevel(src, samp, i.uv, 0.0).rgb;
    c += textureSampleLevel(bloom_tex, samp, i.uv, 0.0).rgb * p.bloom.z;
    c *= p.bloom.w;
    c = tonemap(c);

    // 대비: 중간 회색을 기준으로 살짝
    c = clamp((c - 0.5) * p.grade.z + 0.5, vec3<f32>(0.0), vec3<f32>(1.0));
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
