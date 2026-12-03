//! ConstructableEntity.CanRepair: a player or live vehicle in its `PlayerDetectionTrigger` blocks a
//! build hit. `trigger.entityContents` is the trigger box's overlap at the hit (as
//! `io::detector`), the box and `interestLayers` from truth components.json.

use bevy_ecs::prelude::*;
use rsf_physics::{Obb, QueryFilter, Volume, quat, v3};
use serde_json::Value;

use crate::entity::bounds::rotation_of;
use crate::entity::player::Player;
use crate::entity::{NetId, NetIndex, Networkable, Transform};
use crate::truth::Prefabs;
use crate::truth::repair_fields::Construct;

const BLOCKED_BY_PLAYER: (&str, &str) = ("error_blockedbyplayer", "Blocked by Player {0}");
const BLOCKED_BY_VEHICLE: (&str, &str) = ("error_blockedbyvehicle", "Blocked by Vehicle");
/// `IsStandingOnEntity`'s mask in CanRepair.
const STANDING_MASK: i32 = 134_226_176;

/// The trigger's box in world space and its `interestLayers`.
fn trigger(world: &World, e: Entity) -> Option<(Volume, i32)> {
    let id = world.get::<Networkable>(e)?.prefab_id;
    let t = world.resource::<Prefabs>().get(id)?.components.trigger("PlayerDetectionTrigger")?;
    let layers = t.get("$interestLayers")?.as_i64()? as i32;
    let c = t.get("$colliders")?.as_array()?.iter().find(|c| c.get("$type").and_then(Value::as_str) == Some("BoxCollider"))?;
    let f = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    let (center, size, rot) = (c.get("center")?, c.get("size")?, c.get("rotation")?);
    let root: rsf_physics::Vec3 = world.get::<Transform>(e)?.position.into();
    let root_rot = rotation_of(world, e);
    let obb = Obb {
        center: root + root_rot.rotate(v3(f(center, "x"), f(center, "y"), f(center, "z"))),
        rotation: root_rot.mul_native(quat(f(rot, "x"), f(rot, "y"), f(rot, "z"), f(rot, "w"))),
        half: v3(f(size, "x"), f(size, "y"), f(size, "z")) * 0.5,
    };
    Some((Volume::Box(obb), layers))
}

fn root_parent(world: &World, e: Entity) -> Entity {
    let mut at = e;
    while let Some(p) = crate::children::parent_of(world, at) {
        at = p;
    }
    at
}

/// port: ConstructableEntity.IsNearlyBuilt — every ingredient within one hit of its amount.
#[crate::probe::hit]
pub fn is_nearly_built(c: &Construct, current: &[i32]) -> bool {
    let hits = c.hits_to_complete.max(1) as f32;
    c.ingredients.iter().zip(current).all(|((_, amount), &have)| {
        let num = (amount - have as f32).max(0.0);
        num <= 0.0 || num <= (amount / hits).ceil()
    })
}

/// port: ConstructableEntity.CanRepair
#[crate::probe::hit]
pub fn can_repair(world: &mut World, player: Entity, e: Entity, c: &Construct, current: &[i32]) -> bool {
    let Some((volume, layers)) = trigger(world, e) else { return true };
    if c.only_run_trigger_check_on_last_hit && !is_nearly_built(c, current) {
        return true;
    }
    let phys = world.resource::<crate::physics::Physics>().clone();
    let mut contents = phys.world.overlap_owners(&volume, &QueryFilter::mask(layers));
    contents.sort_unstable();
    contents.dedup();
    for id in contents {
        let Some(&ent) = world.resource::<NetIndex>().0.get(&NetId(id)) else { continue };
        let dead = crate::combat::state::is_dead(world, ent);
        let vehicle = world.get::<Networkable>(ent).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).is_some_and(|i| i.is("BaseVehicle"));
        if vehicle {
            if !dead && root_parent(world, ent) != e {
                crate::base::toast(world, player, crate::building::errors::STYLE_ERROR, BLOCKED_BY_VEHICLE);
                return false;
            }
        } else if world.get::<Player>(ent).is_some()
            && !dead
            && (!c.only_block_when_standing || crate::entity::standing::is_standing_on_entity(world, ent, e, STANDING_MASK))
        {
            crate::base::toast(world, player, crate::building::errors::STYLE_ERROR, BLOCKED_BY_PLAYER);
            return false;
        }
    }
    true
}
