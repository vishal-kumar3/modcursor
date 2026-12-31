use anyhow::{bail, Context, Result};
use std::borrow::Cow;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

struct Target {
    _color: wgpu::Texture,
    color_view: wgpu::TextureView,
    _depth: wgpu::Texture,
    depth_view: wgpu::TextureView,
    readback: wgpu::Buffer,
    padded_row_bytes: u32,
    size: u32,
}

pub struct Gpu {
    _instance: wgpu::Instance,
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    target: Option<Target>,
    errors: Arc<Mutex<Option<String>>>,
    adapter_name: String,
    backend: wgpu::Backend,
}

impl Gpu {
    pub fn new(texture: &super::asset::Texture) -> Result<Self> {
        pollster::block_on(Self::new_async(texture))
    }

    async fn new_async(texture: &super::asset::Texture) -> Result<Self> {
        let instance = wgpu::Instance::new(
            wgpu::InstanceDescriptor {
                backends: wgpu::Backends::VULKAN | wgpu::Backends::DX12 | wgpu::Backends::GL,
                ..wgpu::InstanceDescriptor::new_without_display_handle()
            }
            .with_env(),
        );
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                force_fallback_adapter: false,
                compatible_surface: None,
                ..Default::default()
            })
            .await
            .context("no usable headless GPU adapter (Vulkan, DirectX 12 or GL); try running without --model")?;
        let info = adapter.get_info();
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("modcursor-model-device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_defaults(),
                memory_hints: wgpu::MemoryHints::MemoryUsage,
                ..Default::default()
            })
            .await
            .context("requesting headless GPU device; try running without --model")?;

        let errors = Arc::new(Mutex::new(None));
        let uncaptured = Arc::clone(&errors);
        device.on_uncaptured_error(Arc::new(move |error| {
            if let Ok(mut slot) = uncaptured.lock() {
                slot.get_or_insert_with(|| error.to_string());
            }
        }));
        let lost = Arc::clone(&errors);
        device.set_device_lost_callback(move |reason, message| {
            if let Ok(mut slot) = lost.lock() {
                slot.get_or_insert_with(|| format!("device lost ({reason:?}): {message}"));
            }
        });

        let out_of_memory_scope = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let validation_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);

        let gpu_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("modcursor-model-albedo"),
            size: wgpu::Extent3d {
                width: texture.width,
                height: texture.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &gpu_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &texture.rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(texture.width * 4),
                rows_per_image: Some(texture.height),
            },
            wgpu::Extent3d {
                width: texture.width,
                height: texture.height,
                depth_or_array_layers: 1,
            },
        );
        let gpu_texture_view = gpu_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("modcursor-model-nearest-sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("modcursor-model-texture-layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("modcursor-model-texture-bind-group"),
            layout: &texture_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&gpu_texture_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("modcursor-model-shader"),
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(include_str!("shader.wgsl"))),
        });
        if let Some(message) = shader
            .get_compilation_info()
            .await
            .messages
            .into_iter()
            .find(|message| message.message_type == wgpu::CompilationMessageType::Error)
        {
            bail!("compiling model shader: {}", message.message);
        }
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("modcursor-model-pipeline-layout"),
            bind_group_layouts: &[Some(&texture_layout)],
            immediate_size: 0,
        });
        const ATTRIBUTES: [wgpu::VertexAttribute; 3] =
            wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2];
        let vertex_buffers = [Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &ATTRIBUTES,
        })];
        let color_targets = [Some(wgpu::ColorTargetState {
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            blend: None,
            write_mask: wgpu::ColorWrites::ALL,
        })];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("modcursor-model-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &vertex_buffers,
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: Some(wgpu::Face::Back),
                unclipped_depth: false,
                polygon_mode: wgpu::PolygonMode::Fill,
                conservative: false,
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &color_targets,
            }),
            multiview_mask: None,
            cache: None,
        });
        check_scopes(validation_scope, out_of_memory_scope).await?;
        check_error(&errors)?;

        Ok(Self {
            _instance: instance,
            device,
            queue,
            pipeline,
            bind_group,
            target: None,
            errors,
            adapter_name: info.name,
            backend: info.backend,
        })
    }

    pub fn adapter_name(&self) -> &str {
        &self.adapter_name
    }

    pub fn backend(&self) -> wgpu::Backend {
        self.backend
    }

    pub fn render(
        &mut self,
        vertices: &[Vertex],
        indices: &[u32],
        size: u32,
    ) -> Result<tiny_skia::Pixmap> {
        check_error(&self.errors)?;
        self.ensure_target(size)?;
        let out_of_memory_scope = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let validation_scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let vertex_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("modcursor-model-frame-vertices"),
            size: (std::mem::size_of_val(vertices) as u64)
                .max(std::mem::size_of::<Vertex>() as u64),
            usage: wgpu::BufferUsages::VERTEX,
            mapped_at_creation: true,
        });
        if !vertices.is_empty() {
            vertex_buffer
                .slice(..)
                .get_mapped_range_mut()
                .context("mapping frame vertex buffer")?
                .copy_from_slice(bytemuck::cast_slice(vertices));
        }
        vertex_buffer.unmap();
        let index_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("modcursor-model-frame-indices"),
            size: (std::mem::size_of_val(indices) as u64).max(4),
            usage: wgpu::BufferUsages::INDEX,
            mapped_at_creation: true,
        });
        if !indices.is_empty() {
            index_buffer
                .slice(..)
                .get_mapped_range_mut()
                .context("mapping frame index buffer")?
                .copy_from_slice(bytemuck::cast_slice(indices));
        }
        index_buffer.unmap();

        let target = self.target.as_ref().expect("target created above");
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("modcursor-model-frame-encoder"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("modcursor-model-frame-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.color_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.0,
                            g: 0.0,
                            b: 0.0,
                            a: 0.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &target.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_vertex_buffer(0, vertex_buffer.slice(..));
            pass.set_index_buffer(index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            if !indices.is_empty() {
                pass.draw_indexed(0..indices.len() as u32, 0, 0..1);
            }
        }
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &target._color,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &target.readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(target.padded_row_bytes),
                    rows_per_image: Some(size),
                },
            },
            wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
        );
        let submission = self.queue.submit([encoder.finish()]);
        let target = self.target.as_ref().expect("target created above");
        let (sender, receiver) = mpsc::channel();
        target
            .readback
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = sender.send(result);
            });
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: submission,
                timeout: Some(Duration::from_secs(2)),
            })
            .context("waiting for GPU frame/readback timed out")?;
        receiver
            .recv_timeout(Duration::from_secs(2))
            .context("waiting for GPU buffer mapping timed out")?
            .context("mapping GPU readback buffer failed")?;
        check_scopes_blocking(validation_scope, out_of_memory_scope)?;
        check_error(&self.errors)?;

        let target = self.target.as_ref().expect("target created above");
        let mapped = target
            .readback
            .slice(..)
            .get_mapped_range()
            .context("reading mapped GPU buffer failed")?;
        let mut pixels = vec![0; (size * size * 4) as usize];
        let row_bytes = (size * 4) as usize;
        for row in 0..size as usize {
            let source = row * target.padded_row_bytes as usize;
            let destination = row * row_bytes;
            pixels[destination..destination + row_bytes]
                .copy_from_slice(&mapped[source..source + row_bytes]);
        }
        drop(mapped);
        target.readback.unmap();
        tiny_skia::Pixmap::from_vec(pixels, tiny_skia::IntSize::from_wh(size, size).unwrap())
            .context("creating output pixmap")
    }

    fn ensure_target(&mut self, size: u32) -> Result<()> {
        if self
            .target
            .as_ref()
            .is_some_and(|target| target.size == size)
        {
            return Ok(());
        }
        let out_of_memory_scope = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let validation_scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let color = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("modcursor-model-offscreen-color"),
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let color_view = color.create_view(&wgpu::TextureViewDescriptor::default());
        let depth = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("modcursor-model-offscreen-depth"),
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let depth_view = depth.create_view(&wgpu::TextureViewDescriptor::default());
        let row_bytes = size
            .checked_mul(4)
            .context("render target row size overflow")?;
        let alignment = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_row_bytes = row_bytes
            .checked_add(alignment - 1)
            .context("aligned render target row size overflow")?
            / alignment
            * alignment;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("modcursor-model-offscreen-readback"),
            size: padded_row_bytes as u64 * size as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        check_scopes_blocking(validation_scope, out_of_memory_scope)?;
        check_error(&self.errors)?;
        self.target = Some(Target {
            _color: color,
            color_view,
            _depth: depth,
            depth_view,
            readback,
            padded_row_bytes,
            size,
        });
        Ok(())
    }

    #[cfg(test)]
    pub fn destroy_device(&self) {
        self.device.destroy();
        if let Ok(mut errors) = self.errors.lock() {
            errors.get_or_insert_with(|| "device was destroyed".to_owned());
        }
    }
}

