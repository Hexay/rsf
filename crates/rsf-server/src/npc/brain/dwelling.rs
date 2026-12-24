//! `NPCDwelling.UpdateInformationZone`: a dwelling's move/cover points (npcs.json `dwellings`, prefab
//! space) join the zone at its position when it spawns and leave when it is destroyed. Tunnel and
//! underwater-lab dwellers roam among them.

use bevy_ecs::prelude::*;
use rsf_ai::math::add;

use super::NpcAi;
use super::data::DwellingPoints;
use super::host::v;
use super::overrides::pose;
use super::zones::for_point;
use crate::entity::{Networkable, Transform};

/// `NPCDwelling.ValidateAIPoint`'s CheckSphere mask.
const VALIDATE_MASK: i32 = 65_537;

/// The zone slots a dwelling's points took (`RemoveDynamicAIPoints` frees them).
#[derive(Component, Debug, Clone)]
pub struct DwellingZonePoints {
    zone: usize,
    moves: Vec<usize>,
    covers: Vec<usize>,
}

/// port: NPCDwelling.UpdateInformationZone (remove: false) → AIInformationZone.AddDynamicAIPoints
#[crate::probe::hit]
pub fn add_points(world: &mut World, e: Entity) {
    let Some(mut ai) = world.remove_resource::<NpcAi>() else { return };
    if let Some(points) = placed(world, &ai, e) {
        let zi = points.0;
        let z = &mut ai.data.zones[zi];
        let mut taken = DwellingZonePoints { zone: zi, moves: Vec::new(), covers: Vec::new() };
        for m in points.1.moves.into_iter().filter(|m| validate(world, e, m.pos)) {
            taken.moves.push(z.move_points.len());
            z.move_points.push(m);
        }
        for c in points.1.covers.into_iter().filter(|c| validate(world, e, c.pos)) {
            taken.covers.push(z.cover_points.len());
            z.cover_points.push(c);
        }
        tracing::trace!(target: "rsf_server::npc", "npc dwelling {:?}: zone {zi} takes {:?}", world.get::<Networkable>(e).map(|n| n.id), taken.moves.iter().map(|&i| z.move_points[i].pos).collect::<Vec<_>>());
        let picker = z.picker(zi);
        super::grid::repick(&mut ai.zones[zi], picker);
        world.entity_mut(e).insert(taken);
    }
    world.insert_resource(ai);
}

/// port: NPCDwelling.UpdateInformationZone (remove: true) → AIInformationZone.RemoveDynamicAIPoints
#[crate::probe::hit]
pub fn remove_points(world: &mut World, e: Entity) {
    let Some(t) = world.entity_mut(e).take::<DwellingZonePoints>() else { return };
    let Some(mut ai) = world.get_resource_mut::<NpcAi>() else { return };
    let z = &mut ai.data.zones[t.zone];
    t.moves.iter().for_each(|&i| z.move_points[i].gone = true);
    t.covers.iter().for_each(|&i| z.cover_points[i].gone = true);
    let picker = z.picker(t.zone);
    super::grid::repick(&mut ai.zones[t.zone], picker);
}

/// The dwelling's points in world space and the zone `GetForPoint` gives for its position.
fn placed(world: &World, ai: &NpcAi, e: Entity) -> Option<(usize, DwellingPoints)> {
    let prefab = world.get::<Networkable>(e)?.prefab_id;
    let local = ai.data.dwellings.get(&prefab)?;
    let tf = world.get::<Transform>(e)?;
    let q = crate::math::unity::euler(rsf_physics::v3(tf.rotation.x, tf.rotation.y, tf.rotation.z));
    let zi = for_point(&ai.data.zones, v(tf.position))?;
    let as_zone = super::data::Zone { move_points: local.moves.clone(), cover_points: local.covers.clone(), ..Default::default() };
    let z = pose(v(tf.position), [q.x, q.y, q.z, q.w], &as_zone);
    Some((zi, DwellingPoints { moves: z.move_points, covers: z.cover_points }))
}

/// port: NPCDwelling.ValidateAIPoint — the dwelling's own colliders off for the check.
#[crate::probe::hit]
fn validate(world: &World, e: Entity, p: rsf_ai::math::V3) -> bool {
    let (Some(phys), Some(n)) = (world.get_resource::<crate::physics::Physics>(), world.get::<Networkable>(e)) else { return true };
    let c = add(p, [0.0, 0.6, 0.0]);
    let filter = rsf_physics::QueryFilter::mask(VALIDATE_MASK).with_triggers().ignoring(crate::entity::colliders::owner(n.id));
    !phys.world.check_sphere(rsf_physics::v3(c[0], c[1], c[2]), 0.5, &filter)
}
