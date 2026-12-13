//! Opaque static meshes of shaders nobody ported by hand, drawn into the RRP G-buffer with
//! vanilla's own DEFERRED pass, translated at load by `rsf_shader_xlate`.
//! docs/client/MATERIALS-XLATE.md.
//!
//! No Bevy shader assets or handles here (pipelines are built on the wgpu device), so this
//! module takes no shader-handle UUID range.

mod cache;
mod defaults;
mod draws;
mod extract;
pub mod forward;
pub mod globals;
#[allow(dead_code)]
pub mod pack;
mod pipeline;
mod render;
pub mod route;
pub mod skin;
pub mod source;
pub mod streams;
mod vertex;

use crate::material::ext::flag::{XLATE_DRAWN, XLATE_FORWARD_DRAWN};
use crate::material::gpu::RustMaterial;
use crate::mesh::channels::Channels;
use bevy::prelude::*;
use bevy::render::settings::WgpuSettings;
use cache::Verdict;
use crossbeam_channel::{Receiver, unbounded};
use rsf_shader_xlate::gpu::wgpu;
use source::Source;
use std::collections::HashMap;
use std::sync::Arc;

/// A static draw whose G-buffer texels come from its shader's translated pass.
#[derive(Component, Clone)]
pub struct XlateDraw(pub Arc<Source>);

/// The material copy the draws of a source carry and the flag that stops its own draw
/// ([`drawn_flag`]), by `Source::key`.
#[derive(Resource, Default)]
pub struct Twins(pub HashMap<usize, (Handle<RustMaterial>, u32)>);

pub fn drawn_flag(source: &Source) -> u32 {
    if source.forward.is_some() { XLATE_FORWARD_DRAWN } else { XLATE_DRAWN }
}

/// From the render world: a source started drawing, or stopped for good.
#[derive(Resource)]
struct Verdicts(Receiver<Verdict>);

pub struct MatXlatePlugin;

impl Plugin for MatXlatePlugin {
    fn build(&self, app: &mut App) {
        // What Bevy hands wgpu unless overridden: FXC when no dxcompiler.dll is beside the game.
        let fxc = matches!(WgpuSettings::default().dx12_shader_compiler, wgpu::Dx12Compiler::Fxc);
        let (tx, rx) = unbounded();
        app.insert_resource(Verdicts(rx)).add_systems(PostUpdate, apply_verdicts);
        render::add_render_systems(app, fxc, tx);
    }
}

/// Our own G-buffer draw of a source's materials stops while the translated pass draws them.
fn apply_verdicts(
    verdicts: Res<Verdicts>,
    twins: Res<Twins>,
    mut materials: ResMut<Assets<RustMaterial>>,
    mut waiting: Local<Vec<Verdict>>,
) {
    waiting.extend(verdicts.0.try_iter());
    waiting.retain(|(key, drawn)| {
        let Some((mut m, flag)) = twins.0.get(key).and_then(|(h, flag)| Some((materials.get_mut(h)?, *flag))) else {
            return true;
        };
        let flags = &mut m.extension.params.flags2;
        *flags = if *drawn { *flags | flag } else { *flags & !flag };
        false
    });
}
