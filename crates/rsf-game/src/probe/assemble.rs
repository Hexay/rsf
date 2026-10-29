//! Render-world half: in the main camera's graph, before the RRP lighting samples it, the face
//! images are drawn into the cube's mip 0 (x flipped back, `cameras::face_basis`), then every
//! mip is the 2x2 box of the one above (`rsf_probe_assemble.wesl`).

use super::ProbeTargets;
use crate::rrp::{RrpCamera, rrp_lighting};
use bevy::asset::{Handle, uuid_handle};
use bevy::core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::binding_types::{sampler, texture_2d};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, ViewQuery};
use bevy::render::texture::GpuImage;
use bevy::render::{RenderApp, RenderStartup};
use bevy::shader::Shader;

const SHADER: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7ab1");

#[derive(Resource)]
struct AssemblePipeline {
    layout: BindGroupLayoutDescriptor,
    sampler: Sampler,
    flip: CachedRenderPipelineId,
    down: CachedRenderPipelineId,
}

pub fn insert_shader(shaders: &mut Assets<Shader>) {
    // Uuid handles never fail to insert.
    let _ = shaders.insert(
        &SHADER,
        Shader::from_wesl(
            include_str!("../../assets/shaders/rsf_probe_assemble.wesl"),
            "embedded://rsf_game/rsf_probe_assemble.wesl",
        ),
    );
}

pub fn add_render_systems(app: &mut App) {
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render_app
        .add_systems(RenderStartup, init_pipeline)
        .add_systems(
            Core3d,
            assemble_probe
                .before(rrp_lighting)
                .in_set(Core3dSystems::MainPass),
        );
}

fn init_pipeline(mut commands: Commands, cache: Res<PipelineCache>, device: Res<RenderDevice>) {
    let layout = BindGroupLayoutDescriptor::new(
        "probe_assemble_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture_2d(TextureSampleType::Float { filterable: true }),
                sampler(SamplerBindingType::Filtering),
            ),
        ),
    );
    let queue = |entry: &'static str| {
        cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some(format!("probe_assemble_{entry}").into()),
            layout: vec![layout.clone()],
            vertex: VertexState {
                shader: SHADER,
                ..default()
            },
            fragment: Some(FragmentState {
                shader: SHADER,
                entry_point: Some(entry.into()),
                targets: vec![Some(ColorTargetState {
                    format: TextureFormat::Rgba16Float,
                    blend: None,
                    write_mask: ColorWrites::ALL,
                })],
                ..default()
            }),
            ..default()
        })
    };
    let (flip, down) = (queue("flip"), queue("down"));
    let sampler = device.create_sampler(&SamplerDescriptor {
        mag_filter: FilterMode::Linear,
        min_filter: FilterMode::Linear,
        ..default()
    });
    commands.insert_resource(AssemblePipeline {
        layout,
        sampler,
        flip,
        down,
    });
}

fn assemble_probe(
    _view: ViewQuery<(), With<RrpCamera>>,
    targets: Option<Res<ProbeTargets>>,
    pipe: Option<Res<AssemblePipeline>>,
    images: Res<RenderAssets<GpuImage>>,
    cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let (Some(t), Some(pipe)) = (targets.filter(|t| t.rendering), pipe) else {
        return;
    };
    let (Some(flip), Some(down), Some(cube)) = (
        cache.get_render_pipeline(pipe.flip),
        cache.get_render_pipeline(pipe.down),
        images.get(&t.cube),
    ) else {
        return;
    };
    let Some(faces) = t.faces.iter().map(|h| images.get(h)).collect::<Option<Vec<_>>>() else {
        return;
    };
    let layout = cache.get_bind_group_layout(&pipe.layout);
    let level = |mip: u32, layer: u32| {
        cube.texture.create_view(&TextureViewDescriptor {
            dimension: Some(TextureViewDimension::D2),
            base_mip_level: mip,
            mip_level_count: Some(1),
            base_array_layer: layer,
            array_layer_count: Some(1),
            ..default()
        })
    };
    let mut blit = |pipeline: &RenderPipeline, src: &TextureView, dst: &TextureView| {
        let bind_group = ctx.render_device().create_bind_group(
            "probe_assemble",
            &layout,
            &BindGroupEntries::sequential((src, &pipe.sampler)),
        );
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("probe_assemble"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: dst,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(Default::default()),
                    store: StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_render_pipeline(pipeline);
        pass.set_bind_group(0, &bind_group, &[]);
        pass.draw(0..3, 0..1);
    };
    for (layer, face) in (0u32..).zip(&faces) {
        blit(flip, &face.texture_view, &level(0, layer));
        for mip in 1..cube.texture.mip_level_count() {
            blit(down, &level(mip - 1, layer), &level(mip, layer));
        }
    }
}
