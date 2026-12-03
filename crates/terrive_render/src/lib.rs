//! 렌더링. wgpu는 이 크레이트 밖으로 노출하지 않는다.
//! 창 쪽은 표준 인터페이스(raw-window-handle)만 요구하므로 특정 창 라이브러리에 묶이지 않는다.

mod mesh;

use std::error::Error;

use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use terrive_math::{Mat4, Vec3};
use wgpu::util::DeviceExt;

pub use mesh::MeshData;

pub type Result<T> = std::result::Result<T, Box<dyn Error>>;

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
}

pub struct Scene<'a> {
    pub camera: Camera,
    pub lighting: Lighting,
    pub draws: &'a [Draw],
}

const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const GLOBALS_FLOATS: usize = 16 * 2 + 4 * 9;
const INSTANCE_FLOATS: usize = 16 + 4;
const OUTLINE_WIDTH: f32 = 0.0022;
const NEAR: f32 = 0.1;
const FAR: f32 = 800.0;

const MESH_ATTRS: [wgpu::VertexAttribute; 3] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3];
const INSTANCE_ATTRS: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
    3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4
];

struct GpuMesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
}

pub struct Renderer {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    sample_count: u32,
    depth_view: wgpu::TextureView,
    msaa_view: Option<wgpu::TextureView>,
    globals: wgpu::Buffer,
    globals_bind: wgpu::BindGroup,
    sky_pipeline: wgpu::RenderPipeline,
    main_pipeline: wgpu::RenderPipeline,
    outline_pipeline: wgpu::RenderPipeline,
    instances: wgpu::Buffer,
    instance_capacity: usize,
    meshes: Vec<GpuMesh>,
}

