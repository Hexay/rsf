//! Family aggregation and the markdown body of a `drawmatch` report.

use super::super::{is_surface, Family, Report, VanDraw};
use crate::oursinfo::OursDraw;
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Vanilla-side family totals, keyed by shader.
struct VanFam {
    draws: u32,
    index: u64,
    instances: u32,
    rep: usize,
}

fn van_families(van: &[VanDraw]) -> BTreeMap<String, VanFam> {
    let mut m: BTreeMap<String, VanFam> = BTreeMap::new();
    for (i, v) in van.iter().enumerate() {
        let e = m.entry(v.shader.clone()).or_insert(VanFam {
            draws: 0,
            index: 0,
            instances: 0,
            rep: i,
        });
        e.draws += v.uses.max(1);
        e.index += v.weight();
        e.instances = e.instances.max(v.instances);
        if van[e.rep].num_indices < v.num_indices {
            e.rep = i;
        }
    }
    m
}

/// Ours-side family totals, keyed by shader ("" when unresolved).
fn ours_families(ours: &[OursDraw]) -> BTreeMap<String, (u32, u64)> {
    let mut m: BTreeMap<String, (u32, u64)> = BTreeMap::new();
    for o in ours {
        let e = m.entry(o.shader.clone()).or_insert((0, 0));
        e.0 += 1;
        e.1 += o.index_count as u64;
    }
    m
}

pub(super) fn ratio(a: u64, b: u64) -> f64 {
    if b == 0 { f64::INFINITY } else { a as f64 / b as f64 }
}

/// Named constants that differ between the vanilla upload and our material, with the caveat that
/// non-HDR Color props are linearised on upload (so a difference may be that, not a bug).
pub(super) fn const_diffs(van: &[(String, [f32; 4])], ours: &[(String, [f32; 4])]) -> Vec<String> {
    let mut out = Vec::new();
    for (n, v) in van {
        if let Some((_, o)) = ours.iter().find(|(m, _)| m == n) {
            let d: f32 = (0..3).map(|k| (v[k] - o[k]).abs()).sum();
            if d > 0.02 {
                out.push(format!(
                    "{n}: vanilla ({:.3},{:.3},{:.3}) ours ({:.3},{:.3},{:.3})",
                    v[0], v[1], v[2], o[0], o[1], o[2]
                ));
            }
        }
    }
    out
}

pub(super) fn family_rows(van: &[VanDraw], ours: &[OursDraw]) -> Vec<Family> {
    let vf = van_families(van);
    let of = ours_families(ours);
    let resolved = ours.iter().any(|o| !o.shader.is_empty());
    let mut rows: Vec<Family> = Vec::new();
    for (shader, f) in &vf {
        let o = if resolved { of.get(shader).copied() } else { None };
        rows.push(Family {
            shader: shader.clone(),
            van_draws: f.draws,
            van_index: f.index,
            ours_draws: o.map_or(0, |x| x.0),
            ours_index: o.map_or(0, |x| x.1),
        });
    }
    if resolved {
        for (shader, (d, i)) in &of {
            if !vf.contains_key(shader) && !shader.is_empty() {
                rows.push(Family {
                    shader: shader.clone(),
                    van_draws: 0,
                    van_index: 0,
                    ours_draws: *d,
                    ours_index: *i,
                });
            }
        }
    }
    rows.sort_by_key(|r| std::cmp::Reverse(r.van_index.max(r.ours_index)));
    rows
}

/// How a vanilla surface family ours drew nothing of is explained (terrain/ocean path), else "".
fn surface_note(r: &Report, shader: &str) -> &'static str {
    if shader.contains("Terrain") && r.ours_terrain {
        " (ours draws terrain via its terrain mesh, not drawlist draws)"
    } else if (shader.contains("Ocean") || shader.contains("Water")) && r.ours_ocean {
        " (ours draws the ocean via its water system, not drawlist draws)"
    } else {
        ""
    }
}

