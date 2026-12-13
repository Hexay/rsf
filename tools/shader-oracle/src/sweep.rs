//! `sweep`: `run` over an even sample of the install's materials using one shader, with a
//! summary table (`summary.md`) of every term's max / p99 error per material.

use crate::assets::{self, Res};
use crate::run::{self, Options, Outcome};
use crate::{d3d, ours, slug};
use rayon::prelude::*;
use rsf_assets::{Resolver, SectionId, shader};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

/// (section, path id, material name).
pub type Member = (SectionId, i64, String);

/// Every material by its shader's name, sorted and deduplicated by material name. Decodes every
/// material and shader in the install, in parallel (serially it was most of a short sweep).
pub fn grouped<'a>(res: &'a Resolver<'a>) -> BTreeMap<String, Vec<Member>> {
    let with_shader: Vec<_> = assets::materials(res)
        .into_par_iter()
        .filter_map(|(id, pid, name)| {
            let found = assets::material(res, id, pid).ok()?;
            let at = res.resolve(id, found.material.shader).ok()??;
            Some((at, (id, pid, name)))
        })
        .collect();
    let shaders: HashMap<(SectionId, i64), _> = with_shader
        .iter()
        .map(|(at, _)| ((at.section, at.object.path_id), *at))
        .collect();
    let names: HashMap<(SectionId, i64), String> = shaders
        .par_iter()
        .filter_map(|(_, at)| {
            let s = res.section(at.section).ok()?;
            let name = shader::read(s, at.object).ok()?.name;
            Some(((at.section, at.object.path_id), name))
        })
        .collect();
    let mut out: BTreeMap<String, Vec<Member>> = BTreeMap::new();
    for (at, m) in with_shader {
        if let Some(name) = names.get(&(at.section, at.object.path_id)) {
            out.entry(name.clone()).or_default().push(m);
        }
    }
    for list in out.values_mut() {
        list.sort_by(|a, b| a.2.cmp(&b.2));
        list.dedup_by(|a, b| a.2 == b.2);
    }
    out
}

fn members<'a>(res: &'a Resolver<'a>, family: &str) -> Vec<Member> {
    grouped(res).remove(family).unwrap_or_default()
}

/// An even sample of `sample` members.
pub fn pick(all: &[Member], sample: usize) -> Vec<&Member> {
    let step = (all.len() / sample.max(1)).max(1);
    all.iter().step_by(step).take(sample).collect()
}

pub const SUMMARY_HEAD: &str = "| material | variant | diffuse | occlusion | F0 | smoothness | normal | RT3 |";

pub fn summary_row(o: &Outcome) -> String {
    let cells: Vec<String> = o
        .terms
        .iter()
        .map(|(_, d)| format!("{:.1e} / {:.1e}", d.max_abs(), d.p99_abs()))
        .collect();
    format!(
        "| {} | {} | {} |",
        o.material,
        if o.exact { "exact" } else { "closest" },
        cells.join(" | ")
    )
}

pub fn run<'a>(
    res: &'a Resolver<'a>,
    family: &str,
    sample: usize,
    warp: bool,
    base: &Options,
) -> Res<bool> {
    let dir = base.out.as_path();
    let all = members(res, family);
    if all.is_empty() {
        return Err(format!("no materials use {family:?}").into());
    }
    let picked = pick(&all, sample);
    let dx = d3d::device::create(warp)?;
    let gpu = ours::gpu::create(warp)?;
    let mut s = String::new();
    let _ = writeln!(
        s,
        "# {family}: {} of {} materials\n",
        picked.len(),
        all.len()
    );
    let _ = writeln!(
        s,
        "D3D11 {}; wgpu {}. Cells: max / p99 abs error.\n",
        dx.adapter, gpu.adapter
    );
    let _ = writeln!(s, "{SUMMARY_HEAD}\n|---|---|---|---|---|---|---|---|");
    let mut failures = Vec::new();
    for (id, pid, name) in picked {
        let m = assets::material(res, *id, *pid)?;
        let opts = Options {
            size: base.size,
            keywords: base.keywords.clone(),
            out: dir.join(slug(name)),
            overrides: base.overrides.clone(),
        };
        match run::run_material(&dx, &gpu, res, &m, &opts) {
            Ok(o) => {
                let row = summary_row(&o);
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
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join("summary.md"), &s)?;
    println!("-> {}", dir.join("summary.md").display());
    Ok(true)
}
