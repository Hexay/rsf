//! `--material-report`: maps every Material in the install (textures not loaded) and reports per
//! family how many are fully mapped (every active property and enabled keyword consumed) and
//! which properties/keywords are left, by frequency.

use super::ShaderCache;
use super::family;
use super::surface::Family;
use rsf_assets::Resolver;
use rsf_assets::serialized::CLASS_MATERIAL;
use rsf_assets::typed::Material;
use std::collections::BTreeMap;

#[derive(Default)]
struct Row {
    materials: usize,
    full: usize,
    unconsumed: BTreeMap<String, usize>,
    shaders: BTreeMap<String, usize>,
}

/// Prints the report; `top` caps the unconsumed list per family.
pub fn print_material_report(res: &Resolver<'_>, top: usize) {
    let mut rows: BTreeMap<Family, Row> = BTreeMap::new();
    let mut shaders = ShaderCache::default();
    let mut unresolved = 0usize;
    for id in res.ids() {
        let Ok(s) = res.section(id) else { continue };
        for o in s.sf.objects.iter().filter(|o| o.class_id == CLASS_MATERIAL) {
            let Ok(m) = s.typed::<Material>(o) else {
                continue;
            };
            let Some(sh) = shaders.get(res, id, m.shader) else {
                unresolved += 1;
                continue;
            };
            let mapped = family::map(&m, Some(&sh), &mut |_, _| Some(0));
            let row = rows.entry(mapped.surface.family).or_default();
            row.materials += 1;
            row.full += mapped.unconsumed.is_empty() as usize;
            *row.shaders.entry(sh.name.clone()).or_default() += 1;
            for u in mapped.unconsumed {
                *row.unconsumed.entry(u).or_default() += 1;
            }
        }
    }
    let total: usize = rows.values().map(|r| r.materials).sum();
    println!("{total} materials with a readable shader, {unresolved} without\n");
    println!("| family | materials | fully mapped | top unconsumed |");
    println!("|---|---|---|---|");
    for (family, r) in &rows {
        println!(
            "| {} | {} | {:.1}% | {} |",
            family.label(),
            r.materials,
            100.0 * r.full as f64 / r.materials.max(1) as f64,
            ranked(&r.unconsumed, 6).join(", ")
        );
    }
    for (family, r) in &rows {
        println!(
            "\n== {} ({} materials, {} fully mapped)",
            family.label(),
            r.materials,
            r.full
        );
        println!("  shaders: {}", ranked(&r.shaders, 12).join(", "));
        for (name, n) in sorted(&r.unconsumed).into_iter().take(top) {
            println!("  {n:>6}  {name}");
        }
    }
}

fn sorted(m: &BTreeMap<String, usize>) -> Vec<(&String, usize)> {
    let mut v: Vec<(&String, usize)> = m.iter().map(|(k, n)| (k, *n)).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    v
}

fn ranked(m: &BTreeMap<String, usize>, n: usize) -> Vec<String> {
    sorted(m)
        .into_iter()
        .take(n)
        .map(|(k, c)| format!("{k} ({c})"))
        .collect()
}
