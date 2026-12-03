// 화면 위 2D: 글자(아틀라스에서 알파를 읽음)와 단색 사각형(uv.x < 0)

struct Screen {
    size: vec4<f32>, // xy: 화면 크기(px)
};

@group(0) @binding(0) var<uniform> screen: Screen;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var atlas_sampler: sampler;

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
    // 균일 흐름을 지키기 위해 표본은 항상 읽고, 단색이면 쓰지 않는다
    let coverage = textureSample(atlas, atlas_sampler, max(v.uv, vec2<f32>(0.0))).r;
    let a = select(coverage, 1.0, v.uv.x < 0.0);
    return vec4<f32>(v.color.rgb, v.color.a * a);
}
