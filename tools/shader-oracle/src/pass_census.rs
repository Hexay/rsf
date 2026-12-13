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
use rsf_assets::serialized::{CLASS_MESHFILTER, CLASS_MESHRENDERER, CLASS_SKINNEDMESHRENDERER};
use rsf_assets::shader::{Pass, Shader, queue_number};
use rsf_assets::typed::{GameObject, MeshFilter, MeshRenderer, SkinnedMeshRenderer};
use rsf_assets::shader::program::pass_value;
use rsf_assets::{Resolver, SectionId, Value};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::path::Path;

const STATIC: usize = 0;
const SKINNED: usize = 1;
/// Static slots whose MeshFilter names one of Unity's built-in meshes.
const BUILTIN: usize = 2;
/// Skinned slots whose renderer is serialized with a non-zero blend shape weight.
const SHAPED: usize = 3;

/// Whether the MeshFilter beside a MeshRenderer of section `id` names a built-in mesh.
fn on_builtin_mesh(res: &Resolver<'_>, id: SectionId, r: &MeshRenderer) -> bool {
    let found = (|| {
        let go: GameObject = res.typed(res.resolve(id, r.game_object).ok()??).ok()?;
        let filter = go.components.iter().filter_map(|c| res.resolve(id, *c).ok()?).find(|c| c.object.class_id == CLASS_MESHFILTER)?;
        res.builtin(filter.section, res.typed::<MeshFilter>(filter).ok()?.mesh).ok()?
    })();
    found.is_some()
}

/// Material -> slots by kind (`STATIC`, ...) over every renderer of the install.
fn renderer_slots(res: &Resolver<'_>) -> HashMap<(SectionId, i64), [usize; 4]> {
    let ids: Vec<SectionId> = res.ids().collect();
    let slots: Vec<((SectionId, i64), usize, Option<usize>)> = ids
        .into_par_iter()
        .flat_map_iter(|id| {
            let mut out = Vec::new();
            let Ok(s) = res.section(id) else { return out };
            for o in &s.sf.objects {
                let (materials, kind, extra) = match o.class_id {
                    CLASS_MESHRENDERER => match s.typed::<MeshRenderer>(o) {
                        Ok(r) => {
                            let extra = on_builtin_mesh(res, id, &r).then_some(BUILTIN);
                            (r.materials, STATIC, extra)
                        }
                        Err(_) => continue,
                    },
                    CLASS_SKINNEDMESHRENDERER => match s.typed::<SkinnedMeshRenderer>(o) {
                        Ok(r) => (r.renderer.materials, SKINNED, r.blend_shape_weights.iter().any(|w| *w != 0.0).then_some(SHAPED)),
                        Err(_) => continue,
                    },
                    _ => continue,
                };
                for m in materials {
                    if let Ok(Some(at)) = res.resolve(id, m) {
                        out.push(((at.section, at.object.path_id), kind, extra));
                    }
                }
            }
            out
        })
        .collect();
    let mut by_material: HashMap<_, [usize; 4]> = HashMap::new();
    for (material, kind, extra) in slots {
        let counts = by_material.entry(material).or_default();
        counts[kind] += 1;
        if let Some(extra) = extra {
            counts[extra] += 1;
        }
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
    } else if route::forward(sh, route::Force::Auto).is_some() {
        "forward"
    } else {
        "fallback"
    }
}

type RunDraws = Vec<(String, HashMap<String, [usize; 3]>)>;

/// Per run under `dir` (a client-gate statediff folder), per shader: the camera-visible draws
/// on the fallback mapping, the DEFERRED pass and the forward pass, summed over its scenes.
/// From the state dump's `fidelity: <scene>: shader <name>: ...` lines in `<run>/ours.log`.
fn run_draws(dir: &Path) -> Res<RunDraws> {
    let mut runs: Vec<_> = std::fs::read_dir(dir)?.filter_map(|e| Some(e.ok()?.path())).filter(|p| p.join("ours.log").is_file()).collect();
    runs.sort();
    let mut out = Vec::new();
    for run in runs {
        let mut by_shader: HashMap<String, [usize; 3]> = HashMap::new();
        for line in std::fs::read_to_string(run.join("ours.log"))?.lines() {
            let parsed = (|| {
                let (_, rest) = line.strip_prefix("fidelity: ")?.split_once(": shader ")?;
                let (shader, counts) = rest.rsplit_once(": fallback ")?;
                let (fallback, rest) = counts.split_once(", translated ")?;
                let (translated, forward) = rest.split_once(", forward ")?;
                let n = |s: &str| s.trim().parse::<usize>().ok();
                Some((shader, [n(fallback)?, n(translated)?, n(forward)?]))
            })();
            if let Some((shader, counts)) = parsed {
                let t = by_shader.entry(shader.to_string()).or_default();
                *t = [t[0] + counts[0], t[1] + counts[1], t[2] + counts[2]];
            }
        }
        let name = run.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        out.push((name, by_shader));
    }
    Ok(out)
}

