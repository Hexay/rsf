//! RRP's deferred lighting after the G-buffer (order of `CameraRenderer`'s deferred path):
//! `Hidden/RustRenderPipeline/DeferredIndirectLighting` pass 0 (indirect diffuse + specular
//! from ambient SH and the sky reflection) and pass 1 (added into the camera colour = RT3),
//! then `Hidden/RustRenderPipeline/DeferredLighting` pass "Directional Lighting" for the sun
//! (shadowed when the scene has `shadow`'s atlas). All fullscreen vertex-id triangles reading the G-buffer by global name.

use super::bind::{self, View};
use super::globals::SceneGlobals;
use super::program::{self, PassProgram};
use crate::assets::{FullShader, Res};
use crate::d3d::device::Dx;
use crate::d3d::pipeline::Bindings;
use crate::d3d::scene::SceneTargets;
use crate::values;
use std::collections::HashMap;

pub const INDIRECT_SHADER: &str = "Hidden/RustRenderPipeline/DeferredIndirectLighting";
pub const LIGHTING_SHADER: &str = "Hidden/RustRenderPipeline/DeferredLighting";

/// Scratch targets after RT0..RT3.
pub const RT_INDIRECT_DIFFUSE: usize = 4;
pub const RT_INDIRECT_SPECULAR: usize = 5;

/// Bindings of a pass shader: constant buffers from the globals, textures from `views` by
/// global name (else white 2D / black cube).
pub fn pass_bindings(
    dx: &Dx,
    pp: &PassProgram,
    globals: &SceneGlobals,
    views: &HashMap<String, View>,
) -> Res<Bindings> {
    let fill =
        |cb: &rsf_assets::shader::params::CBuffer| values::fill_globals(cb, &|n| globals.get(n));
    let tex =
        |t: &rsf_assets::shader::params::TextureSlot| views.get(&t.name).map(|v| (v.clone(), None));
    let default_name = |t: &rsf_assets::shader::params::TextureSlot| {
        if t.dim == 4 { "black" } else { "white" }.to_string()
    };
    let stage = |layout: &rsf_assets::shader::params::Layout| -> Res<_> {
        let mut s = bind::stage(dx, layout, &fill, &tex, &default_name)?;
        for (name, reg) in layout.buffers.iter().filter(|b| b.1 >= 0) {
            if let Some(v) = views.get(name) {
                s.srv.push((*reg as u32, v.clone()));
            }
        }
        Ok(s)
    };
    Ok(Bindings {
        vs: stage(&pp.vs_layout)?,
        ps: stage(&pp.ps_layout)?,
    })
}

/// The G-buffer and depth under their global names.
pub fn gbuffer_views(t: &SceneTargets) -> HashMap<String, View> {
    let mut v = HashMap::new();
    for i in 0..4 {
        v.insert(format!("_CameraGBufferTexture{i}"), t.rts[i].srv.clone());
    }
    v.insert("_CameraDepthTexture".into(), t.depth_srv.clone());
    v
}

fn pass(dx: &Dx, sh: &FullShader<'_>, name: &str, keywords: &[&str]) -> Res<PassProgram> {
    let at = program::find_pass(&sh.meta, name)
        .ok_or_else(|| format!("{}: no pass {name:?}", sh.meta.name))?;
    program::load(dx, &sh.full, at, keywords)
}

/// Runs indirect + combine + directional into RT3. `extra` adds scene textures and buffers by
/// global name (sky reflection, probe, shadow atlas); `dir_keywords` picks the directional
/// variant (none = shadows off).
#[allow(clippy::too_many_arguments)]
pub fn run(
    dx: &Dx,
    t: &SceneTargets,
    indirect: &FullShader<'_>,
    lighting: &FullShader<'_>,
    globals: &SceneGlobals,
    extra: &HashMap<String, View>,
    dir_keywords: &[&str],
    asm_dir: &std::path::Path,
) -> Res<()> {
    let mut views = gbuffer_views(t);
    views.extend(extra.iter().map(|(k, v)| (k.clone(), v.clone())));

    let p0 = pass(dx, indirect, "DeferredIndirectLighting", &[])?;
    p0.write_asm(asm_dir, "indirect")?;
    let b0 = pass_bindings(dx, &p0, globals, &views)?;
    t.clear(dx, RT_INDIRECT_DIFFUSE, [0.0; 4]);
    t.clear(dx, RT_INDIRECT_SPECULAR, [0.0; 4]);
    t.fullscreen(
        dx,
        &p0.program,
        &b0,
        None,
        &[RT_INDIRECT_DIFFUSE, RT_INDIRECT_SPECULAR],
        false,
    );

    views.insert(
        "_IndirectDiffuseTexture".into(),
        t.rts[RT_INDIRECT_DIFFUSE].srv.clone(),
    );
    views.insert(
        "_IndirectSpecularTexture".into(),
        t.rts[RT_INDIRECT_SPECULAR].srv.clone(),
    );
    let p1 = pass(dx, indirect, "CombineLighting", &[])?;
    p1.write_asm(asm_dir, "combine")?;
    let b1 = pass_bindings(dx, &p1, globals, &views)?;
    t.fullscreen(dx, &p1.program, &b1, None, &[3], true);

    let p2 = pass(dx, lighting, "Directional Lighting", dir_keywords)?;
    p2.write_asm(asm_dir, "directional")?;
    let b2 = pass_bindings(dx, &p2, globals, &views)?;
    t.fullscreen(dx, &p2.program, &b2, None, &[3], true);
    Ok(())
}