impl Renderer {
    pub fn new<W>(target: W, width: u32, height: u32) -> Result<Self>
    where
        W: HasWindowHandle + HasDisplayHandle + Send + Sync + 'static,
    {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let surface = instance.create_surface(target)?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))?;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))?;
        let config = surface
            .get_default_config(&adapter, width.max(1), height.max(1))
            .ok_or("이 그래픽 장치는 창 출력을 지원하지 않습니다")?;
        surface.configure(&device, &config);

        let sample_count = if adapter
            .get_texture_format_features(config.format)
            .flags
            .sample_count_supported(4)
        {
            4
        } else {
            1
        };

        let info = adapter.get_info();
        println!(
            "[render] {} ({:?}), {:?}, MSAA x{sample_count}",
            info.name, info.backend, config.format
        );

        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: (GLOBALS_FLOATS * 4) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globals"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let globals_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globals"),
            layout: &bind_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("toon"),
            bind_group_layouts: &[&bind_layout],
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
                    targets: &[Some(wgpu::ColorTargetState {
                        format: config.format,
                        blend: Some(wgpu::BlendState::REPLACE),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview: None,
                cache: None,
            })
        };

        let both = [mesh_layout, instance_layout];
        let sky_pipeline = make(
            "sky",
            "vs_sky",
            "fs_sky",
            &[],
            None,
            false,
            wgpu::CompareFunction::Always,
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

        let instance_capacity = 1024;
        let instances = create_instance_buffer(&device, instance_capacity);
        let (depth_view, msaa_view) = create_targets(&device, &config, sample_count);

        Ok(Self {
            surface,
            device,
            queue,
            config,
            sample_count,
            depth_view,
            msaa_view,
            globals,
            globals_bind,
            sky_pipeline,
            main_pipeline,
            outline_pipeline,
            instances,
            instance_capacity,
            meshes: Vec::new(),
        })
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
        self.meshes.push(GpuMesh {
            vertices,
            indices,
            index_count: data.indices.len() as u32,
        });
        MeshId(self.meshes.len() - 1)
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return; // 최소화
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
        let (depth, msaa) = create_targets(&self.device, &self.config, self.sample_count);
        self.depth_view = depth;
        self.msaa_view = msaa;
    }

    pub fn aspect(&self) -> f32 {
        self.config.width as f32 / self.config.height.max(1) as f32
    }

    pub fn render(&mut self, scene: &Scene) -> Result<()> {
        let frame = match self.surface.get_current_texture() {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.device, &self.config);
                return Ok(());
            }
            Err(wgpu::SurfaceError::Timeout) => return Ok(()),
            Err(e) => return Err(e.into()),
        };

        self.write_globals(scene);
        self.write_instances(scene.draws);

        let frame_view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let (color_view, resolve) = match &self.msaa_view {
            Some(msaa) => (msaa, Some(&frame_view)),
            None => (&frame_view, None),
        };

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("world"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color_view,
                    resolve_target: resolve,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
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

            pass.set_pipeline(&self.sky_pipeline);
            pass.draw(0..3, 0..1);

            pass.set_vertex_buffer(1, self.instances.slice(..));
            pass.set_pipeline(&self.main_pipeline);
            for (i, d) in scene.draws.iter().enumerate() {
                let m = &self.meshes[d.mesh.0];
                pass.set_vertex_buffer(0, m.vertices.slice(..));
                pass.set_index_buffer(m.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..m.index_count, 0, i as u32..i as u32 + 1);
            }

            pass.set_pipeline(&self.outline_pipeline);
            for (i, d) in scene.draws.iter().enumerate().filter(|(_, d)| d.outline) {
                let m = &self.meshes[d.mesh.0];
                pass.set_vertex_buffer(0, m.vertices.slice(..));
                pass.set_index_buffer(m.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..m.index_count, 0, i as u32..i as u32 + 1);
            }
        }
        self.queue.submit([encoder.finish()]);
        frame.present();
        Ok(())
    }

    fn write_globals(&self, scene: &Scene) {
        let cam = &scene.camera;
        let l = &scene.lighting;
        let view = Mat4::look_at_rh(cam.position, cam.target, Vec3::Y);
        let proj = Mat4::perspective_rh(cam.fov_y, self.aspect(), NEAR, FAR);
        let view_proj = proj * view;
        let inv = view_proj.inverse().unwrap_or(Mat4::IDENTITY);
        let sun = l.sun_dir.normalize();
        let rgb = |c: Rgb| [c[0], c[1], c[2], 1.0];

        let mut g = Vec::with_capacity(GLOBALS_FLOATS);
        g.extend_from_slice(&view_proj.to_flat());
        g.extend_from_slice(&inv.to_flat());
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
            0.0,
        ]);
        g.extend_from_slice(&rgb(l.outline_color));
        debug_assert_eq!(g.len(), GLOBALS_FLOATS);
        self.queue.write_buffer(&self.globals, 0, f32_bytes(&g));
    }

    fn write_instances(&mut self, draws: &[Draw]) {
        if draws.len() > self.instance_capacity {
            self.instance_capacity = draws.len().next_power_of_two();
            self.instances = create_instance_buffer(&self.device, self.instance_capacity);
        }
        let mut data = Vec::with_capacity(draws.len() * INSTANCE_FLOATS);
        for d in draws {
            data.extend_from_slice(&d.transform.to_flat());
            data.extend_from_slice(&[d.color[0], d.color[1], d.color[2], 1.0]);
        }
        if !data.is_empty() {
            self.queue
                .write_buffer(&self.instances, 0, f32_bytes(&data));
        }
    }
}

fn create_instance_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("instances"),
        size: (capacity * INSTANCE_FLOATS * 4) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn create_targets(
    device: &wgpu::Device,
    config: &wgpu::SurfaceConfiguration,
    sample_count: u32,
) -> (wgpu::TextureView, Option<wgpu::TextureView>) {
    let size = wgpu::Extent3d {
        width: config.width,
        height: config.height,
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
    let depth = texture("depth", DEPTH_FORMAT);
    let msaa = (sample_count > 1).then(|| texture("msaa color", config.format));
    (depth, msaa)
}

fn f32_bytes(v: &[f32]) -> &[u8] {
    // f32는 패딩이 없는 4바이트 값이므로 바이트로 보는 것이 안전하다.
    unsafe { std::slice::from_raw_parts(v.as_ptr().cast::<u8>(), std::mem::size_of_val(v)) }
}

fn u32_bytes(v: &[u32]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(v.as_ptr().cast::<u8>(), std::mem::size_of_val(v)) }
}
