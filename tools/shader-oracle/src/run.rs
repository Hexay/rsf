//! `run`: one material through both sides at its DEFERRED pass, compared per G-buffer term,
//! with images and `report.md` under the output directory.

use crate::assets::{self, FoundMaterial, Res};
use crate::d3d::device::Dx;
use crate::diff::{self, TargetDiff};
use crate::gbuffer;
use crate::ours::{self, gpu::Gpu};
use crate::reference;
use crate::report;
use crate::scene::{self, Target};
use rsf_assets::Resolver;
use std::path::{Path, PathBuf};

pub struct Options {
    pub size: (u32, u32),
    /// Keywords added to the material's own (e.g. global ones), `-KW` removes one.
    pub keywords: Vec<String>,
    pub out: PathBuf,
    /// WGSL functions replacing same-named production ones on our side (`--override`).
    pub overrides: Option<String>,
}

pub struct Outcome {
    /// The reference G-buffer layout (RT2.w material tag).
    pub layout: &'static str,
    pub material: String,
    pub shader: String,
    pub exact: bool,
    pub terms: Vec<(&'static str, TargetDiff)>,
}

/// G-buffer term and the register it lives in (both sides write the same register).
const TERMS: [(&str, usize); 6] = [
    ("diffuse rgb (RT0)", 0),
    ("occlusion (RT0.a)", 0),
    ("F0 rgb (RT1)", 1),
    ("smoothness (RT1.a)", 1),
    ("normal (RT2, decoded)", 2),
    ("emission+indirect (RT3.rgb)", 3),
];

fn channels(t: &Target, keep: [bool; 4]) -> Target {
    Target {
        width: t.width,
        height: t.height,
        pixels: t
            .pixels
            .iter()
            .map(|p| [0, 1, 2, 3].map(|c| if keep[c] { p[c] } else { 0.0 }))
            .collect(),
    }
}

/// The first DEFERRED pass as (sub-shader, pass).
fn deferred_pass(sh: &rsf_assets::shader::Shader) -> Option<(usize, usize)> {
    sh.sub_shaders.iter().enumerate().find_map(|(si, s)| {
        s.passes
            .iter()
            .position(|p| {
                p.tags
                    .iter()
                    .any(|(k, v)| k.eq_ignore_ascii_case("LightMode") && v == "DEFERRED")
            })
            .map(|pi| (si, pi))
    })
}

pub fn run_material<'a>(
    dx: &Dx,
    gpu: &Gpu,
    res: &'a Resolver<'a>,
    m: &FoundMaterial<'a>,
    opts: &Options,
) -> Res<Outcome> {
    let sh = assets::material_shader(res, m)?;
    let pass = deferred_pass(&sh.meta)
        .ok_or_else(|| format!("{}: no DEFERRED pass (forward-only shader)", sh.meta.name))?;
    let mut enabled: Vec<&str> = m
        .material
        .valid_keywords
        .iter()
        .map(|k| k.as_ref())
        .collect();
    for k in &opts.keywords {
        match k.strip_prefix('-') {
            Some(off) => enabled.retain(|e| *e != off),
            None => enabled.push(k),
        }
    }
    let (verts, idx) = scene::quad();
    let r = reference::run(dx, res, m, &sh, pass, &enabled, (&verts, &idx), opts.size)?;
    // `--variant` keywords count for our mapping too, as if the material enabled them.
    let mut mine = FoundMaterial {
        at: m.at,
        material: m.material.clone(),
    };
    for k in &opts.keywords {
        match k.strip_prefix('-') {
            Some(off) => mine.material.valid_keywords.retain(|e| e != off),
            None => mine.material.valid_keywords.push(k.clone().into()),
        }
    }
    let o = ours::surface::run(
        gpu,
        res,
        &mine,
        &sh,
        (&verts, &idx),
        opts.size,
        opts.overrides.as_deref(),
    )?;

    let get = |i: usize| -> Res<&Target> {
        r.targets
            .get(i)
            .and_then(Option::as_ref)
            .ok_or_else(|| format!("reference wrote no RT{i}").into())
    };
    let mut terms = Vec::new();
    for (name, reg) in TERMS {
        let (a, b) = match name {
            n if n.starts_with("normal") => {
                let rt2 = get(reg)?;
                let foliage = gbuffer::is_foliage(rt2);
                (
                    gbuffer::reference_normals(rt2),
                    gbuffer::our_normals(&o.targets[reg], foliage),
                )
            }
            n if n.starts_with("emission") => {
                (gbuffer::rgb(get(reg)?), gbuffer::rgb(&o.targets[reg]))
            }
            n if n.contains(".a)") => {
                let k = [false, false, false, true];
                (channels(get(reg)?, k), channels(&o.targets[reg], k))
            }
            _ => {
                let k = [true, true, true, false];
                (channels(get(reg)?, k), channels(&o.targets[reg], k))
            }
        };
        let stem = name
            .split_whitespace()
            .next()
            .unwrap_or("t")
            .replace('+', "_");
        diff::write_images(&opts.out, &stem, &a, &b)?;
        terms.push((name, diff::compare(&a, &b)));
    }
    let foliage = get(2).is_ok_and(gbuffer::is_foliage);
    let out = Outcome {
        layout: if foliage {
            "foliage: RT1 = translucency colour, not F0"
        } else {
            "standard"
        },
        material: m.material.name.to_string(),
        shader: sh.meta.name.clone(),
        exact: r.vs.exact && r.ps.exact,
        terms,
    };
    report::write(&opts.out, &out, &r, &o, &enabled, &dx.adapter, &gpu.adapter)?;
    Ok(out)
}

