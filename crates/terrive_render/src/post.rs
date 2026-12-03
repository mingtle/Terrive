//! 후처리: 장면을 HDR(1보다 밝은 빛도 담는) 그림에 그린 뒤,
//! 밝은 곳을 번지게(블룸) 하고 톤 커브·색 보정을 거쳐 화면에 낸다.

pub(crate) const HDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// 블룸 단계 수 (반씩 줄어드는 그림)
const BLOOM_LEVELS: usize = 6;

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
}

impl Default for PostSettings {
    fn default() -> Self {
        Self {
            bloom_threshold: 1.3,
            bloom_strength: 0.4,
            exposure: 0.88,
            saturation: 1.15,
            vignette: 0.2,
            contrast: 1.08,
            warmth: 0.4,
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
    mips: Vec<Target>,
    /// 각 그림을 원본으로 읽는 묶음: [hdr, mip0, mip1, ...]
    reads: Vec<wgpu::BindGroup>,
    final_read: wgpu::BindGroup,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    params: wgpu::Buffer,
    bright: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    up: wgpu::RenderPipeline,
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
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let (scene_msaa, hdr, mips, reads, final_read) = targets(
            device,
            &layout,
            &sampler,
            &params,
            width,
            height,
            sample_count,
        );
        Post {
            scene_msaa,
            hdr,
            mips,
            reads,
            final_read,
            layout,
            sampler,
            params,
            bright,
            down,
            up,
            finish,
        }
    }

    pub fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32, sample_count: u32) {
        let (scene_msaa, hdr, mips, reads, final_read) = targets(
            device,
            &self.layout,
            &self.sampler,
            &self.params,
            width,
            height,
            sample_count,
        );
        self.scene_msaa = scene_msaa;
        self.hdr = hdr;
        self.mips = mips;
        self.reads = reads;
        self.final_read = final_read;
    }

    pub fn write_params(&self, queue: &wgpu::Queue, s: &PostSettings) {
        let v = [
            s.bloom_threshold,
            0.5,
            s.bloom_strength,
            s.exposure,
            s.saturation,
            s.vignette,
            s.contrast,
            s.warmth,
        ];
        queue.write_buffer(&self.params, 0, crate::f32_bytes(&v));
    }

    /// 블룸 단계들을 그린다 (장면이 hdr에 다 그려진 뒤)
    pub fn bloom(&self, encoder: &mut wgpu::CommandEncoder) -> u32 {
        let pass = |encoder: &mut wgpu::CommandEncoder,
                    target: &wgpu::TextureView,
                    pipeline: &wgpu::RenderPipeline,
                    read: &wgpu::BindGroup,
                    load: wgpu::LoadOp<wgpu::Color>| {
            let mut p = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("bloom"),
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
        };
        let clear = wgpu::LoadOp::Clear(wgpu::Color::BLACK);
        pass(
            encoder,
            &self.mips[0].view,
            &self.bright,
            &self.reads[0],
            clear,
        );
        for i in 1..self.mips.len() {
            pass(
                encoder,
                &self.mips[i].view,
                &self.down,
                &self.reads[i],
                clear,
            );
        }
        for i in (0..self.mips.len() - 1).rev() {
            pass(
                encoder,
                &self.mips[i].view,
                &self.up,
                &self.reads[i + 2],
                wgpu::LoadOp::Load,
            );
        }
        (self.mips.len() * 2) as u32
    }

    /// 톤 커브·색 보정을 거쳐 화면 쪽 패스에 그린다
    pub fn finish<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>) {
        pass.set_pipeline(&self.finish);
        pass.set_bind_group(0, &self.final_read, &[]);
        pass.draw(0..3, 0..1);
    }
}

type Targets = (
    Option<wgpu::TextureView>,
    wgpu::TextureView,
    Vec<Target>,
    Vec<wgpu::BindGroup>,
    wgpu::BindGroup,
);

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
    let scene_msaa = (sample_count > 1).then(|| {
        texture(
            "hdr msaa",
            width,
            height,
            sample_count,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
        )
    });
    let hdr = texture("hdr", width, height, 1, readable);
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
    let read = |src: &wgpu::TextureView, second: &wgpu::TextureView| {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("post read"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(src),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(second),
                },
            ],
        })
    };
    // 블룸 단계에서는 두 번째 그림을 쓰지 않는다 (그리는 대상과 겹치면 안 되므로 빈 그림)
    let unused = texture("unused", 1, 1, 1, wgpu::TextureUsages::TEXTURE_BINDING);
    let mut reads = vec![read(&hdr, &unused)];
    for m in &mips {
        reads.push(read(&m.view, &unused));
    }
    let final_read = read(&hdr, &mips[0].view);
    (scene_msaa, hdr, mips, reads, final_read)
}
