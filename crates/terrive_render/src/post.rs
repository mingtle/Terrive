//! 후처리: 장면을 HDR(1보다 밝은 빛도 담는) 그림에 그린 뒤,
//! 구석 그늘(SSAO), 햇살 줄기, 먼 곳 흐림(피사계 심도), 밝은 곳 번짐(블룸)을 더하고
//! 톤 커브·색 보정을 거쳐 화면에 낸다.
//!
//! 장면을 그릴 때 화소마다 법선과 카메라까지 거리도 함께 적어 둔다 (gbuf).

pub(crate) const HDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// 장면과 함께 적는 법선(xyz)·거리(w)
pub(crate) const GBUF_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// 하늘 화소의 거리
pub(crate) const SKY_DISTANCE: f32 = 10000.0;
/// 블룸 단계 수 (반씩 줄어드는 그림)
const BLOOM_LEVELS: usize = 6;
/// 후처리 설정 버퍼 크기 (post.wgsl의 Params)
const PARAMS_SIZE: u64 = 224;

/// 후처리 설정 (Lighting에서 온다)
#[derive(Debug, Clone, Copy)]
pub struct PostSettings {
    /// 이보다 밝은 곳이 번진다
    pub bloom_threshold: f32,
    pub bloom_strength: f32,
    pub exposure: f32,
    pub saturation: f32,
    pub vignette: f32,
    pub contrast: f32,
    /// 밝은 곳 노랗게·어두운 곳 푸르게 (0 없음 ~ 1)
    pub warmth: f32,
    /// 구석·틈이 어두워지는 정도 (0 없음 ~ 1)
    pub ambient_occlusion: f32,
    /// 먼 곳이 흐려지는 정도 (0 없음 ~ 1)
    pub depth_of_field: f32,
    /// 해 쪽으로 뻗는 햇살 줄기 세기 (0 없음 ~ 1)
    pub sun_rays: f32,
}

/// 후처리에 필요한 카메라와 해 정보 (매 프레임)
pub(crate) struct FrameView {
    pub view_proj: terrive_math::Mat4,
    pub inv_view_proj: terrive_math::Mat4,
    pub camera: terrive_math::Vec3,
    /// 초점 거리 (카메라가 바라보는 곳까지)
    pub focus: f32,
    /// 해의 화면 위치 (0~1)와 보이는 정도
    pub sun_uv: [f32; 2],
    pub sun_visible: f32,
    pub sun_color: [f32; 3],
}

impl Default for PostSettings {
    fn default() -> Self {
        Self {
            bloom_threshold: 1.3,
            bloom_strength: 0.4,
            exposure: 0.88,
            // 실사에 가깝게: 채도·대비는 톤 곡선에 맡기고 색 분리·비네트는 아주 살짝만
            saturation: 1.0,
            vignette: 0.08,
            contrast: 1.0,
            warmth: 0.15,
            ambient_occlusion: 0.7,
            depth_of_field: 0.5,
            sun_rays: 0.0,
        }
    }
}

struct Target {
    view: wgpu::TextureView,
}

pub(crate) struct Post {
    /// 장면을 그리는 곳 (MSAA면 여러 표본, 아니면 hdr 그 자체)
    pub scene_msaa: Option<wgpu::TextureView>,
    pub hdr: wgpu::TextureView,
    /// 법선·거리 (MSAA면 여러 표본, 아니면 gbuf 그 자체)
    pub gbuf_msaa: Option<wgpu::TextureView>,
    pub gbuf: wgpu::TextureView,
    t: Targets,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    params: wgpu::Buffer,
    bright: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    up: wgpu::RenderPipeline,
    ao: wgpu::RenderPipeline,
    ao_blur: wgpu::RenderPipeline,
    blur: wgpu::RenderPipeline,
    rays: wgpu::RenderPipeline,
    finish: wgpu::RenderPipeline,
}

