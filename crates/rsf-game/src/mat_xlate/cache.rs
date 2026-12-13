//! Render-world state of the translated path: per source its pipelines (one per mesh vertex
//! layout and winding) and bound textures; constant buffers kept by what changes them (nothing,
//! the view, the draw, both); bind groups per (source, view, draw).
//! docs/client/MATERIALS-XLATE.md § Drawing.

use super::defaults::Defaults;
use super::globals::{self, DrawConstants, Kind, ViewConstants};
use super::pack;
use super::skin::SkinItem;
use super::source::Source;
use super::{streams, vertex};
use bevy::asset::AssetId;
use bevy::ecs::entity::Entity;
use bevy::math::Mat4;
use bevy::mesh::{Mesh, MeshVertexBufferLayoutRef};
use bevy::render::mesh::RenderMesh;
use bevy::render::render_asset::RenderAssets;
use bevy::render::texture::GpuImage;
use rsf_shader_xlate::fill;
use rsf_shader_xlate::gpu::{Caps, Inputs, PassPipeline, Raster, SamplerSpec, wgpu};
use std::collections::HashMap;
use std::sync::Arc;

/// Frames a view- or draw-scoped object outlives its last use.
const KEEP_FRAMES: u64 = 600;
const LINEAR_REPEAT: SamplerSpec = SamplerSpec {
    filter: 1,
    wrap: [0; 3],
    compare: false,
};

/// One translated draw this frame.
pub struct Item {
    pub entity: Entity,
    pub world: Mat4,
    pub mesh: AssetId<Mesh>,
    pub source: Arc<Source>,
    /// Skinned before the draw: `world` is then the identity.
    pub skin: Option<SkinItem>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Scope {
    Material,
    View(Entity),
    Draw(Entity),
    Both(Entity, Entity),
}

struct Kept {
    buffer: wgpu::Buffer,
    written: u64,
}

struct Bound {
    groups: [wgpu::BindGroup; 2],
    generation: u32,
    seen: u64,
}

#[derive(Default)]
struct SourceState {
    failed: bool,
    /// The main world was told this source draws.
    announced: bool,
    /// By the mesh's vertex layout (None: the skinning pre-pass's) and winding.
    pipelines: HashMap<(Option<MeshVertexBufferLayoutRef>, bool), Arc<PassPipeline>>,
    /// Per (stage, b register): whether its fields change with the view, with the draw.
    scopes: HashMap<(usize, i32), (bool, bool)>,
    /// The slots' texture views as last bound; a change (streaming) bumps `generation`.
    views: Vec<wgpu::TextureView>,
    generation: u32,
    checked: u64,
}

pub struct Gpu<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub caps: Caps,
    pub images: &'a RenderAssets<GpuImage>,
    pub defaults: &'a Defaults,
    pub depth_format: wgpu::TextureFormat,
}

/// A draw with everything bound.
pub struct Ready {
    pub pipeline: Arc<PassPipeline>,
    pub groups: [wgpu::BindGroup; 2],
}

/// What the main world should hear about a source: it draws, or it stopped for good.
pub type Verdict = (usize, bool);

#[derive(bevy::prelude::Resource, Default)]
pub struct Cache {
    pub frame: u64,
    sources: HashMap<usize, SourceState>,
    buffers: HashMap<(usize, usize, i32, Scope), Kept>,
    groups: HashMap<(usize, Entity, Entity), Bound>,
    pub verdicts: Vec<Verdict>,
}

/// Runs `f` and returns its value, or the validation error it raised on the device.
fn scoped<T>(device: &wgpu::Device, f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let out = f();
    match bevy::tasks::block_on(scope.pop()) {
        Some(e) => Err(e.to_string()),
        None => out,
    }
}

fn textures(source: &Source, gpu: &Gpu<'_>) -> Result<Option<Vec<wgpu::TextureView>>, String> {
    let mut out = Vec::new();
    for slot in &source.slots {
        let view = match &slot.image {
            Some((handle, _)) => match gpu.images.get(handle) {
                Some(image) => (*image.texture_view).clone(),
                None => return Ok(None),
            },
            None => gpu
                .defaults
                .view(&slot.default, slot.dim)
                .ok_or_else(|| format!("{}: no default texture of dimension {}", slot.name, slot.dim))?
                .clone(),
        };
        out.push(view);
    }
    Ok(Some(out))
}

