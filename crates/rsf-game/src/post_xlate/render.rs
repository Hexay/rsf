//! The chain on the render graph: after `RustPost`, each step of `chain::Chain::steps` drawn with
//! its translated pass. Which texture a step reads and writes: POST.md § Frame textures.

use super::chain::{self, Chain, Step, Tex};
use super::load::Key;
use crate::lighting::post::RustPost;
use bevy::core_pipeline::fullscreen_material::fullscreen_material_system;
use bevy::core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::render::extract_resource::ExtractResource;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::{
    Extent3d, TextureDescriptor, TextureDimension, TextureFormat, TextureUsages, TextureView,
};
use bevy::render::renderer::{RenderAdapterInfo, RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::texture::{GpuImage, TextureCache};
use bevy::render::view::ViewTarget;
use bevy::render::{RenderApp, RenderStartup};
use rsf_shader_xlate::Pass;
use rsf_shader_xlate::gpu::{Caps, Inputs, PassPipeline, SamplerSpec, wgpu};
use std::collections::HashMap;
use std::sync::Arc;

/// The translated variants and the dirt texture, once loaded.
#[derive(Resource, Clone)]
pub struct Passes {
    pub passes: Arc<HashMap<Key, Pass>>,
    pub dirt: Option<(Handle<Image>, SamplerSpec)>,
}

impl ExtractResource<RenderApp> for Passes {
    type Source = Self;

    fn extract_resource(source: &Self) -> Self {
        source.clone()
    }
}

/// This frame's chain and auto-exposure multiplier; None until the camera has its post settings.
#[derive(Resource, Clone, Default)]
pub struct PostChain(pub Option<(Chain, f32)>);

impl ExtractResource<RenderApp> for PostChain {
    type Source = Self;

    fn extract_resource(source: &Self) -> Self {
        source.clone()
    }
}

/// DX12 would compile with FXC (`Caps::dx12_fxc`).
#[derive(Resource, Clone, Copy)]
pub struct Dx12Fxc(pub bool);

/// Small constant inputs.
#[derive(Resource)]
struct Constants {
    curves: TextureView,
    spectral: TextureView,
    white: TextureView,
    black: TextureView,
}

#[derive(Resource, Default)]
struct Pipelines {
    built: HashMap<(Key, TextureFormat), Arc<PassPipeline>>,
    /// Why the chain is off for good on this device.
    refused: Option<String>,
}

pub fn add_render_systems(app: &mut App, fxc: bool) {
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render_app
        .insert_resource(Dx12Fxc(fxc))
        .init_resource::<Pipelines>()
        .add_systems(RenderStartup, init_constants)
        .add_systems(
            Core3d,
            run_chain
                .in_set(Core3dSystems::PostProcess)
                .after(fullscreen_material_system::<RustPost>)
                .before(bevy::core_pipeline::tonemapping::tonemapping),
        );
}

fn half_texture(device: &RenderDevice, queue: &RenderQueue, width: u32, texels: &[[f32; 4]]) -> TextureView {
    let data: Vec<u8> = texels.iter().flatten().flat_map(|v| half::f16::from_f32(*v).to_le_bytes()).collect();
    let texture = device.create_texture_with_data(
        queue,
        &TextureDescriptor {
            label: Some("post_xlate constant"),
            size: Extent3d {
                width,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba16Float,
            usage: TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        Default::default(),
        &data,
    );
    texture.create_view(&Default::default())
}

fn init_constants(mut commands: Commands, device: Res<RenderDevice>, queue: Res<RenderQueue>) {
    let solid = |v: f32| half_texture(&device, &queue, 1, &[[v; 4]]);
    commands.insert_resource(Constants {
        // HSVRemap with empty curves: 0.5 everywhere is neutral.
        curves: solid(0.5),
        spectral: half_texture(&device, &queue, 3, &[[1.0, 0.0, 0.0, 1.0], [0.0, 1.0, 0.0, 1.0], [0.0, 0.0, 1.0, 1.0]]),
        white: solid(1.0),
        black: solid(0.0),
    });
}

/// The pipelines of `steps` for targets of `format`, building the missing ones; Err = this
/// device cannot run one, with why.
fn pipelines(
    cache: &mut Pipelines,
    device: &RenderDevice,
    caps: &Caps,
    passes: &HashMap<Key, Pass>,
    steps: &[Step],
    format: TextureFormat,
) -> Result<Vec<Arc<PassPipeline>>, String> {
    let mut out = Vec::new();
    for step in steps {
        let key = (step.key(), format);
        if let Some(p) = cache.built.get(&key) {
            out.push(p.clone());
            continue;
        }
        let pass = passes.get(&key.0).ok_or_else(|| format!("{}: variant not translated", step.label))?;
        let scope = device.wgpu_device().push_error_scope(wgpu::ErrorFilter::Validation);
        let built = PassPipeline::new(device.wgpu_device(), pass.clone(), &[format], caps, false, step.label);
        if let Some(e) = bevy::tasks::block_on(scope.pop()) {
            return Err(format!("{}: {e}", step.label));
        }
        let p = Arc::new(built.map_err(|e| format!("{}: {e}", step.label))?);
        info!("post_xlate: {} runs as {:?}", step.label, p.routes);
        cache.built.insert(key, p.clone());
        out.push(p);
    }
    Ok(out)
}

#[derive(SystemParam)]
struct Loaded<'w> {
    passes: Option<Res<'w, Passes>>,
    chain: Option<Res<'w, PostChain>>,
    constants: Option<Res<'w, Constants>>,
}

#[derive(SystemParam)]
struct Gpu<'w> {
    device: Res<'w, RenderDevice>,
    queue: Res<'w, RenderQueue>,
    adapter: Res<'w, RenderAdapterInfo>,
    fxc: Res<'w, Dx12Fxc>,
    images: Res<'w, RenderAssets<GpuImage>>,
}

fn linear(v: &TextureView) -> Option<(&wgpu::TextureView, SamplerSpec)> {
    Some((&**v, SamplerSpec::LINEAR_CLAMP))
}

fn run_chain(
    view: ViewQuery<&ViewTarget, With<RustPost>>,
    loaded: Loaded,
    gpu: Gpu,
    mut cache: ResMut<Pipelines>,
    mut textures: ResMut<TextureCache>,
    mut ctx: RenderContext,
) {
    let target = view.into_inner();
    let (Some(passes), Some(chain), Some(constants)) = (loaded.passes, loaded.chain, loaded.constants) else {
        return;
    };
    let Gpu { device, queue, adapter, fxc, images } = gpu;
    let Some((chain, exposure)) = &chain.0 else { return };
    if cache.refused.is_some() {
        return;
    }
    let size = target.main_texture().size();
    let steps = chain.steps((size.width, size.height));
    if steps.is_empty() {
        return;
    }
    let format = target.main_texture_format();
    let caps = Caps {
        backend: adapter.backend,
        passthrough: adapter.backend == wgpu::Backend::Vulkan
            && device.features().contains(wgpu::Features::PASSTHROUGH_SHADERS),
        dx12_fxc: fxc.0,
    };
    let ready = if format == TextureFormat::Rgba16Float {
        pipelines(&mut cache, &device, &caps, &passes.passes, &steps, format)
    } else {
        Err("the camera target is not HDR".into())
    };
    let pipelines = match ready {
        Ok(p) => p,
        Err(why) => {
            error!("post_xlate: effects off: {why}");
            cache.refused = Some(why);
            return;
        }
    };
    let exposure = half_texture(&device, &queue, 1, &[[*exposure, *exposure, *exposure, 1.0]]);
    let dirt = passes.dirt.as_ref().and_then(|(h, spec)| Some((&images.get(h)?.texture_view, *spec)));
    // Before any step flips the target: the scene `RustPost` read.
    let scene: &TextureView = target.main_texture_other_view();
    let mut made: HashMap<Tex, TextureView> = HashMap::new();
    for (step, pipeline) in steps.iter().zip(&pipelines) {
        let flip = matches!(step.output, Tex::Fxaa | Tex::SharpenVignette).then(|| target.post_process_write());
        let own;
        let (frame, output): (&TextureView, &TextureView) = match (&flip, step.output) {
            (Some(pp), _) => (pp.source, pp.destination),
            (None, Tex::Uber) => (scene, target.main_texture_view()),
            (None, _) => {
                own = textures
                    .get(&device, TextureDescriptor {
                        label: Some("post_xlate"),
                        size: Extent3d {
                            width: step.size.0,
                            height: step.size.1,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: TextureDimension::D2,
                        format,
                        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                    })
                    .default_view;
                (scene, &own)
            }
        };
        let globals = |name: &str| {
            let all = step.globals.iter().chain([&chain::ROWS_TOP_DOWN]);
            all.into_iter().find(|(n, _)| *n == name).map(|(_, v)| vec![*v])
        };
        let texture = |name: &str| {
            let (_, tex) = step.inputs.iter().find(|(n, _)| *n == name)?;
            match tex {
                Tex::Scene => linear(scene),
                Tex::Graded | Tex::Uber | Tex::Fxaa | Tex::SharpenVignette => linear(frame),
                Tex::Exposure => linear(&exposure),
                Tex::Curves => linear(&constants.curves),
                Tex::SpectralLut => linear(&constants.spectral),
                Tex::White => linear(&constants.white),
                Tex::Dirt => dirt.map(|(v, spec)| (&**v, spec)).or_else(|| linear(&constants.black)),
                other => linear(made.get(other)?),
            }
        };
        let inputs = Inputs {
            globals: &globals,
            texture: &texture,
            white: &constants.white,
            sampler: None,
        };
        if let Err(e) = pipeline.draw(device.wgpu_device(), ctx.command_encoder(), &inputs, &[&**output], step.label) {
            error!("post_xlate: effects off: {}: {e}", step.label);
            cache.refused = Some(e);
            return;
        }
        if flip.is_none() && step.output != Tex::Uber {
            made.insert(step.output, output.clone());
        }
    }
}
