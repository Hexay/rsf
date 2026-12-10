//! Non-entity types whose fields a vector records: component nodes and held classes.

use std::collections::BTreeSet;

use super::{owner, type_name, Excludes, Field};

/// Non-entity types whose instances are vector nodes (docs/net/PROBES.md § Vectors, component
/// nodes): a non-entity `this` (a component such as HelicopterTurret, or a plain class recorded by
/// value) and the types its fields hold whose fields the closure reads (`HelicopterTurret._heliAI`);
/// those holding fields are graph edges.
pub(super) fn part_types(fields: &[&Field], this_ty: &str) -> (BTreeSet<String>, BTreeSet<String>) {
    let (mut types, mut edges) = (BTreeSet::new(), BTreeSet::new());
    let own = |f: &&Field| !f.is_static && type_name(owner(&f.key)) == this_ty;
    if fields.iter().copied().filter(own).any(|f| f.entity) {
        return (types, edges);
    }
    types.insert(this_ty.to_owned());
    for f in fields.iter().copied().filter(own).filter(|f| !f.simple) {
        let held = type_name(f.item.as_deref().unwrap_or(&f.ty));
        if fields.iter().any(|g| !g.entity && type_name(owner(&g.key)) == held) {
            types.insert(held);
            edges.insert(f.name.clone());
        }
    }
    (types, edges)
}

/// Non-entity types an entity node reaches by a property path (`HumanNPC.Brain.Senses`), which
/// the packet can't show; [`held`] adds the field-held ones.
const HELD: &[(&str, &str)] = &[("AIBrainSenses", "Brain.Senses")];

/// Non-entity holder type → its path from the entity node: [`HELD`], plus an entity field holding
/// the entity's own nested class (`SamSite.mostRecentTargetType`) or a class (or base of it) whose
/// fields the closure reads (`TreeEntity.treeAdditionPrefab` → `ResourceRef`1::guid`). Their simple
/// fields, read or written, go to `state` under the path (a node without the path records null).
pub(super) fn held(fields: &[&Field], ex: &Excludes) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = HELD.iter().map(|&(t, p)| (t.to_owned(), p.to_owned())).collect();
    let read_owners: BTreeSet<&str> = fields.iter().filter(|g| !g.entity && !g.is_static).map(|g| owner(&g.key)).collect();
    for f in fields.iter().filter(|f| f.entity && !f.is_static && !f.simple && !f.edge && f.item.is_none()) {
        if Excludes::any(&ex.state, &f.key) {
            continue;
        }
        let nested = f.ty.strip_prefix(owner(&f.key)).is_some_and(|r| r.starts_with('/'));
        for ty in std::iter::once(&f.ty).chain(&f.bases).filter(|t| (nested && **t == f.ty) || read_owners.contains(t.as_str())) {
            out.push((ty.clone(), f.name.clone()));
        }
    }
    out
}
