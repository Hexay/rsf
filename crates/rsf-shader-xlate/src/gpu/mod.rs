//! Translated passes on wgpu: shader modules (WGSL, or SPIR-V passthrough on Vulkan), pipelines
//! for a vertex-id fullscreen triangle, and bind groups filled by Unity name. Backend rules:
//! README § Backends.

mod bind;
mod mesh;
mod sampler;

use crate::fill::Globals;
use crate::{Pass, Stage};
pub use bind::Kept;
pub use mesh::{Raster, VertexFeed};
pub use sampler::SamplerSpec;
use std::collections::HashMap;
use std::sync::Mutex;
pub use wgpu;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Wgsl,
    Spirv,
}

/// What the device can run.
#[derive(Clone, Copy, Debug)]
pub struct Caps {
    pub backend: wgpu::Backend,
    /// `Features::PASSTHROUGH_SHADERS` is enabled.
    pub passthrough: bool,
    /// DX12 compiles HLSL with FXC, not DXC.
    pub dx12_fxc: bool,
}

impl Caps {
    /// Err when translated shaders must not run here at all.
    pub fn check(&self) -> Result<(), String> {
        match self.backend {
            wgpu::Backend::Vulkan => Ok(()),
            wgpu::Backend::Dx12 if !self.dx12_fxc => Ok(()),
            wgpu::Backend::Dx12 => Err("translated vanilla shaders are wrong under DX12 with FXC \
                (it drops integer bit patterns kept in float registers): use Vulkan \
                (WGPU_BACKEND=vulkan) or DXC (WGPU_DX12_COMPILER=dxc with dxcompiler.dll)"
                .into()),
            other => Err(format!("translated vanilla shaders are unverified on {other:?}: use Vulkan or DX12 with DXC")),
        }
    }

    /// WGSL where naga produced it (or SPIR-V when `prefer_spirv` and possible), else SPIR-V.
    pub fn route(&self, stage: &Stage, prefer_spirv: bool) -> Result<Route, String> {
        self.check()?;
        let spirv_ok = self.passthrough && self.backend == wgpu::Backend::Vulkan;
        match &stage.wgsl {
            _ if prefer_spirv && spirv_ok => Ok(Route::Spirv),
            Ok(_) => Ok(Route::Wgsl),
            Err(_) if spirv_ok => Ok(Route::Spirv),
            Err(why) => Err(format!(
                "no WGSL for this shader ({}) and no SPIR-V passthrough on {:?}",
                why.lines().next().unwrap_or(""),
                self.backend
            )),
        }
    }
}

fn module(device: &wgpu::Device, stage: &Stage, route: Route, label: &str) -> Result<wgpu::ShaderModule, String> {
    match (route, &stage.wgsl) {
        (Route::Wgsl, Ok(text)) => Ok(device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(label),
            source: wgpu::ShaderSource::Wgsl(text.as_str().into()),
        })),
        (Route::Wgsl, Err(why)) => Err(why.clone()),
        // SAFETY: the module is vkd3d's output with only binding decorations rewritten; the bind
        // group layout is derived from the same module.
        (Route::Spirv, _) => Ok(unsafe {
            device.create_shader_module_passthrough(wgpu::ShaderModuleDescriptorPassthrough {
                label: Some(label),
                entry_points: vec![wgpu::PassthroughShaderEntryPoint {
                    name: "main".into(),
                    workgroup_size: (0, 0, 0),
                }]
                .into(),
                spirv: Some(stage.spirv.as_slice().into()),
                ..Default::default()
            })
        }),
    }
}

/// What a pass reads, by Unity name.
pub struct Inputs<'a> {
    pub globals: Globals<'a>,
    /// A texture and how Unity samples it through its own sampler slot.
    pub texture: &'a dyn Fn(&str) -> Option<(&'a wgpu::TextureView, SamplerSpec)>,
    /// Bound to 2D slots `texture` does not know (Unity's default white).
    pub white: &'a wgpu::TextureView,
    /// Every sampler slot gets this state, whatever Unity pairs it with (fixed-sampler runs).
    pub sampler: Option<SamplerSpec>,
}

/// A pass ready to draw: both stages' modules, layouts and the pipeline for one set of target
/// formats and one [`Raster`].
pub struct PassPipeline {
    pub pass: Pass,
    pub routes: [Route; 2],
    layouts: [wgpu::BindGroupLayout; 2],
    pipeline: wgpu::RenderPipeline,
    samplers: Mutex<HashMap<SamplerSpec, wgpu::Sampler>>,
    defaults: Option<wgpu::Buffer>,
}

impl PassPipeline {
    /// A vertex-id fullscreen triangle without depth or culling.
    pub fn new(
        device: &wgpu::Device,
        pass: Pass,
        targets: &[wgpu::TextureFormat],
        caps: &Caps,
        prefer_spirv: bool,
        label: &str,
    ) -> Result<Self, String> {
        Self::with_raster(device, pass, targets, &Raster::default(), caps, prefer_spirv, label)
    }

