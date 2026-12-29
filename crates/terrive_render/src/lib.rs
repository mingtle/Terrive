//! 렌더링. wgpu는 이 크레이트 밖으로 노출하지 않는다.
//! 창 쪽은 표준 인터페이스(raw-window-handle)만 요구하므로 특정 창 라이브러리에 묶이지 않는다.

mod batch;
mod gpu_timer;
mod icons;
mod material;
mod mesh;
pub mod model;
pub mod png;

/// 글을 화면에 그렸을 때의 (폭, 높이) px (글꼴을 정한 뒤부터 잰다)
pub fn text_size(text: &str, size: f32, max_width: Option<f32>) -> Option<(f32, f32)> {
    text::measure(text, size, max_width)
}
mod post;
mod text;

use std::error::Error;

use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use terrive_math::{Mat4, Vec3};
use wgpu::util::DeviceExt;

pub use icons::Icon;
pub use material::{BLADE_DISTANCE, Material, MaterialImages};
pub use mesh::{MeshData, SkinWeights};
pub use model::{ModelPart, load_glb, load_glb_markers};
pub use post::PostSettings;

pub type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// 화질 설정 (게임 중에 바꿀 수 있다. MSAA만 다시 켤 때 적용: `prefer_msaa`)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quality {
    /// 3D를 그리는 해상도 비율 (0.5~1). 글자·UI는 늘 화면 해상도로 그린다
    pub render_scale: f32,
    /// 해 그림자
    pub shadows: bool,
    /// 그림자 가장자리를 곱게 (표본을 더 읽는다)
    pub soft_shadows: bool,
    /// 땅의 입체 무늬(시차 매핑)·큰 얼룩, 먼 나무를 늦게 단순화하기 (끄면 가볍다)
    pub detail: bool,
    /// 풀잎이 보이는 거리 배율 (0.4~1)
    pub grass: f32,
    /// 먼 것을 단순하게 바꾸는 거리의 배율 (0.5~1.5)
    pub view: f32,
    pub bloom: bool,
    /// 구석 그늘 (SSAO)
    pub corners: bool,
    /// 햇살 줄기
    pub rays: bool,
    /// 먼 곳 흐리기
    pub far_blur: bool,
    /// 화면 밝기 (1 = 그대로)
    pub brightness: f32,
    /// 윤곽 세우기 (0~1)
    pub sharpness: f32,
}

impl Default for Quality {
    fn default() -> Self {
        Self {
            render_scale: 1.0,
            shadows: true,
            soft_shadows: true,
            detail: true,
            grass: 1.0,
            view: 1.0,
            bloom: true,
            corners: true,
            rays: true,
            far_blur: true,
            brightness: 1.0,
            sharpness: 0.0,
        }
    }
}

static MSAA_WANT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(4);

/// 렌더러를 만들기 전에 부른다: 계단 현상 줄이기(MSAA) 표본 수 1·2·4 (TERRIVE_MSAA가 있으면 그것)
pub fn prefer_msaa(samples: u32) {
    MSAA_WANT.store(samples.clamp(1, 4), std::sync::atomic::Ordering::Relaxed);
}

/// 선형(linear) RGB. 화면에 낼 때 sRGB로 자동 변환된다.
pub type Rgb = [f32; 3];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeshId(usize);

#[derive(Debug, Clone, Copy)]
pub struct Draw {
    pub mesh: MeshId,
    pub transform: Mat4,
    pub color: Rgb,
    pub outline: bool,
    /// 스스로 빛나는 정도 (0 보통 그림자 셰이딩 ~ 1 빛과 상관없이 제 색). 등불 같은 것에 쓴다.
    pub glow: f32,
    pub surface: Surface,
    /// 사진 같은 재질 (텍스처). 색이 텍스처에 곱해진다.
    pub material: Material,
    /// 뼈를 따르는 메시 (캐릭터): 정점마다 뼈 4개까지의 변환을 무게로 섞는다 (GPU 스키닝).
    /// 없으면 transform만 쓴다.
    pub skin: Option<Skin>,
}

/// 스키닝으로 그리기: 정점 = Σ 무게 × 팔레트[palette + 뼈 번호] × pre × 위치.
/// transform은 화면 밖 고르기에만 쓴다 (주로 따르는 뼈의 변환).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Skin {
    /// 이 캐릭터 뼈 변환들이 `DrawList::bones`에서 시작하는 자리
    pub palette: u32,
    /// 뼈 변환 전에 모델 좌표에서 먼저 거는 변환 (눈 깜빡임처럼 부위만 움직이는 것)
    pub pre: Mat4,
    /// 두 번째 색: 옷 무늬 색, 머리 끝 물들임 색 (빨강이 음수면 없음)
    pub accent: Rgb,
}

/// Skin::accent가 없음
pub const NO_ACCENT: Rgb = [-1.0, 0.0, 0.0];

/// 한 프레임에 그릴 것들과 캐릭터 뼈 변환(팔레트). `Vec<Draw>`처럼 쓸 수 있다.
#[derive(Debug, Clone, Default)]
pub struct DrawList {
    pub draws: Vec<Draw>,
    pub bones: Vec<Mat4>,
}

impl DrawList {
    pub fn clear(&mut self) {
        self.draws.clear();
        self.bones.clear();
    }

    /// 뼈 변환들을 올리고 그 시작 자리를 돌려준다 (Skin::palette에 쓴다)
    pub fn add_palette(&mut self, bones: &[Mat4]) -> u32 {
        let at = self.bones.len() as u32;
        self.bones.extend_from_slice(bones);
        at
    }
}

impl std::ops::Deref for DrawList {
    type Target = Vec<Draw>;
    fn deref(&self) -> &Vec<Draw> {
        &self.draws
    }
}

impl std::ops::DerefMut for DrawList {
    fn deref_mut(&mut self) -> &mut Vec<Draw> {
        &mut self.draws
    }
}

/// 표면의 움직임과 질감
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Surface {
    #[default]
    Solid,
    /// 나뭇잎·풀: 바람에 흔들린다 (메시 위쪽일수록 많이)
    Foliage,
    /// 천(차양 등): 바람에 조금 펄럭인다
    Cloth,
    /// 물: 잔물결과 반짝임
    Water,
    /// 섬세한 만화풍 인물: 외곽선을 가늘게
    Fine,
}

