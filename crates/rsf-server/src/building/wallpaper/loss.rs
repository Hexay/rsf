//! What takes wallpaper off a block: its hard side no longer inside (`CheckWallpaper`), and damage.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::settings::side_that_must_be_inside;
use super::{has, has_side, remove, sight};
use crate::building::geom::{mul, rot};
use crate::building::target::Placement;
use crate::building::{Block, BuildingDefs, Cx};
use crate::combat::hit::HitInfo;
use crate::deployable::{Timer, ctx};
use crate::entity::bounds::rotation_of;
use crate::entity::{Networkable, Transform};
use crate::truth::fields::damage_type;

pub const CHECK_WALLPAPER: &str = "BuildingBlock.CheckWallpaper";

/// port: BuildingBlock.StabilityCheck
#[crate::probe::hit]
pub fn stability_check(world: &mut World, e: Entity) {
    crate::stability::check::stability_check(world, e);
    if has(world, e) {
        ctx::invoke(world, e, Timer::CheckWallpaper, 0.5);
    }
}

/// port: BuildingBlock.OnDecay
#[crate::probe::hit]
pub fn on_decay(world: &mut World, e: Entity, decay_delta_time: f32) {
    crate::privilege::decay::base_on_decay(world, e, decay_delta_time);
    if has(world, e) {
        check(world, e);
    }
}

/// port: BuildingBlock.CheckWallpaper
// TODO(exact): returns at once under `creative.allUsers` with `creative.freePlacement` (both default false).
#[crate::probe::hit]
pub fn check(world: &mut World, e: Entity) {
    if let Some(side) = exposed_side(world, e) {
        remove(world, e, side);
    }
}

/// The papered side that must be inside and is not.
fn exposed_side(world: &World, e: Entity) -> Option<usize> {
    let prefab = world.get::<Networkable>(e)?.prefab_id;
    let side = side_that_must_be_inside(&ctx::prefab(world, e)?.path)?;
    if !has_side(world, e, side) {
        return None;
    }
    let cx = Cx::new(world)?;
    let settings = &world.resource::<BuildingDefs>().wallpaper;
    // Side 0's construction first: it is not always that of the side checked.
    let c = [0, 1].into_iter().find_map(|s| cx.defs.get(settings.matching(prefab, s)?.construction))?;
    let (sockets, i) = sight::socket(world, e, side)?;
    let s = &sockets[i];
    let pos: Vec3 = world.get::<Transform>(e)?.position.into();
    let q = rotation_of(world, e);
    let mut place = Placement::none();
    place.position = pos + rot(q, s.local_position);
    place.rotation = mul(q, s.local_rotation);
    let inside = c.sockets.iter().all(|s| crate::building::socket_mod::inside_mods_pass(&cx, s, &mut place));
    (!inside).then_some(side)
}

/// port: BuildingBlock.DamageWallpaper
#[crate::probe::hit]
fn damage(world: &mut World, e: Entity, total: f32, side: usize) {
    let Some(mut b) = world.get_mut::<Block>(e) else { return };
    b.paper[side].health -= total;
    if b.paper[side].health <= 0.0 {
        remove(world, e, side);
    }
}

/// The wallpaper part of BuildingBlock.Hurt, before `base.Hurt`: decay, fire and explosions reach both sides, any
/// other hit the side it came from. No block prefab has a `wallpaperProtection`.
pub fn hurt(world: &mut World, e: Entity, info: &HitInfo) {
    if !has(world, e) {
        return;
    }
    let total = info.damage_types.total();
    let is = |name: &str, t: usize| damage_type(name) == Some(t);
    let major = info.damage_types.majority();
    let explosion = damage_type("Explosion").is_some_and(|t| info.damage_types.has(t) && info.damage_types.get(t).is_finite());
    if explosion || is("Decay", major) || is("Heat", major) {
        damage(world, e, total, 0);
        damage(world, e, total, 1);
    } else {
        let soft = crate::combat::direction::any_weakspot(world, e, info);
        damage(world, e, total, usize::from(!soft));
    }
}
