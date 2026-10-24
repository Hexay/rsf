//! The RRP G-buffer and class ids for `--dump-passes`: bevy's deferred and lighting-pass-id
//! targets have no COPY_SRC usage, so a fullscreen pass (`assets/shaders/rrp_copy.wesl`) copies
//! each into a copyable Rgba32Uint texture first; `render::decode` unpacks the G-buffer into
//! vanilla's four targets. Bevy's lighting pass id is unused on the RRP path, so our materials
//! write a pixel class id there (`fidelity::attrib::classes`).

use super::PassDump;
use super::Target;
use super::render::{Copied, Copies, new_request, push_copy, targets_per_dump};
use crate::rrp::{COPY_SHADER, RrpCamera};
use bevy::core_pipeline::prepass::ViewPrepassTextures;
use bevy::prelude::*;
use bevy::render::RenderStartup;
use bevy::render::render_resource::binding_types::texture_2d;
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, ViewQuery};

#[derive(Resource)]
pub struct GBufferCopyPipeline {
    layout: BindGroupLayoutDescriptor,
    id: CachedRenderPipelineId,
}

pub fn init(render_app: &mut SubApp) {
    render_app.add_systems(RenderStartup, init_pipeline);
}

fn init_pipeline(mut commands: Commands, cache: Res<PipelineCache>) {
    let layout = BindGroupLayoutDescriptor::new(
        "rrp_gbuffer_copy_layout",
        &BindGroupLayoutEntries::single(
            ShaderStages::FRAGMENT,
            texture_2d(TextureSampleType::Uint),
        ),
    );
    let id = cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("rrp_gbuffer_copy".into()),
        layout: vec![layout.clone()],
        vertex: VertexState {
            shader: COPY_SHADER,
            ..default()
        },
        fragment: Some(FragmentState {
            shader: COPY_SHADER,
            targets: vec![Some(ColorTargetState {
                format: TextureFormat::Rgba32Uint,
                blend: None,
                write_mask: ColorWrites::ALL,
            })],
            ..default()
        }),
        ..default()
    });
    commands.insert_resource(GBufferCopyPipeline { layout, id });
}

/// `src` drawn into a new copyable Rgba32Uint texture of `size`.
fn copy_to_uint(
    ctx: &mut RenderContext,
    pipe: &GBufferCopyPipeline,
    cache: &PipelineCache,
    pipeline: &RenderPipeline,
    src: &TextureView,
    size: Extent3d,
) -> Texture {
    let copy = ctx.render_device().create_texture(&TextureDescriptor {
        label: Some("rrp gbuffer copy"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: TextureFormat::Rgba32Uint,
        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let target = copy.create_view(&TextureViewDescriptor::default());
    let bind_group = ctx.render_device().create_bind_group(
        "rrp_gbuffer_copy",
        &cache.get_bind_group_layout(&pipe.layout),
        &BindGroupEntries::single(src),
    );
    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("rrp_gbuffer_copy"),
        color_attachments: &[Some(RenderPassColorAttachment {
            view: &target,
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
    drop(pass);
    copy
}

pub fn copy_gbuffer(
    view: ViewQuery<&ViewPrepassTextures, With<RrpCamera>>,
    pipe: Res<GBufferCopyPipeline>,
    cache: Res<PipelineCache>,
    dump: Res<PassDump>,
    mut copies: ResMut<Copies>,
    mut last: Local<u64>,
    mut ctx: RenderContext,
) {
    let textures = view.into_inner();
    let (Some(pipeline), Some(deferred), Some(class)) = (
        cache.get_render_pipeline(pipe.id),
        textures.deferred.as_ref(),
        textures.deferred_lighting_pass_id.as_ref(),
    ) else {
        return;
    };
    let Some(seq) = new_request(&dump, &mut last) else {
        return;
    };
    let total = targets_per_dump(true);
    let size = deferred.texture.texture.size();
    for (src, what) in [
        (&deferred.texture.default_view, Copied::GBuffer),
        (&class.texture.default_view, Copied::One(Target::Class)),
    ] {
        let copy = copy_to_uint(&mut ctx, &pipe, &cache, pipeline, src, size);
        push_copy(
            &mut ctx,
            &mut copies,
            (seq, total, what),
            &copy,
            TextureAspect::All,
        );
    }
}
