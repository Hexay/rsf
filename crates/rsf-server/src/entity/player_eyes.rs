//! `PlayerEyes`: the eye position and look rotation helpers (breadth pass, unwired).

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3, v3};

use super::bounds::{eye_position_for_player, position, rotation_of};
use super::player::Player;
use crate::math::unity::{eq_v, mul, rotate};

pub const EYE_OFFSET: PVec3 = v3(0.0, 1.5, 0.0);
pub const DUCK_OFFSET: PVec3 = v3(0.0, -0.6, 0.0);
pub const CRAWL_OFFSET: PVec3 = v3(0.0, -1.15, 0.175);
pub const PARACHUTE_OFFSET: PVec3 = v3(0.0, -1.45, 0.3);

const UP: PVec3 = v3(0.0, 1.0, 0.0);
const FORWARD: PVec3 = v3(0.0, 0.0, 1.0);

fn seat(world: &World, player: Entity) -> Option<Entity> {
    world.get::<crate::vehicle::Mounted>(player).map(|m| m.seat)
}

fn pos(world: &World, player: Entity) -> PVec3 {
    position(world, player).unwrap_or_default()
}

/// `viewOffset`. Gotcha: only `NetworkUpdate` moves it, so one who stops crawling keeps the low eye until it turns or moves.
// TODO(exact): a player from before a replay's window starts at zero; vanilla's may be ducked.
pub fn view_offset(world: &World, player: Entity) -> PVec3 {
    world.get::<Player>(player).map_or(PVec3::ZERO, |p| p.view_offset)
}

/// `NetworkUpdate`'s `viewOffset`: `CrawlOffset` crawling, else `DuckOffset` lerped by `ducking`.
pub(super) fn set_view_offset(p: &mut Player) {
    use crate::combat::wounded::{INCAPACITATED, WOUNDED};
    p.view_offset = if p.has(WOUNDED) && !p.has(INCAPACITATED) {
        CRAWL_OFFSET
    } else {
        let t = crate::math::mathf::clamp01(p.model_state.ducking);
        v3(DUCK_OFFSET.x * t, DUCK_OFFSET.y * t, DUCK_OFFSET.z * t)
    };
}

/// `BaseMountable.MountPlayer`'s `eyes.NetworkUpdate`; the rider's rotation is its seat's (`body_facing`).
pub fn on_mounted(world: &mut World, player: Entity) {
    if let Some(mut p) = world.get_mut::<Player>(player) {
        set_view_offset(&mut p);
    }
}

/// port: PlayerEyes.get_worldStandingPosition
#[crate::probe::hit]
pub fn world_standing_position(world: &World, player: Entity) -> PVec3 {
    pos(world, player) + EYE_OFFSET
}

/// port: PlayerEyes.get_worldCrawlingPosition
#[crate::probe::hit]
pub fn world_crawling_position(world: &World, player: Entity) -> PVec3 {
    world_standing_position(world, player) + CRAWL_OFFSET
}

/// port: PlayerEyes.GetMountedPos — `BodyLeanOffset` is zero.
#[crate::probe::hit]
pub fn get_mounted_pos(world: &World, player: Entity, p: PVec3, rot: Quat) -> PVec3 {
    let up = rotate(rot, UP);
    let h = EYE_OFFSET.y + view_offset(world, player).y;
    p + v3(up.x * h, up.y * h, up.z * h)
}

/// port: PlayerEyes.GetUnmountedPos
#[crate::probe::hit]
pub fn get_unmounted_pos(world: &World, player: Entity, p: PVec3, rot: Quat) -> PVec3 {
    p + rotate(rot, EYE_OFFSET + view_offset(world, player))
}

/// port: PlayerEyes.GetPos
#[crate::probe::hit]
pub fn get_pos(world: &World, player: Entity, p: PVec3, rot: Quat, is_mounted: bool, mounted: Option<Entity>) -> PVec3 {
    if is_mounted && let Some(m) = mounted {
        let eye = eye_position_for_player(world, m, player, super::body_facing::rotation(world, player));
        if !eq_v(eye, PVec3::ZERO) {
            return eye;
        }
        return get_mounted_pos(world, player, p, rot);
    }
    get_unmounted_pos(world, player, p, rot)
}

/// port: PlayerEyes.get_position
#[crate::probe::hit]
pub fn eyes_position(world: &World, player: Entity) -> PVec3 {
    let (p, rot) = (pos(world, player), rotation_of(world, player));
    if let Some(m) = seat(world, player) {
        let eye = eye_position_for_player(world, m, player, get_look_rotation(world, player));
        if !eq_v(eye, PVec3::ZERO) {
            return eye;
        }
        return get_mounted_pos(world, player, p, rot);
    }
    get_unmounted_pos(world, player, p, rot)
}

/// port: PlayerEyes.get_bodyRotation
#[crate::probe::hit]
pub fn body_rotation(world: &World, player: Entity) -> Quat {
    world.get::<Player>(player).map_or(Quat::IDENTITY, |p| p.body_rotation)
}

/// port: PlayerEyes.set_bodyRotation
#[crate::probe::hit]
pub fn set_body_rotation(world: &mut World, player: Entity, value: Quat) {
    if let Some(mut p) = world.get_mut::<Player>(player) {
        p.body_rotation = value;
    }
}

/// port: PlayerEyes.set_rotation — `bodyRotation = Inverse(parentRotation) * value`.
#[crate::probe::hit]
pub fn set_rotation(world: &mut World, player: Entity, value: Quat) {
    let parent = super::body_facing::parent_rotation(world, player);
    let q = mul(crate::math::unity::inverse(parent), value);
    // the auto-property setter is inlined (vanilla records no set_bodyRotation call)
    if let Some(mut p) = world.get_mut::<Player>(player) {
        p.body_rotation = q;
    }
}

/// port: PlayerEyes.GetLookRotation
#[crate::probe::hit]
pub fn get_look_rotation(world: &World, player: Entity) -> Quat {
    super::body_facing::rotation(world, player)
}

/// port: PlayerEyes.HeadForward
#[crate::probe::hit]
pub fn head_forward(world: &World, player: Entity) -> PVec3 {
    rotate(get_look_rotation(world, player), FORWARD)
}

/// port: PlayerEyes.HeadRight
#[crate::probe::hit]
pub fn head_right(world: &World, player: Entity) -> PVec3 {
    rotate(get_look_rotation(world, player), crate::math::unity::builtins::right())
}

/// port: PlayerEyes.HeadRay — (origin, direction).
#[crate::probe::hit]
pub fn head_ray(world: &World, player: Entity) -> (PVec3, PVec3) {
    (eyes_position(world, player), head_forward(world, player))
}

// PlayerEyes is `_components.2` of player.prefab: the tap's ProbeLocate path from the host
crate::part_fields!(Player {
    "_components.2.<bodyRotation>k__BackingField" => |h| h.body_rotation;
});

crate::probe::inventory::submit! {
    crate::watch::Static { path: "PlayerEyes.DuckOffset", read: |_| crate::probe::V::from(DUCK_OFFSET), set: None }
}

crate::probe::inventory::submit! {
    crate::watch::Static { path: "PlayerEyes.CrawlOffset", read: |_| crate::probe::V::from(CRAWL_OFFSET), set: None }
}
