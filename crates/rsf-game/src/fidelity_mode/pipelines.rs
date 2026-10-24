//! Render pipelines still compiling, mirrored into the main world for `Readiness`: a frame taken
//! while Bevy compiles pipelines skips the draws that need them (under a frame debugger the first
//! scene rendered only the clear colour).

use bevy::prelude::*;
use bevy::render::render_resource::PipelineCache;
use bevy::render::{Render, RenderApp, RenderSystems};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Resource, Clone, Default)]
pub struct PipelinesPending(Arc<AtomicUsize>);

impl PipelinesPending {
    pub fn count(&self) -> usize {
        self.0.load(Ordering::Relaxed)
    }
}

pub fn add_pipeline_tracking(app: &mut App) {
    let pending = PipelinesPending::default();
    app.insert_resource(pending.clone());
    if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
        render_app
            .insert_resource(pending)
            .add_systems(Render, count_waiting.in_set(RenderSystems::Cleanup));
    }
}

fn count_waiting(cache: Res<PipelineCache>, pending: Res<PipelinesPending>) {
    pending
        .0
        .store(cache.waiting_pipelines().count(), Ordering::Relaxed);
}