fn pipeline(source: &Source, gpu: &Gpu<'_>, layout: Option<&MeshVertexBufferLayoutRef>, flipped: bool) -> Result<PassPipeline, String> {
    let feed = match layout {
        Some(layout) => vertex::feed(&source.pass.vs, layout)?,
        None => vertex::skinned(),
    };
    let (cull, front_face) = streams::winding(source.cull, flipped);
    let raster = Raster {
        vertex: Some(feed.as_feed()),
        depth: Some(wgpu::DepthStencilState {
            format: gpu.depth_format,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        cull,
        front_face,
    };
    scoped(gpu.device, || {
        PassPipeline::with_raster(gpu.device, (*source.pass).clone(), &pack::TARGETS, &raster, &gpu.caps, false, &source.label)
    })
}

impl Cache {
    fn fail(&mut self, key: usize, source: &Source, why: &str) {
        let state = self.sources.entry(key).or_default();
        bevy::log::warn!("mat_xlate: {} stays on the fallback: {why}", source.label);
        state.failed = true;
        if state.announced {
            self.verdicts.push((key, false));
        }
    }

    /// The pipeline and bind groups of `item` in `view`, building what is missing and writing
    /// this frame's constants. None: not drawable (yet, or ever: the fallback keeps drawing).
    pub fn ready(&mut self, gpu: &Gpu<'_>, view: (Entity, &ViewConstants), item: &Item, mesh: &RenderMesh) -> Option<Ready> {
        let key = item.source.key();
        let frame = self.frame;
        let state = self.sources.entry(key).or_default();
        if state.failed {
            return None;
        }
        if state.checked != frame {
            match textures(&item.source, gpu) {
                Ok(Some(views)) if views != state.views => {
                    state.views = views;
                    state.generation += 1;
                }
                Ok(Some(_)) => {}
                Ok(None) => return None,
                Err(e) => {
                    self.fail(key, &item.source, &e);
                    return None;
                }
            }
            state.checked = frame;
        }
        let layout = item.skin.is_none().then(|| mesh.layout.clone());
        let variant = (layout, globals::flipped(item.world));
        if !state.pipelines.contains_key(&variant) {
            match pipeline(&item.source, gpu, variant.0.as_ref(), variant.1) {
                Ok(p) => {
                    for (stage, cb, _) in p.cbuffers() {
                        let kinds: Vec<Kind> = cb.fields.iter().filter_map(|f| globals::kind(&f.name)).collect();
                        state.scopes.insert((stage, cb.slot), (kinds.contains(&Kind::View), kinds.contains(&Kind::Draw)));
                    }
                    bevy::log::info!("mat_xlate: {} runs as {:?}", item.source.label, p.routes);
                    state.pipelines.insert(variant.clone(), Arc::new(p));
                }
                Err(e) => {
                    self.fail(key, &item.source, &e);
                    return None;
                }
            }
        }
        let Self { sources, buffers, groups, verdicts, .. } = self;
        let state = sources.get_mut(&key)?;
        let pipeline = state.pipelines.get(&variant)?.clone();
        let draw = DrawConstants::new(item.world);
        let constants = &item.source.constants;
        let value = |name: &str| constants.get(name).map(|v| vec![v]).or_else(|| globals::value(name, view.1, &draw));
        let scope_of = |stage: usize, register: i32| match state.scopes.get(&(stage, register)) {
            Some((true, true)) => Scope::Both(view.0, item.entity),
            Some((true, false)) => Scope::View(view.0),
            Some((false, true)) => Scope::Draw(item.entity),
            _ => Scope::Material,
        };
        for (stage, cb, bytes) in pipeline.cbuffers() {
            let scope = scope_of(stage, cb.slot);
            let slot = (key, stage, cb.slot, scope);
            match buffers.get_mut(&slot) {
                Some(kept) if scope == Scope::Material || kept.written == frame => {}
                Some(kept) => {
                    gpu.queue.write_buffer(&kept.buffer, 0, &fill::globals(cb, bytes, &value));
                    kept.written = frame;
                }
                None => {
                    use wgpu::util::DeviceExt;
                    let buffer = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("mat_xlate constants"),
                        contents: &fill::globals(cb, bytes, &value),
                        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    });
                    buffers.insert(slot, Kept { buffer, written: frame });
                }
            }
        }
        let at = (key, view.0, item.entity);
        if groups.get(&at).is_none_or(|b| b.generation != state.generation) {
            let slots = &item.source.slots;
            let texture = |name: &str| {
                let i = slots.iter().position(|s| s.name == name)?;
                let spec = slots[i].image.as_ref().map_or(LINEAR_REPEAT, |(_, spec)| *spec);
                Some((state.views.get(i)?, spec))
            };
            let inputs = Inputs {
                globals: &value,
                texture: &texture,
                white: gpu.defaults.view("white", 2)?,
                sampler: None,
            };
            let kept = |stage: usize, register: i32| Some(buffers.get(&(key, stage, register, scope_of(stage, register)))?.buffer.clone());
            let build = || pipeline.bind_groups_with(gpu.device, &inputs, &kept);
            // Gotcha: an uncaptured validation error is fatal, so a source's first groups are scoped.
            let built = if state.announced { build() } else { scoped(gpu.device, build) };
            match built {
                Ok(g) => {
                    groups.insert(at, Bound { groups: g, generation: state.generation, seen: frame });
                }
                Err(e) => {
                    bevy::log::warn!("mat_xlate: {} stays on the fallback: {e}", item.source.label);
                    state.failed = true;
                    if state.announced {
                        verdicts.push((key, false));
                    }
                    return None;
                }
            }
        }
        if !state.announced {
            state.announced = true;
            verdicts.push((key, true));
        }
        let bound = groups.get_mut(&at)?;
        bound.seen = frame;
        Some(Ready {
            pipeline,
            groups: bound.groups.clone(),
        })
    }

    /// Drops view- and draw-scoped objects not used for [`KEEP_FRAMES`].
    pub fn sweep(&mut self) {
        let old = self.frame.saturating_sub(KEEP_FRAMES);
        self.groups.retain(|_, b| b.seen >= old);
        self.buffers.retain(|k, b| k.3 == Scope::Material || b.written >= old);
    }
}
