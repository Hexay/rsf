//! Our side of a material run for the RustSurface families: rsf-game's own mapping (material ->
//! `Surface` -> RustSurface uniform, compiled in from its sources) feeding the assembled WGSL.

use super::draw::{self, Job};
use super::gpu::Gpu;
use super::wgsl;
use crate::assets::{FoundMaterial, FullShader, Res};
use crate::material::{
    ext, family,
    standard::srgb_to_linear,
    surface::{Alpha, Surface},
};
use crate::scene::{self, Image, Target, Vertex};
use crate::{textures, values};
use rsf_assets::Resolver;
use rsf_assets::typed::TexEnv;
use rsf_assets::upload::Role;
use std::collections::BTreeMap;

pub struct Ours {
    /// RustSurface flag bits (rust_surface_bindings.wesl).
    pub flags: u32,
    pub surface: Surface,
    pub unconsumed: Vec<String>,
    /// Texture loads that failed (slot role, error).
    pub load_errors: Vec<String>,
    pub targets: Vec<Target>,
}

fn f32s(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|f| f.to_le_bytes()).collect()
}

/// `OracleUniform` of surface.wgsl.
fn oracle_uniform(s: &Surface) -> Vec<u8> {
    let [r, g, b, a] = s.tint;
    let [sx, sy, tx, ty] = s.main_st;
    let [cx, cy, cz] = scene::CAMERA;
    let cutoff = match s.alpha {
        Alpha::Mask(c) => c,
        _ => -1.0,
    };
    f32s(&[
        srgb_to_linear(r),
        srgb_to_linear(g),
        srgb_to_linear(b),
        a,
        sx,
        0.0,
        0.0,
        0.0,
        0.0,
        sy,
        0.0,
        0.0,
        tx,
        ty,
        1.0,
        0.0,
        cx,
        cy,
        -cz,
        1.0,
        cutoff,
        s.reflectance,
        0.0,
        0.0,
    ])
}

pub fn run(
    gpu: &Gpu,
    res: &Resolver<'_>,
    m: &FoundMaterial<'_>,
    sh: &FullShader<'_>,
    scene: (&[Vertex], &[u32]),
    size: (u32, u32),
    overrides: Option<&str>,
) -> Res<Ours> {
    let mut images: Vec<Image> = Vec::new();
    let mut load_errors = Vec::new();
    let mut load = |env: &TexEnv, role: Role| -> Option<usize> {
        match textures::load(res, m.at, env, role) {
            Ok(img) => {
                images.push(img);
                Some(images.len() - 1)
            }
            Err(e) => {
                load_errors.push(format!("{role:?}: {e}"));
                None
            }
        }
    };
    let mapped = family::map(&m.material, Some(&sh.meta), &mut load);
    let e = ext::extension(&mapped.surface, &|i| i);
    let white = textures::builtin("white", 2);
    let base = mapped.surface.albedo.map(|t| t.image);
    let mut tex: BTreeMap<(u32, u32), &Image> = BTreeMap::new();
    tex.insert((1, 2), base.map_or(&white, |i| &images[i]));
    for (k, img) in e.images().iter().enumerate() {
        if let Some(i) = img {
            tex.insert((2, 101 + k as u32), &images[*i]);
        }
    }
    let mut module = wgsl::surface_module()?;
    if let Some(o) = overrides {
        module = wgsl::apply_overrides(&module, o);
    }
    let props: Vec<f32> = overrides
        .and_then(|o| o.lines().find_map(|l| l.trim().strip_prefix("// props:")))
        .map(|list| {
            list.split(',')
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default()
        .iter()
        .flat_map(|n| values::material_value(&m.material, &sh.meta, n))
        .chain(std::iter::repeat(0.0))
        .take(32 * 4)
        .collect();
    let job = Job {
        wgsl: &module,
        uniforms: BTreeMap::from([
            ((1, 0), oracle_uniform(&mapped.surface)),
            ((1, 3), f32s(&props)),
            ((2, 100), e.params.bytes()),
        ]),
        textures: tex,
        vertices: scene.0,
        indices: scene.1,
        targets: 4,
        width: size.0,
        height: size.1,
    };
    let targets = draw::run(gpu, &job)?;
    Ok(Ours {
        flags: e.params.flags,
        surface: mapped.surface,
        unconsumed: mapped.unconsumed,
        load_errors,
        targets,
    })
}