impl Surface {
    /// 셰이더에 넘기는 값: (흔들림 세기, 물, 가는 외곽선)
    fn params(self) -> [f32; 3] {
        match self {
            Surface::Solid => [0.0, 0.0, 0.0],
            Surface::Foliage => [1.0, 0.0, 0.0],
            Surface::Cloth => [0.35, 0.0, 0.0],
            Surface::Water => [0.0, 1.0, 0.0],
            Surface::Fine => [0.0, 0.0, 1.0],
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Camera {
    pub position: Vec3,
    pub target: Vec3,
    /// 세로 시야각 (라디안)
    pub fov_y: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct Lighting {
    /// 빛이 오는 방향 (물체에서 해 쪽)
    pub sun_dir: Vec3,
    pub sun_intensity: f32,
    pub sun_color: Rgb,
    pub shadow_color: Rgb,
    pub sky_top: Rgb,
    pub sky_horizon: Rgb,
    pub ground_ambient: Rgb,
    pub fog_density: f32,
    pub outline_color: Rgb,
    pub show_sun_disc: bool,
    /// 외곽선을 그릴지 (사실적인 그림에서는 끈다)
    pub outlines: bool,
    /// 해(달)가 드리우는 그림자 진하기 (0 없음 ~ 1)
    pub shadow_strength: f32,
    /// 하늘의 구름 양 (0 맑음 ~ 1 흐림)
    pub cloud_cover: f32,
    /// 바람 세기 (0 고요 ~ 1 강풍)
    pub wind: f32,
    pub post: PostSettings,
}

pub struct Scene<'a> {
    pub camera: Camera,
    /// 흐르는 시간 (초). 구름, 바람, 물결에 쓴다.
    pub time: f32,
    pub lighting: Lighting,
    pub draws: &'a [Draw],
    /// 캐릭터 뼈 변환 (Draw::skin의 팔레트가 가리키는 곳)
    pub bones: &'a [Mat4],
    /// 3D 위에 겹쳐 그리는 2D (글자, 사각형)
    pub overlay: &'a Overlay,
}

/// RGBA (선형, 0~1)
pub type Rgba = [f32; 4];

/// 화면 위에 그리는 것들. 좌표는 화면 왼쪽 위가 (0, 0)인 픽셀.
#[derive(Debug, Clone, Default)]
pub struct Overlay {
    pub panels: Vec<Panel>,
    pub texts: Vec<Text>,
    /// 지도 그림 (`Renderer::set_map_image`로 올린 그림). 판 다음, 표시 앞에 그린다.
    pub maps: Vec<MapView>,
    /// 점·화살표 표시 (지도 위)
    pub shapes: Vec<Shape>,
    /// 그림표 (표시 다음, 글자 앞에 그린다)
    pub icons: Vec<IconMark>,
    /// 이 위에 차례로 겹쳐 그리는 층 (겹친 창: 뒤 창의 글자가 앞 창 위로 비치지 않게).
    /// 층 안의 층은 그리지 않는다
    pub layers: Vec<Overlay>,
}

impl Overlay {
    pub fn clear(&mut self) {
        self.panels.clear();
        self.texts.clear();
        self.maps.clear();
        self.shapes.clear();
        self.icons.clear();
        self.layers.clear();
    }

    /// 지금까지 그린 것 위에 새 층을 연다 (그 위에 그릴 것을 담는다)
    pub fn layer(&mut self) -> &mut Overlay {
        self.layers.push(Overlay::default());
        self.layers.last_mut().expect("방금 연 층")
    }

    /// 그림표 하나 (가운데 x, y, 크기 px)
    pub fn icon(&mut self, icon: Icon, x: f32, y: f32, size: f32, color: Rgba) -> &mut IconMark {
        self.icons.push(IconMark {
            icon,
            x,
            y,
            size,
            color,
            outline: None,
        });
        self.icons.last_mut().expect("방금 넣은 그림표")
    }
}

/// 화면에 놓은 그림표
#[derive(Debug, Clone, Copy)]
pub struct IconMark {
    pub icon: Icon,
    /// 가운데 (px)
    pub x: f32,
    pub y: f32,
    /// 한 변 (px)
    pub size: f32,
    pub color: Rgba,
    /// 테두리 (색, 두께 px)
    pub outline: Option<(Rgba, f32)>,
}

/// 지도 그림의 한 변 (px). 월드 ±`MAP_HALF_METERS`를 덮는다.
pub const MAP_SIZE: u32 = 1024;

/// 화면에 지도 보이기
#[derive(Debug, Clone, Copy)]
pub struct MapView {
    /// 화면 가운데 (px)
    pub x: f32,
    pub y: f32,
    /// 둥글면 반지름, 네모면 반 너비·반 높이 (px)
    pub half_w: f32,
    pub half_h: f32,
    pub round: bool,
    /// 가운데에 보일 월드 위치 (x, z)
    pub world: (f32, f32),
    /// 화면 1px에 해당하는 미터
    pub meters_per_px: f32,
    /// 화면 위쪽이 가리킬 방향 (월드 yaw, 0이면 북쪽(-z)이 위)
    pub yaw: f32,
    /// 지도 그림이 덮는 월드 반 너비 (m)
    pub map_half: f32,
    pub alpha: f32,
}

impl MapView {
    /// 월드 위치 → 화면 위치 (px)
    pub fn to_screen(&self, x: f32, z: f32) -> (f32, f32) {
        let (dx, dz) = (x - self.world.0, z - self.world.1);
        let (s, c) = self.yaw.sin_cos();
        // 월드 → 화면: yaw만큼 되돌린다
        let sx = dx * c - dz * s;
        let sy = dx * s + dz * c;
        (
            self.x + sx / self.meters_per_px,
            self.y + sy / self.meters_per_px,
        )
    }

    /// 화면 점이 지도 안에 있는지 (가장자리에서 `margin` px 안쪽)
    pub fn contains(&self, px: f32, py: f32, margin: f32) -> bool {
        let (dx, dy) = (px - self.x, py - self.y);
        if self.round {
            (dx * dx + dy * dy).sqrt() <= self.half_w - margin
        } else {
            dx.abs() <= self.half_w - margin && dy.abs() <= self.half_h - margin
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ShapeKind {
    Dot,
    /// 끝이 뾰족한 화살표 (`direction` 쪽을 가리킨다)
    Arrow,
    /// 마름모 (장식). `direction`으로 돌린다
    Diamond,
    /// 고리: 두께는 반지름에 대한 비율
    Ring(f32),
}

/// 지도 표시
#[derive(Debug, Clone, Copy)]
pub struct Shape {
    pub kind: ShapeKind,
    pub x: f32,
    pub y: f32,
    /// 반지름 (px)
    pub size: f32,
    /// 화면에서 가리키는 방향 (단위 벡터, 화면 y는 아래가 +)
    pub direction: (f32, f32),
    pub color: Rgba,
}

/// 단색 사각형 (모서리를 둥글게, 아래에 그늘을 깔 수 있다)
#[derive(Debug, Clone, Copy, Default)]
pub struct Panel {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub color: Rgba,
    /// 모서리 반지름 (px)
    pub radius: f32,
    /// 아래로 번지는 그늘 진하기 (0 없음)
    pub shadow: f32,
    /// 테두리 (색, 두께 px)
    pub border: Option<(Rgba, f32)>,
    /// 가로로 옅어지기: 왼쪽 끝, 가운데, 오른쪽 끝의 진하기 (없으면 고르게)
    pub fade: Option<[f32; 3]>,
}

impl Panel {
    /// 가로로 옅어지기 (왼쪽, 가운데, 오른쪽 진하기)
    pub fn fade(mut self, left: f32, middle: f32, right: f32) -> Self {
        self.fade = Some([left, middle, right]);
        self
    }

    pub fn new(x: f32, y: f32, width: f32, height: f32, color: Rgba) -> Self {
        Self {
            x,
            y,
            width,
            height,
            color,
            ..Default::default()
        }
    }

    pub fn round(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    pub fn shadow(mut self, strength: f32) -> Self {
        self.shadow = strength;
        self
    }

    pub fn border(mut self, color: Rgba, width: f32) -> Self {
        self.border = Some((color, width));
        self
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Anchor {
    /// 화면의 한 점 (px)
    Screen { x: f32, y: f32 },
    /// 3D 위치를 화면에 투영한 점에서 위로 `lift` px
    World { position: Vec3, lift: f32 },
    /// 3D 면 위에 쓴 글자 (간판): 글 상자 가운데가 `center`, 글자 가로 `right`, 위 `up` (단위 벡터),
    /// 글자 크기 1em이 `em` 미터. 면 뒤에서 보면 그리지 않는다.
    Plane {
        center: Vec3,
        right: Vec3,
        up: Vec3,
        em: f32,
    },
}

#[derive(Debug, Clone)]
pub struct Text {
    pub text: String,
    pub anchor: Anchor,
    /// 글자 크기 (px)
    pub size: f32,
    pub color: Rgba,
    /// 글자 테두리 색 (밝은 배경에서도 잘 보이게)
    pub outline: Option<Rgba>,
    /// 글 상자 배경 (말풍선 등)
    pub background: Option<Rgba>,
    /// 글 상자에서 기준점이 놓이는 비율: (0,0) 왼쪽 위, (0.5,1) 아래 가운데
    pub pivot: (f32, f32),
    /// 이 폭(px)을 넘으면 줄을 바꾼다
    pub max_width: Option<f32>,
    /// 아래로 살짝 번진 그늘 (테두리보다 부드럽다)
    pub shadow: Option<Rgba>,
}

impl Text {
    pub fn new(text: impl Into<String>, anchor: Anchor, size: f32, color: Rgba) -> Self {
        Self {
            text: text.into(),
            anchor,
            size,
            color,
            outline: None,
            background: None,
            pivot: (0.0, 0.0),
            max_width: None,
            shadow: None,
        }
    }
}

const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const GLOBALS_FLOATS: usize = 16 * 3 + 4 * 11;
/// 해 그림자 지도 한 변 (텍셀)
const SHADOW_SIZE: u32 = 4096;
/// 움직이는 것만 그리는 그림자 지도 한 변 (같은 넓이를 덮는다)
const SHADOW_DYNAMIC_SIZE: u32 = 2048;
const INSTANCE_FLOATS: usize = 16 + 4 + 4 + 4;
const OUTLINE_WIDTH: f32 = 0.0022;
const NEAR: f32 = 0.1;
const FAR: f32 = 2600.0;

const MESH_ATTRS: [wgpu::VertexAttribute; 7] = wgpu::vertex_attr_array![
    0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 9 => Float32x3, 10 => Float32x2,
    11 => Float32x4, 13 => Float32x4
];
const INSTANCE_ATTRS: [wgpu::VertexAttribute; 7] = wgpu::vertex_attr_array![
    3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4,
    12 => Float32x4
];
/// 뼈 변환 버퍼의 처음 크기 (행렬 수)
const BONE_START: usize = 256;

struct GpuMesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
}

/// 그린 결과가 나가는 곳: 창, 또는 메모리 속 그림(스크린샷용)
enum Output {
    Window {
        surface: wgpu::Surface<'static>,
        config: wgpu::SurfaceConfiguration,
    },
    Image {
        texture: wgpu::Texture,
    },
}

/// 화면 밖에서 그려 읽어 온 그림. 한 픽셀에 RGBA 4바이트(sRGB), 위쪽 줄부터.
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Image {
    pub fn save_png(&self, path: &std::path::Path) -> std::io::Result<()> {
        png::save_rgba(path, self.width, self.height, &self.rgba)
    }
}

const IMAGE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

pub struct Renderer {
    output: Output,
    device: wgpu::Device,
    queue: wgpu::Queue,
    width: u32,
    height: u32,
    sample_count: u32,
    depth_view: wgpu::TextureView,
    post: post::Post,
    globals: wgpu::Buffer,
    globals_bind: wgpu::BindGroup,
    globals_layout: wgpu::BindGroupLayout,
    /// 캐릭터 뼈 변환 (정점 셰이더가 읽는 저장 버퍼)
    bones: wgpu::Buffer,
    bone_capacity: usize,
    shadow_view: wgpu::TextureView,
    shadow_dynamic_view: wgpu::TextureView,
    shadow_cache: ShadowCache,
    shadow_bind: wgpu::BindGroup,
    quality: Quality,
    /// 메시별 먼 거리 단순화: (이 거리부터, 바꿔 그릴 메시)
    lods: Vec<Vec<(f32, usize)>>,
    /// 그림자 그리기용: 잎 모양 텍스처만
    cutout_bind: wgpu::BindGroup,
    /// 재질 텍스처 배열: 색, 노멀, AO·거칠기
    material_textures: [wgpu::Texture; 3],
    shadow_pipeline: wgpu::RenderPipeline,
    sky_pipeline: wgpu::RenderPipeline,
    main_pipeline: wgpu::RenderPipeline,
    outline_pipeline: wgpu::RenderPipeline,
    instances: wgpu::Buffer,
    instance_capacity: usize,
    meshes: Vec<GpuMesh>,
    bounds: Vec<batch::Bounds>,
    /// 돌려받아 비어 있는 메시 번호
    free_meshes: Vec<usize>,
    /// 이번 프레임에 그릴 순서 (draws 번호): 카메라에 보이는 것, 이어서 그림자를 드리우는 것
    order: Vec<u32>,
    camera_batches: Vec<batch::Batch>,
    /// 그림자: 움직이지 않는 것 (캐시를 다시 그릴 때만), 움직이는 것 (프레임마다)
    shadow_batches: Vec<batch::Batch>,
    shadow_dynamic_batches: Vec<batch::Batch>,
    ui: UiResources,
    glyphs: Option<text::GlyphCache>,
    stats: FrameStats,
    /// GPU 단계별 시간 (TERRIVE_GPU_TIMES일 때만)
    gpu_timer: Option<gpu_timer::GpuTimer>,
    /// 성능 실험용으로 빼고 그릴 재질 이름 (TERRIVE_SKIP)
    debug_skip: Vec<String>,
    /// 이때까지 기다렸다가 화면에 낸다 (프레임을 고른 간격으로 내기)
    present_at: Option<std::time::Instant>,
    /// 마지막 프레임이 화면에 낼 준비가 된 때
    ready_at: std::time::Instant,
}

/// 지난 프레임을 그리는 데 든 비용 (성능 표시용)
#[derive(Debug, Clone, Copy, Default)]
pub struct FrameStats {
    /// 화면 버퍼를 받을 때까지 기다린 시간 (수직 동기화 대기 포함)
    pub acquire_ms: f32,
    /// 이번 프레임에 그린 삼각형 (그림자, 장면, 외곽선)
    pub triangles: [u64; 3],
    /// 움직이지 않는 것의 그림자를 다시 그렸는지 (아니면 캐시를 썼다)
    pub shadow_redraw: bool,
    /// 명령을 만들고 보내는 데 든 CPU 시간
    pub encode_ms: f32,
    /// 그 가운데 명령 만들기 (버퍼 올리기 포함)
    pub record_ms: f32,
    /// 보내기 (submit)
    pub submit_ms: f32,
    /// 화면에 내기 (present: GPU가 밀리면 여기서 기다린다)
    pub present_ms: f32,
    /// 기록 가운데: 보이는 것 고르기·묶기, 물체 정보 올리기, 화면 글자
    pub cull_ms: f32,
    pub instances_ms: f32,
    pub overlay_ms: f32,
    /// 그리기 호출 수 (그림자, 본 그림, 외곽선 합)
    pub draw_calls: u32,
    /// 그릴 물체 수
    pub draws: u32,
}

struct UiResources {
    pipeline: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
    screen: wgpu::Buffer,
    atlas: wgpu::Texture,
    map: wgpu::Texture,
    vertices: wgpu::Buffer,
    vertex_capacity: usize,
    vertex_count: u32,
    /// 3D 장면 안에서 그리는 글자 (간판): 깊이 검사, 장면과 같은 표본 수
    world_pipeline: wgpu::RenderPipeline,
    world_vertices: wgpu::Buffer,
    world_capacity: usize,
    world_count: u32,
}

/// 2D 정점: 위치(px) 2 + uv 2 + 색 4
/// 정확히 기다리기: 대부분은 잠들고, 마지막 조금은 돌면서 기다린다
fn wait_until(t: std::time::Instant) {
    use std::time::{Duration, Instant};
    loop {
        let now = Instant::now();
        if now >= t {
            return;
        }
        let left = t - now;
        if left > Duration::from_micros(1500) {
            std::thread::sleep(left - Duration::from_micros(1000));
        } else {
            std::hint::spin_loop();
        }
    }
}

/// 화면 정점: 위치 2, uv 2, 색 4, 둥근 상자 4 (반폭, 반높이, 반지름, 흐림 px; 반폭 0이면 아님)
const UI_FLOATS: usize = 12;

impl Renderer {
    pub fn new<W>(target: W, width: u32, height: u32) -> Result<Self>
    where
        W: HasWindowHandle + HasDisplayHandle + Send + Sync + Clone + 'static,
    {
        let mut found = None;
        let mut last_error: Box<dyn Error> = "그래픽 장치를 찾지 못했습니다".into();
        for backends in backend_choices() {
            let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
                backends,
                ..wgpu::InstanceDescriptor::from_env_or_default()
            });
            let surface = match instance.create_surface(target.clone()) {
                Ok(s) => s,
                Err(e) => {
                    last_error = e.into();
                    continue;
                }
            };
            match pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })) {
                Ok(adapter) => {
                    found = Some((surface, adapter));
                    break;
                }
                Err(e) => last_error = e.into(),
            }
        }
        let Some((surface, adapter)) = found else {
            return Err(last_error);
        };
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                // 2배 MSAA 같은 장치별 표본 수를 쓰려면 이 기능이 있어야 한다
                required_features: gpu_timer::wanted(&adapter)
                    | (adapter.features()
                        & wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES),
                ..Default::default()
            }))?;
        let config = surface
            .get_default_config(&adapter, width.max(1), height.max(1))
            .ok_or("이 그래픽 장치는 창 출력을 지원하지 않습니다")?;
        surface.configure(&device, &config);
        let (width, height, format) = (config.width, config.height, config.format);
        Self::build(
            &adapter,
            device,
            queue,
            format,
            width,
            height,
            Output::Window { surface, config },
        )
    }

