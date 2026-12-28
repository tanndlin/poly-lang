use wgpu::{
    Adapter, BindGroup, BindGroupDescriptor, BindGroupEntry, Buffer, BufferDescriptor,
    BufferUsages, Color, CommandEncoderDescriptor, Device, DeviceDescriptor, ErrorFilter,
    FragmentState, Instance, LoadOp, MultisampleState, Operations, PowerPreference, PrimitiveState,
    Queue, RenderPassColorAttachment, RenderPassDescriptor, RenderPipeline,
    RenderPipelineDescriptor, RequestAdapterOptions, ShaderModuleDescriptor, ShaderSource, StoreOp,
    Surface, TextureFormat, TextureView, VertexState,
};

use crate::preview::camera::View;

/// Draws shapes on the GPU
pub struct Renderer {
    pub adapter: Adapter,
    pub device: Device,
    queue: Queue,
    view: Buffer,
}

/// The shader of a single shape, ready to be drawn
pub struct ShapePipeline {
    pipeline: RenderPipeline,
    bind_group: BindGroup,
}

impl Renderer {
    /// `surface` is what will be drawn to, if it's a window
    pub fn new(instance: &Instance, surface: Option<&Surface>) -> Result<Self, String> {
        let adapter = pollster::block_on(instance.request_adapter(&RequestAdapterOptions {
            power_preference: PowerPreference::HighPerformance,
            compatible_surface: surface,
            ..Default::default()
        }))
        .map_err(|e| format!("could not find a GPU: {e}"))?;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&DeviceDescriptor::default()))
                .map_err(|e| format!("could not use the GPU: {e}"))?;
        let view = device.create_buffer(&BufferDescriptor {
            label: Some("view"),
            size: size_of::<View>() as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Ok(Self {
            adapter,
            device,
            queue,
            view,
        })
    }

    /// Compiles the shader for a shape. `sdf` is from [`SDFProgram::to_wgsl`]
    ///
    /// [`SDFProgram::to_wgsl`]: crate::codegen::SDFProgram::to_wgsl
    pub fn compile(&self, sdf: &str, format: TextureFormat) -> Result<ShapePipeline, String> {
        // Without this, wgpu panics when a shader is invalid
        let errors = self.device.push_error_scope(ErrorFilter::Validation);

        let source = format!("{}\n{sdf}", include_str!("shader.wgsl"));
        let module = self.device.create_shader_module(ShaderModuleDescriptor {
            label: Some("shape"),
            source: ShaderSource::Wgsl(source.into()),
        });
        let pipeline = self
            .device
            .create_render_pipeline(&RenderPipelineDescriptor {
                label: Some("shape"),
                layout: None,
                vertex: VertexState {
                    module: &module,
                    entry_point: Some("vertex"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                primitive: PrimitiveState::default(),
                depth_stencil: None,
                multisample: MultisampleState::default(),
                fragment: Some(FragmentState {
                    module: &module,
                    entry_point: Some("fragment"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(format.into())],
                }),
                multiview_mask: None,
                cache: None,
            });
        let bind_group = self.device.create_bind_group(&BindGroupDescriptor {
            label: Some("shape"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[BindGroupEntry {
                binding: 0,
                resource: self.view.as_entire_binding(),
            }],
        });

        match pollster::block_on(errors.pop()) {
            Some(e) => Err(format!("could not compile the shader: {e}")),
            None => Ok(ShapePipeline {
                pipeline,
                bind_group,
            }),
        }
    }

    pub fn draw(&self, shape: &ShapePipeline, view: &View, target: &TextureView) {
        self.queue
            .write_buffer(&self.view, 0, bytemuck::bytes_of(view));

        let mut encoder = self
            .device
            .create_command_encoder(&CommandEncoderDescriptor::default());
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(Color::BLACK),
                    store: StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&shape.pipeline);
        pass.set_bind_group(0, &shape.bind_group, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        self.queue.submit([encoder.finish()]);
    }

    pub fn present(&self, texture: wgpu::SurfaceTexture) {
        self.queue.present(texture);
    }
}

#[cfg(test)]
mod tests {
    use wgpu::{
        Extent3d, InstanceDescriptor, MapMode, PollType, TexelCopyBufferInfo,
        TexelCopyBufferLayout, TextureDescriptor, TextureDimension, TextureUsages,
    };

    use super::*;
    use crate::{
        codegen::{SDFProgram, generate},
        evaluation::{Cuboid, Cylinder, Primitive, Shape, Sphere},
        generation::Vertex,
        preview::camera::Camera,
    };

    /// Rows of 256 pixels are exactly as wide as copying them needs
    const SIZE: u32 = 256;

    /// The brightness of each pixel, or `None` if this computer has no GPU
    fn render(prog: &SDFProgram) -> Option<Vec<u32>> {
        let instance = Instance::new(InstanceDescriptor::new_without_display_handle());
        let renderer = match Renderer::new(&instance, None) {
            Ok(renderer) => renderer,
            Err(e) => {
                eprintln!("skipped: {e}");
                return None;
            }
        };
        let format = TextureFormat::Rgba8UnormSrgb;
        let pipeline = renderer.compile(&prog.to_wgsl(), format).unwrap();

        let size = Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        };
        let texture = renderer.device.create_texture(&TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = Camera::new(&prog.bounds).view(&prog.bounds, SIZE, SIZE);
        renderer.draw(
            &pipeline,
            &view,
            &texture.create_view(&wgpu::TextureViewDescriptor::default()),
        );

        let buffer = renderer.device.create_buffer(&BufferDescriptor {
            label: None,
            size: u64::from(SIZE * SIZE * 4),
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = renderer
            .device
            .create_command_encoder(&CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &buffer,
                layout: TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(SIZE * 4),
                    rows_per_image: None,
                },
            },
            size,
        );
        renderer.queue.submit([encoder.finish()]);
        buffer.map_async(MapMode::Read, .., |result| result.unwrap());
        renderer
            .device
            .poll(PollType::Wait {
                submission_index: None,
                timeout: None,
            })
            .unwrap();
        let bytes = buffer.get_mapped_range(..).unwrap();
        Some(
            bytes
                .chunks(4)
                .map(|pixel| pixel[..3].iter().map(|&c| u32::from(c)).sum())
                .collect(),
        )
    }

    /// The background is much darker than any shape
    fn covered(pixels: &[u32]) -> usize {
        pixels
            .iter()
            .filter(|&&brightness| brightness > 220)
            .count()
    }

    #[test]
    fn sphere_is_a_circle_of_the_right_size() {
        let Ok(prog) = generate(&Primitive::Sphere(Sphere { radius: 5.0 }).into());
        let Some(pixels) = render(&prog) else { return };

        // The camera fits a sphere around the bounds, which is √3 times as big as this one
        let half_fov = 0.35f32;
        let angle = (half_fov.sin() / 3.0f32.sqrt()).asin();
        let radius = angle.tan() / half_fov.tan() * 128.0;
        let expected = std::f32::consts::PI * radius * radius;
        #[allow(clippy::cast_precision_loss)]
        let ratio = covered(&pixels) as f32 / expected;
        assert!((ratio - 1.0).abs() < 0.03, "{ratio}");
    }

    #[test]
    fn combined_shapes_compile_and_draw() {
        let cuboid = Shape::from(Primitive::Cuboid(Cuboid::new(6.0, 4.0, 5.0)));
        let cylinder = Shape::from(Primitive::Cylinder(Cylinder {
            radius: 1.0,
            length: 9.0,
        }));
        let turned = Shape::Rotation {
            shape: Box::new(cylinder.clone()),
            degrees: Vertex {
                x: 0.0,
                y: 90.0,
                z: 20.0,
            },
        };
        let cut = Shape::Difference(Box::new(cuboid), Box::new(turned));
        let shape = Shape::Union(Box::new(cut), Box::new(cylinder));
        let Ok(prog) = generate(&shape);
        let Some(pixels) = render(&prog) else { return };

        assert!(covered(&pixels) > 5_000);
        assert!(pixels[0] <= 220, "the corner should be background");
    }

    #[test]
    fn empty_shapes_draw_nothing() {
        let Ok(prog) = generate(&Primitive::Sphere(Sphere { radius: 0.0 }).into());
        let Some(pixels) = render(&prog) else { return };
        assert_eq!(covered(&pixels), 0);
    }

    #[test]
    fn invalid_shaders_are_errors() {
        let instance = Instance::new(InstanceDescriptor::new_without_display_handle());
        let Ok(renderer) = Renderer::new(&instance, None) else {
            return;
        };
        let sdf = "fn sdf(p: vec3f) -> f32 { return inff; }";
        assert!(
            renderer
                .compile(sdf, TextureFormat::Rgba8UnormSrgb)
                .is_err()
        );
    }
}