impl Post {
    pub fn new(
        device: &wgpu::Device,
        out_format: wgpu::TextureFormat,
        width: u32,
        height: u32,
        sample_count: u32,
    ) -> Post {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("post"),
            source: wgpu::ShaderSource::Wgsl(include_str!("post.wgsl").into()),
        });
        let tex_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("post"),
            entries: &[
                tex_entry(0),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                tex_entry(3),
                tex_entry(4),
                tex_entry(5),
                tex_entry(6),
                tex_entry(7),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("post"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let make = |label: &str, fs: &str, format, blend| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_full"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview: None,
                cache: None,
            })
        };
        let add = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent::REPLACE,
        };
        let bright = make("bloom bright", "fs_bright", HDR_FORMAT, None);
        let down = make("bloom down", "fs_down", HDR_FORMAT, None);
        let up = make("bloom up", "fs_up", HDR_FORMAT, Some(add));
        let ao = make("ao", "fs_ao", HDR_FORMAT, None);
        let ao_blur = make("ao blur", "fs_ao_blur", HDR_FORMAT, None);
        let blur = make("dof blur", "fs_blur", HDR_FORMAT, None);
        let rays = make("sun rays", "fs_rays", HDR_FORMAT, None);
        let finish = make("post final", "fs_final", out_format, None);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("post"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("post params"),
            size: PARAMS_SIZE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let t = targets(
            device,
            &layout,
            &sampler,
            &params,
            width,
            height,
            sample_count,
        );
        Post {
            scene_msaa: t.scene_msaa.clone(),
            hdr: t.hdr.clone(),
            gbuf_msaa: t.gbuf_msaa.clone(),
            gbuf: t.gbuf.clone(),
            t,
            layout,
            sampler,
            params,
            bright,
            down,
            up,
            ao,
            ao_blur,
            blur,
            rays,
            finish,
        }
    }

    pub fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32, sample_count: u32) {
        let t = targets(
            device,
            &self.layout,
            &self.sampler,
            &self.params,
            width,
            height,
            sample_count,
        );
        self.scene_msaa = t.scene_msaa.clone();
        self.hdr = t.hdr.clone();
        self.gbuf_msaa = t.gbuf_msaa.clone();
        self.gbuf = t.gbuf.clone();
        self.t = t;
    }

    pub fn write_params(
        &self,
        queue: &wgpu::Queue,
        s: &PostSettings,
        f: &FrameView,
        [brightness, sharpness]: [f32; 2],
    ) {
        let mut v = Vec::with_capacity(PARAMS_SIZE as usize / 4);
        v.extend_from_slice(&[
            s.bloom_threshold,
            0.5,
            s.bloom_strength,
            s.exposure,
            s.saturation,
            s.vignette,
            s.contrast,
            s.warmth,
        ]);
        v.extend_from_slice(&f.view_proj.to_flat());
        v.extend_from_slice(&f.inv_view_proj.to_flat());
        v.extend_from_slice(&[f.camera.x, f.camera.y, f.camera.z, f.focus]);
        v.extend_from_slice(&[
            s.ambient_occlusion.clamp(0.0, 1.0),
            s.depth_of_field.clamp(0.0, 1.0),
            s.sun_rays.max(0.0),
            sharpness.clamp(0.0, 1.0),
        ]);
        v.extend_from_slice(&[
            f.sun_uv[0],
            f.sun_uv[1],
            f.sun_visible,
            brightness.clamp(0.5, 2.0),
        ]);
        v.extend_from_slice(&[f.sun_color[0], f.sun_color[1], f.sun_color[2], 0.0]);
        debug_assert_eq!(v.len() * 4, PARAMS_SIZE as usize);
        queue.write_buffer(&self.params, 0, crate::f32_bytes(&v));
    }

    /// 구석 그늘, 흐린 장면, 햇살 줄기를 그린다 (장면과 gbuf가 다 그려진 뒤)
    pub fn effects(&self, encoder: &mut wgpu::CommandEncoder, s: &PostSettings) -> u32 {
        let t = &self.t;
        let mut calls = 0;
        if s.ambient_occlusion > 0.0 {
            full_pass(encoder, &t.ao_raw, &self.ao, &t.read_gbuf, "ao");
            full_pass(encoder, &t.ao, &self.ao_blur, &t.read_ao_raw, "ao blur");
            calls += 2;
        }
        if s.depth_of_field > 0.0 {
            full_pass(encoder, &t.blurred, &self.blur, &t.read_hdr_plain, "dof");
            calls += 1;
        }
        if s.sun_rays > 0.0 {
            full_pass(encoder, &t.rays, &self.rays, &t.read_gbuf, "sun rays");
            calls += 1;
        }
        calls
    }

    /// 블룸 단계들을 그린다 (장면이 hdr에 다 그려진 뒤)
    pub fn bloom(&self, encoder: &mut wgpu::CommandEncoder) -> u32 {
        let t = &self.t;
        let pass = |encoder: &mut wgpu::CommandEncoder,
                    target: &wgpu::TextureView,
                    pipeline: &wgpu::RenderPipeline,
                    read: &wgpu::BindGroup,
                    load: wgpu::LoadOp<wgpu::Color>| {
            draw_pass(encoder, target, pipeline, read, load, "bloom");
        };
        let clear = wgpu::LoadOp::Clear(wgpu::Color::BLACK);
        pass(encoder, &t.mips[0].view, &self.bright, &t.reads[0], clear);
        for i in 1..t.mips.len() {
            pass(encoder, &t.mips[i].view, &self.down, &t.reads[i], clear);
        }
        for i in (0..t.mips.len() - 1).rev() {
            pass(
                encoder,
                &t.mips[i].view,
                &self.up,
                &t.reads[i + 2],
                wgpu::LoadOp::Load,
            );
        }
        (t.mips.len() * 2) as u32
    }

    /// 톤 커브·색 보정을 거쳐 화면 쪽 패스에 그린다
    pub fn finish<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>) {
        pass.set_pipeline(&self.finish);
        pass.set_bind_group(0, &self.t.final_read, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn draw_pass(
    encoder: &mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
    pipeline: &wgpu::RenderPipeline,
    read: &wgpu::BindGroup,
    load: wgpu::LoadOp<wgpu::Color>,
    label: &str,
) {
    let mut p = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            resolve_target: None,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
    });
    p.set_pipeline(pipeline);
    p.set_bind_group(0, read, &[]);
    p.draw(0..3, 0..1);
}

