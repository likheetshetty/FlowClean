use anyhow::{ensure, Context, Result};
use wgpu::{util::DeviceExt, BufferUsages as B};
pub struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::ComputePipeline,
    pub name: String,
}
impl Gpu {
    pub fn new() -> Result<Self> {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .context("No GPU adapter found")?;
        let name = adapter.get_info().name;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default(), None))?;
        let shader = device.create_shader_module(wgpu::include_wgsl!("repair.wgsl"));
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &shader,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        Ok(Self {
            device,
            queue,
            pipeline,
            name,
        })
    }
    pub fn run(&self, values: &[u8], alpha: &[f32], width: usize, white: f32) -> Result<Vec<u8>> {
        ensure!(
            values.len() == alpha.len() && !values.is_empty() && values.len() <= 4000000,
            "Invalid repair area"
        );
        let data: Vec<[u32; 4]> = values
            .iter()
            .zip(alpha)
            .map(|(&v, &a)| {
                [
                    (v as f32).to_bits(),
                    a.to_bits(),
                    white.to_bits(),
                    width as u32,
                ]
            })
            .collect();
        let device = &self.device;
        let src = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&data),
            usage: B::STORAGE,
        });
        let size = (values.len() * 4) as u64;
        let buf = |usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let dst = buf(B::STORAGE | B::COPY_SRC);
        let read = buf(B::COPY_DST | B::MAP_READ);
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: src.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: dst.as_entire_binding(),
                },
            ],
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups((values.len() as u32).div_ceil(64), 1, 1);
        }
        encoder.copy_buffer_to_buffer(&dst, 0, &read, 0, size);
        self.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        read.slice(..).map_async(wgpu::MapMode::Read, move |s| {
            let _ = tx.send(s);
        });
        device.poll(wgpu::Maintain::Wait);
        rx.recv()??;
        let slice = read.slice(..).get_mapped_range();
        Ok(bytemuck::cast_slice::<u8, f32>(&slice)
            .iter()
            .map(|&x| x as u8)
            .collect())
    }
}
