//! The `runtime` summary: per category, the identified draws whose shader matches and their
//! matching constants and tiny-texture values, per scene.

use super::runtime::{Named, Scan};
use std::collections::HashMap;
use std::fmt::Write as _;

struct Category {
    name: &'static str,
    /// Shader-name substrings ("" = any shader).
    shaders: &'static [&'static str],
    /// Lower-case field-name substrings; empty = every field except `unity_*` and matrix/array
    /// rows.
    fields: &'static [&'static str],
    /// Raw `cbN[register]` of the PS printed beside the names.
    raw: Option<(u32, u32)>,
    /// Print the draws' tiny-texture values.
    tiny: bool,
    /// Per scene.
    max_draws: usize,
}

const fn cat(
    name: &'static str,
    shaders: &'static [&'static str],
    fields: &'static [&'static str],
    tiny: bool,
    max_draws: usize,
) -> Category {
    Category {
        name,
        shaders,
        fields,
        raw: None,
        tiny,
        max_draws,
    }
}

const CATEGORIES: &[Category] = &[
    cat(
        "camera (passes.toml [depth] from _ProjectionParams y/z)",
        &[""],
        &["_projectionparams", "_zbufferparams"],
        false,
        1,
    ),
    cat(
        "exposure (post; tiny textures = auto exposure)",
        &["Post FX", "Uber", "Exposure", "Tonemap"],
        &["exposure"],
        true,
        4,
    ),
    cat(
        "sun (directional deferred lighting)",
        &["RenderPipeline/DeferredLighting"],
        &["light"],
        true,
        2,
    ),
    cat(
        "ambient (indirect lighting: SH, probes)",
        &["DeferredIndirectLighting"],
        &["_sha", "_shb", "_shc", "ambient", "probe", "speccube", "indirect", "reflect"],
        true,
        3,
    ),
    Category {
        raw: Some((0, 299)),
        ..cat(
            "foliage _BaseColor (raw ps cb0[299] beside it)",
            &["Foliage"],
            &["_basecolor"],
            false,
            24,
        )
    },
    cat(
        "terrain (splat colours)",
        &["Terrain"],
        &["splat", "color", "terrain_"],
        false,
        3,
    ),
    cat("sky (TOD scattering)", &["Time of Day", "Scattering"], &["tod_"], true, 2),
    cat("clouds", &["Cloud"], &[], true, 3),
    cat("ocean", &["Ocean", "Water"], &[], true, 3),
];

fn fmt4(v: &[f32; 4]) -> String {
    let parts: Vec<String> = v
        .iter()
        .filter(|x| !x.is_nan())
        // Int fields (counts, flags) read as denormal floats: print their bits.
        .map(|x| match x.to_bits() {
            b @ 1..0x0080_0000 => format!("int {b}"),
            _ => format!("{x:.5}"),
        })
        .collect();
    format!("({})", parts.join(", "))
}

fn wanted(c: &Category, name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    if c.fields.is_empty() {
        return !l.starts_with("unity_") && !l.ends_with("[0]");
    }
    c.fields.iter().any(|f| l.contains(f))
}

fn tiny_lines(n: &Named, md: &mut String) {
    for t in &n.tiny {
        let first = t.texels.first().copied().unwrap_or([f32::NAN; 4]);
        let ev = if first[0] > 0.0 {
            format!(" (log2 r = {:.3})", first[0].log2())
        } else {
            String::new()
        };
        let texels: Vec<String> = t.texels.iter().map(fmt4).collect();
        let _ = writeln!(
            md,
            "  - texture {} t{} `{}` {} {}x{}: {}{ev}",
            t.stage,
            t.slot,
            t.name,
            t.format,
            t.size[0],
            t.size[1],
            texels.join(" ")
        );
    }
}

/// The draw's lines; false (nothing written) when nothing in it matches.
fn draw_lines(c: &Category, n: &Named, md: &mut String) -> bool {
    let fields: Vec<_> = n.fields.iter().filter(|(f, _)| wanted(c, f)).collect();
    let raw = c.raw.and_then(|(cb, r)| n.raw_ps(cb, r).map(|v| (cb, r, v)));
    let tiny = c.tiny && !n.tiny.is_empty();
    if fields.is_empty() && !tiny && raw.is_none() {
        return false;
    }
    let _ = writeln!(
        md,
        "- {} eid {} ({}, x{}) `{}` sub {} pass {} — {}",
        n.scene, n.eid, n.source, n.instances, n.shader, n.sub, n.pass, n.path
    );
    for (f, v) in fields {
        let _ = writeln!(md, "  - `{f}` = {}", fmt4(v));
    }
    if tiny {
        tiny_lines(n, md);
    }
    if let Some((cb, r, v)) = raw {
        let _ = writeln!(md, "  - raw ps cb{cb}[{r}] = {}", fmt4(&v));
    }
    true
}

pub fn markdown(s: &Scan) -> String {
    let mut md = String::from("# Vanilla runtime values (RenderDoc capture)\n\n");
    for (scene, dumped, identified) in &s.counts {
        let _ = writeln!(md, "- {scene}: {identified} of {dumped} dumped draws identified");
    }
    let _ = writeln!(
        md,
        "\nUnidentified draws (compute, non-Rust or stripped programs) carry no names; every \
         named value of every identified draw is in the JSON beside this file.\n"
    );
    for c in CATEGORIES {
        let _ = writeln!(md, "## {}\n", c.name);
        let mut shown: HashMap<&str, usize> = HashMap::new();
        for n in &s.named {
            let k = shown.entry(n.scene.as_str()).or_default();
            if *k >= c.max_draws || !c.shaders.iter().any(|p| n.shader.contains(p)) {
                continue;
            }
            if draw_lines(c, n, &mut md) {
                *k += 1;
            }
        }
        if shown.values().all(|&k| k == 0) {
            let _ = writeln!(md, "(no identified draw)");
        }
        md.push('\n');
    }
    md
}