fn full_pass(
    encoder: &mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
    pipeline: &wgpu::RenderPipeline,
    read: &wgpu::BindGroup,
    label: &str,
) {
    draw_pass(
        encoder,
        target,
        pipeline,
        read,
        wgpu::LoadOp::Clear(wgpu::Color::WHITE),
        label,
    );
}

struct Targets {
    scene_msaa: Option<wgpu::TextureView>,
    hdr: wgpu::TextureView,
    gbuf_msaa: Option<wgpu::TextureView>,
    gbuf: wgpu::TextureView,
    mips: Vec<Target>,
    /// 반 크기 그림들
    ao_raw: wgpu::TextureView,
    ao: wgpu::TextureView,
    blurred: wgpu::TextureView,
    rays: wgpu::TextureView,
    /// 각 그림을 원본으로 읽는 블룸 묶음: [hdr, mip0, mip1, ...]
    reads: Vec<wgpu::BindGroup>,
    read_gbuf: wgpu::BindGroup,
    read_ao_raw: wgpu::BindGroup,
    read_hdr_plain: wgpu::BindGroup,
    final_read: wgpu::BindGroup,
}

fn targets(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    params: &wgpu::Buffer,
    width: u32,
    height: u32,
    sample_count: u32,
) -> Targets {
    let texture = |label: &str, w: u32, h: u32, samples: u32, usage| {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: w.max(1),
                    height: h.max(1),
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format: HDR_FORMAT,
                usage,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default())
    };
    let readable = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
    let msaa = |label| {
        (sample_count > 1).then(|| {
            texture(
                label,
                width,
                height,
                sample_count,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
            )
        })
    };
    let scene_msaa = msaa("hdr msaa");
    let hdr = texture("hdr", width, height, 1, readable);
    let gbuf_msaa = msaa("gbuf msaa");
    let gbuf = texture("gbuf", width, height, 1, readable);
    let (hw, hh) = ((width / 2).max(1), (height / 2).max(1));
    let ao_raw = texture("ao raw", hw, hh, 1, readable);
    let ao = texture("ao", hw, hh, 1, readable);
    let blurred = texture("dof", hw, hh, 1, readable);
    let rays = texture("rays", hw, hh, 1, readable);
    let mut mips = Vec::new();
    let (mut w, mut h) = (width / 2, height / 2);
    while mips.len() < BLOOM_LEVELS && w >= 4 && h >= 4 {
        mips.push(Target {
            view: texture("bloom", w, h, 1, readable),
        });
        w /= 2;
        h /= 2;
    }
    if mips.is_empty() {
        mips.push(Target {
            view: texture("bloom", 1, 1, 1, readable),
        });
    }
    // 묶음의 그림 칸: 0 원본, 3 블룸, 4 gbuf, 5 그늘, 6 흐린 장면, 7 햇살.
    // 쓰지 않는 칸에는 빈 그림 (그리는 대상과 같은 그림을 읽으면 안 되므로).
    let unused = texture("unused", 1, 1, 1, wgpu::TextureUsages::TEXTURE_BINDING);
    let read = |views: [&wgpu::TextureView; 6]| {
        let [src, bloom, gbuf, ao, blurred, rays] = views;
        let tex = |binding, view| wgpu::BindGroupEntry {
            binding,
            resource: wgpu::BindingResource::TextureView(view),
        };
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("post read"),
            layout,
            entries: &[
                tex(0, src),
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: params.as_entire_binding(),
                },
                tex(3, bloom),
                tex(4, gbuf),
                tex(5, ao),
                tex(6, blurred),
                tex(7, rays),
            ],
        })
    };
    let u = &unused;
    let mut reads = vec![read([&hdr, u, u, u, u, u])];
    for m in &mips {
        reads.push(read([&m.view, u, u, u, u, u]));
    }
    let read_gbuf = read([&gbuf, u, u, u, u, u]);
    let read_ao_raw = read([&ao_raw, u, &gbuf, u, u, u]);
    let read_hdr_plain = read([&hdr, u, u, u, u, u]);
    let final_read = read([&hdr, &mips[0].view, &gbuf, &ao, &blurred, &rays]);
    Targets {
        scene_msaa,
        hdr,
        gbuf_msaa,
        gbuf,
        mips,
        ao_raw,
        ao,
        blurred,
        rays,
        reads,
        read_gbuf,
        read_ao_raw,
        read_hdr_plain,
        final_read,
    }
}
