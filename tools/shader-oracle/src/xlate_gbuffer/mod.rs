//! `xlate-sweep`: the DEFERRED pass of shaders rsf-game has not hand-ported, original DXBC on
//! D3D11 vs its `rsf-shader-xlate` translation on wgpu, per material. Two comparisons: the raw
//! float targets, and the G-buffer terms after rsf-game's conversion pass, against the reference
//! quantised to vanilla's target formats. One `summary.md` per shader in `sweep`'s layout plus a
//! `raw` column, and `coverage.md`. docs/client/MATERIALS-XLATE.md § Verification.

#[allow(dead_code)]
#[path = "../../../../crates/rsf-game/src/mat_xlate/pack.rs"]
pub mod pack;
#[path = "../../../../crates/rsf-game/src/rrp/gbuffer.rs"]
mod packed;
#[allow(dead_code)]
#[path = "../../../../crates/rsf-game/src/mat_xlate/route.rs"]
pub mod route;
pub mod translated;

use crate::assets::{self, FoundMaterial, Res};
use crate::diff::TargetDiff;
use crate::d3d::device::Dx;
use crate::material::family::family_of;
use crate::material::surface::Family;
use crate::run::{self, Outcome};
use crate::scene::{self, Target};
use crate::sweep::{self, Member};
use crate::values::{self, Source};
use crate::xlate_post::translated::{self as device, Gpu};
use crate::{d3d, diff, gbuffer, reference, slug};
use half::f16;
use rsf_assets::Resolver;
use rsf_assets::shader::program::Stage;
use rsf_assets::shader::variant;
use rsf_shader_xlate::gpu::Route;
use rsf_shader_xlate::{Translator, find};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;
use translated::{Drawn, MeshIn};

pub struct Args<'a> {
    pub sample: usize,
    /// Only this shader, whatever its family.
    pub shader: Option<&'a str>,
    /// Hand-ported families too.
    pub all: bool,
    pub size: (u32, u32),
    pub keywords: &'a [String],
    pub out: &'a Path,
}

struct Ctx<'a> {
    dx: Dx,
    gpu: Gpu,
    packer: pack::Packer,
    translator: Translator,
    res: &'a Resolver<'a>,
    args: &'a Args<'a>,
    /// Per shader: fields a sampled variant reads that nothing feeds (zero on both sides).
    unfed: RefCell<BTreeMap<String, BTreeSet<String>>>,
}

