//! `replay --draw <dir>`: one draw exported from a RenderDoc capture (`fidelity rdc export
//! --draws`), three ways (docs/client/FIDELITY.md § Captured draws):
//! 1. floor: the captured DXBC replayed on D3D11 with every captured input vs the captured
//!    targets (hardware/driver/replay error only);
//! 2. inputs: each constant the draw read, named by its identified variant's layout, vs the
//!    oracle's reconstruction and vs rsf-game's inputs.json for the scene;
//! 3. maths (`--material`): vanilla's DXBC vs our WGSL on the material with the captured
//!    constants (`run::run_material`), plus a texel identity check of the bound textures.

mod formats;
mod identify;
mod inputs;
mod maths;
mod model;
pub mod oursinfo;
mod replay;
pub mod runtime;
mod runtime_md;
pub mod scan;
mod state;
mod textures;

use crate::assets::{self, Res};
use crate::diff;
use crate::run::{self, Options};
use crate::values;
use model::DrawDir;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

pub struct ReplayArgs<'a> {
    pub draw: &'a Path,
    pub material: Option<&'a str>,
    pub shader_filter: Option<&'a str>,
    pub ours_inputs: Option<&'a Path>,
    pub warp: bool,
    pub out: &'a Path,
}

fn floor(dd: &DrawDir, a: &ReplayArgs, md: &mut String) -> Res<()> {
    let dx = crate::d3d::device::create(a.warp)?;
    let r = replay::run(&dx, dd)?;
    let _ = writeln!(
        md,
        "## 1. Floor: replay vs capture ({})\n\n{}",
        dx.adapter,
        diff::HEADER
    );
    println!("floor ({}):\n{}", dx.adapter, diff::HEADER);
    for (slot, before, after, got) in &r.targets {
        let changed = before
            .pixels
            .iter()
            .zip(&after.pixels)
            .filter(|(a, b)| a != b)
            .count();
        let d = diff::compare(after, got);
        let row = diff::row(&format!("{slot} ({changed} px written)"), &d);
        println!("{row}");
        let _ = writeln!(md, "{row}");
        diff::write_images(a.out, &format!("floor-{slot}"), after, got)?;
    }
    Ok(())
}

pub fn cli(res_open: impl FnOnce() -> Res<rsf_assets::Library>, a: &ReplayArgs) -> Res<bool> {
    let dd = DrawDir::load(a.draw)?;
    std::fs::create_dir_all(a.out)?;
    let d = &dd.draw;
    let mut md = format!("# Captured draw {} `{}` ({})\n\n", d.eid, d.name, d.api);
    if let Err(e) = floor(&dd, a, &mut md) {
        println!("floor: not run: {e}");
        let _ = writeln!(md, "## 1. Floor\n\nnot run: {e}");
    }
    let lib = res_open()?;
    let res = rsf_assets::Resolver::new(&lib);
    let mat = a
        .material
        .map(|n| assets::material_by_name(&res, n))
        .transpose()?;
    let only = mat
        .as_ref()
        .map(|m| assets::material_shader(&res, m))
        .transpose()?;
    let code = |s: &str| d.stages.get(s).map(|st| dd.bytes(&st.code)).transpose();
    let (vs, ps) = (
        code("vs")?.unwrap_or_default(),
        code("ps")?.unwrap_or_default(),
    );
    let Some(id) = identify::find(&res, only, a.shader_filter.unwrap_or(""), &vs, &ps)? else {
        let _ = writeln!(
            md,
            "\n## 2. Inputs\n\nshader not identified (bytecode matches no install program)"
        );
        std::fs::write(a.out.join("report.md"), md)?;
        println!(
            "shader not identified; -> {}",
            a.out.join("report.md").display()
        );
        return Ok(false);
    };
    println!(
        "identified {} sub {} pass {} (vs {}, ps {})",
        id.shader,
        id.sub,
        id.pass,
        id.vs.is_some(),
        id.ps.is_some()
    );
    let (vs_cb, ps_cb) = (dd.cbuffers("vs")?, dd.cbuffers("ps")?);
    let mut captured = maths::captured_values(id.vs.as_ref(), &vs_cb)?;
    captured.extend(maths::captured_values(id.ps.as_ref(), &ps_cb)?);
    let mut oracle = BTreeMap::new();
    if let Some(m) = &mat {
        let sh = assets::material_shader(&res, m)?;
        for (layout, size) in [(&id.vs, (256, 256)), (&id.ps, (256, 256))] {
            for cb in layout.iter().flat_map(|l| &l.cbuffers) {
                for (n, _, v) in values::fill(cb, &m.material, &sh.meta, &|_| None, size).1 {
                    oracle.insert(n, v);
                }
            }
        }
    }
    let ours = inputs::load_ours(a.ours_inputs);
    let rows = inputs::rows(&captured, &oracle, &ours);
    let _ = write!(
        md,
        "\n## 2. Inputs ({} sub {} pass {})\n\n{}",
        id.shader,
        id.sub,
        id.pass,
        inputs::markdown(&rows, &ours)
    );
    if let Some(mut m) = mat {
        let sh = assets::material_shader(&res, &m)?;
        let _ = writeln!(
            md,
            "\n## 3. Maths: DXBC vs WGSL on the captured constants\n"
        );
        if let Some(l) = &id.ps {
            for line in maths::texture_check(&res, &m, l, &dd) {
                let _ = writeln!(md, "- {line}");
            }
        }
        let set = maths::with_captured(&mut m, &sh.meta, &captured);
        let _ = writeln!(
            md,
            "\nmaterial constants from the capture: {}\n",
            set.join(", ")
        );
        let opts = Options {
            size: (256, 256),
            keywords: Vec::new(),
            out: a.out.join("maths"),
            overrides: None,
        };
        let dx = crate::d3d::device::create(a.warp)?;
        let gpu = crate::ours::gpu::create(a.warp)?;
        let o = run::run_material(&dx, &gpu, &res, &m, &opts)?;
        let _ = writeln!(md, "{}", diff::HEADER);
        println!("maths ({}):\n{}", o.material, diff::HEADER);
        for (n, t) in &o.terms {
            println!("{}", diff::row(n, t));
            let _ = writeln!(md, "{}", diff::row(n, t));
        }
    }
    std::fs::write(a.out.join("report.md"), md)?;
    println!("-> {}", a.out.join("report.md").display());
    Ok(true)
}
