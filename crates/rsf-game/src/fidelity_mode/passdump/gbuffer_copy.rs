//! The RRP G-buffer for `--dump-passes`: bevy's deferred target has no COPY_SRC usage, so a
//! fullscreen pass (`assets/shaders/rrp_copy.wesl`) copies it into a copyable Rgba32Uint texture
//! first; `render::decode` unpacks it into vanilla's four targets.

use super::PassDump;
use super::render::{Copied, Copies, new_request, push_copy, targets_per_dump};
use crate::rrp::{COPY_SHADER, RrpCamera};
use bevy::core_pipeline::prepass::ViewPrepassTextures;
use bevy::prelude::*;
use bevy::render::render_resource::binding_types::texture_2d;
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, ViewQuery};
use bevy::render::RenderStartup;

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
        &BindGroupLayoutEntries::single(ShaderStages::FRAGMENT, texture_2d(TextureSampleType::Uint)),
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

pub fn copy_gbuffer(
    view: ViewQuery<&ViewPrepassTextures, With<RrpCamera>>,
    pipe: Res<GBufferCopyPipeline>,
    cache: Res<PipelineCache>,
    dump: Res<PassDump>,
    mut copies: ResMut<Copies>,
    mut last: Local<u64>,
    mut ctx: RenderContext,
) {
    let (Some(pipeline), Some(deferred)) = (
        cache.get_render_pipeline(pipe.id),
        view.into_inner().deferred.as_ref(),
    ) else {
        return;
    };
    let Some(seq) = new_request(&dump, &mut last) else {
        return;
    };
    let src = &deferred.texture.texture;
    let size = src.size();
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
        &BindGroupEntries::single(&deferred.texture.default_view),
    );
    {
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
    }
    let job = (seq, targets_per_dump(true), Copied::GBuffer);
    push_copy(&mut ctx, &mut copies, job, &copy, TextureAspect::All);
}