    /// 창 없이 메모리 속 그림에 그리는 렌더러 (스크린샷, 자동 검사용).
    /// 그래픽 카드가 없으면 소프트웨어 렌더러라도 쓴다.
    pub fn headless(width: u32, height: u32) -> Result<Self> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))?;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))?;
        let (width, height) = (width.max(1), height.max(1));
        let texture = create_image_texture(&device, width, height);
        Self::build(
            &adapter,
            device,
            queue,
            IMAGE_FORMAT,
            width,
            height,
            Output::Image { texture },
        )
    }

    fn build(
        adapter: &wgpu::Adapter,
        device: wgpu::Device,
        queue: wgpu::Queue,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
        output: Output,
    ) -> Result<Self> {
        // 성능 실험: TERRIVE_MSAA=1/2/4
        let want: u32 = std::env::var("TERRIVE_MSAA")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or_else(|| MSAA_WANT.load(std::sync::atomic::Ordering::Relaxed));
        let flags = adapter.get_texture_format_features(post::HDR_FORMAT).flags;
        let specific = device
            .features()
            .contains(wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES);
        // 기능이 없으면 1·4배만 (WebGPU가 늘 보장하는 수)
        let sample_count = [want, 4, 2, 1]
            .into_iter()
            .find(|&n| {
                n <= want && (n == 1 || (flags.sample_count_supported(n) && (specific || n == 4)))
            })
            .unwrap_or(1);

        let info = adapter.get_info();
        println!(
            "[render] {} ({:?}), {:?}, MSAA x{sample_count}",
            info.name, info.backend, format
        );

        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: (GLOBALS_FLOATS * 4) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globals"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // 캐릭터 뼈 변환 (스키닝)
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let bone_capacity = BONE_START;
        let bones = create_bone_buffer(&device, bone_capacity);
        let globals_bind = globals_bind_group(&device, &bind_layout, &globals, &bones);
        // 그림자 지도: 해 쪽에서 본 깊이. 본 그리기에서 비교 샘플러로 읽는다.
        let shadow_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shadow map"),
            size: wgpu::Extent3d {
                width: SHADOW_SIZE,
                height: SHADOW_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let shadow_view = shadow_texture.create_view(&wgpu::TextureViewDescriptor::default());
        // 움직이는 것(사람 등)만 그리는 작은 그림자 지도: 같은 투영, 프레임마다 지우고 다시 그린다.
        // 큰 지도(움직이지 않는 것)는 바뀔 때만 다시 그린다. 셰이더가 둘을 함께 읽는다
        let shadow_dynamic = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shadow map (moving)"),
            size: wgpu::Extent3d {
                width: SHADOW_DYNAMIC_SIZE,
                height: SHADOW_DYNAMIC_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let shadow_dynamic_view =
            shadow_dynamic.create_view(&wgpu::TextureViewDescriptor::default());
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shadow"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let shadow_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
                material_entry(2),
                material_entry(3),
                material_entry(4),
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        // 재질 텍스처 배열 (불러오기 전에는 무늬 없는 기본값)
        let material_textures = [
            create_material_array(
                &device,
                &queue,
                "material albedo",
                true,
                [255, 255, 255, 255],
            ),
            create_material_array(
                &device,
                &queue,
                "material normal",
                false,
                [128, 128, 255, 255],
            ),
            create_material_array(&device, &queue, "material arm", false, [255, 160, 0, 255]),
        ];
        let material_views = material_textures.each_ref().map(|t| {
            t.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            })
        });
        let material_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("material"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            anisotropy_clamp: 8,
            ..Default::default()
        });
        let shadow_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow"),
            layout: &shadow_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&shadow_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&shadow_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&material_views[0]),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&material_views[1]),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&material_views[2]),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::Sampler(&material_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(&shadow_dynamic_view),
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("toon"),
            bind_group_layouts: &[&bind_layout, &shadow_layout],
            push_constant_ranges: &[],
        });
        // 그림자 그리기: 잎 카드의 뚫린 곳을 알려고 잎 모양(arm 텍스처)만 본다
        let cutout_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cutout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let cutout_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cutout"),
            layout: &cutout_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&material_views[2]),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::Sampler(&material_sampler),
                },
            ],
        });
        let depth_only_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadow"),
            bind_group_layouts: &[&bind_layout, &cutout_layout],
            push_constant_ranges: &[],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("toon"),
            source: wgpu::ShaderSource::Wgsl(include_str!("toon.wgsl").into()),
        });

        let mesh_layout = wgpu::VertexBufferLayout {
            array_stride: (mesh::FLOATS_PER_VERTEX * 4) as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &MESH_ATTRS,
        };
        let instance_layout = wgpu::VertexBufferLayout {
            array_stride: (INSTANCE_FLOATS * 4) as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &INSTANCE_ATTRS,
        };

        let make = |label: &str,
                    vs: &str,
                    fs: &str,
                    buffers: &[wgpu::VertexBufferLayout],
                    cull: Option<wgpu::Face>,
                    depth_write: bool,
                    compare: wgpu::CompareFunction| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: wgpu::PrimitiveState {
                    cull_mode: cull,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: depth_write,
                    depth_compare: compare,
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: sample_count,
                    mask: !0,
                    alpha_to_coverage_enabled: false,
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[
                        Some(wgpu::ColorTargetState {
                            format: post::HDR_FORMAT,
                            blend: Some(wgpu::BlendState::REPLACE),
                            write_mask: wgpu::ColorWrites::ALL,
                        }),
                        Some(wgpu::ColorTargetState {
                            format: post::GBUF_FORMAT,
                            blend: None,
                            write_mask: wgpu::ColorWrites::ALL,
                        }),
                    ],
                }),
                multiview: None,
                cache: None,
            })
        };

        let both = [mesh_layout, instance_layout];
        let shadow_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow"),
            layout: Some(&depth_only_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_shadow"),
                compilation_options: Default::default(),
                buffers: &both,
            },
            // 양면을 다 그려 얇은 판(잎, 지붕)도 그림자를 드리운다
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: Default::default(),
                bias: wgpu::DepthBiasState {
                    constant: 2,
                    slope_scale: 2.0,
                    clamp: 0.0,
                },
            }),
            multisample: Default::default(),
            // 잎 카드의 뚫린 곳은 그림자도 뚫는다 (색은 쓰지 않음)
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_shadow"),
                compilation_options: Default::default(),
                targets: &[],
            }),
            multiview: None,
            cache: None,
        });
        let sky_pipeline = make(
            "sky",
            "vs_sky",
            "fs_sky",
            &[],
            None,
            false,
            // 다른 것을 다 그린 뒤 빈 곳(깊이 1)만 채운다: 가려진 하늘을 계산하지 않게
            wgpu::CompareFunction::LessEqual,
        );
        let main_pipeline = make(
            "main",
            "vs_main",
            "fs_main",
            &both,
            Some(wgpu::Face::Back),
            true,
            wgpu::CompareFunction::Less,
        );
        let outline_pipeline = make(
            "outline",
            "vs_outline",
            "fs_outline",
            &both,
            Some(wgpu::Face::Front),
            true,
            wgpu::CompareFunction::Less,
        );

        let gpu_timer = gpu_timer::GpuTimer::new(&device, &queue);
        let ui = create_ui(&device, format, 1, sample_count);
        let post = post::Post::new(&device, format, width, height, sample_count);
        let instance_capacity = 1024;
        let instances = create_instance_buffer(&device, instance_capacity);
        let depth_view = create_depth(&device, width, height, sample_count);

        Ok(Self {
            output,
            device,
            queue,
            width,
            height,
            sample_count,
            depth_view,
            post,
            globals,
            globals_bind,
            globals_layout: bind_layout,
            bones,
            bone_capacity,
            shadow_view,
            shadow_dynamic_view,
            shadow_cache: ShadowCache::default(),
            shadow_bind,
            quality: Quality::default(),
            lods: Vec::new(),
            cutout_bind,
            material_textures,
            shadow_pipeline,
            sky_pipeline,
            main_pipeline,
            outline_pipeline,
            instances,
            instance_capacity,
            meshes: Vec::new(),
            ui,
            glyphs: None,
            stats: FrameStats::default(),
            gpu_timer,
            present_at: None,
            ready_at: std::time::Instant::now(),
            debug_skip: std::env::var("TERRIVE_SKIP")
                .map(|v| v.split(',').map(|s| s.trim().to_lowercase()).collect())
                .unwrap_or_default(),
            bounds: Vec::new(),
            free_meshes: Vec::new(),
            order: Vec::new(),
            camera_batches: Vec::new(),
            shadow_batches: Vec::new(),
            shadow_dynamic_batches: Vec::new(),
        })
    }

    /// 재질 텍스처를 불러온다 (JPEG, 512x512). 잘못된 재질은 건너뛰고 오류를 모아 돌려준다.
    pub fn load_materials(&mut self, images: &[MaterialImages]) -> std::result::Result<(), String> {
        let mut errors = Vec::new();
        for img in images {
            let layer = img.material.id() as u32;
            if layer == 0 || layer >= material::MAX_MATERIALS {
                continue;
            }
            for (i, bytes) in [img.albedo, img.normal, img.arm].into_iter().enumerate() {
                match material::decode_jpeg(bytes) {
                    Ok(rgba) => {
                        write_material_layer(&self.queue, &self.material_textures[i], layer, rgba)
                    }
                    Err(e) => errors.push(format!("{}: {e}", img.material.file_name())),
                }
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join(", "))
        }
    }

    /// 글자에 쓸 글꼴 (TTF/OTF). 설정하기 전에는 글자가 그려지지 않는다.
    pub fn set_font(&mut self, data: &'static [u8]) -> Result<()> {
        self.glyphs = Some(text::GlyphCache::new(data)?);
        Ok(())
    }

    /// 지도 그림을 올린다: `MAP_SIZE`×`MAP_SIZE` RGBA (위 줄이 북쪽)
    pub fn set_map_image(&mut self, rgba: &[u8]) {
        if rgba.len() != (MAP_SIZE * MAP_SIZE * 4) as usize {
            return;
        }
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.ui.map,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(MAP_SIZE * 4),
                rows_per_image: Some(MAP_SIZE),
            },
            wgpu::Extent3d {
                width: MAP_SIZE,
                height: MAP_SIZE,
                depth_or_array_layers: 1,
            },
        );
    }

    pub fn upload_mesh(&mut self, data: &MeshData) -> MeshId {
        let vertices = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("mesh vertices"),
                contents: f32_bytes(&data.vertex_floats()),
                usage: wgpu::BufferUsages::VERTEX,
            });
        let indices = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("mesh indices"),
                contents: u32_bytes(&data.indices),
                usage: wgpu::BufferUsages::INDEX,
            });
        let mesh = GpuMesh {
            vertices,
            indices,
            index_count: data.indices.len() as u32,
        };
        let bounds = batch::Bounds::of(data);
        if let Some(i) = self.free_meshes.pop() {
            self.meshes[i] = mesh;
            self.bounds[i] = bounds;
            return MeshId(i);
        }
        self.meshes.push(mesh);
        self.bounds.push(bounds);
        MeshId(self.meshes.len() - 1)
    }

    /// 다시 쓰지 않을 메시의 메모리를 돌려준다. 번호는 다음에 올리는 메시가 쓰므로,
    /// 이 메시를 그리는 것이 남아 있으면 안 된다
    pub fn release_mesh(&mut self, mesh: MeshId) {
        if mesh.0 >= self.meshes.len() || self.free_meshes.contains(&mesh.0) {
            return;
        }
        self.meshes[mesh.0].index_count = 0;
        self.meshes[mesh.0].vertices.destroy();
        self.meshes[mesh.0].indices.destroy();
        if let Some(l) = self.lods.get_mut(mesh.0) {
            l.clear();
        }
        self.free_meshes.push(mesh.0);
        self.shadow_cache.invalidate();
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return; // 최소화
        }
        self.width = width;
        self.height = height;
        match &mut self.output {
            Output::Window { surface, config } => {
                config.width = width;
                config.height = height;
                surface.configure(&self.device, config);
            }
            Output::Image { texture } => {
                *texture = create_image_texture(&self.device, width, height);
            }
        }
        self.resize_scene();
    }

    /// 3D를 그리는 크기 (화면 × 해상도 비율)
    fn scene_size(&self) -> (u32, u32) {
        let s = self.quality.render_scale.clamp(0.4, 1.0);
        (
            ((self.width as f32 * s).round() as u32).max(1),
            ((self.height as f32 * s).round() as u32).max(1),
        )
    }

    fn resize_scene(&mut self) {
        let (w, h) = self.scene_size();
        self.depth_view = create_depth(&self.device, w, h, self.sample_count);
        self.post.resize(&self.device, w, h, self.sample_count);
    }

    /// 화질을 바꾼다 (같으면 아무 일도 하지 않는다)
    pub fn set_quality(&mut self, q: Quality) {
        if q == self.quality {
            return;
        }
        let rescale = q.render_scale != self.quality.render_scale;
        if (q.shadows, q.detail, q.view)
            != (self.quality.shadows, self.quality.detail, self.quality.view)
        {
            self.shadow_cache.invalidate();
        }
        self.quality = q;
        if rescale {
            self.resize_scene();
        }
    }

    pub fn quality(&self) -> Quality {
        self.quality
    }

    /// 지금 쓰는 MSAA 표본 수
    pub fn msaa(&self) -> u32 {
        self.sample_count
    }

    /// 먼 거리 단순화: 카메라에서 `levels`의 거리(m)보다 멀면 그 메시로 바꿔 그린다 (가까운 것부터)
    pub fn set_lods(&mut self, mesh: MeshId, levels: &[(f32, MeshId)]) {
        if self.lods.len() <= mesh.0 {
            self.lods.resize(mesh.0 + 1, Vec::new());
        }
        let mut v: Vec<(f32, usize)> = levels.iter().map(|(d, m)| (*d, m.0)).collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.lods[mesh.0] = v;
        self.shadow_cache.invalidate();
    }

    /// 그리는 화면 크기 (px)
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn aspect(&self) -> f32 {
        self.width as f32 / self.height.max(1) as f32
    }

    pub fn stats(&self) -> FrameStats {
        self.stats
    }

    /// 다음 프레임을 이 시각까지 기다렸다가 화면에 낸다 (한 번만 쓴다)
    pub fn set_present_at(&mut self, at: std::time::Instant) {
        self.present_at = Some(at);
    }

    /// 마지막 프레임이 화면에 낼 준비가 된 때 (그리기 명령을 다 보낸 때)
    pub fn ready_at(&self) -> std::time::Instant {
        self.ready_at
    }

    /// 최근에 끝난 프레임의 GPU 단계별 시간 (ms). 장치가 지원하지 않으면 비어 있다
    pub fn gpu_times(&self) -> &[(&'static str, f32)] {
        self.gpu_timer.as_ref().map_or(&[], |t| &t.last)
    }

    /// 지난번 부른 뒤로 모은 GPU 단계별 평균 시간 (ms)
    pub fn take_gpu_average(&mut self) -> Vec<(&'static str, f32)> {
        self.gpu_timer
            .as_mut()
            .map_or_else(Vec::new, |t| t.take_average())
    }

    /// 수직 동기화 켜기/끄기 (끄면 화면 주사율보다 빨리 그린다: 성능 측정용)
    pub fn set_vsync(&mut self, on: bool) {
        if let Output::Window { surface, config } = &mut self.output {
            config.present_mode = if on {
                wgpu::PresentMode::AutoVsync
            } else {
                wgpu::PresentMode::AutoNoVsync
            };
            surface.configure(&self.device, config);
        }
    }

    pub fn render(&mut self, scene: &Scene) -> Result<()> {
        let started = std::time::Instant::now();
        let frame = match &self.output {
            Output::Window { surface, config } => match surface.get_current_texture() {
                Ok(f) => Some(f),
                Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                    surface.configure(&self.device, config);
                    return Ok(());
                }
                Err(wgpu::SurfaceError::Timeout) => return Ok(()),
                Err(e) => return Err(e.into()),
            },
            Output::Image { .. } => None,
        };
        let target = match (&frame, &self.output) {
            (Some(f), _) => f.texture.clone(),
            (None, Output::Image { texture }) => texture.clone(),
            (None, Output::Window { .. }) => unreachable!(),
        };
        let acquired = std::time::Instant::now();
        let mut encoder = self.encode(scene, &target);
        if let Some(t) = &mut self.gpu_timer {
            t.resolve(&mut encoder);
        }
        let commands = encoder.finish();
        let recorded = std::time::Instant::now();
        self.queue.submit([commands]);
        let submitted = std::time::Instant::now();
        self.ready_at = submitted;
        if let Some(at) = self.present_at.take() {
            wait_until(at);
        }
        let submitted = std::time::Instant::now().max(submitted);
        if let Some(f) = frame {
            f.present();
        }
        self.stats.record_ms = (recorded - acquired).as_secs_f32() * 1000.0;
        self.stats.submit_ms = (submitted - recorded).as_secs_f32() * 1000.0;
        self.stats.present_ms = submitted.elapsed().as_secs_f32() * 1000.0;
        if let Some(t) = &mut self.gpu_timer {
            t.collect(&self.device);
        }
        self.stats.acquire_ms = (acquired - started).as_secs_f32() * 1000.0;
        self.stats.encode_ms = acquired.elapsed().as_secs_f32() * 1000.0;
        Ok(())
    }

    /// 장면을 그려 그림으로 읽어 온다. `headless`로 만든 렌더러에서만 쓸 수 있다.
    pub fn capture(&mut self, scene: &Scene) -> Result<Image> {
        let Output::Image { texture } = &self.output else {
            return Err("창에 그리는 렌더러는 capture를 쓸 수 없습니다".into());
        };
        let texture = texture.clone();
        let (width, height) = (self.width, self.height);
        let row = width * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_row = row.div_ceil(align) * align;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: (padded_row * height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = self.encode(scene, &texture);
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit([encoder.finish()]);

        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device.poll(wgpu::PollType::Wait)?;
        rx.recv()??;

        let mut rgba = Vec::with_capacity((row * height) as usize);
        {
            let data = slice.get_mapped_range();
            for y in 0..height as usize {
                let start = y * padded_row as usize;
                rgba.extend_from_slice(&data[start..start + row as usize]);
            }
        }
        readback.unmap();
        Ok(Image {
            width,
            height,
            rgba,
        })
    }

    fn encode(&mut self, scene: &Scene, target: &wgpu::Texture) -> wgpu::CommandEncoder {
        self.update_shadow_light(scene);
        self.write_globals(scene);
        let t0 = std::time::Instant::now();
        self.prepare_batches(scene);
        let t1 = std::time::Instant::now();
        self.write_instances(scene.draws);
        self.write_bones(scene.bones);
        let t2 = std::time::Instant::now();
        self.write_overlay(scene);
        let t3 = std::time::Instant::now();
        self.stats.cull_ms = (t1 - t0).as_secs_f32() * 1000.0;
        self.stats.instances_ms = (t2 - t1).as_secs_f32() * 1000.0;
        self.stats.overlay_ms = (t3 - t2).as_secs_f32() * 1000.0;
        let frame = self.frame_view(scene);
        let q = self.quality;
        let off = |on: bool, v: f32| if on { v } else { 0.0 };
        let look = PostSettings {
            bloom_strength: off(q.bloom, scene.lighting.post.bloom_strength),
            ambient_occlusion: off(q.corners, scene.lighting.post.ambient_occlusion),
            sun_rays: off(q.rays, scene.lighting.post.sun_rays),
            depth_of_field: off(q.far_blur, scene.lighting.post.depth_of_field),
            ..scene.lighting.post
        };
        self.post
            .write_params(&self.queue, &look, &frame, [q.brightness, q.sharpness]);

        let frame_view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let (color_view, resolve) = match &self.post.scene_msaa {
            Some(msaa) => (msaa, Some(&self.post.hdr)),
            None => (&self.post.hdr, None),
        };
        let (gbuf_view, gbuf_resolve) = match &self.post.gbuf_msaa {
            Some(msaa) => (msaa, Some(&self.post.gbuf)),
            None => (&self.post.gbuf, None),
        };

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        let mut calls = 0u32;
        let mut tris = [0u64; 3];
        if let Some(t) = &mut self.gpu_timer {
            t.mark(&mut encoder, "시작");
        }
        if self.shadows_on(scene) {
            // 해 쪽에서 본 깊이 (빛나는 것·입자는 그림자를 드리우지 않는다).
            // 움직이지 않는 것은 바뀔 때만 따로 그려 두고, 프레임마다 그것을 복사한 위에 움직이는 것만 더 그린다
            let lists: [(&wgpu::TextureView, &[batch::Batch], bool); 2] = [
                (
                    &self.shadow_view,
                    &self.shadow_batches,
                    self.shadow_cache.redraw,
                ),
                (
                    &self.shadow_dynamic_view,
                    &self.shadow_dynamic_batches,
                    true,
                ),
            ];
            for (n, (view, batches, run)) in lists.into_iter().enumerate() {
                if !run {
                    continue;
                }
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some(if n == 0 {
                        "shadow (static)"
                    } else {
                        "shadow (moving)"
                    }),
                    color_attachments: &[],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                pass.set_bind_group(0, &self.globals_bind, &[]);
                pass.set_bind_group(1, &self.cutout_bind, &[]);
                pass.set_pipeline(&self.shadow_pipeline);
                pass.set_vertex_buffer(1, self.instances.slice(..));
                for b in batches {
                    let m = &self.meshes[b.mesh];
                    pass.set_vertex_buffer(0, m.vertices.slice(..));
                    pass.set_index_buffer(m.indices.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..m.index_count, 0, b.first..b.first + b.count);
                    calls += 1;
                    tris[0] += (m.index_count / 3) as u64 * b.count as u64;
                }
            }
        }
        if let Some(t) = &mut self.gpu_timer {
            t.mark(&mut encoder, "그림자");
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("world"),
                color_attachments: &[
                    Some(wgpu::RenderPassColorAttachment {
                        view: color_view,
                        resolve_target: resolve,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    }),
                    Some(wgpu::RenderPassColorAttachment {
                        view: gbuf_view,
                        resolve_target: gbuf_resolve,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color {
                                r: 0.0,
                                g: 0.0,
                                b: 0.0,
                                a: post::SKY_DISTANCE as f64,
                            }),
                            store: wgpu::StoreOp::Store,
                        },
                    }),
                ],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_bind_group(0, &self.globals_bind, &[]);
            pass.set_bind_group(1, &self.shadow_bind, &[]);

            pass.set_vertex_buffer(1, self.instances.slice(..));
            pass.set_pipeline(&self.main_pipeline);
            for b in &self.camera_batches {
                let m = &self.meshes[b.mesh];
                pass.set_vertex_buffer(0, m.vertices.slice(..));
                pass.set_index_buffer(m.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..m.index_count, 0, b.first..b.first + b.count);
                calls += 1;
                tris[1] += (m.index_count / 3) as u64 * b.count as u64;
            }

            pass.set_pipeline(&self.outline_pipeline);
            let outlines = scene.lighting.outlines;
            let skip_outline = self.debug_skip.iter().any(|s| s == "outline");
            for b in self
                .camera_batches
                .iter()
                .filter(|b| !skip_outline && (b.toon || (b.outline && outlines)))
            {
                let m = &self.meshes[b.mesh];
                pass.set_vertex_buffer(0, m.vertices.slice(..));
                pass.set_index_buffer(m.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..m.index_count, 0, b.first..b.first + b.count);
                calls += 1;
                tris[2] += (m.index_count / 3) as u64 * b.count as u64;
            }
            // 하늘은 맨 나중에: 물체에 가려진 곳은 깊이 검사로 건너뛴다
            pass.set_pipeline(&self.sky_pipeline);
            pass.set_bind_group(1, &self.shadow_bind, &[]);
            pass.draw(0..3, 0..1);
            calls += 1;
            if self.ui.world_count > 0 {
                pass.set_pipeline(&self.ui.world_pipeline);
                pass.set_bind_group(0, &self.ui.bind, &[]);
                pass.set_vertex_buffer(0, self.ui.world_vertices.slice(..));
                pass.draw(0..self.ui.world_count, 0..1);
                calls += 1;
            }
        }
        if let Some(t) = &mut self.gpu_timer {
            t.mark(&mut encoder, "장면");
        }
        calls += self.post.effects(&mut encoder, &look);
        if let Some(t) = &mut self.gpu_timer {
            t.mark(&mut encoder, "후처리");
        }
        calls += self.post.bloom(&mut encoder);
        if let Some(t) = &mut self.gpu_timer {
            t.mark(&mut encoder, "번짐");
        }
        {
            // 톤 커브·색 보정을 거쳐 화면에, 그 위에 글자와 사각형
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("final"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &frame_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            self.post.finish(&mut pass);
            calls += 1;
            if self.ui.vertex_count > 0 {
                pass.set_pipeline(&self.ui.pipeline);
                pass.set_bind_group(0, &self.ui.bind, &[]);
                pass.set_vertex_buffer(0, self.ui.vertices.slice(..));
                pass.draw(0..self.ui.vertex_count, 0..1);
            }
        }
        if let Some(t) = &mut self.gpu_timer {
            t.mark(&mut encoder, "화면·UI");
        }
        self.stats.draw_calls = calls;
        self.stats.triangles = tris;
        self.stats.shadow_redraw = self.shadows_on(scene) && self.shadow_cache.redraw;
        self.stats.draws = scene.draws.len() as u32;
        encoder
    }

    /// 후처리에 넘길 카메라와 해 정보
    fn frame_view(&self, scene: &Scene) -> post::FrameView {
        let cam = &scene.camera;
        let l = &scene.lighting;
        let view_proj = self.view_proj(cam);
        let sun = l.sun_dir.normalize();
        let forward = (cam.target - cam.position).normalize();
        // 해가 화면 쪽에 있고 지평선 위에 있을 때만 햇살 줄기
        let toward = sun.dot(forward);
        let mut sun_uv = [0.5, -1.0];
        let mut sun_visible = 0.0;
        if toward > 0.0 && sun.y > 0.0 {
            let p = cam.position + sun * 500.0;
            let m = &view_proj.cols;
            let w = m[0][3] * p.x + m[1][3] * p.y + m[2][3] * p.z + m[3][3];
            if w > 0.0 {
                let ndc = view_proj.transform_point(p);
                sun_uv = [ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5];
                let edge = (toward / 0.35).clamp(0.0, 1.0);
                let height = (sun.y / 0.05).clamp(0.0, 1.0);
                sun_visible = edge * height * l.sun_intensity.clamp(0.0, 1.0);
            }
        }
        post::FrameView {
            view_proj,
            inv_view_proj: view_proj.inverse().unwrap_or(Mat4::IDENTITY),
            camera: cam.position,
            focus: (cam.target - cam.position).length(),
            sun_uv,
            sun_visible,
            sun_color: l.sun_color,
        }
    }

    fn view_proj(&self, cam: &Camera) -> Mat4 {
        let view = Mat4::look_at_rh(cam.position, cam.target, Vec3::Y);
        let proj = Mat4::perspective_rh(cam.fov_y, self.aspect(), NEAR, FAR);
        proj * view
    }

    /// 2D 겹쳐 그리기: 정점을 만들고, 새로 생긴 글자가 있으면 아틀라스를 올린다
    fn write_overlay(&mut self, scene: &Scene) {
        let (w, h) = (self.width as f32, self.height as f32);
        let view_proj = self.view_proj(&scene.camera);
        let mut v: Vec<f32> = Vec::new();
        let mut world_text: Vec<f32> = Vec::new();
        let layers = std::iter::once(scene.overlay).chain(scene.overlay.layers.iter());
        for o in layers {
            for p in &o.panels {
                push_panel(&mut v, p);
            }
            for m in &o.maps {
                push_map(&mut v, m);
            }
            for s in &o.shapes {
                push_shape(&mut v, s);
            }
            for m in &o.icons {
                push_icon(&mut v, m);
            }
            let Some(cache) = &mut self.glyphs else {
                continue;
            };
            for t in &o.texts {
                if let Anchor::Plane {
                    center,
                    right,
                    up,
                    em,
                } = t.anchor
                {
                    push_plane_text(
                        &mut world_text,
                        cache,
                        t,
                        center,
                        right,
                        up,
                        em,
                        scene.camera.position,
                        &view_proj,
                    );
                    continue;
                }
                let (ax, ay) = match t.anchor {
                    Anchor::Screen { x, y } => (x, y),
                    Anchor::World { position, lift } => {
                        let Some((x, y)) = project(&view_proj, position, w, h) else {
                            continue;
                        };
                        (x, y - lift)
                    }
                    Anchor::Plane { .. } => unreachable!(),
                };
                let lay = text::layout(cache, &t.text, t.size, t.max_width);
                let pad = if t.background.is_some() {
                    t.size * 0.4
                } else {
                    0.0
                };
                let (bw, bh) = (lay.width + pad * 2.0, lay.height + pad * 2.0);
                let left = (ax - t.pivot.0 * bw).round();
                let top = (ay - t.pivot.1 * bh).round();
                if left > w || top > h || left + bw < 0.0 || top + bh < 0.0 {
                    continue;
                }
                if let Some(bg) = t.background {
                    push_round(
                        &mut v,
                        left,
                        top,
                        bw,
                        bh,
                        (bh * 0.5).min(t.size * 0.55),
                        1.0,
                        bg,
                    );
                }
                let (ox, oy) = (left + pad, top + pad);
                let glyphs = |dx: f32, dy: f32, color: Rgba, v: &mut Vec<f32>| {
                    for g in &lay.glyphs {
                        if g.glyph.width <= 0.0 {
                            continue;
                        }
                        // 픽셀 격자에 맞춰야 글자가 번지지 않는다
                        push_quad(
                            v,
                            (ox + g.x).round() + dx,
                            (oy + g.y).round() + dy,
                            g.glyph.width,
                            g.glyph.height,
                            Some(g.glyph.uv),
                            color,
                        );
                    }
                };
                if let Some(sc) = t.shadow {
                    // 아래로 1~2px, 옆으로 번진 그늘
                    let d = (t.size / 12.0).max(1.0);
                    let soft = [sc[0], sc[1], sc[2], sc[3] * 0.45];
                    for (dx, dy) in [(-0.7, d), (0.7, d), (0.0, d + 0.8)] {
                        glyphs(dx, dy, soft, &mut v);
                    }
                    glyphs(0.0, d * 0.6, sc, &mut v);
                }
                if let Some(oc) = t.outline {
                    let d = (t.size / 14.0).round().max(1.0);
                    for (dx, dy) in [
                        (-d, 0.0),
                        (d, 0.0),
                        (0.0, -d),
                        (0.0, d),
                        (-d, -d),
                        (d, -d),
                        (-d, d),
                        (d, d),
                    ] {
                        glyphs(dx, dy, oc, &mut v);
                    }
                }
                glyphs(0.0, 0.0, t.color, &mut v);
            }
        }
        if let Some(cache) = &mut self.glyphs
            && cache.dirty
        {
            cache.dirty = false;
            // 바뀐 줄만 올린다 (새 글자 하나에 4MB 전체를 올리면 프레임이 튄다)
            let (y0, y1) = cache.dirty_rows;
            let y1 = y1.min(text::ATLAS_SIZE).max(y0 + 1);
            let start = (y0 * text::ATLAS_SIZE) as usize;
            let end = (y1 * text::ATLAS_SIZE) as usize;
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.ui.atlas,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: 0, y: y0, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                &cache.pixels[start..end],
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(text::ATLAS_SIZE),
                    rows_per_image: Some(y1 - y0),
                },
                wgpu::Extent3d {
                    width: text::ATLAS_SIZE,
                    height: y1 - y0,
                    depth_or_array_layers: 1,
                },
            );
        }

        self.queue
            .write_buffer(&self.ui.screen, 0, f32_bytes(&[w, h, 0.0, 0.0]));
        let count = v.len() / UI_FLOATS;
        if count > self.ui.vertex_capacity {
            self.ui.vertex_capacity = count.next_power_of_two();
            self.ui.vertices = create_ui_vertex_buffer(&self.device, self.ui.vertex_capacity);
        }
        if !v.is_empty() {
            self.queue.write_buffer(&self.ui.vertices, 0, f32_bytes(&v));
        }
        self.ui.vertex_count = count as u32;
        let count = world_text.len() / UI_FLOATS;
        if count > self.ui.world_capacity {
            self.ui.world_capacity = count.next_power_of_two();
            self.ui.world_vertices = create_ui_vertex_buffer(&self.device, self.ui.world_capacity);
        }
        if !world_text.is_empty() {
            self.queue
                .write_buffer(&self.ui.world_vertices, 0, f32_bytes(&world_text));
        }
        self.ui.world_count = count as u32;
    }

    fn write_globals(&self, scene: &Scene) {
        let cam = &scene.camera;
        let l = &scene.lighting;
        let view_proj = self.view_proj(cam);
        let inv = view_proj.inverse().unwrap_or(Mat4::IDENTITY);
        let sun = l.sun_dir.normalize();
        let rgb = |c: Rgb| [c[0], c[1], c[2], 1.0];

        let mut g = Vec::with_capacity(GLOBALS_FLOATS);
        g.extend_from_slice(&view_proj.to_flat());
        g.extend_from_slice(&inv.to_flat());
        g.extend_from_slice(&self.shadow_cache.light.to_flat());
        g.extend_from_slice(&[cam.position.x, cam.position.y, cam.position.z, 1.0]);
        g.extend_from_slice(&[sun.x, sun.y, sun.z, l.sun_intensity]);
        g.extend_from_slice(&rgb(l.sun_color));
        g.extend_from_slice(&rgb(l.shadow_color));
        g.extend_from_slice(&rgb(l.sky_top));
        g.extend_from_slice(&rgb(l.sky_horizon));
        g.extend_from_slice(&rgb(l.ground_ambient));
        g.extend_from_slice(&[
            l.fog_density,
            OUTLINE_WIDTH,
            if l.show_sun_disc { 1.0 } else { 0.0 },
            if self.shadows_on(scene) {
                l.shadow_strength.clamp(0.0, 1.0)
            } else {
                0.0
            },
        ]);
        g.extend_from_slice(&rgb(l.outline_color));
        g.extend_from_slice(&[
            scene.time,
            l.cloud_cover.clamp(0.0, 1.0),
            l.wind.max(0.0),
            0.0,
        ]);
        g.extend_from_slice(&[
            if self.quality.detail { 1.0 } else { 0.0 },
            self.blade_distance(),
            if self.quality.soft_shadows { 1.0 } else { 0.0 },
            0.0,
        ]);
        debug_assert_eq!(g.len(), GLOBALS_FLOATS);
        self.queue.write_buffer(&self.globals, 0, f32_bytes(&g));
    }

    fn shadows_on(&self, scene: &Scene) -> bool {
        self.quality.shadows && scene.lighting.shadow_strength > 0.0
    }

    /// 풀잎이 보이는 거리 (m)
    fn blade_distance(&self) -> f32 {
        BLADE_DISTANCE * self.quality.grass.clamp(0.4, 1.0)
    }

    /// 그림자 지도의 해 방향과 투영을 정한다. 해는 조금씩만 따라가고, 투영은 카메라가 조금
    /// 움직여서는 바뀌지 않게 격자에 맞춘다 (그래야 움직이지 않는 것의 그림자를 다시 쓸 수 있다)
    fn update_shadow_light(&mut self, scene: &Scene) {
        let now = scene.lighting.sun_dir.normalize();
        let c = &mut self.shadow_cache;
        let sun = match c.sun {
            Some(s) if s.dot(now) > SHADOW_SUN_COS => s,
            _ => now,
        };
        c.sun = Some(sun);
        c.light = light_view_proj(&scene.camera, sun);
    }

    /// 카메라에 보이는 것과 그림자를 드리우는 것을 골라 같은 메시끼리 묶는다
    fn prepare_batches(&mut self, scene: &Scene) {
        self.order.clear();
        self.camera_batches.clear();
        self.shadow_batches.clear();
        self.shadow_dynamic_batches.clear();
        let cam = &scene.camera;
        let view = batch::Frustum::from_view_proj(&self.view_proj(cam));
        let eye = cam.position;
        // 단순하게 하면 먼 나무를 더 가까이에서부터 단순화한다
        let lod = batch::Lod {
            eye,
            levels: &self.lods,
            scale: self.quality.view.clamp(0.3, 2.0),
        };
        // 성능 실험: TERRIVE_SKIP=blades,foliage,... 로 재질을 빼고 그린다
        let skip = &self.debug_skip;
        let skipped = |d: &Draw| {
            !skip.is_empty()
                && skip
                    .iter()
                    .any(|s| format!("{:?}", d.material).to_lowercase() == *s)
        };
        let blades = self.blade_distance() + 4.0;
        batch::build(
            scene.draws,
            &self.bounds,
            &view,
            // 풀잎은 가까이에서만
            |d| {
                !skipped(d)
                    && (d.material != Material::Blades
                        || (d.transform.transform_point(Vec3::ZERO) - eye).length() < blades)
            },
            &lod,
            &mut self.order,
            &mut self.camera_batches,
        );
        if !(self.quality.shadows && scene.lighting.shadow_strength > 0.0) {
            self.shadow_cache.invalidate();
            return;
        }
        let light = batch::Frustum::from_view_proj(&self.shadow_cache.light);
        // 빛나는 것·입자는 그림자를 드리우지 않는다.
        // 만화풍 머리카락도: 앞머리 그림자가 얼굴 한가운데 얼룩으로 진다 (머리통은 그대로 드리운다)
        let casts = |d: &Draw| {
            d.glow <= 0.0
                && !matches!(
                    d.material,
                    Material::Blades | Material::ToonHair | Material::Inner
                )
                && !skipped(d)
        };
        let c = &mut self.shadow_cache;
        let moving = c.update(scene.draws, self.meshes.len(), &casts);
        let static_key = (c.light.to_flat().map(f32::to_bits), moving, c.epoch);
        c.redraw = c.key != Some(static_key);
        c.key = Some(static_key);
        let c = &self.shadow_cache;
        let is_moving = |d: &Draw| d.skin.is_some() || c.is_moving(d.mesh.0);
        if c.redraw {
            batch::build(
                scene.draws,
                &self.bounds,
                &light,
                |d| casts(d) && !is_moving(d),
                &lod,
                &mut self.order,
                &mut self.shadow_batches,
            );
        }
        batch::build(
            scene.draws,
            &self.bounds,
            &light,
            |d| casts(d) && is_moving(d),
            &lod,
            &mut self.order,
            &mut self.shadow_dynamic_batches,
        );
    }

    /// 캐릭터 뼈 변환을 올린다 (모자라면 버퍼를 키우고 묶음을 다시 만든다)
    fn write_bones(&mut self, bones: &[Mat4]) {
        if bones.len() > self.bone_capacity {
            self.bone_capacity = bones.len().next_power_of_two();
            self.bones = create_bone_buffer(&self.device, self.bone_capacity);
            self.globals_bind = globals_bind_group(
                &self.device,
                &self.globals_layout,
                &self.globals,
                &self.bones,
            );
        }
        if !bones.is_empty() {
            let data: Vec<f32> = bones.iter().flat_map(|m| m.to_flat()).collect();
            self.queue.write_buffer(&self.bones, 0, f32_bytes(&data));
        }
    }

    fn write_instances(&mut self, draws: &[Draw]) {
        let count = self.order.len();
        if count > self.instance_capacity {
            self.instance_capacity = count.next_power_of_two();
            self.instances = create_instance_buffer(&self.device, self.instance_capacity);
        }
        let mut data = Vec::with_capacity(count * INSTANCE_FLOATS);
        for d in self.order.iter().map(|&i| &draws[i as usize]) {
            // 스키닝: 셰이더가 팔레트의 뼈 변환을 섞은 뒤 pre를 곱한다 (팔레트 자리 < 0이면 뼈 없음)
            let (m, palette, accent) = match d.skin {
                Some(s) => (s.pre, s.palette as f32, s.accent),
                None => (d.transform, -1.0, NO_ACCENT),
            };
            data.extend_from_slice(&m.to_flat());
            data.extend_from_slice(&[d.color[0], d.color[1], d.color[2], d.glow]);
            let [sway, water, paving] = d.surface.params();
            data.extend_from_slice(&[sway, water, paving, d.material.id()]);
            data.extend_from_slice(&[palette, accent[0], accent[1], accent[2]]);
        }
        if !data.is_empty() {
            self.queue
                .write_buffer(&self.instances, 0, f32_bytes(&data));
        }
    }
}

