// 화면 위 2D: 글자(아틀라스에서 알파를 읽음)와 단색 사각형(uv.x < 0)

struct Screen {
    size: vec4<f32>, // xy: 화면 크기(px)
};

@group(0) @binding(0) var<uniform> screen: Screen;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var atlas_sampler: sampler;
@group(0) @binding(3) var map_image: texture_2d<f32>;
@group(0) @binding(4) var map_sampler: sampler;

struct VIn {
    @location(0) pos: vec2<f32>,   // px, 왼쪽 위 원점
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
};

struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

@vertex
fn vs_ui(v: VIn) -> VOut {
    var o: VOut;
    let ndc = vec2<f32>(v.pos.x / screen.size.x * 2.0 - 1.0, 1.0 - v.pos.y / screen.size.y * 2.0);
    o.clip = vec4<f32>(ndc, 0.0, 1.0);
    o.uv = v.uv;
    o.color = v.color;
    return o;
}

@fragment
fn fs_ui(v: VOut) -> @location(0) vec4<f32> {
    // 균일 흐름을 지키기 위해 표본은 항상 읽고, 쓰지 않는 것은 버린다
    let coverage = textureSample(atlas, atlas_sampler, clamp(v.uv, vec2<f32>(0.0), vec2<f32>(1.0))).r;
    let map = textureSample(map_image, map_sampler, v.uv - vec2<f32>(10.0));
    // 화면 한 칸 크기 (가장자리를 부드럽게)
    let px = max(fwidth(v.color.r), 1e-4);
    let spx = max(fwidth(v.uv.x), 1e-4);
    if (v.uv.x >= 5.0) {
        // 지도: 둥근 것은 원 밖을 버린다
        var a = v.color.a;
        if (v.color.b > 0.5) {
            let d = length(v.color.rg);
            a *= 1.0 - smoothstep(1.0 - px * 1.5, 1.0, d);
        }
        return vec4<f32>(map.rgb, a);
    }
    if (v.uv.x < -5.0) {
        let p = vec2<f32>(v.uv.x + 20.0, v.uv.y);
        var inside = 0.0;
        if (p.y > 5.0) {
            // 화살표: 위가 뾰족하고 아래 가운데가 패인 모양
            let q = vec2<f32>(abs(p.x), p.y - 10.0);
            let body = (q.y + 1.0) * 0.62 - q.x;
            let notch = q.x - (q.y - 0.35) * 0.95;
            inside = clamp(min(min(body, notch), 0.9 - q.y) / (spx * 1.5) + 0.5, 0.0, 1.0);
        } else {
            inside = 1.0 - smoothstep(1.0 - spx * 1.5, 1.0, length(p));
        }
        return vec4<f32>(v.color.rgb, v.color.a * inside);
    }
    let a = select(coverage, 1.0, v.uv.x < 0.0);
    return vec4<f32>(v.color.rgb, v.color.a * a);
}