fn srgb_encode(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn unorm(v: f32, max: f32) -> f32 {
    (v.clamp(0.0, 1.0) * max + 0.5).floor() / max
}

/// A float target as vanilla's target `index` stores it: RT0 and RT1 as their sRGB bytes / 255
/// (so a rounding tie is one 8-bit step wherever it falls), RT2 and RT3 as read back.
fn quantise(t: &Target, index: usize) -> Target {
    let texel = |p: [f32; 4]| match index {
        0 | 1 => {
            let c = |v: f32| unorm(srgb_encode(v.clamp(0.0, 1.0)), 255.0);
            [c(p[0]), c(p[1]), c(p[2]), unorm(p[3], 255.0)]
        }
        2 => [unorm(p[0], 1023.0), unorm(p[1], 1023.0), unorm(p[2], 1023.0), unorm(p[3], 3.0)],
        _ => p.map(|v| f16::from_f32(v).to_f32()),
    };
    Target {
        width: t.width,
        height: t.height,
        pixels: t.pixels.iter().map(|&p| texel(p)).collect(),
    }
}

/// A decoded RT0 or RT1 back in its stored form.
fn srgb_bytes(t: &Target) -> Target {
    Target {
        width: t.width,
        height: t.height,
        pixels: t.pixels.iter().map(|p| [srgb_encode(p[0]), srgb_encode(p[1]), srgb_encode(p[2]), p[3]]).collect(),
    }
}

fn stacked(targets: &[&Target]) -> Target {
    Target {
        width: targets.first().map_or(0, |t| t.width),
        height: targets.iter().map(|t| t.height).sum(),
        pixels: targets.iter().flat_map(|t| t.pixels.iter().copied()).collect(),
    }
}

fn run_material(ctx: &Ctx<'_>, m: &FoundMaterial<'_>) -> Res<Outcome> {
    let (res, size) = (ctx.res, ctx.args.size);
    let sh = assets::material_shader(res, m)?;
    let pass = route::deferred_pass(&sh.meta).ok_or("no DEFERRED pass")?;
    let mut enabled: Vec<&str> = m.material.valid_keywords.iter().map(|k| k.as_ref()).collect();
    for k in ctx.args.keywords {
        match k.strip_prefix('-') {
            Some(off) => enabled.retain(|e| *e != off),
            None => enabled.push(k),
        }
    }
    for stage in [Stage::Hull, Stage::Domain, Stage::Geometry] {
        if variant::select_in(&sh.full, pass.0, pass.1, stage, &enabled).is_some() {
            return Err(format!("the pass has a {} stage", stage.short()).into());
        }
    }
    let (verts, idx) = scene::quad();
    let r = reference::run(&ctx.dx, res, m, &sh, pass, &enabled, (&verts, &idx), size)?;
    let want: Vec<&Target> = r.targets.iter().take(4).map_while(Option::as_ref).collect();
    if want.len() < 4 {
        return Err(format!("the reference wrote {} float targets, not 4", want.len()).into());
    }
    let unfed = r.reads.iter().filter(|x| x.2 == Source::Zero).filter_map(|x| x.1.split(' ').next());
    ctx.unfed.borrow_mut().entry(sh.meta.name.clone()).or_default().extend(unfed.map(str::to_string));
    let xpass = ctx.translator.pass(&find::pass_blobs(&sh.full, pass, &enabled)?)?;
    let images: Vec<_> = [&xpass.vs_layout, &xpass.ps_layout]
        .into_iter()
        .flat_map(|layout| reference::material_textures(res, m, &sh, layout))
        .map(|(_, name, image, _)| (name, image))
        .collect();
    let size_of = |name: &str| images.iter().find(|(n, _)| n == name).map(|(_, i)| (i.width, i.height));
    let globals = |name: &str| {
        let fixed = |n: &str| values::global(n, size.0, size.1);
        let (source, value) = values::value(&m.material, &sh.meta, name, &size_of, &fixed);
        (source != Source::Zero).then_some(value)
    };
    let got = translated::run((&ctx.gpu, Some(&ctx.packer)), &xpass, &globals, &images, &MeshIn::quad(&verts, &idx), size, want.len())?;
    Ok(Outcome {
        layout: if gbuffer::is_foliage(want[2]) { "foliage" } else { "standard" },
        material: m.material.name.to_string(),
        shader: sh.meta.name.clone(),
        exact: r.vs.exact && r.ps.exact,
        terms: terms(&want, &got, &m.material.name),
    })
}

/// Every G-buffer term of the reference's float targets, quantised to vanilla's formats, against
/// the packed G-buffer decoded, then the float targets against the translated pass's own.
pub fn terms(want: &[&Target], got: &Drawn, name: &str) -> Vec<(&'static str, TargetDiff)> {
    let quantised: Vec<Target> = want.iter().enumerate().map(|(i, t)| quantise(t, i)).collect();
    let mut terms = Vec::new();
    let stored: Vec<Target> = got.packed.iter().flatten().enumerate().map(|(i, t)| if i < 2 { srgb_bytes(t) } else { t.clone() }).collect();
    for (term, reg) in run::TERMS.into_iter().filter(|_| stored.len() == 4) {
        let (a, b) = (&quantised[reg], &stored[reg]);
        let pair = if term.starts_with("normal") {
            (gbuffer::reference_normals(a), gbuffer::reference_normals(b))
        } else if term.starts_with("emission") {
            (gbuffer::rgb(a), gbuffer::rgb(b))
        } else {
            let alpha = term.contains(".a)");
            let keep = [!alpha, !alpha, !alpha, alpha];
            (run::channels(a, keep), run::channels(b, keep))
        };
        let d = diff::compare(&pair.0, &pair.1);
        if d.p99_abs() > 4.0e-3 {
            let (x, y, a, b) = d.worst;
            println!("  {name}: {term} worst at ({x}, {y}): reference {a:?}, packed {b:?}");
        }
        terms.push((term, d));
    }
    if got.routes != [Route::Wgsl; 2] {
        println!("  {name}: stages run as {:?}", got.routes);
    }
    let raw: Vec<&Target> = got.raw.iter().collect();
    terms.push(("raw RT0-3", diff::compare(&stacked(want), &stacked(&raw))));
    terms
}

/// One shader's sample: its `summary.md` and its `coverage.md` row.
fn run_shader(ctx: &Ctx<'_>, shader: &str, all: &[Member]) -> Res<String> {
    let picked = sweep::pick(all, ctx.args.sample);
    let mut s = format!("# {shader}: {} of {} materials\n\n", picked.len(), all.len());
    let _ = writeln!(s, "D3D11 {}; wgpu {} ({:?}). Cells: max / p99 abs error.\n", ctx.dx.adapter, ctx.gpu.gpu.adapter, ctx.gpu.caps.backend);
    let _ = writeln!(s, "{} raw |\n|---|---|---|---|---|---|---|---|---|", sweep::SUMMARY_HEAD);
    let (mut ran, mut exact, mut failures) = (0, 0, Vec::new());
    for (id, pid, name) in picked.iter().copied() {
        match assets::material(ctx.res, *id, *pid).and_then(|m| run_material(ctx, &m)) {
            Ok(o) => {
                ran += 1;
                exact += usize::from(o.terms.last().is_some_and(|(_, d)| d.max_abs() == 0.0));
                let row = sweep::summary_row(&o);
                println!("{row}");
                let _ = writeln!(s, "{row}");
            }
            Err(e) => {
                println!("| {name} | error: {e} |");
                failures.push(format!("- {name}: {e}"));
            }
        }
    }
    if !failures.is_empty() {
        let _ = writeln!(s, "\nNot run:\n\n{}", failures.join("\n"));
    }
    let dir = ctx.args.out.join(slug(shader));
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("summary.md"), &s)?;
    let why = failures.first().map_or("", |f| f.split_once(": ").map_or(f.as_str(), |x| x.1));
    Ok(format!("| {shader} | {} | {} | {ran} | {exact} | {} |", all.len(), picked.len(), why.replace('|', "/")))
}