/// 창에 그릴 때 시도할 그래픽 백엔드 순서. WGPU_BACKEND 환경 변수가 있으면 그것만 쓴다.
/// Windows에서는 DX12를 먼저 쓴다: 노트북(내장+외장 그래픽)에서 Vulkan은 화면 갱신이
/// 몇 프레임씩 밀려 끊겨 보이는 일이 있었다.
fn backend_choices() -> Vec<wgpu::Backends> {
    if std::env::var_os("WGPU_BACKEND").is_some() {
        return vec![wgpu::InstanceDescriptor::from_env_or_default().backends];
    }
    if cfg!(windows) {
        vec![wgpu::Backends::DX12, wgpu::Backends::all()]
    } else {
        vec![wgpu::Backends::all()]
    }
}

/// 그림자 지도가 덮는 반지름 단계 (m): 카메라를 당기고 밀어도 이 단계를 넘을 때만 바뀐다
const SHADOW_REACHES: [f32; 6] = [20.0, 26.0, 34.0, 44.0, 57.0, 74.0];
/// 해가 이만큼(약 0.2도) 움직여야 그림자 방향을 바꾼다 (cos)
const SHADOW_SUN_COS: f32 = 0.999_994;

/// 해 쪽에서 카메라가 보는 곳 둘레를 내려다보는 직교 투영.
/// 가운데를 반지름의 1/8 격자에 맞춰 (덮는 범위를 그만큼 넓힌다) 카메라가 조금 움직여도 그대로다.
/// 텍셀 단위로도 맞춰 그림자 가장자리가 떨리지 않게 한다.
fn light_view_proj(cam: &Camera, sun: Vec3) -> Mat4 {
    let want = ((cam.position - cam.target).length() * 1.6).clamp(18.0, 74.0);
    let reach = SHADOW_REACHES
        .iter()
        .copied()
        .find(|r| *r >= want)
        .unwrap_or(74.0);
    let step = reach / 8.0;
    let snap_to = |v: f32| (v / step).round() * step;
    let center = Vec3::new(snap_to(cam.target.x), 0.0, snap_to(cam.target.z));
    let half = reach + step * 0.75;
    let up = if sun.y.abs() > 0.99 { Vec3::Z } else { Vec3::Y };
    let view = Mat4::look_at_rh(center + sun * 150.0, center, up);
    let proj = Mat4::orthographic_rh(-half, half, -half, half, 1.0, 320.0);
    let m = proj * view;
    let texel = 2.0 / SHADOW_SIZE as f32;
    let o = m.transform_point(Vec3::ZERO);
    let snap = |v: f32| (v / texel).round() * texel - v;
    Mat4::from_translation(Vec3::new(snap(o.x), snap(o.y), 0.0)) * m
}

