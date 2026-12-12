//! The reference side: each step's original DXBC on D3D11, steps chained through their own
//! outputs.

use super::chain::{Step, Tex};
use super::inputs::LINEAR_CLAMP;
use crate::assets::{FullShader, Res};
use crate::d3d::device::Dx;
use crate::d3d::pipeline::Bindings;
use crate::d3d::readback::RtFormat;
use crate::d3d::resources::texture_view;
use crate::d3d::scene::SceneTargets;
use crate::refscene::bind::{self, View};
use crate::refscene::program;
use crate::scene::{Image, Target};
use crate::values;
use rsf_assets::shader::params::{CBuffer, Layout, TextureSlot};
use std::collections::HashMap;

/// Every step's output, in step order.
pub fn run(
    dx: &Dx,
    shaders: &[FullShader<'_>],
    steps: &[Step],
    inputs: &HashMap<Tex, Image>,
) -> Res<Vec<Target>> {
    let mut views: HashMap<Tex, View> = HashMap::new();
    for (tex, img) in inputs {
        views.insert(*tex, texture_view(&dx.device, img)?);
    }
    let mut out = Vec::new();
    for step in steps {
        let sh = &shaders[step.shader];
        let at = super::locate(sh, step)?;
        let prog = program::load(dx, &sh.full, at, &step.keywords)?;
        let fill = |cb: &CBuffer| values::fill_globals(cb, &|n| super::global(step, n));
        let tex = |t: &TextureSlot| {
            let (_, id) = step.inputs.iter().find(|(n, _)| *n == t.name)?;
            Some((views.get(id)?.clone(), Some(LINEAR_CLAMP)))
        };
        let white = |_: &TextureSlot| "white".to_string();
        let stage = |l: &Layout| bind::stage(dx, l, &fill, &tex, &white);
        let b = Bindings {
            vs: stage(&prog.vs_layout)?,
            ps: stage(&prog.ps_layout)?,
        };
        let rt = SceneTargets::new(dx, step.size.0, step.size.1, &[RtFormat::Rgba16f])?;
        rt.fullscreen(dx, &prog.program, &b, None, &[0], false);
        out.push(rt.read(dx, 0)?);
        views.insert(step.output, rt.rts[0].srv.clone());
    }
    Ok(out)
}