/// `devices --material <name>`: the reference on the hardware adapter vs on WARP, per target.
pub fn devices<'a>(res: &'a Resolver<'a>, name: &str, opts: &Options) -> Res<bool> {
    let m = assets::material_by_name(res, name)?;
    let sh = assets::material_shader(res, &m)?;
    let pass = deferred_pass(&sh.meta).ok_or("no DEFERRED pass")?;
    let enabled: Vec<&str> = m
        .material
        .valid_keywords
        .iter()
        .map(|k| k.as_ref())
        .collect();
    let (verts, idx) = scene::quad();
    let mut runs = Vec::new();
    for warp in [false, true] {
        let dx = crate::d3d::device::create(warp)?;
        let r = reference::run(&dx, res, &m, &sh, pass, &enabled, (&verts, &idx), opts.size)?;
        runs.push((dx.adapter, r.targets));
    }
    println!(
        "{} ({}): {:?} vs {:?}",
        name, sh.meta.name, runs[0].0, runs[1].0
    );
    println!("{}", diff::HEADER);
    for (i, (a, b)) in runs[0].1.iter().zip(&runs[1].1).enumerate() {
        if let (Some(a), Some(b)) = (a, b) {
            println!("{}", diff::row(&format!("RT{i} raw"), &diff::compare(a, b)));
        }
    }
    Ok(true)
}

/// `run --material <name|section:pathid>`.
pub fn cli<'a>(res: &'a Resolver<'a>, name: &str, warp: bool, opts: &Options) -> Res<bool> {
    let m = assets::material_by_name(res, name)?;
    let dx = crate::d3d::device::create(warp)?;
    let gpu = ours::gpu::create(warp)?;
    let o = run_material(&dx, &gpu, res, &m, opts)?;
    println!(
        "{} ({}), variant {}",
        o.material,
        o.shader,
        if o.exact { "exact" } else { "closest" }
    );
    println!("{}", diff::HEADER);
    for (n, d) in &o.terms {
        println!("{}", diff::row(n, d));
    }
    println!("-> {}", Path::new(&opts.out).join("report.md").display());
    Ok(true)
}
