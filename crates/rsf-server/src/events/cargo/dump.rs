//! The ship's `rsf.dumpev` tokens (tools/tap ScenarioCargo.cs, same names and order) and its
//! riders' lines: crates parented to it, by local pose.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::CargoShip;

fn f(v: f32) -> String {
    format!("0x{:08x}", v.to_bits())
}

fn v(p: PVec3) -> String {
    format!("{},{},{}", f(p.x), f(p.y), f(p.z))
}

fn b(x: bool) -> String {
    if x { "True" } else { "False" }.into()
}

/// The tokens after the common `ev` fields.
pub fn tokens(world: &World, e: Entity, s: &CargoShip) -> String {
    let t: [(&str, String); 18] = [
        ("targetNodeIndex", s.target_node.to_string()),
        ("layoutChoice", s.layout.to_string()),
        ("currentHarborApproachNode", s.harbor_node.to_string()),
        ("harborIndex", s.harbor_index.to_string()),
        ("isDoingHarborApproach", b(s.approaching)),
        ("dockCount", s.dock_count.to_string()),
        ("shouldLookAhead", b(s.look_ahead)),
        ("lifetime", f(s.lifetime)),
        ("currentVelocity", v(s.velocity)),
        ("currentThrottle", f(s.throttle)),
        ("currentTurnSpeed", f(s.turn_speed)),
        ("turnScale", f(s.turn_scale)),
        ("lootRoundsPassed", s.loot_rounds_passed.to_string()),
        ("hornCount", s.horn_count.to_string()),
        ("currentRadiation", f(s.radiation)),
        ("egressing", b(s.egressing)),
        ("lastSpeed", f(s.last_speed)),
        ("availableCrateSpawnIndices", s.crate_slots.len().to_string()),
    ];
    let t: Vec<String> = t.iter().map(|(k, x)| format!("{k}={x}")).collect();
    format!("{} children={}", t.join(" "), children(world, e))
}

/// `children.Count`: entities whose parent is the ship.
fn children(world: &World, e: Entity) -> usize {
    world.iter_entities().filter(|c| crate::children::parent_of(world, c.id()) == Some(e)).count()
}

/// A rider's fields after its type (ScenarioCargo.Line): local pose, flags, `local`, loot. Riders
/// are the ship's loot containers and NPCs.
pub fn rider(world: &World, c: Entity) -> Option<Vec<String>> {
    if world.get::<crate::loot::LootInventory>(c).is_none() && !crate::npc::is(world, c) {
        return None;
    }
    let p = world.get::<crate::weapons::world_object::Parented>(c)?;
    world.get::<CargoShip>(p.parent)?;
    let (lp, lq) = (p.local_pos, p.local_rot);
    let mut out: Vec<String> = [lp.x, lp.y, lp.z, lq.x, lq.y, lq.z, lq.w].map(f).to_vec();
    out.push(crate::base::flags::get(world, c).to_string());
    out.push("local".into());
    out.push(super::super::dump::loot(world, c));
    Some(out)
}
