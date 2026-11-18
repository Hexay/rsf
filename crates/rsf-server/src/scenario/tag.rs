//! `rsf.tag <tag> <Type> [x y z]` (tools/tap Scenario.cs Tag).

use bevy_ecs::prelude::*;

use super::Scenario;

/// The newest (highest net id) entity of C# type `ty` under `tag`; with `near`, the one nearest it.
pub(super) fn tag(world: &mut World, tag: &str, ty: &str, near: Option<crate::math::Vec3>) -> String {
    let newest = crate::entity::net_cached::with_query::<(Entity, &crate::entity::Networkable), (), _>(world, |q, w| {
        let prefabs = w.resource::<crate::truth::Prefabs>();
        let all = q.iter(w).filter(|(_, n)| prefabs.get(n.prefab_id).is_some_and(|p| p.type_name == ty));
        let dist = |e: Entity, at: crate::math::Vec3| w.get::<crate::entity::Transform>(e).map_or(f32::MAX, |t| crate::events::heli::flight::distance(t.position.into(), at.into()));
        let best = match near {
            Some(at) => all.min_by(|a, b| dist(a.0, at).total_cmp(&dist(b.0, at))),
            None => all.max_by_key(|(_, n)| n.id.0),
        };
        best.map(|(e, n)| (e, n.id.0))
    });
    let Some((e, id)) = newest else { return format!("rsf.tag: no {ty}") };
    if let Some(mut s) = world.get_resource_mut::<Scenario>() {
        s.tags.insert(tag.to_owned(), e);
    }
    format!("rsf.tag {tag} = {id}")
}
