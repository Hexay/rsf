//! `pass-census`: every shader the install's materials use, with how rsf-game routes it and what
//! its first sub-shader's passes are (LightMode, blend, depth write, cull from the serialized
//! pass state), its queue, and how many materials and renderer slots are on it. The table behind
//! docs/client/MATERIALS-XLATE.md § Forward.

use crate::assets::{self, Res};
use crate::material::family::family_of;
use crate::material::surface::Family;
use crate::sweep;
use crate::xlate_gbuffer::route;
use rayon::prelude::*;
use rsf_assets::serialized::{CLASS_MESHRENDERER, CLASS_SKINNEDMESHRENDERER};
use rsf_assets::shader::{Pass, Shader, queue_number};
use rsf_assets::typed::{MeshRenderer, SkinnedMeshRenderer};
use rsf_assets::shader::program::pass_value;
use rsf_assets::{Resolver, SectionId, Value};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::path::Path;

/// Material -> (static slots, skinned slots) over every renderer of the install.
fn renderer_slots(res: &Resolver<'_>) -> HashMap<(SectionId, i64), [usize; 2]> {
    let ids: Vec<SectionId> = res.ids().collect();
    let slots: Vec<((SectionId, i64), usize)> = ids
        .into_par_iter()
        .flat_map_iter(|id| {
            let mut out = Vec::new();
            let Ok(s) = res.section(id) else { return out };
            for o in &s.sf.objects {
                let (materials, skinned) = match o.class_id {
                    CLASS_MESHRENDERER => (s.typed::<MeshRenderer>(o).map(|r| r.materials).ok(), 0),
                    CLASS_SKINNEDMESHRENDERER => (s.typed::<SkinnedMeshRenderer>(o).map(|r| r.renderer.materials).ok(), 1),
                    _ => continue,
                };
                for m in materials.into_iter().flatten() {
                    if let Ok(Some(at)) = res.resolve(id, m) {
                        out.push(((at.section, at.object.path_id), skinned));
                    }
                }
            }
            out
        })
        .collect();
    let mut by_material: HashMap<_, [usize; 2]> = HashMap::new();
    for (material, skinned) in slots {
        by_material.entry(material).or_default()[skinned] += 1;
    }
    by_material
}

fn light_mode(p: &Pass) -> String {
    p.tags.get("LIGHTMODE").or_else(|| p.tags.get("LightMode")).cloned().unwrap_or_else(|| "ALWAYS".into())
}

fn passes(sh: &Shader, full: &Value<'_>) -> String {
    let Some(sub) = sh.sub_shaders.first() else { return "-".into() };
    let mut seen: Vec<String> = Vec::new();
    for (i, p) in sub.passes.iter().enumerate() {
        let used = pass_value(full, 0, i).and_then(|v| v.get("m_UseName")).and_then(Value::as_str).unwrap_or("");
        let s = &p.state;
        let d = |d: &rsf_assets::shader::Driven| d.property.as_ref().map_or(format!("{}", d.value), |p| format!("[{p}]"));
        let line = match p.kind {
            // No program or state of its own.
            1 => format!("UsePass {used}"),
            2 => "GrabPass".into(),
            _ => format!("{} (Blend {} {}, ZWrite {}, Cull {})", light_mode(p), d(&s.src_blend), d(&s.dst_blend), d(&s.z_write), d(&s.cull)),
        };
        if !seen.contains(&line) {
            seen.push(line);
        }
    }
    seen.join("; ")
}

fn routed(sh: &Shader) -> &'static str {
    if family_of(&sh.name) != Family::Fallback {
        "ported"
    } else if route::held(&sh.name).is_some() {
        "held"
    } else if route::deferred_pass(sh).is_some() {
        "translated"
    } else {
        "fallback"
    }
}

pub fn cli<'a>(res: &'a Resolver<'a>, out: &Path) -> Res<bool> {
    let slots = renderer_slots(res);
    let mut rows = Vec::new();
    let mut totals: BTreeMap<&str, [usize; 4]> = BTreeMap::new();
    for (name, members) in sweep::grouped(res) {
        let Some((id, pid, _)) = members.first() else { continue };
        let sh = assets::material_shader(res, &assets::material(res, *id, *pid)?)?;
        let route = routed(&sh.meta);
        let queue = sh.meta.sub_shaders.first().and_then(|s| s.tags.get("QUEUE").or_else(|| s.tags.get("Queue"))).map_or(2000, |q| queue_number(q));
        let used = members.iter().fold([0; 2], |acc, (id, pid, _)| {
            let s = slots.get(&(*id, *pid)).copied().unwrap_or_default();
            [acc[0] + s[0], acc[1] + s[1]]
        });
        let t = totals.entry(route).or_default();
        *t = [t[0] + 1, t[1] + members.len(), t[2] + used[0], t[3] + used[1]];
        rows.push((route, members.len(), format!("| {name} | {route} | {} | {} | {} | {queue} | {} |", members.len(), used[0], used[1], passes(&sh.meta, &sh.full))));
    }
    rows.sort_by(|a, b| a.0.cmp(b.0).then(b.1.cmp(&a.1)));
    let mut s = String::from("# Shader pass census\n\nGenerated: `shader-oracle pass-census --out <this file>`. Route: how rsf-game draws the\nshader's materials (docs/client/MATERIALS-XLATE.md § Switch). Slots: material slots of the install's\nMeshRenderers and SkinnedMeshRenderers (particle, trail and line renderers are not counted).\nMaterials are counted once per name. Passes: the first sub-shader's, by LightMode, with Unity enum numbers (`[x]` = driven\nby material float x).\n\n");
    let _ = writeln!(s, "| route | shaders | materials | static slots | skinned slots |\n|---|---|---|---|---|");
    for (route, t) in &totals {
        let _ = writeln!(s, "| {route} | {} | {} | {} | {} |", t[0], t[1], t[2], t[3]);
    }
    let _ = writeln!(s, "\n| shader | route | materials | static slots | skinned slots | queue | passes |\n|---|---|---|---|---|---|---|");
    for (_, _, row) in &rows {
        let _ = writeln!(s, "{row}");
    }
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(out, &s)?;
    println!("{} shaders -> {}", rows.len(), out.display());
    Ok(true)
}