    /// Validation errors surface through the device's error scopes, as for any wgpu object.
    /// A target the pixel shader does not write gets an empty write mask.
    pub fn with_raster(
        device: &wgpu::Device,
        pass: Pass,
        targets: &[wgpu::TextureFormat],
        raster: &Raster<'_>,
        caps: &Caps,
        prefer_spirv: bool,
        label: &str,
    ) -> Result<Self, String> {
        let routes = [caps.route(&pass.vs, prefer_spirv)?, caps.route(&pass.ps, prefer_spirv)?];
        let vsm = module(device, &pass.vs, routes[0], label)?;
        let psm = module(device, &pass.ps, routes[1], label)?;
        let layouts = [
            bind::layout(device, &pass.vs, routes[0], wgpu::ShaderStages::VERTEX),
            bind::layout(device, &pass.ps, routes[1], wgpu::ShaderStages::FRAGMENT),
        ];
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(label),
            bind_group_layouts: &[Some(&layouts[0]), Some(&layouts[1])],
            immediate_size: 0,
        });
        let targets: Vec<Option<wgpu::ColorTargetState>> = targets
            .iter()
            .enumerate()
            .map(|(i, &format)| {
                let written = pass.ps.outputs.iter().any(|o| o.location == i as u32);
                let (blend, mask) = raster.blend.map_or((None, wgpu::ColorWrites::ALL), |(b, m)| (Some(b), m));
                Some(wgpu::ColorTargetState {
                    format,
                    blend,
                    write_mask: if written { mask } else { wgpu::ColorWrites::empty() },
                })
            })
            .collect();
        let attributes = match &raster.vertex {
            Some(feed) => Some(mesh::attributes(&pass.vs, feed)?),
            None => None,
        };
        let buffers = attributes.as_ref().map(|a| mesh::buffer_layouts(a, raster.vertex.as_ref().map_or(0, |f| f.stride)));
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &vsm,
                entry_point: Some("main"),
                compilation_options: Default::default(),
                buffers: buffers.as_ref().map_or(&[][..], |b| &b[..]),
            },
            primitive: wgpu::PrimitiveState {
                front_face: raster.front_face,
                cull_mode: raster.cull,
                ..Default::default()
            },
            depth_stencil: raster.depth.clone(),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &psm,
                entry_point: Some("main"),
                compilation_options: Default::default(),
                targets: &targets,
            }),
            multiview_mask: None,
            cache: None,
        });
        Ok(Self {
            pass,
            routes,
            layouts,
            pipeline,
            samplers: Mutex::default(),
            defaults: attributes.is_some().then(|| mesh::defaults(device)),
        })
    }

    pub fn pipeline(&self) -> &wgpu::RenderPipeline {
        &self.pipeline
    }

    /// Vertex buffer 1 of a mesh pipeline: the values of streams the mesh lacks.
    pub fn vertex_defaults(&self) -> Option<&wgpu::Buffer> {
        self.defaults.as_ref()
    }

    /// The vertex (group 0) and fragment (group 1) bind groups for `inputs`.
    pub fn bind_groups(&self, device: &wgpu::Device, inputs: &Inputs<'_>) -> Result<[wgpu::BindGroup; 2], String> {
        self.bind_groups_with(device, inputs, &|_, _| None)
    }

    fn sampler(&self, device: &wgpu::Device, spec: SamplerSpec) -> wgpu::Sampler {
        let mut cache = self.samplers.lock().unwrap_or_else(|e| e.into_inner());
        cache.entry(spec).or_insert_with(|| spec.create(device)).clone()
    }

    /// Draws the fullscreen pass into `targets` (replacing their contents) with `inputs`.
    pub fn draw(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        inputs: &Inputs<'_>,
        targets: &[&wgpu::TextureView],
        label: &str,
    ) -> Result<(), String> {
        let groups = self.bind_groups(device, inputs)?;
        let attachments: Vec<Option<wgpu::RenderPassColorAttachment<'_>>> = targets
            .iter()
            .map(|view| {
                Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })
            })
            .collect();
        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: &attachments,
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        rp.set_pipeline(&self.pipeline);
        rp.set_bind_group(0, &groups[0], &[]);
        rp.set_bind_group(1, &groups[1], &[]);
        // Base vertex 0: `spirv::legalize` zeroed the draw parameters.
        rp.draw(0..3, 0..1);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fxc_is_refused_and_missing_wgsl_needs_passthrough() {
        let stage = |wgsl: Result<String, String>| Stage {
            kind: crate::interface::StageKind::Fragment,
            group: 1,
            resources: Vec::new(),
            inputs: Vec::new(),
            outputs: Vec::new(),
            semantics: Vec::new(),
            wgsl,
            spirv: Vec::new(),
        };
        let caps = |backend, passthrough, dx12_fxc| Caps {
            backend,
            passthrough,
            dx12_fxc,
        };
        let ok = stage(Ok(String::new()));
        let bad = stage(Err("Float literal is NaN".into()));
        assert!(caps(wgpu::Backend::Dx12, false, true).route(&ok, false).is_err());
        assert_eq!(caps(wgpu::Backend::Dx12, false, false).route(&ok, false), Ok(Route::Wgsl));
        assert!(caps(wgpu::Backend::Dx12, false, false).route(&bad, false).is_err());
        assert_eq!(caps(wgpu::Backend::Vulkan, true, false).route(&bad, false), Ok(Route::Spirv));
        assert_eq!(caps(wgpu::Backend::Vulkan, true, false).route(&ok, true), Ok(Route::Spirv));
        assert_eq!(caps(wgpu::Backend::Vulkan, false, false).route(&ok, true), Ok(Route::Wgsl));
        assert!(caps(wgpu::Backend::Metal, false, false).route(&ok, false).is_err());
    }
}
