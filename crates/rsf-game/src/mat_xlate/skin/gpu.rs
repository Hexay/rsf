//! The skinning pre-pass on the device: one compute pipeline (`xlate_skin.wgsl`), and per
//! skinned draw its joint matrices and finished vertex buffer. Bevy-free: shader-oracle's
//! `xlate-skin` runs this file.

use super::streams::SkinStreams;
use rsf_shader_xlate::gpu::wgpu;
use wgpu::util::DeviceExt;

const SHADER: &str = include_str!("../../../assets/shaders/xlate_skin.wgsl");
const GROUP_SIZE: u32 = 64;

pub struct Skinner {
    pipeline: wgpu::ComputePipeline,
}

/// One skinned draw's buffers.
pub struct Skinned {
    joints: wgpu::Buffer,
    joint_count: usize,
    /// `streams::element` places its streams.
    pub vertices: wgpu::Buffer,
    group: wgpu::BindGroup,
    count: u32,
}

impl Skinner {
    pub fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("xlate skin"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("xlate skin"),
            layout: None,
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        Self { pipeline }
    }

    /// `bind`: the streams' bind pose on the device ([`bind_buffer`]), shared by every draw of
    /// the submesh.
    pub fn target(&self, device: &wgpu::Device, streams: &SkinStreams, bind: &wgpu::Buffer, joints: usize) -> Skinned {
        let joint_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("xlate skin joints"),
            size: 64 * joints.max(1) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("xlate skinned vertices"),
            contents: &streams.rest,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_SRC,
        });
        fn entry(binding: u32, buffer: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
            wgpu::BindGroupEntry {
                binding,
                resource: buffer.as_entire_binding(),
            }
        }
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("xlate skin"),
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[entry(0, bind), entry(1, &joint_buffer), entry(2, &vertices)],
        });
        Skinned {
            joints: joint_buffer,
            joint_count: joints.max(1),
            vertices,
            group,
            count: streams.vertices,
        }
    }

    /// Skins `target` with `joints` (column-major world-from-bind matrices, one per bone); a
    /// bone count other than the target's is ignored.
    pub fn skin(&self, queue: &wgpu::Queue, pass: &mut wgpu::ComputePass<'_>, target: &Skinned, joints: &[[f32; 16]]) {
        if joints.len() != target.joint_count {
            return;
        }
        queue.write_buffer(&target.joints, 0, bytemuck::cast_slice(joints));
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &target.group, &[]);
        pass.dispatch_workgroups(target.count.div_ceil(GROUP_SIZE), 1, 1);
    }
}

pub fn bind_buffer(device: &wgpu::Device, streams: &SkinStreams) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("xlate skin bind pose"),
        contents: &streams.bind,
        usage: wgpu::BufferUsages::STORAGE,
    })
}