fn check_error(errors: &Arc<Mutex<Option<String>>>) -> Result<()> {
    if let Some(message) = errors
        .lock()
        .map_err(|_| anyhow::anyhow!("GPU error state poisoned"))?
        .clone()
    {
        bail!("GPU renderer failure: {message}");
    }
    Ok(())
}

async fn check_scopes(
    validation_scope: wgpu::ErrorScopeGuard,
    out_of_memory_scope: wgpu::ErrorScopeGuard,
) -> Result<()> {
    let validation = validation_scope.pop().await;
    let out_of_memory = out_of_memory_scope.pop().await;
    if let Some(error) = validation.or(out_of_memory) {
        bail!("GPU initialization failed: {error}");
    }
    Ok(())
}

fn check_scopes_blocking(
    validation_scope: wgpu::ErrorScopeGuard,
    out_of_memory_scope: wgpu::ErrorScopeGuard,
) -> Result<()> {
    pollster::block_on(check_scopes(validation_scope, out_of_memory_scope))
}

#[cfg(test)]
mod tests {
    use super::Gpu;
    use crate::model::asset::load;

    #[test]
    #[ignore = "requires a usable Vulkan or GL adapter"]
    fn headless_adapter_can_clear_and_read_back_texture() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/models/voxel-chicken");
        let model = load(&dir).unwrap();
        let mut gpu = Gpu::new(&model.texture).unwrap();
        let pixels = gpu.render(&[], &[], 1).unwrap();
        assert_eq!(&pixels.data()[..4], &[0, 0, 0, 0]);
    }
}
