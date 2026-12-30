//! Whether an entity fits somewhere without a planner's target.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3};

use super::Cx;
use super::target::Placement;
use super::volume::{self, Ignore};

/// port: ContainerCorpse.IsValidPointForEntity — `mask` -1, `ignored` with all that stands on it. The target's
/// `onTerrain` reaches no socket mod.
#[crate::probe::hit]
pub fn is_valid_point_for_entity(world: &World, prefab: u32, point: Vec3, rotation: Quat, ignored: Entity) -> bool {
    let Some(cx) = Cx::new(world) else { return false };
    let Some(c) = cx.defs.get(prefab) else { return true };
    if volume::check_ignoring(&cx, &c, point, rotation, -1, Ignore { entity: Some(ignored), children: true, debris: true }).is_some() {
        return false;
    }
    (0..c.sockets.len()).filter(|&i| c.sockets[i].male).all(|i| {
        let mut place = Placement { position: point, rotation, is_populated: true, ..Placement::none() };
        super::socket_mod::check_socket_mods(&cx, &c, i, &mut place)
    })
}
