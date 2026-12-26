//! `BuildingBlock.CanSeeWallpaperSocket`.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use crate::building::geom::{magnitude, mul, normalized, rot};
use crate::building::rays::raycast;
use crate::building::socket_def::Socket;
use crate::building::{BuildingDefs, Cx, Placed};
use crate::entity::bounds::{eyes_center, eyes_position, rotation_of};
use crate::entity::{Networkable, Transform};

const EYES_MASK: i32 = 136_380_416;
const PAPER_MASK: i32 = 136_314_880;

/// The block's sockets and the index of its `wallpaper` one for `side`.
pub(super) fn socket(world: &World, block: Entity, side: usize) -> Option<(Arc<Vec<Socket>>, usize)> {
    let sockets = world.get::<Placed>(block)?.construction.sockets.clone();
    let end = if side == 0 { "1" } else { "2" };
    let i = sockets.iter().position(|s| s.name.contains("wallpaper") && s.name.ends_with(end))?;
    Some((sockets, i))
}

/// port: BuildingBlock.CanSeeWallpaperSocket
#[crate::probe::hit]
pub fn can_see_socket(world: &World, block: Entity, player: Entity, side: usize) -> bool {
    can_see(world, block, player, side).unwrap_or(false)
}

fn can_see(world: &World, block: Entity, player: Entity, side: usize) -> Option<bool> {
    let cx = Cx::new(world)?;
    let prefab = world.get::<Networkable>(block)?.prefab_id;
    let setting = world.resource::<BuildingDefs>().wallpaper.matching(prefab, side)?;
    let paper = cx.defs.get(setting.construction)?;
    let (center, eyes) = (eyes_center(world, player), eyes_position(world, player));
    if !cx.game().line_of_sight_radius(center, eyes, EYES_MASK, 0.0, 0.0, 0.0, None) {
        return Some(false);
    }
    let (sockets, i) = socket(world, block, side)?;
    let s = &sockets[i];
    let pos: Vec3 = world.get::<Transform>(block)?.position.into();
    let q = rotation_of(world, block);
    // Gotcha: the socket's own position is left out here, unlike in the alternative checks below.
    let to = pos + rot(q, rot(s.rotation, setting.deploy_offset)) - eyes;
    let clear = |from: Vec3, dir: Vec3, len: f32| raycast(&cx, from, normalized(dir), len, PAPER_MASK).is_none();
    if clear(eyes, normalized(to), magnitude(to)) {
        return Some(true);
    }
    let at = pos + rot(q, s.local_position);
    let turned = mul(q, s.local_rotation);
    Some(paper.alternative_los.iter().any(|&v| {
        let d = at + rot(turned, v) - center;
        clear(center, d, magnitude(d))
    }))
}
