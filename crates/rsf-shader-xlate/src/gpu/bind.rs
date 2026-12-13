//! Bind group layouts from a stage's reflected resources, and bind groups filled by Unity name.

use super::{Inputs, PassPipeline, Route, SamplerSpec};
use crate::Stage;
use crate::fill;
use crate::interface::{Resource, ResourceKind, Sample, Scalar, TexDim};
use rsf_assets::shader::params::{CBuffer, Layout};
use wgpu::util::DeviceExt;

pub(super) fn binding(stage: &Stage, route: Route, r: &Resource) -> u32 {
    match route {
        Route::Wgsl => r.binding,
        Route::Spirv => stage.spirv_binding(r),
    }
}

pub(super) fn layout(
    device: &wgpu::Device,
    stage: &Stage,
    route: Route,
    visibility: wgpu::ShaderStages,
) -> wgpu::BindGroupLayout {
    let entries: Vec<wgpu::BindGroupLayoutEntry> = stage
        .resources
        .iter()
        .map(|r| wgpu::BindGroupLayoutEntry {
            binding: binding(stage, route, r),
            visibility,
            ty: match r.kind {
                ResourceKind::CBuffer { .. } => wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                ResourceKind::Texture { dim, sample, multisampled } => wgpu::BindingType::Texture {
                    sample_type: match sample {
                        Sample::Scalar(Scalar::Sint) => wgpu::TextureSampleType::Sint,
                        Sample::Scalar(Scalar::Uint) => wgpu::TextureSampleType::Uint,
                        Sample::Scalar(Scalar::Float) => wgpu::TextureSampleType::Float {
                            filterable: !multisampled,
                        },
                        Sample::Depth => wgpu::TextureSampleType::Depth,
                    },
                    view_dimension: match dim {
                        TexDim::D1 => wgpu::TextureViewDimension::D1,
                        TexDim::D2 => wgpu::TextureViewDimension::D2,
                        TexDim::D2Array => wgpu::TextureViewDimension::D2Array,
                        TexDim::D3 => wgpu::TextureViewDimension::D3,
                        TexDim::Cube => wgpu::TextureViewDimension::Cube,
                        TexDim::CubeArray => wgpu::TextureViewDimension::CubeArray,
                    },
                    multisampled,
                },
                ResourceKind::Sampler { comparison } => wgpu::BindingType::Sampler(if comparison {
                    wgpu::SamplerBindingType::Comparison
                } else {
                    wgpu::SamplerBindingType::Filtering
                }),
            },
            count: None,
        })
        .collect();
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &entries,
    })
}

/// A constant buffer the caller keeps (and refills) for `(stage, b register)`; None = one made
/// from the inputs' globals for this bind group only.
pub type Kept<'a> = &'a dyn Fn(usize, i32) -> Option<wgpu::Buffer>;

impl PassPipeline {
    /// [`PassPipeline::bind_groups`] over constant buffers the caller keeps across draws.
    pub fn bind_groups_with(
        &self,
        device: &wgpu::Device,
        inputs: &Inputs<'_>,
        kept: Kept<'_>,
    ) -> Result<[wgpu::BindGroup; 2], String> {
        Ok([self.group(device, 0, inputs, kept)?, self.group(device, 1, inputs, kept)?])
    }

    /// Every constant buffer the pass binds: `(stage, Unity layout, reflected bytes)`.
    pub fn cbuffers(&self) -> impl Iterator<Item = (usize, &CBuffer, u32)> {
        let stages = [(&self.pass.vs, &self.pass.vs_layout), (&self.pass.ps, &self.pass.ps_layout)];
        stages.into_iter().enumerate().flat_map(|(i, (stage, unity))| {
            stage.resources.iter().filter_map(move |r| match r.kind {
                ResourceKind::CBuffer { bytes } => Some((i, unity.cbuffer_at(r.register as i32)?, bytes)),
                _ => None,
            })
        })
    }

    /// The bind group of stage `index` (0 vertex, 1 fragment). A sampler takes the state of the
    /// texture Unity pairs it with, else its inline state, else linear clamp.
    pub(super) fn group(
        &self,
        device: &wgpu::Device,
        index: usize,
        inputs: &Inputs<'_>,
        kept: Kept<'_>,
    ) -> Result<wgpu::BindGroup, String> {
        let (stage, unity): (&Stage, &Layout) = match index {
            0 => (&self.pass.vs, &self.pass.vs_layout),
            _ => (&self.pass.ps, &self.pass.ps_layout),
        };
        let slot_of = |reg: u32| unity.textures.iter().find(|t| t.slot == reg as i32);
        let mut buffers = Vec::new();
        let mut samplers = Vec::new();
        // Indices into `buffers`/`samplers`, or a view; resolved before entries borrow them.
        enum Bound<'v> {
            Buffer(usize),
            View(&'v wgpu::TextureView),
            Sampler(usize),
        }
        let mut bound = Vec::new();
        for r in &stage.resources {
            bound.push(match r.kind {
                ResourceKind::CBuffer { bytes } => {
                    let made = || {
                        let contents = match unity.cbuffer_at(r.register as i32) {
                            Some(cb) => fill::globals(cb, bytes, inputs.globals),
                            None => vec![0; bytes.max(16) as usize],
                        };
                        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                            label: None,
                            contents: &contents,
                            usage: wgpu::BufferUsages::UNIFORM,
                        })
                    };
                    buffers.push(kept(index, r.register as i32).unwrap_or_else(made));
                    Bound::Buffer(buffers.len() - 1)
                }
                ResourceKind::Texture { dim, .. } => {
                    let named = slot_of(r.register).and_then(|t| (inputs.texture)(&t.name));
                    match (named, dim) {
                        (Some((view, _)), _) => Bound::View(view),
                        (None, TexDim::D2) => Bound::View(inputs.white),
                        (None, other) => {
                            let name = slot_of(r.register).map_or("?", |t| t.name.as_str());
                            return Err(format!("t{} ({name}): no {other:?} texture bound", r.register));
                        }
                    }
                }
                ResourceKind::Sampler { .. } => {
                    let paired = unity
                        .textures
                        .iter()
                        .find(|t| t.sampler == r.register as i32)
                        .map(|t| (inputs.texture)(&t.name).map_or(SamplerSpec::LINEAR_CLAMP, |x| x.1));
                    let inline = unity
                        .samplers
                        .iter()
                        .find(|s| s.1 == r.register as i32)
                        .map(|s| SamplerSpec::inline(s.0));
                    let spec = inputs.sampler.or(paired).or(inline).unwrap_or(SamplerSpec::LINEAR_CLAMP);
                    samplers.push(self.sampler(device, spec));
                    Bound::Sampler(samplers.len() - 1)
                }
            });
        }
        let entries: Vec<wgpu::BindGroupEntry<'_>> = stage
            .resources
            .iter()
            .zip(&bound)
            .map(|(r, b)| wgpu::BindGroupEntry {
                binding: binding(stage, self.routes[index], r),
                resource: match b {
                    Bound::Buffer(i) => buffers[*i].as_entire_binding(),
                    Bound::View(v) => wgpu::BindingResource::TextureView(v),
                    Bound::Sampler(i) => wgpu::BindingResource::Sampler(&samplers[*i]),
                },
            })
            .collect();
        Ok(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.layouts[index],
            entries: &entries,
        }))
    }
}
