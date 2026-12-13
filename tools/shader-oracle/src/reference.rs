//! Reference side of a material run: picks the variant the client would run, rebuilds its
//! constant buffers and texture bindings from the material, and draws the original VS/PS.

use crate::asm::{self, Asm};
use crate::assets::{FoundMaterial, FullShader, Res};
use crate::d3d::fxc;
use crate::d3d::pipeline::Cull;
use crate::d3d::{self, device::Dx};
use crate::scene::{Image, Target, Vertex};
use crate::textures;
use crate::values::{self, Globals, Record, Source};
use rsf_assets::Resolver;
use rsf_assets::dxbc;
use rsf_assets::shader::params::{self, Layout};
use rsf_assets::shader::program::{Blob, Stage};
use rsf_assets::shader::variant::{self, Selection};
use rsf_assets::upload::Role;

pub struct Reference {
    pub vs: Selection,
    pub ps: Selection,
    pub vs_layout: Layout,
    pub vs_text: String,
    pub ps_layout: Layout,
    pub ps_text: String,
    /// Fields the variant reads (literal register reads) with their source and value.
    pub reads: Vec<(Stage, String, Source, [f32; 4])>,
    /// `(slot, property, how it was bound)`.
    pub textures: Vec<(i32, String, String)>,
    pub targets: Vec<Option<Target>>,
}

fn read_fields(
    layout: &Layout,
    asm: &Asm,
    recs: &[(i32, Vec<Record>)],
    stage: Stage,
) -> Vec<(Stage, String, Source, [f32; 4])> {
    let mut out = Vec::new();
    for (slot, rec) in recs {
        let Some(cb) = layout.cbuffer_at(*slot) else {
            continue;
        };
        for f in &cb.fields {
            let hit = asm.indexed.contains(&(*slot as u32))
                || asm.reads.iter().any(|&(s, r)| {
                    s == *slot as u32 && f.offset < r * 16 + 16 && r * 16 < f.offset + f.span()
                });
            if let (true, Some((_, src, val))) = (hit, rec.iter().find(|r| r.0 == f.name)) {
                let lane = ["x", "y", "z", "w"][(f.offset % 16 / 4) as usize];
                let at = format!("{} cb{slot}[{}].{lane}", f.name, f.offset / 16);
                out.push((stage, at, *src, *val));
            }
        }
    }
    out
}

/// Unity's default for an unbound slot: the property's declared default; for globals, black
/// cubemaps (no environment light) and white 2D maps (LUTs read as `1 / x` stay finite).
fn default_texture<'s>(sh: &'s FullShader<'_>, name: &str, dim: i32) -> &'s str {
    match sh.meta.prop(name) {
        Some(p) => p.default_texture.as_str(),
        None if dim == 4 => "black",
        None => "white",
    }
}

/// `(slot, property, image, how it was bound)` per texture slot of `layout`: the material's
/// texture, uploaded raw, else Unity's default for the slot.
pub fn material_textures(
    res: &Resolver<'_>,
    m: &FoundMaterial<'_>,
    sh: &FullShader<'_>,
    layout: &Layout,
) -> Vec<(i32, String, Image, String)> {
    layout
        .textures
        .iter()
        .map(|t| {
            let loaded = m.material.texture(&t.name).map(|env| textures::load(res, m.at, env, Role::Color));
            let (img, how) = match loaded {
                Some(Ok(img)) => {
                    let how = format!("{} {}x{} {:?}", img.name, img.width, img.height, img.format);
                    (img, how)
                }
                other => {
                    let name = default_texture(sh, &t.name, t.dim);
                    let why = match other {
                        Some(Err(e)) => format!(" (load failed: {e})"),
                        _ => String::new(),
                    };
                    (textures::builtin(name, t.dim), format!("builtin {name:?}{why}"))
                }
            };
            (t.slot, t.name.clone(), img, how)
        })
        .collect()
}

/// A draw's globals in place of the fixed ones and, for a mesh, its cull mode and front-face
/// winding (counter-clockwise or not) in place of the quad's state.
pub struct Pose<'a> {
    pub globals: Globals<'a>,
    pub mesh: Option<(Cull, bool)>,
}

#[allow(clippy::too_many_arguments)]
pub fn run(
    dx: &Dx,
    res: &Resolver<'_>,
    m: &FoundMaterial<'_>,
    sh: &FullShader<'_>,
    pass: (usize, usize),
    enabled: &[&str],
    scene: (&[Vertex], &[u32]),
    size: (u32, u32),
) -> Res<Reference> {
    run_posed(dx, res, m, sh, pass, enabled, scene, size, None)
}