pub(super) fn family_md(md: &mut String, r: &Report) {
    let rows = family_rows(&r.van, &r.ours);
    let resolved = r.ours.iter().any(|o| !o.shader.is_empty());
    let vf = van_families(&r.van);
    let _ = writeln!(md, "## Surface shader families (biggest geometry first)\n");
    if !resolved {
        let _ = writeln!(
            md,
            "Our side is unresolved (no `ours-info.json`); run `shader-oracle oursinfo --drawlist \
             <dump>/drawlist.json` to cross-name our draws. Our per-kind counts are below.\n"
        );
        let mut kinds: BTreeMap<&str, u32> = BTreeMap::new();
        for o in &r.ours {
            *kinds.entry(o.kind.as_str()).or_default() += 1;
        }
        let _ = writeln!(md, "Our draws by kind: {kinds:?}\n");
    }
    let _ = writeln!(md, "| shader | vanilla draws | vanilla idx | ours draws | ours idx | idx ratio | note |");
    let _ = writeln!(md, "|---|--:|--:|--:|--:|--:|---|");
    let surface: Vec<&Family> = rows.iter().filter(|f| is_surface(&f.shader)).collect();
    for f in surface.iter().take(40) {
        let note = if f.van_draws > 0 && f.ours_draws == 0 {
            let n = surface_note(r, &f.shader);
            if n.is_empty() && resolved { "⟵ MISSING" } else { n }
        } else if f.van_draws == 0 {
            "⟵ EXTRA"
        } else {
            ""
        };
        let _ = writeln!(
            md,
            "| {} | {} | {} | {} | {} | {:.2} | {note} |",
            if f.shader.is_empty() { "(unidentified)" } else { &f.shader },
            f.van_draws,
            f.van_index,
            f.ours_draws,
            f.ours_index,
            ratio(f.van_index, f.ours_index)
        );
    }
    // Non-surface vanilla families = pipeline / post / effect passes, not world objects.
    let non: Vec<&Family> = rows
        .iter()
        .filter(|f| !is_surface(&f.shader) && f.van_draws > 0)
        .collect();
    if !non.is_empty() {
        let _ = writeln!(
            md,
            "\n## Vanilla-only pipeline / post / effect passes\n\nOurs renders these through its own \
             pipeline or not at all (clouds, decals, fog, refraction, particles, HUD): not world \
             objects to match.\n"
        );
        for f in &non {
            let _ = writeln!(md, "- `{}` — {} draws", f.shader, f.van_draws);
        }
    }
    // Constants/textures to match, for the top vanilla surface families.
    let _ = writeln!(md, "\n### Top surface families: constants vanilla uploads\n");
    let mut top: Vec<_> = vf.iter().filter(|(s, _)| is_surface(s)).collect();
    top.sort_by_key(|(_, f)| std::cmp::Reverse(f.index));
    for (shader, f) in top.into_iter().take(10) {
        let rep = &r.van[f.rep];
        let _ = writeln!(md, "- `{shader}` ({} draws, eid {}) — {}", f.draws, rep.eid, rep.path);
        for (n, v) in rep.consts.iter().take(8) {
            let _ = writeln!(md, "  - `{n}` = ({:.4}, {:.4}, {:.4})", v[0], v[1], v[2]);
        }
    }
}

pub(super) fn object_md(md: &mut String, r: &Report) {
    let (mut missing, mut extra, mut mis) = (Vec::new(), Vec::new(), Vec::new());
    for p in &r.pairs {
        match (p.van, p.ours) {
            (Some(i), None) => missing.push(i),
            (None, Some(j)) => extra.push(j),
            (Some(i), Some(j)) => {
                let (v, o) = (&r.van[i], &r.ours[j]);
                let shader_bad = !o.shader.is_empty() && o.shader != v.shader;
                let lod = ratio(v.num_indices as u64, o.index_count as u64);
                let cdiffs = const_diffs(&v.consts, &o.colors);
                if shader_bad || !(0.5..2.0).contains(&lod) || !cdiffs.is_empty() {
                    mis.push((i, j, p.dist, shader_bad, lod, cdiffs));
                }
            }
            (None, None) => {}
        }
    }
    missing.sort_by_key(|&i| std::cmp::Reverse(r.van[i].num_indices));
    extra.sort_by_key(|&j| std::cmp::Reverse(r.ours[j].index_count));
    mis.sort_by(|a, b| r.van[b.0].num_indices.cmp(&r.van[a.0].num_indices));

    let _ = writeln!(md, "## Missing objects (vanilla draws with no match in ours)\n");
    let _ = writeln!(md, "| shader | idx | pos | pass |\n|---|--:|---|---|");
    for &i in missing.iter().take(40) {
        let v = &r.van[i];
        let p = v.world.unwrap_or([0.0; 3]);
        let _ = writeln!(
            md,
            "| {} | {} | {:.1},{:.1},{:.1} | {} |",
            v.shader, v.num_indices, p[0], p[1], p[2], v.path
        );
    }
    let _ = writeln!(md, "\n## Extra objects (ours draws with no vanilla match)\n");
    let _ = writeln!(md, "| shader/material | idx | pos |\n|---|--:|---|");
    for &j in extra.iter().take(40) {
        let o = &r.ours[j];
        let p = o.world_pos();
        let name = if o.shader.is_empty() { &o.material } else { &o.shader };
        let _ = writeln!(md, "| {name} | {} | {:.1},{:.1},{:.1} |", o.index_count, p[0], p[1], p[2]);
    }
    let _ = writeln!(md, "\n## Mis-shaded matched pairs (wrong shader / LOD / constants)\n");
    for (i, j, dist, bad, lod, cd) in mis.iter().take(40) {
        let (v, o) = (&r.van[*i], &r.ours[*j]);
        let mut note = Vec::new();
        if *bad {
            note.push(format!("shader vanilla `{}` ours `{}`", v.shader, o.shader));
        }
        if !(0.5..2.0).contains(lod) {
            note.push(format!("LOD idx vanilla {} ours {} ({lod:.2}x)", v.num_indices, o.index_count));
        }
        note.extend(cd.iter().cloned());
        let _ = writeln!(md, "- `{}` @ {:.2}m: {}", v.shader, dist, note.join("; "));
    }
}
