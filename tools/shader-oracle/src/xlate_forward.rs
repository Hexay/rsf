//! `xlate-forward`: the first forward pass of every shader rsf-game still draws with its fallback
//! (no hand port, no DEFERRED pass), original DXBC on D3D11 against the `rsf_shader_xlate`
//! translation on wgpu, over the oracle's quad. Compared is what the blender receives: colour
//! weighted by the pass's source factor, and alpha where the destination factor uses it.
//! Lighting constants are zero on both sides. docs/client/MATERIALS-XLATE.md § Forward.

use crate::assets::{self, FoundMaterial, Res};
use crate::d3d::device::Dx;
use crate::material::family::family_of;
use crate::material::surface::Family;
use crate::scene::{self, Target};
use crate::sweep;
use crate::values::{self, Source};
use crate::xlate_gbuffer::route;
use crate::xlate_gbuffer::translated::{self, MeshIn};
use crate::xlate_post::translated::{self as device, Gpu};
use crate::{d3d, diff, reference, slug};
use rsf_assets::Resolver;
use rsf_assets::shader::program::Stage;
use rsf_assets::shader::{Shader, blend, variant};
use rsf_shader_xlate::{Translator, find};
use std::fmt::Write as _;
use std::path::Path;

pub struct Args<'a> {
    pub sample: usize,
    pub shader: Option<&'a str>,
    pub size: (u32, u32),
    pub out: &'a Path,
}

const NOT_FORWARD: [&str; 5] = ["SHADOWCASTER", "META", "MOTIONVECTORS", "DEFERRED", "PREPASSBASE"];

/// The first pass Unity's forward path would draw, as (sub-shader, pass).
pub fn forward_pass(sh: &Shader) -> Option<(usize, usize)> {
    let sub = sh.sub_shaders.first()?;
    let at = sub.passes.iter().position(|p| {
        let mode = p.tags.get("LIGHTMODE").or_else(|| p.tags.get("LightMode")).map_or("ALWAYS", String::as_str);
        p.kind == 0 && !NOT_FORWARD.iter().any(|m| m.eq_ignore_ascii_case(mode))
    })?;
    Some((0, at))
}

struct Ctx<'a> {
    dx: Dx,
    gpu: Gpu,
    translator: Translator,
    res: &'a Resolver<'a>,
    size: (u32, u32),
    /// Print each pass's tags, state and the names its stages bind (`--shader`).
    describe: bool,
}

/// `t` as the blender weighs it: rgb times alpha under a SrcAlpha source factor, alpha kept only
/// when the destination factor reads it.
fn blended(t: &Target, (src, dst): (f32, f32)) -> Target {
    let alpha_used = dst == blend::ONE_MINUS_SRC_ALPHA || dst == blend::SRC_ALPHA;
    let texel = |p: &[f32; 4]| {
        let w = if src == blend::SRC_ALPHA { p[3] } else { 1.0 };
        [p[0] * w, p[1] * w, p[2] * w, if alpha_used { p[3] } else { 0.0 }]
    };
    Target {
        width: t.width,
        height: t.height,
        pixels: t.pixels.iter().map(texel).collect(),
    }
}