pub fn cli<'a>(res: &'a Resolver<'a>, out: &Path, runs: Option<&Path>) -> Res<bool> {
    let runs = runs.map(run_draws).transpose()?.unwrap_or_default();
    let slots = renderer_slots(res);
    let mut rows = Vec::new();
    let mut totals: BTreeMap<&str, [usize; 6]> = BTreeMap::new();
    // `12 (3)`: 12 slots, 3 of them of the bracketed kind.
    let with = |all: usize, part: usize| if part == 0 { format!("{all}") } else { format!("{all} ({part})") };
    for (name, members) in sweep::grouped(res) {
        let Some((id, pid, _)) = members.first() else { continue };
        let sh = assets::material_shader(res, &assets::material(res, *id, *pid)?)?;
        let route = routed(&sh.meta);
        let queue = sh.meta.sub_shaders.first().and_then(|s| s.tags.get("QUEUE").or_else(|| s.tags.get("Queue"))).map_or(2000, |q| queue_number(q));
        let used = members.iter().fold([0; 4], |acc, (id, pid, _)| {
            let s = slots.get(&(*id, *pid)).copied().unwrap_or_default();
            std::array::from_fn(|i| acc[i] + s[i])
        });
        let t = totals.entry(route).or_default();
        *t = [t[0] + 1, t[1] + members.len(), t[2] + used[STATIC], t[3] + used[SKINNED], t[4] + used[BUILTIN], t[5] + used[SHAPED]];
        let drawn: String = runs.iter().map(|(_, by)| by.get(&name).map_or(" - |".into(), |c| format!(" {} / {} / {} |", c[0], c[1], c[2]))).collect();
        let (fixed, skinned) = (with(used[STATIC], used[BUILTIN]), with(used[SKINNED], used[SHAPED]));
        rows.push((route, members.len(), format!("| {name} | {route} | {} | {fixed} | {skinned} | {queue} |{drawn} {} |", members.len(), passes(&sh.meta, &sh.full))));
    }
    let (run_heads, run_rules): (String, String) = runs.iter().map(|(run, _)| (format!(" {run} |"), "---|")).unzip();
    rows.sort_by(|a, b| a.0.cmp(b.0).then(b.1.cmp(&a.1)));
    let mut s = String::from("# Shader pass census\n\nGenerated: `shader-oracle pass-census --runs out/client/gate/state --out <this file>`. Route: how rsf-game draws the\nshader's materials (docs/client/MATERIALS-XLATE.md § Switch); `forward` = `route::forward` takes the shader, and\na pass reading a global without a value still keeps the fallback (`xlate-forward`'s `globals.md` has the verdicts). Run columns: camera-visible draws of the shader\nover the run's scenes in the client gate's last statediff check, as fallback / DEFERRED / forward (`-`: none drawn). Slots: material slots of the install's\nMeshRenderers and SkinnedMeshRenderers (particle, trail and line renderers are not counted); in brackets the static slots on one of\nUnity's built-in meshes, and the skinned slots whose renderer is stored with a non-zero blend shape weight.\nMaterials are counted once per name. Passes: the first sub-shader's, by LightMode, with Unity enum numbers (`[x]` = driven\nby material float x).\n\n");
    let _ = writeln!(s, "| route | shaders | materials | static slots | skinned slots |\n|---|---|---|---|---|");
    for (route, t) in &totals {
        let _ = writeln!(s, "| {route} | {} | {} | {} | {} |", t[0], t[1], with(t[2], t[4]), with(t[3], t[5]));
    }
    for (run, by) in &runs {
        let t = by.values().fold([0; 3], |t, c| [t[0] + c[0], t[1] + c[1], t[2] + c[2]]);
        let _ = writeln!(s, "\n{run}: {} draws on the fallback mapping, {} on a DEFERRED pass, {} on a forward pass.", t[0], t[1], t[2]);
    }
    let _ = writeln!(s, "\n| shader | route | materials | static slots | skinned slots | queue |{run_heads} passes |\n|---|---|---|---|---|---|{run_rules}---|");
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
