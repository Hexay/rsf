//! `xlate-mesh`: a translated shader's DEFERRED pass on real renderers of the install, drawn the
//! way rsf-game draws them (`game`: its mesh streams, mirror, Bevy camera, constants, feed and
//! winding) against the original DXBC on D3D11 fed the Unity-space mesh and Unity's own matrices
//! (`unity`). `xlate-sweep` proves the pass on a quad with the oracle's matrices; this proves
//! what rsf-game feeds it. One `summary.md` per shader in `sweep`'s layout.
//! docs/client/MATERIALS-XLATE.md § Verification.

mod cases;
mod game;
mod pose;
mod unity;

use crate::assets::{self, FoundMaterial, FullShader, Res};
use crate::d3d::device::Dx;
use crate::d3d::pipeline::Cull as RefCull;
use crate::material::family;
use crate::material::surface::Cull;
use crate::reference;
use crate::refscene::mesh::{self as refmesh, MeshData};
use crate::scene::{Image, Target};
use crate::sweep;
use crate::xlate_gbuffer::translated::{self, MeshIn};
use crate::xlate_gbuffer::{self, pack, route};
use crate::xlate_post::translated::{self as device, Gpu};
use crate::{d3d, slug};
use cases::Case;
use pose::Pose;
use rsf_assets::shader::cull;
use rsf_assets::{Located, Resolver, typed};
use rsf_shader_xlate::material::Constants;
use rsf_shader_xlate::{Pass, Translator, find};
use std::fmt::Write as _;
use std::path::Path;

pub struct Args<'a> {
    /// Renderers per shader.
    pub sample: usize,
    pub shader: Option<&'a str>,
    pub size: (u32, u32),
    pub out: &'a Path,
}

/// Fewer covered pixels than this fraction of the target is not a comparison.
const MIN_COVERAGE: f32 = 0.003;

/// Constants the two sides hold differently by design: the mirror is folded into ours, and the
/// reference renders Unity's flipped render-texture projection.
const BY_DESIGN: [&str; 4] = ["unity_ObjectToWorld", "unity_WorldToObject", "unity_Matrix", "_ProjectionParams"];

fn flip_rows(t: &Target) -> Target {
    let rows = t.pixels.chunks(t.width.max(1) as usize).rev();
    Target {
        width: t.width,
        height: t.height,
        pixels: rows.flatten().copied().collect(),
    }
}

struct Ctx<'a> {
    dx: Dx,
    gpu: Gpu,
    packer: pack::Packer,
    translator: Translator,
    res: &'a Resolver<'a>,
    size: (u32, u32),
}

/// A renderer's material, shader and mesh, loaded once for its poses.
struct Loaded<'a> {
    m: FoundMaterial<'a>,
    sh: FullShader<'a>,
    pass: (usize, usize),
    mesh: typed::Mesh<'a>,
    bytes: Vec<u8>,
    submesh: usize,
    unity_mesh: MeshData,
    culls: (RefCull, Cull),
    xpass: Pass,
    images: Vec<(String, Image)>,
    constants: Constants,
}

fn load<'a>(ctx: &Ctx<'a>, case: &Case) -> Res<Loaded<'a>> {
    let res = ctx.res;
    let m = assets::material(res, case.material.0, case.material.1)?;
    let sh = assets::material_shader(res, &m)?;
    let pass = route::deferred_pass(&sh.meta).ok_or("no DEFERRED pass")?;
    let at = Located {
        section: case.mesh.0,
        object: res.object(case.mesh.0, case.mesh.1)?.ok_or("mesh object vanished")?,
    };
    let mesh: typed::Mesh = res.typed(at)?;
    let state = &sh.meta.sub_shaders[pass.0].passes[pass.1].state;
    let unity_cull = match state.cull.resolve(|n| m.material.float(n)) {
        x if x == cull::OFF => RefCull::Off,
        x if x == cull::FRONT => RefCull::Front,
        _ => RefCull::Back,
    };
    let game_cull = family::map(&m.material, Some(&sh.meta), &mut |_, _| None).surface.cull;
    let enabled: Vec<&str> = m.material.valid_keywords.iter().map(|k| k.as_ref()).collect();
    let xpass = ctx.translator.pass(&find::pass_blobs(&sh.full, pass, &enabled)?)?;
    let images: Vec<_> = [&xpass.vs_layout, &xpass.ps_layout]
        .into_iter()
        .flat_map(|layout| reference::material_textures(res, &m, &sh, layout))
        .map(|(_, name, image, _)| (name, image))
        .collect();
    let mut constants = Constants::of(&m.material, &sh.meta);
    for (name, image) in &images {
        constants.set_size(name, (image.width, image.height));
    }
    Ok(Loaded {
        bytes: mesh.vertex_bytes(res.bundle(at.section))?.into_owned(),
        unity_mesh: refmesh::load_at(res, at)?,
        submesh: case.submesh,
        culls: (unity_cull, game_cull),
        mesh,
        pass,
        xpass,
        images,
        constants,
        m,
        sh,
    })
}