/// 움직이지 않는 것의 그림자 캐시: 메시마다 놓인 자리들을 요약해 지난 프레임과 비교한다.
/// 요약이 바뀐 메시는 한동안 '움직이는 것'으로 보고 프레임마다 그린다.
#[derive(Default)]
struct ShadowCache {
    /// 그림자에 쓰는 해 방향 (조금씩만 따라간다)
    sun: Option<Vec3>,
    light: Mat4,
    /// 움직이지 않는 그림자를 그린 때의 (투영, 움직이지 않는 것 요약, 무효화 횟수)
    key: Option<([u32; 16], u64, u32)>,
    epoch: u32,
    /// 이번 프레임에 움직이지 않는 그림자를 다시 그리는지
    redraw: bool,
    hash: Vec<u64>,
    prev: Vec<u64>,
    moving_until: Vec<u32>,
    frame: u32,
}

/// 메시가 멈춘 뒤 이만큼 프레임이 지나야 다시 '움직이지 않는 것'으로 본다
const SHADOW_SETTLE_FRAMES: u32 = 90;

impl ShadowCache {
    fn invalidate(&mut self) {
        self.key = None;
        self.epoch = self.epoch.wrapping_add(1);
    }

    fn is_moving(&self, mesh: usize) -> bool {
        self.moving_until.get(mesh).is_some_and(|f| *f > self.frame)
    }