#[allow(clippy::too_many_arguments)]
pub fn run_posed(
    dx: &Dx,
    res: &Resolver<'_>,
    m: &FoundMaterial<'_>,
    sh: &FullShader<'_>,
    (sub, pass): (usize, usize),
    enabled: &[&str],
    scene: (&[Vertex], &[u32]),
    size: (u32, u32),
    pose: Option<&Pose<'_>>,
) -> Res<Reference> {
    let fixed = |n: &str| values::global(n, size.0, size.1);
    let globals: Globals<'_> = pose.map_or(&fixed, |p| p.globals);
    let full = &sh.full;
    let blob = Blob::d3d11(full)?;
    let pick = |st| variant::select_in(full, sub, pass, st, enabled).ok_or("stage has no variants");
    let (vs, ps) = (pick(Stage::Vertex)?, pick(Stage::Fragment)?);
    let code = |s: &Selection| -> Res<Vec<u8>> {
        Ok(blob
            .entry(s.program.blob)
            .and_then(dxbc::find_container)
            .ok_or("no DXBC")?
            .to_vec())
    };
    let (vs_code, ps_code) = (code(&vs)?, code(&ps)?);
    let vs_layout = params::variant(full, sub, pass, Stage::Vertex, &vs.program, &blob)?;
    let ps_layout = params::variant(full, sub, pass, Stage::Fragment, &ps.program, &blob)?;

    // VS and PS have separate texture slots.
    let bind = |layout: &Layout| material_textures(res, m, sh, layout);
    let (vs_tex, ps_tex) = (bind(&vs_layout), bind(&ps_layout));
    let bound = vs_tex
        .iter()
        .map(|(s, n, _, h)| (*s, format!("VS {n}"), h.clone()))
        .chain(
            ps_tex
                .iter()
                .map(|(s, n, _, h)| (*s, format!("PS {n}"), h.clone())),
        )
        .collect();
    let size_of = |name: &str| {
        ps_tex
            .iter()
            .chain(&vs_tex)
            .find(|t| t.1 == name)
            .map(|t| (t.2.width, t.2.height))
    };
    let fill = |layout: &Layout| -> Vec<(i32, Vec<u8>, Vec<Record>)> {
        layout
            .cbuffers
            .iter()
            .filter(|c| c.slot >= 0)
            .map(|c| {
                let (bytes, rec) = values::fill_scene(c, &m.material, &sh.meta, &size_of, globals);
                (c.slot, bytes, rec)
            })
            .collect()
    };
    let (vs_cb, ps_cb) = (fill(&vs_layout), fill(&ps_layout));
    let vs_text = fxc::disassemble(&vs_code)?;
    let vs_asm = asm::parse(&vs_text);
    let ps_text = fxc::disassemble(&ps_code)?;
    let ps_asm = asm::parse(&ps_text);
    let recs = |cbs: &[(i32, Vec<u8>, Vec<Record>)]| -> Vec<(i32, Vec<Record>)> {
        cbs.iter().map(|(s, _, r)| (*s, r.clone())).collect()
    };
    let mut reads = read_fields(&vs_layout, &vs_asm, &recs(&vs_cb), Stage::Vertex);
    reads.extend(read_fields(
        &ps_layout,
        &ps_asm,
        &recs(&ps_cb),
        Stage::Fragment,
    ));

    let job = d3d::draw::Job {
        vs: &vs_code,
        ps: &ps_code,
        vs_cbuffers: vs_cb
            .iter()
            .map(|(s, b, _)| (*s as u32, b.clone()))
            .collect(),
        ps_cbuffers: ps_cb
            .iter()
            .map(|(s, b, _)| (*s as u32, b.clone()))
            .collect(),
        vs_textures: vs_tex.iter().map(|t| (t.0 as u32, &t.2)).collect(),
        ps_textures: ps_tex.iter().map(|t| (t.0 as u32, &t.2)).collect(),
        samplers: (0..16).collect(),
        vertices: scene.0,
        indices: scene.1,
        targets: d3d::draw::ps_targets(&ps_code)?,
        width: size.0,
        height: size.1,
        mesh: pose.and_then(|p| p.mesh),
    };
    let targets = d3d::draw::run(dx, &job)?;
    Ok(Reference {
        vs,
        ps,
        vs_layout,
        vs_text,
        ps_layout,
        ps_text,
        reads,
        textures: bound,
        targets,
    })
}
