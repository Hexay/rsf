//! `rsf.pins` `unseen_moves` (tools/replay `unseen_moves.rs`): where the saved bodies stood that vanilla's
//! physics moved while no client watched (gather8-auto-s12's scrap heli settles 3 cm and 1 degree).

use bevy_ecs::prelude::*;
use serde::Deserialize;

use crate::config::ServerConfig;
use crate::entity::groups::switch_group;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::gather::pins::SpawnPins;
use crate::math::Vec3;

#[derive(Debug, Clone, Deserialize)]
pub struct UnseenMove {
    pub uid: u64,
    pub prefab: u32,
    pub pos: [f32; 3],
    pub rot: [f32; 3],
    pub group: u32,
}

/// Each saved body to its pose, nothing sent. With `rsf.physx` the bodies settle on their own.
pub(super) fn place_all(world: &mut World) {
    let Some(mut pins) = world.get_resource_mut::<SpawnPins>() else { return };
    let moves = std::mem::take(&mut pins.vehicles.unseen_moves);
    if world.get_resource::<ServerConfig>().is_some_and(|c| c.physx) {
        return;
    }
    for m in moves {
        let Some(e) = world.resource::<NetIndex>().0.get(&NetId(m.uid)).copied() else { continue };
        if world.get::<Networkable>(e).is_none_or(|n| n.prefab_id != m.prefab) {
            continue;
        }
        let v = |a: [f32; 3]| Vec3::new(a[0], a[1], a[2]);
        super::track::place(world, e, (v(m.pos), v(m.rot)));
        switch_group(world, e, m.group);
    }
}