    /// 메시별 요약을 새로 내고, 움직이지 않는 것 전체의 요약을 돌려준다
    fn update(&mut self, draws: &[Draw], meshes: usize, casts: &impl Fn(&Draw) -> bool) -> u64 {
        self.frame = self.frame.wrapping_add(1);
        self.hash.clear();
        self.hash.resize(meshes, 0);
        self.prev.resize(meshes, 0);
        self.moving_until.resize(meshes, 0);
        for d in draws {
            if d.skin.is_none() && casts(d) {
                let h = &mut self.hash[d.mesh.0];
                *h = h.wrapping_add(draw_hash(d));
            }
        }
        let mut all = 0u64;
        for m in 0..meshes {
            if self.hash[m] != self.prev[m] {
                self.moving_until[m] = self.frame + SHADOW_SETTLE_FRAMES;
            }
            if self.moving_until[m] <= self.frame {
                all = all.wrapping_add(mix64(self.hash[m] ^ (m as u64).wrapping_mul(0x9E37_79B9)));
            } else {
                // 움직이는 메시가 늘거나 줄면 다시 그린다
                all = all.wrapping_add(mix64(m as u64 + 0x5151));
            }
        }
        std::mem::swap(&mut self.hash, &mut self.prev);
        all
    }
}

fn mix64(mut h: u64) -> u64 {
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
    h ^= h >> 33;
    h = h.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    h ^ (h >> 33)
}