/// A pose's summary row, or how many pixels the reference covered when too few to compare.
fn compare(ctx: &Ctx<'_>, l: &Loaded<'_>, pose: &Pose) -> Res<Result<String, usize>> {
    let size = ctx.size;
    let name = format!("{} on {}#{} ({})", l.m.material.name, l.mesh.name, l.submesh, pose.label);
    let unity_indices = l.unity_mesh.submeshes.get(l.submesh).filter(|i| !i.is_empty()).ok_or("submesh is not a triangle list")?;
    let enabled: Vec<&str> = l.m.material.valid_keywords.iter().map(|k| k.as_ref()).collect();
    let scene = unity::globals(pose, size);
    let posed = reference::Pose {
        globals: &|n| scene.get(n),
        mesh: (l.culls.0, !unity::mirrored(pose)),
    };
    let scene_mesh = (&l.unity_mesh.vertices[..], &unity_indices[..]);
    let r = reference::run_posed(&ctx.dx, ctx.res, &l.m, &l.sh, l.pass, &enabled, scene_mesh, size, Some(&posed))?;
    let want: Vec<Target> = r.targets.iter().take(4).map_while(Option::as_ref).map(flip_rows).collect();
    if want.len() < 4 {
        return Err(format!("the reference wrote {} float targets, not 4", want.len()).into());
    }
    let covered = want[2].pixels.iter().filter(|p| **p != [0.0; 4]).count();
    if (covered as f32) < MIN_COVERAGE * (size.0 * size.1) as f32 {
        return Ok(Err(covered));
    }
    let draw = game::GameDraw::new(&l.mesh, &l.bytes, l.submesh, pose, l.culls.1, size)?;
    let value = |n: &str| l.constants.get(n).map(|v| vec![v]).or_else(|| draw.value(n));
    for (_, field, _, theirs) in &r.reads {
        let field = field.split(' ').next().unwrap_or(field);
        let ours = value(field).and_then(|v| v.first().copied()).unwrap_or([0.0; 4]);
        let differs = ours.iter().zip(theirs).any(|(a, b)| (a - b).abs() > 1e-4 * b.abs().max(1.0));
        if differs && !BY_DESIGN.iter().any(|p| field.starts_with(p)) {
            return Err(format!("{field}: the reference reads {theirs:?}, rsf-game feeds {ours:?}").into());
        }
    }
    let feed = MeshIn {
        vertices: &draw.vertices,
        stride: draw.stride,
        element: &|s| draw.element(s),
        indices: &draw.indices,
        winding: Some(draw.winding),
    };
    let got = translated::run((&ctx.gpu, Some(&ctx.packer)), &l.xpass, &value, &l.images, &feed, size, want.len())?;
    let want: Vec<&Target> = want.iter().collect();
    let cells: Vec<String> = xlate_gbuffer::terms(&want, &got, &name)
        .iter()
        .map(|(_, d)| format!("{:.1e} / {:.1e}", d.max_abs(), d.p99_abs()))
        .collect();
    let exact = if r.vs.exact && r.ps.exact { "exact" } else { "closest" };
    Ok(Ok(format!("| {name} | {exact} | {} |", cells.join(" | "))))
}

/// One summary row per pose of `case`, from the first view that shows enough of the mesh.
fn run_case(ctx: &Ctx<'_>, case: &Case) -> Res<Vec<String>> {
    let l = load(ctx, case)?;
    let mut covered = 0;
    for view in pose::VIEWS {
        let mut rows = Vec::new();
        for p in pose::poses(&l.mesh.local_aabb, view) {
            match compare(ctx, &l, &p)? {
                Ok(row) => rows.push(row),
                Err(n) => covered = covered.max(n),
            }
        }
        if rows.len() == 2 {
            return Ok(rows);
        }
    }
    Err(format!("no view covers enough pixels (at most {covered})").into())
}

fn run_shader(ctx: &Ctx<'_>, shader: &str, picked: &[Case], out: &Path) -> Res<()> {
    let mut s = format!("# {shader}: {} renderers\n\n", picked.len());
    let _ = writeln!(s, "D3D11 {}; wgpu {} ({:?}). Cells: max / p99 abs error.\n", ctx.dx.adapter, ctx.gpu.gpu.adapter, ctx.gpu.caps.backend);
    let _ = writeln!(s, "{} raw |\n|---|---|---|---|---|---|---|---|---|", sweep::SUMMARY_HEAD);
    let mut failures = Vec::new();
    for case in picked {
        match run_case(ctx, case) {
            Ok(rows) => {
                for row in rows {
                    println!("{row}");
                    let _ = writeln!(s, "{row}");
                }
            }
            Err(e) => {
                println!("| {} | error: {e} |", case.label);
                failures.push(format!("- {}: {e}", case.label));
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
    let found = cases::find(res, args.shader)?;
    let gpu = device::create(wgpu::Backends::VULKAN, None)?;
    let ctx = Ctx {
        dx: d3d::device::create(warp)?,
        packer: pack::Packer::new(&gpu.gpu.device),
        gpu,
        translator: Translator::default(),
        res,
        size: args.size,
    };
    for (shader, all) in &found {
        println!("## {shader}: {} renderers", all.len());
        let step = (all.len() / args.sample.max(1)).max(1);
        let picked: Vec<Case> = all.iter().step_by(step).take(args.sample).cloned().collect();
        run_shader(&ctx, shader, &picked, args.out)?;
    }
    println!("-> {}", args.out.display());
    Ok(true)
}