pub fn cli<'a>(res: &'a Resolver<'a>, args: &'a Args<'a>, warp: bool) -> Res<bool> {
    let groups = sweep::grouped(res);
    let gpu = device::create(wgpu::Backends::VULKAN, None)?;
    let ctx = Ctx {
        dx: d3d::device::create(warp)?,
        packer: pack::Packer::new(&gpu.gpu.device),
        gpu,
        translator: Translator::default(),
        res,
        args,
        unfed: RefCell::default(),
    };
    let mut coverage = String::from(
        "# xlate-sweep coverage\n\n| shader | materials | sampled | ran | raw bit-exact | first failure |\n|---|---|---|---|---|---|\n",
    );
    for (shader, all) in &groups {
        // A hand-ported shader with a port gap: only the materials that leave the port.
        let gap = route::port_gap(shader).filter(|_| !args.all);
        let wanted = match args.shader {
            Some(only) => only == shader,
            None => args.all || gap.is_some() || family_of(shader) == Family::Fallback,
        };
        let enabled = |m: &&Member| gap.is_none_or(|k| assets::material(res, m.0, m.1).is_ok_and(|f| f.material.valid_keywords.iter().any(|x| x == k)));
        let all = &all.iter().filter(enabled).cloned().collect::<Vec<Member>>();
        let Some((id, pid, _)) = all.first().filter(|_| wanted) else { continue };
        let first = assets::material(res, *id, *pid)?;
        if route::deferred_pass(&assets::material_shader(res, &first)?.meta).is_none() {
            continue;
        }
        println!("## {shader}");
        let _ = writeln!(coverage, "{}", run_shader(&ctx, shader, all)?);
    }
    std::fs::create_dir_all(args.out)?;
    std::fs::write(args.out.join("coverage.md"), &coverage)?;
    let mut unfed = String::from("# Fields read but fed zero\n\n| shader | fields |\n|---|---|\n");
    for (shader, names) in ctx.unfed.borrow().iter().filter(|(_, n)| !n.is_empty()) {
        let _ = writeln!(unfed, "| {shader} | {} |", names.iter().cloned().collect::<Vec<_>>().join(" "));
    }
    std::fs::write(args.out.join("unfed.md"), &unfed)?;
    println!("-> {}", args.out.join("coverage.md").display());
    Ok(true)
}