/// 그림자에 드는 자리·크기·방향만 요약한다 (색은 상관없다)
fn draw_hash(d: &Draw) -> u64 {
    let c = &d.transform.cols;
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for v in [
        c[3][0], c[3][1], c[3][2], c[0][0], c[0][1], c[0][2], c[1][1], c[2][0], c[2][2],
    ] {
        h = (h ^ v.to_bits() as u64).wrapping_mul(0x0100_0000_01b3);
    }
    mix64(h)
}

fn project(view_proj: &Mat4, p: Vec3, w: f32, h: f32) -> Option<(f32, f32)> {
    let c = &view_proj.cols;
    let x = c[0][0] * p.x + c[1][0] * p.y + c[2][0] * p.z + c[3][0];
    let y = c[0][1] * p.x + c[1][1] * p.y + c[2][1] * p.z + c[3][1];
    let cw = c[0][3] * p.x + c[1][3] * p.y + c[2][3] * p.z + c[3][3];
    if cw <= NEAR {
        return None;
    }
    Some(((x / cw * 0.5 + 0.5) * w, (1.0 - (y / cw * 0.5 + 0.5)) * h))
}

fn clip_of(view_proj: &Mat4, p: Vec3) -> [f32; 4] {
    let c = &view_proj.cols;
    std::array::from_fn(|r| c[0][r] * p.x + c[1][r] * p.y + c[2][r] * p.z + c[3][r])
}

/// 면 위 글자: 3D 장면 안에서 그린다 (깊이 검사를 해서 앞의 나무·사람에 가려진다).
/// 정점의 마지막 네 값이 클립 좌표다
#[allow(clippy::too_many_arguments)]
fn push_plane_text(
    v: &mut Vec<f32>,
    cache: &mut text::GlyphCache,
    t: &Text,
    center: Vec3,
    right: Vec3,
    up: Vec3,
    em: f32,
    camera: Vec3,
    view_proj: &Mat4,
) {
    // 뒤에서 보면 그리지 않는다
    let normal = right.cross(up);
    if (camera - center).dot(normal) <= 0.0 {
        return;
    }
    let lay = text::layout(cache, &t.text, t.size, t.max_width);
    let s = em / t.size.max(1.0);
    let (hw, hh) = (lay.width * 0.5, lay.height * 0.5);
    let at = |x: f32, y: f32| center + right * ((x - hw) * s) - up * ((y - hh) * s);
    let glyphs = |dx: f32, dy: f32, color: Rgba, v: &mut Vec<f32>| {
        for g in &lay.glyphs {
            if g.glyph.width <= 0.0 {
                continue;
            }
            let (x0, y0) = (g.x + dx, g.y + dy);
            let (x1, y1) = (x0 + g.glyph.width, y0 + g.glyph.height);
            let p = [at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1)].map(|c| clip_of(view_proj, c));
            let [u0, v0, u1, v1] = g.glyph.uv;
            let uv = [(u0, v0), (u1, v0), (u0, v1), (u1, v1)];
            for i in [0, 1, 2, 1, 3, 2] {
                let (q, (u, vv)) = (p[i], uv[i]);
                v.extend_from_slice(&[
                    0.0, 0.0, u, vv, color[0], color[1], color[2], color[3], q[0], q[1], q[2], q[3],
                ]);
            }
        }
    };
    if let Some(oc) = t.outline {
        let d = (t.size / 16.0).max(1.0);
        for (dx, dy) in [(-d, 0.0), (d, 0.0), (0.0, -d), (0.0, d)] {
            glyphs(dx, dy, oc, v);
        }
    }
    glyphs(0.0, 0.0, t.color, v);
}

/// 사각형 하나 = 삼각형 둘. uv가 없으면 단색.
fn push_quad(v: &mut Vec<f32>, x: f32, y: f32, w: f32, h: f32, uv: Option<[f32; 4]>, c: Rgba) {
    let [u0, v0, u1, v1] = uv.unwrap_or([-1.0, -1.0, -1.0, -1.0]);
    let corners = [
        (x, y, u0, v0),
        (x + w, y, u1, v0),
        (x, y + h, u0, v1),
        (x + w, y, u1, v0),
        (x + w, y + h, u1, v1),
        (x, y + h, u0, v1),
    ];
    for (px, py, u, vv) in corners {
        v.extend_from_slice(&[px, py, u, vv, c[0], c[1], c[2], c[3], 0.0, 0.0, 0.0, 0.0]);
    }
}

/// 둥근 상자: uv에 상자 가운데에서 잰 px 좌표를 담고, 셰이더가 모서리를 깎는다.
/// `soft`만큼 가장자리가 번진다 (1이면 또렷, 크면 그늘)
#[allow(clippy::too_many_arguments)]
fn push_round(v: &mut Vec<f32>, x: f32, y: f32, w: f32, h: f32, radius: f32, soft: f32, c: Rgba) {
    push_round_fade(v, x, y, w, h, radius, soft, c, [1.0; 3]);
}

/// 둥근 상자를 왼쪽·가운데·오른쪽 진하기를 달리해 (가로 그러데이션) 그린다
#[allow(clippy::too_many_arguments)]
fn push_round_fade(
    v: &mut Vec<f32>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    soft: f32,
    c: Rgba,
    fade: [f32; 3],
) {
    let (hw, hh) = (w * 0.5, h * 0.5);
    let r = radius.min(hw).min(hh).max(0.0);
    let grow = soft.max(1.0);
    let (cx, cy) = (x + hw, y + hh);
    let (ex, ey) = (hw + grow, hh + grow);
    // 음수면 고리 두께 (흐림 없음)
    let soft = if soft < 0.0 { soft } else { soft.max(1.0) };
    // 왼쪽 반, 오른쪽 반 (가운데에서 진하기가 이어진다)
    for (xa, xb, fa, fb) in [(-ex, 0.0, fade[0], fade[1]), (0.0, ex, fade[1], fade[2])] {
        let corners = [
            (xa, -ey, fa),
            (xb, -ey, fb),
            (xa, ey, fa),
            (xb, -ey, fb),
            (xb, ey, fb),
            (xa, ey, fa),
        ];
        for (lx, ly, f) in corners {
            v.extend_from_slice(&[
                cx + lx,
                cy + ly,
                lx,
                ly,
                c[0],
                c[1],
                c[2],
                c[3] * f,
                hw,
                hh,
                r,
                soft,
            ]);
        }
    }
}

/// 그림표: 거리 그림을 문턱값으로 자른다 (문턱이 낮을수록 굵다 = 테두리)
fn push_icon(v: &mut Vec<f32>, m: &IconMark) {
    let [u0, v0, u1, v1] = m.icon.uv();
    let mut one = |color: Rgba, threshold: f32| {
        let h = m.size * 0.5;
        let corners = [
            (-h, -h, u0, v0),
            (h, -h, u1, v0),
            (-h, h, u0, v1),
            (h, -h, u1, v0),
            (h, h, u1, v1),
            (-h, h, u0, v1),
        ];
        for (lx, ly, u, w) in corners {
            v.extend_from_slice(&[
                m.x + lx,
                m.y + ly,
                u,
                w,
                color[0],
                color[1],
                color[2],
                color[3],
                -1.0,
                threshold,
                0.0,
                0.0,
            ]);
        }
    };
    if let Some((oc, width)) = m.outline {
        // 화면 px → 칸 px → 거리 값
        let cell_px = width * icons::CELL as f32 / m.size.max(1.0);
        one(oc, (0.5 - cell_px / (icons::SPREAD * 2.0)).max(0.04));
    }
    one(m.color, 0.5);
}

