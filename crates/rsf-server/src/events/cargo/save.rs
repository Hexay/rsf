//! `CargoShip.Save`'s `cargoShip` message.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{CargoShip as ProtoCargo, Entity as ProtoEntity};

use super::CargoShip;
use crate::entity::save::SaveInfo;

/// port: CargoShip.Save — the disk form adds lifetime, loot rounds and the free crate slots
/// (`playerIds`: boarded players are not tracked, empty).
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(s) = world.get::<CargoShip>(e) else { return };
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
