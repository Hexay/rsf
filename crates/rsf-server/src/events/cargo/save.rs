//! `CargoShip.Save`'s `cargoShip` message, and its `Load`.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{CargoShip as ProtoCargo, Entity as ProtoEntity};

use super::timers::{is_invoking, repeating, timer};
use super::{CargoShip, Convars, Timer, harbor, loot, with_ship};
use crate::base::flags::RESERVED1;
use crate::entity::save::SaveInfo;

/// `CargoShip.Save` of a ship; nothing for anything else.
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    if let Some(s) = world.get::<CargoShip>(e) {
        save_ship(s, info, msg);
    }
}

/// port: CargoShip.Save — the disk form adds lifetime, loot rounds and the free crate slots
/// (`playerIds`: boarded players are not tracked, empty).
#[crate::probe::hit]
fn save_ship(s: &CargoShip, info: SaveInfo, msg: &mut ProtoEntity) {
    let mut m = ProtoCargo {
        layout: s.layout,
        current_harbor_approach_node: s.harbor_node,
        is_doing_harbor_approach: s.approaching,
        dock_count: s.dock_count,
        should_look_ahead: s.look_ahead,
        is_egressing: s.egressing,
        harbor_index: s.harbor_index,
        ..Default::default()
    };
    if info.for_disk {
        m.lifetime = s.lifetime;
        m.loot_rounds_passed = s.loot_rounds_passed;
        m.available_crate_spawn_indices = s.crate_slots.iter().map(|&i| i as i32).collect();
    }
    msg.cargo_ship = Some(Box::new(m));
}

/// port: CargoShip.Load (server) — after `ServerInit` built the ship (ours' order); the harbor
/// approach nodes are truth's, `RefreshActiveLayout` has no server state but the layout.
#[crate::probe::hit]
pub fn load(world: &mut World, e: Entity, m: &ProtoCargo) {
    let docked = crate::base::flags::has(world, e, RESERVED1);
    let c = *world.resource::<Convars>();
    let Some(finished) = with_ship(world, e, |w, s| {
        s.layout = m.layout;
        s.approaching = m.is_doing_harbor_approach;
        s.harbor_index = m.harbor_index;
        s.harbor_node = m.current_harbor_approach_node;
        s.dock_count = m.dock_count;
        s.look_ahead = m.should_look_ahead;
        s.lifetime = m.lifetime;
        s.loot_rounds_passed = m.loot_rounds_passed;
        if !m.available_crate_spawn_indices.is_empty() {
            s.crate_slots = m.available_crate_spawn_indices.iter().map(|&i| i as usize).collect();
        }
        harbor::finished_docking(w, s).then(|| loot::event_time_remaining(w, s))
    }) else {
        return;
    };
    if m.is_doing_harbor_approach && docked {
        timer(world, e, Timer::LeaveHarbor, c.dock_time);
        timer(world, e, Timer::PreHarborLeaveHorn, c.dock_time - 60.0);
    }
    if m.is_egressing {
        loot::start_egress(world, e);
    }
    if let Some(remaining) = finished {
        timer(world, e, Timer::StartEgress, remaining.max(120.0));
    }
    let lifetime = world.get::<CargoShip>(e).map_or(0.0, |s| s.lifetime);
    if m.loot_rounds_passed < c.loot_rounds {
        let spacing = c.loot_round_spacing_minutes * 60.0;
        let first = spacing - crate::math::mathf::repeat(lifetime, spacing);
        repeating(world, e, Timer::RespawnLoot, first, 60.0 * c.loot_round_spacing_minutes);
    }
    if docked && !is_invoking(world, e, Timer::LeaveHarbor) {
        timer(world, e, Timer::LeaveHarbor, c.dock_time);
    }
}