fn push_panel(v: &mut Vec<f32>, p: &Panel) {
    if p.shadow > 0.0 {
        let blur = 14.0;
        push_round(
            v,
            p.x,
            p.y + 5.0,
            p.width,
            p.height,
            p.radius + 4.0,
            blur,
            [0.0, 0.0, 0.0, 0.45 * p.shadow * p.color[3].min(1.0)],
        );
    }
    if p.radius > 0.0 || p.border.is_some() || p.fade.is_some() {
        let fade = p.fade.unwrap_or([1.0; 3]);
        push_round_fade(v, p.x, p.y, p.width, p.height, p.radius, 1.0, p.color, fade);
    } else {
        push_quad(v, p.x, p.y, p.width, p.height, None, p.color);
    }
    if let Some((bc, bw)) = p.border {
        // 테두리는 고리로 (속이 비쳐도 테두리 색이 안을 채우지 않게): 흐림 자리에 음수 두께
        push_round(v, p.x, p.y, p.width, p.height, p.radius, -bw, bc);
    }
}

/// 네 귀퉁이(왼위, 오위, 왼아래, 오아래)로 사각형 (돌아간 것도)
fn push_corners(v: &mut Vec<f32>, p: [(f32, f32); 4], uv: [(f32, f32); 4], c: [Rgba; 4]) {
    for i in [0, 1, 2, 1, 3, 2] {
        let ((x, y), (u, w), k) = (p[i], uv[i], c[i]);
        v.extend_from_slice(&[x, y, u, w, k[0], k[1], k[2], k[3], 0.0, 0.0, 0.0, 0.0]);
    }
}

/// 지도: 셰이더가 uv ≥ 5이면 지도 그림 (uv - 10)을 읽고, 색 rg에 담은 귀퉁이 좌표(-1~1)로 둥글게 자른다.
/// 테두리와 그늘은 지도보다 조금 큰 점으로 먼저 그린다.
fn push_map(v: &mut Vec<f32>, m: &MapView) {
    if m.round {
        let ring = Shape {
            kind: ShapeKind::Dot,
            x: m.x,
            y: m.y + 2.0,
            size: m.half_w + 6.0,
            direction: (0.0, -1.0),
            color: [0.0, 0.0, 0.0, 0.35 * m.alpha],
        };
        push_shape(v, &ring);
        push_shape(
            v,
            &Shape {
                y: m.y,
                size: m.half_w + 3.0,
                color: [0.08, 0.09, 0.11, 0.9 * m.alpha],
                ..ring
            },
        );
    } else {
        push_quad(
            v,
            m.x - m.half_w - 3.0,
            m.y - m.half_h - 3.0,
            m.half_w * 2.0 + 6.0,
            m.half_h * 2.0 + 6.0,
            None,
            [0.08, 0.09, 0.11, 0.9 * m.alpha],
        );
    }
    let (s, c) = m.yaw.sin_cos();
    let local = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)];
    let mut p = [(0.0, 0.0); 4];
    let mut uv = [(0.0, 0.0); 4];
    let mut col = [[0.0; 4]; 4];
    for (i, (lx, ly)) in local.iter().enumerate() {
        let (dx, dy) = (lx * m.half_w, ly * m.half_h);
        p[i] = (m.x + dx, m.y + dy);
        // 화면 → 월드: yaw만큼 돌린다
        let wx = m.world.0 + (dx * c + dy * s) * m.meters_per_px;
        let wz = m.world.1 + (-dx * s + dy * c) * m.meters_per_px;
        let size = m.map_half * 2.0;
        uv[i] = (
            10.0 + (wx + m.map_half) / size,
            10.0 + (wz + m.map_half) / size,
        );
        col[i] = [*lx, *ly, if m.round { 1.0 } else { 0.0 }, m.alpha];
    }
    push_corners(v, p, uv, col);
}

/// 점·화살표: uv.x < -5이면 모양 (uv.x + 20, uv.y는 모양 안 좌표 -1~1, 화살표는 uv.y에 10을 더한다)
fn push_shape(v: &mut Vec<f32>, s: &Shape) {
    let (dx, dy) = s.direction;
    let len = (dx * dx + dy * dy).sqrt().max(1e-6);
    let (fx, fy) = (dx / len, dy / len);
    // 모양의 위(-y)가 direction, 오른쪽(+x)은 그에 수직
    let (rx, ry) = (-fy, fx);
    let local = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)];
    let (shift, ring) = match s.kind {
        ShapeKind::Dot => (0.0, 0.0),
        ShapeKind::Arrow => (10.0, 0.0),
        ShapeKind::Diamond => (30.0, 0.0),
        ShapeKind::Ring(t) => (50.0, t.clamp(0.01, 1.0)),
    };
    let mut p = [(0.0, 0.0); 4];
    let mut uv = [(0.0, 0.0); 4];
    for (i, (lx, ly)) in local.iter().enumerate() {
        let x = s.x + s.size * (lx * rx - ly * fx);
        let y = s.y + s.size * (lx * ry - ly * fy);
        p[i] = (x, y);
        uv[i] = (lx - 20.0, ly + shift);
    }
    let start = v.len();
    push_corners(v, p, uv, [s.color; 4]);
    // 고리 두께는 둥근 상자 값의 두 번째 자리에 (첫 값이 0이라 둥근 상자로 읽히지 않는다)
    for k in 0..6 {
        v[start + k * UI_FLOATS + 9] = ring;
    }
}

fn create_ui_vertex_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ui vertices"),
        size: (capacity.max(6) * UI_FLOATS * 4) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn create_ui(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    sample_count: u32,
    world_samples: u32,
) -> UiResources {
    let screen = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ui screen"),
        size: 16,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let atlas = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("glyph atlas"),
        size: wgpu::Extent3d {
            width: text::ATLAS_SIZE,
            height: text::ATLAS_SIZE,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("glyph sampler"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("ui"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 4,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });
    let map = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("map image"),
        size: wgpu::Extent3d {
            width: MAP_SIZE,
            height: MAP_SIZE,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let map_view = map.create_view(&wgpu::TextureViewDescriptor::default());
    let map_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("map sampler"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        ..Default::default()
    });
    let atlas_view = atlas.create_view(&wgpu::TextureViewDescriptor::default());
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("ui"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: screen.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&atlas_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(&map_view),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::Sampler(&map_sampler),
            },
        ],
    });
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("ui"),
        source: wgpu::ShaderSource::Wgsl(include_str!("ui.wgsl").into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("ui"),
        bind_group_layouts: &[&layout],
        push_constant_ranges: &[],
    });
    const ATTRS: [wgpu::VertexAttribute; 4] =
        wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4, 3 => Float32x4];
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("ui"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_ui"),
            compilation_options: Default::default(),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: (UI_FLOATS * 4) as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &ATTRS,
            }],
        },
        primitive: wgpu::PrimitiveState::default(),
        // 3D 패스 안에서 그리므로 깊이 형식은 맞추되, 깊이 검사·기록은 하지 않는다
        depth_stencil: None,
        multisample: wgpu::MultisampleState {
            count: sample_count,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_ui"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview: None,
        cache: None,
    });
    let world_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("ui world text"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_world"),
            compilation_options: Default::default(),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: (UI_FLOATS * 4) as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &ATTRS,
            }],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: false,
            depth_compare: wgpu::CompareFunction::LessEqual,
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: world_samples,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_ui"),
            compilation_options: Default::default(),
            // 색만 쓰고 거리 버퍼(두 번째)는 건드리지 않는다
            targets: &[
                Some(wgpu::ColorTargetState {
                    format: post::HDR_FORMAT,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                }),
                Some(wgpu::ColorTargetState {
                    format: post::GBUF_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::empty(),
                }),
            ],
        }),
        multiview: None,
        cache: None,
    });
    UiResources {
        pipeline,
        bind,
        screen,
        atlas,
        map,
        vertices: create_ui_vertex_buffer(device, 1024),
        vertex_capacity: 1024,
        vertex_count: 0,
        world_pipeline,
        world_vertices: create_ui_vertex_buffer(device, 1024),
        world_capacity: 1024,
        world_count: 0,
    }
}

fn material_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2Array,
            multisampled: false,
        },
        count: None,
    }
}

/// 재질 텍스처 배열을 만들고 모든 칸을 `fill` 색으로 채운다
fn create_material_array(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    srgb: bool,
    fill: [u8; 4],
) -> wgpu::Texture {
    let size = material::TEXTURE_SIZE;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: material::MAX_MATERIALS,
        },
        mip_level_count: material::mip_count(size),
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: if srgb {
            wgpu::TextureFormat::Rgba8UnormSrgb
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        },
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let plain: Vec<u8> = fill.repeat((size * size) as usize);
    for layer in 0..material::MAX_MATERIALS {
        write_material_layer(queue, &texture, layer, plain.clone());
    }
    texture
}

/// 한 칸에 그림과 작은 그림들(밉맵)을 쓴다
fn write_material_layer(queue: &wgpu::Queue, texture: &wgpu::Texture, layer: u32, rgba: Vec<u8>) {
    let mut size = material::TEXTURE_SIZE;
    let mut level = rgba;
    for mip in 0..material::mip_count(material::TEXTURE_SIZE) {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: mip,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: 0,
                    z: layer,
                },
                aspect: wgpu::TextureAspect::All,
            },
            &level,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size * 4),
                rows_per_image: Some(size),
            },
            wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
        );
        if size > 1 {
            level = material::half(&level, size);
            size /= 2;
        }
    }
}

fn create_bone_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("bones"),
        size: (capacity * 16 * 4) as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn globals_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    globals: &wgpu::Buffer,
    bones: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("globals"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: bones.as_entire_binding(),
            },
        ],
    })
}

fn create_instance_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("instances"),
        size: (capacity * INSTANCE_FLOATS * 4) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn create_image_texture(device: &wgpu::Device, width: u32, height: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("image"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: IMAGE_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

fn create_depth(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    sample_count: u32,
) -> wgpu::TextureView {
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let texture = |label: &str, format: wgpu::TextureFormat| {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size,
                mip_level_count: 1,
                sample_count,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default())
    };
    texture("depth", DEPTH_FORMAT)
}

pub(crate) fn f32_bytes(v: &[f32]) -> &[u8] {
    // f32는 패딩이 없는 4바이트 값이므로 바이트로 보는 것이 안전하다.
    unsafe { std::slice::from_raw_parts(v.as_ptr().cast::<u8>(), std::mem::size_of_val(v)) }
}

fn u32_bytes(v: &[u32]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(v.as_ptr().cast::<u8>(), std::mem::size_of_val(v)) }
}