fn run_material(ctx: &Ctx<'_>, m: &FoundMaterial<'_>) -> Res<String> {
    let (res, size) = (ctx.res, ctx.size);
    let sh = assets::material_shader(res, m)?;
    let pass = forward_pass(&sh.meta).ok_or("no forward pass")?;
    let enabled: Vec<&str> = m.material.valid_keywords.iter().map(|k| k.as_ref()).collect();
    for stage in [Stage::Hull, Stage::Domain, Stage::Geometry] {
        if variant::select_in(&sh.full, pass.0, pass.1, stage, &enabled).is_some() {
            return Err(format!("the pass has a {} stage", stage.short()).into());
        }
    }
    let (verts, idx) = scene::quad();
    let r = reference::run(&ctx.dx, res, m, &sh, pass, &enabled, (&verts, &idx), size)?;
    let want = r.targets.first().and_then(Option::as_ref).ok_or("the reference wrote no target")?;
    let xpass = ctx.translator.pass(&find::pass_blobs(&sh.full, pass, &enabled)?)?;
    if ctx.describe {
        let p = &sh.meta.sub_shaders[pass.0].passes[pass.1];
        println!("  pass {} {:?} tags {:?}\n  {:?}", pass.1, p.name, p.tags, p.state);
        for (stage, layout) in [("vs", &xpass.vs_layout), ("ps", &xpass.ps_layout)] {
            let textures: Vec<&str> = layout.textures.iter().map(|t| t.name.as_str()).collect();
            let fields: Vec<&str> = layout.cbuffers.iter().filter(|c| c.slot >= 0).flat_map(|c| &c.fields).map(|f| f.name.as_str()).collect();
            println!("  {stage} textures {textures:?}\n  {stage} constants {fields:?}");
        }
        println!("  keywords {enabled:?}, targets written {}", r.targets.iter().flatten().count());
    }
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
    let got = translated::run((&ctx.gpu, None), &xpass, &globals, &images, &MeshIn::quad(&verts, &idx), size, 1)?;
    let ours = got.raw.first().ok_or("the translated pass wrote no target")?;
    let state = &sh.meta.sub_shaders[pass.0].passes[pass.1].state;
    let float = |n: &str| m.material.float(n);
    let factors = (state.src_blend.resolve(float), state.dst_blend.resolve(float));
    let d = diff::compare(&blended(want, factors), &blended(ours, factors));
    let raw = diff::compare(want, ours);
    let exact = if r.vs.exact && r.ps.exact { "exact" } else { "closest" };
    let cell = |d: &diff::TargetDiff| format!("{:.1e} / {:.1e}", d.max_abs(), d.p99_abs());
    Ok(format!("| {} | {exact} | {} | {} |", m.material.name, cell(&d), cell(&raw)))
}

fn run_shader(ctx: &Ctx<'_>, shader: &str, picked: &[&sweep::Member], out: &Path) -> Res<()> {
    let mut s = format!("# {shader}: {} materials\n\nCells: max / p99 abs error.\n\n", picked.len());
    let _ = writeln!(s, "| material | variant | blended | raw |\n|---|---|---|---|");
    let mut failures = Vec::new();
    for (id, pid, name) in picked {
        match assets::material(ctx.res, *id, *pid).and_then(|m| run_material(ctx, &m)) {
            Ok(row) => {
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
    let dir = out.join(slug(shader));
    std::fs::create_dir_all(&dir)?;
    Ok(std::fs::write(dir.join("summary.md"), &s)?)
}

pub fn cli<'a>(res: &'a Resolver<'a>, args: &'a Args<'a>, warp: bool) -> Res<bool> {
    let ctx = Ctx {
        dx: d3d::device::create(warp)?,
        gpu: device::create(wgpu::Backends::VULKAN, None)?,
        translator: Translator::default(),
        res,
        size: args.size,
        describe: args.shader.is_some(),
    };
    for (shader, members) in sweep::grouped(res) {
        let Some((id, pid, _)) = members.first().filter(|_| args.shader.is_none_or(|s| s == shader)) else { continue };
        let meta = assets::material_shader(res, &assets::material(res, *id, *pid)?)?.meta;
        // A named shader runs whatever its route: the extra passes of translated shaders.
        let on_fallback = family_of(&shader) == Family::Fallback && route::deferred_pass(&meta).is_none();
        if (!on_fallback && args.shader.is_none()) || forward_pass(&meta).is_none() {
            continue;
        }
        println!("## {shader}: {} materials", members.len());
        let step = (members.len() / args.sample.max(1)).max(1);
        let picked: Vec<&sweep::Member> = members.iter().step_by(step).take(args.sample).collect();
        run_shader(&ctx, &shader, &picked, args.out)?;
    }
    println!("-> {}", args.out.display());
    Ok(true)
}
