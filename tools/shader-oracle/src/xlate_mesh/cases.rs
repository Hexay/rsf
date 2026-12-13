//! The install's renderers that draw a translated shader: MeshRenderer -> its material slots
//! on such a shader -> the MeshFilter's mesh, submesh = slot; or SkinnedMeshRenderers, with
//! their own mesh and bones.

use crate::assets::{self, Res};
use crate::sweep;
use crate::xlate_gbuffer::route::{self, Force};
use rayon::prelude::*;
use super::rig::Rig;
use rsf_assets::serialized::{CLASS_MESHFILTER, CLASS_MESHRENDERER, CLASS_SKINNEDMESHRENDERER};
use rsf_assets::typed::{GameObject, MeshFilter, MeshRenderer, SkinnedMeshRenderer};
use rsf_assets::{Resolver, SectionId};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone)]
pub struct Case {
    pub label: String,
    pub material: (SectionId, i64),
    pub mesh: (SectionId, i64),
    pub submesh: usize,
    /// A SkinnedMeshRenderer's bones.
    pub rig: Option<Rig>,
}

type Wanted<'a> = HashMap<(SectionId, i64), (&'a str, &'a str)>;

fn section_cases(res: &Resolver<'_>, id: SectionId, wanted: &Wanted<'_>, skinned: bool) -> Vec<(String, Case)> {
    let mut out = Vec::new();
    let Ok(s) = res.section(id) else { return out };
    let class = if skinned { CLASS_SKINNEDMESHRENDERER } else { CLASS_MESHRENDERER };
    for o in s.sf.objects.iter().filter(|o| o.class_id == class) {
        let (r, skin) = if skinned {
            let Ok(smr) = s.typed::<SkinnedMeshRenderer>(o) else { continue };
            (smr.renderer, Some((smr.mesh, smr.bones)))
        } else {
            let Ok(r) = s.typed::<MeshRenderer>(o) else { continue };
            (r, None)
        };
        let slots = r.materials.iter().enumerate().filter_map(|(i, m)| {
            let at = res.resolve(id, *m).ok()??;
            Some((i, at, wanted.get(&(at.section, at.object.path_id))?))
        });
        for (submesh, material, (shader, name)) in slots {
            let mesh = (|| match &skin {
                Some((mesh, _)) => res.resolve(id, *mesh).ok()?,
                None => {
                    let go = res.resolve(id, r.game_object).ok()??;
                    let go: GameObject = res.typed(go).ok()?;
                    let filter = go.components.iter().filter_map(|c| res.resolve(id, *c).ok()?).find(|c| c.object.class_id == CLASS_MESHFILTER)?;
                    res.resolve(filter.section, res.typed::<MeshFilter>(filter).ok()?.mesh).ok()?
                }
            })();
            let Some(mesh) = mesh else { continue };
            let case = Case {
                label: format!("{name} slot {submesh} ({}:{})", res.name(id), o.path_id),
                material: (material.section, material.object.path_id),
                mesh: (mesh.section, mesh.object.path_id),
                submesh,
                rig: skin.as_ref().map(|(_, bones)| Rig {
                    section: id,
                    bones: bones.clone(),
                }),
            };
            out.push((shader.to_string(), case));
        }
    }
    out
}

/// Materials per shader drawn on borrowed meshes.
const BORROWED: usize = 4;

/// A translated shader none of whose renderers has a mesh in the install (the developer grid
/// materials sit on Unity's built-in primitives) gets its first materials on [`DONOR`]'s meshes.
fn borrow_meshes(out: &mut BTreeMap<String, Vec<Case>>, groups: &BTreeMap<String, Vec<sweep::Member>>, wanted: &Wanted<'_>) {
    let Some(donor) = out.get(DONOR).cloned() else { return };
    for (name, all) in groups {
        let translated = all.first().is_some_and(|(id, pid, _)| wanted.contains_key(&(*id, *pid)));
        if !translated || out.contains_key(name) {
            continue;
        }
        let step = (donor.len() / BORROWED).max(1);
        let cases = all.iter().zip(donor.iter().step_by(step)).take(BORROWED).map(|((id, pid, material), d)| Case {
            label: format!("{material} on a borrowed mesh"),
            material: (*id, *pid),
            ..d.clone()
        });
        out.insert(name.clone(), cases.collect());
    }
}

/// Small props with tangents and UVs.
const DONOR: &str = "Custom/StandardWithDecal";

/// Per translated shader (or only `shader`): its static or skinned renderers, one per
/// (material, mesh, submesh), in a stable order.
pub fn find<'a>(res: &'a Resolver<'a>, shader: Option<&str>, skinned: bool) -> Res<BTreeMap<String, Vec<Case>>> {
    let groups = sweep::grouped(res);
    let mut wanted: Wanted<'_> = HashMap::new();
    for (name, all) in &groups {
        let Some((id, pid, _)) = all.first() else { continue };
        let first = assets::material(res, *id, *pid)?;
        let meta = assets::material_shader(res, &first)?.meta;
        // A shader with a port gap routes by material.
        let routed = |id: SectionId, pid: i64| {
            let found = assets::material(res, id, pid).ok();
            let keywords: Vec<&str> = found.iter().flat_map(|f| &f.material.valid_keywords).map(|k| k.as_ref()).collect();
            route::translated(&meta, &keywords, Force::Auto)
        };
        if route::port_gap(name).is_none() && !routed(*id, *pid) {
            continue;
        }
        let members = all.iter().filter(|(id, pid, _)| route::port_gap(name).is_none() || routed(*id, *pid));
        wanted.extend(members.map(|(id, pid, material)| ((*id, *pid), (name.as_str(), material.as_str()))));
    }
    let ids: Vec<SectionId> = res.ids().collect();
    let found: Vec<(String, Case)> = ids.into_par_iter().flat_map_iter(|id| section_cases(res, id, &wanted, skinned)).collect();
    let mut out: BTreeMap<String, Vec<Case>> = BTreeMap::new();
    for (shader, case) in found {
        out.entry(shader).or_default().push(case);
    }
    for list in out.values_mut() {
        list.sort_by(|a, b| a.label.cmp(&b.label));
        let mut seen = HashSet::new();
        list.retain(|c| seen.insert((c.material, c.mesh, c.submesh)));
    }
    if !skinned {
        borrow_meshes(&mut out, &groups, &wanted);
    }
    out.retain(|name, _| shader.is_none_or(|s| s == name));
    Ok(out)
}
