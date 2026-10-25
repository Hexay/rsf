//! `layouts`: decodes every variant's parameter layout (exact blob consumption) and, for a
//! sample of variants, checks it against the disassembly: every declared constant buffer has a
//! bound layout at least as large, every literal `cbN[k]` read lands on a named field, every
//! declared texture has a slot of the same dimension, every sampler a user.

use crate::asm::{self, Asm};
use crate::assets::{self, Res};
use crate::d3d::fxc;
use rsf_assets::dxbc;
use rsf_assets::shader::params::{self, Layout};
use rsf_assets::shader::program::{Blob, Stage, sub_programs};
use rsf_assets::{Resolver, Value};
use std::collections::BTreeMap;

const STAGES: [Stage; 2] = [Stage::Vertex, Stage::Fragment];

#[derive(Default)]
struct Tally {
    variants: usize,
    blob_errors: BTreeMap<String, usize>,
    checked: usize,
    problems: BTreeMap<String, usize>,
}

fn dim_of(kind: &str) -> i32 {
    match kind {
        "texture2d" => 2,
        "texture3d" => 3,
        "texturecube" => 4,
        "texture2darray" => 5,
        "texturecubearray" => 6,
        _ => -1,
    }
}

/// Mismatches between a layout and what the program declares and reads.
pub fn check(layout: &Layout, a: &Asm) -> Vec<String> {
    let mut out = Vec::new();
    for (&slot, &count) in &a.cbuffers {
        match layout.cbuffer_at(slot as i32) {
            None => out.push(format!("cb{slot}: declared, no bound layout")),
            Some(c) if c.size < count * 16 => out.push(format!(
                "cb{slot} {}: layout {} bytes < declared {}",
                c.name,
                c.size,
                count * 16
            )),
            _ => {}
        }
    }
    for &(slot, reg) in &a.reads {
        let Some(c) = layout.cbuffer_at(slot as i32) else {
            continue;
        };
        let hit = c
            .fields
            .iter()
            .any(|f| f.offset < reg * 16 + 16 && reg * 16 < f.offset + f.span());
        if !hit {
            out.push(format!("cb{slot}[{reg}] ({}): no field", c.name));
        }
    }
    for (&slot, kind) in &a.resources {
        if kind == "structured" || kind == "raw" {
            if !layout.buffers.iter().any(|b| b.1 == slot as i32) {
                out.push(format!("t{slot} {kind}: no buffer"));
            }
            continue;
        }
        match layout.textures.iter().find(|t| t.slot == slot as i32) {
            None => out.push(format!("t{slot} {kind}: no texture slot")),
            Some(t) if t.dim != dim_of(kind) => {
                out.push(format!("t{slot} {}: dim {} vs {kind}", t.name, t.dim))
            }
            _ => {}
        }
    }
    for &s in &a.samplers {
        let used = layout.textures.iter().any(|t| t.sampler == s as i32)
            || layout.samplers.iter().any(|x| x.1 == s as i32);
        if !used {
            out.push(format!("s{s}: no texture or inline sampler"));
        }
    }
    out
}

/// Disassembles blob `index` of `blob`.
pub fn disasm_of(blob: &Blob, index: usize) -> Res<Asm> {
    let code = blob
        .entry(index)
        .and_then(dxbc::find_container)
        .ok_or("no DXBC in program blob")?;
    Ok(asm::parse(&fxc::disassemble(code)?))
}

fn shader(full: &Value<'_>, sample: usize, t: &mut Tally) -> Res<()> {
    let blob = Blob::d3d11(full)?;
    let subs = full
        .path("m_ParsedForm.m_SubShaders")
        .and_then(Value::as_array)
        .unwrap_or_default();
    for (si, sub) in subs.iter().enumerate() {
        let passes = sub
            .get("m_Passes")
            .and_then(Value::as_array)
            .map_or(0, <[_]>::len);
        for pi in 0..passes {
            for stage in STAGES {
                let progs = sub_programs(full, si, pi, stage);
                let step = (progs.len() / sample.max(1)).max(1);
                for (i, sp) in progs.iter().enumerate() {
                    t.variants += 1;
                    let layout = match params::variant(full, si, pi, stage, sp, &blob) {
                        Ok(l) => l,
                        Err(e) => {
                            let n = t.blob_errors.entry(e.to_string()).or_default();
                            if *n == 0
                                && let (Some(dir), Some(b)) =
                                    (std::env::var_os("ORACLE_DUMP"), sp.params_blob)
                            {
                                let path = std::path::Path::new(&dir)
                                    .join(format!("blob-{}.bin", t.blob_errors.len()));
                                std::fs::write(&path, blob.entry(b).unwrap_or_default())?;
                                println!("{}: {e}", path.display());
                            }
                            *t.blob_errors.entry(e.to_string()).or_default() += 1;
                            continue;
                        }
                    };
                    if std::env::var_os("ORACLE_PRINT_LAYOUT").is_some() {
                        print_layout(si, pi, stage, i, &layout);
                    }
                    if sample == 0 || i % step != 0 || i / step >= sample {
                        continue;
                    }
                    t.checked += 1;
                    for p in check(&layout, &disasm_of(&blob, sp.blob)?) {
                        *t.problems.entry(p).or_default() += 1;
                    }
                }
            }
        }
    }
    Ok(())
}

/// `ORACLE_PRINT_LAYOUT=1`: one variant's named registers and slots (variant-specific names
/// are only in the parameter blob).
fn print_layout(si: usize, pi: usize, stage: Stage, i: usize, l: &Layout) {
    println!("sub {si} pass {pi} {stage:?} variant {i}");
    for c in &l.cbuffers {
        for f in &c.fields {
            println!("  cb{}[{}].{} {}", c.slot, f.offset / 16, f.offset % 16 / 4, f.name);
        }
    }
    for t in &l.textures {
        println!("  t{} {} (s{}, dim {})", t.slot, t.name, t.sampler, t.dim);
    }
    for (n, s) in &l.buffers {
        println!("  t{s} {n} (buffer)");
    }
}

/// `layouts [--shader <name>] [--sample N]`: every shader by default; N disassembly checks per
/// pass stage (0 = blob decoding only).
pub fn run<'a>(res: &'a Resolver<'a>, name: Option<&str>, sample: usize) -> Res<bool> {
    let mut t = Tally::default();
    let mut shaders = 0;
    for (id, index, meta) in assets::shaders(res) {
        if name.is_some_and(|n| n != meta.name) {
            continue;
        }
        let full = assets::read_full(res, id, index)?;
        if let Err(e) = shader(&full.full, sample, &mut t) {
            *t.blob_errors
                .entry(format!("{}: {e}", meta.name))
                .or_default() += 1;
        }
        shaders += 1;
    }
    println!(
        "{shaders} shaders, {} variants, {} blob errors, {} disassembly checks, {} problems",
        t.variants,
        t.blob_errors.values().sum::<usize>(),
        t.checked,
        t.problems.values().sum::<usize>()
    );
    for (e, n) in t.blob_errors.iter().take(20) {
        println!("  blob x{n}: {e}");
    }
    for (p, n) in t.problems.iter().take(40) {
        println!("  check x{n}: {p}");
    }
    Ok(t.blob_errors.is_empty() && t.problems.is_empty())
}
