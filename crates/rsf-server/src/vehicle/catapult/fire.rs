//! `Catapult.SERVER_WantsFire` → `Fire`: boulders (`ItemModCatapultBoulder`) or the storage's
//! ammo as server projectiles from the muzzle; the console command `catapult.fire`.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3, v3};

use super::{Catapult, reload_progress, set_reload_progress};
use crate::base::flags::{self, RESERVED4};
use crate::console::Arg;
use crate::math::mathf;
use crate::math::unity as u;
use crate::sim::SimTime;
use crate::truth::{ItemDefinitions, StringPool};
use crate::weapons::explosive::Explosive;
use crate::weapons::flight::Body;

/// `Fire`'s CheckSphere / Trace mask.
const BLOCK_MASK: i32 = 1_236_994_833;
/// `Rust.AmmoTypes.CATAPULT_BOULDER`.
const CATAPULT_BOULDER: i32 = 1 << 13;

/// port: Catapult.CanFire — armed (`reloadProgress >= 0.4`), not reloading, not waterlogged.
#[crate::probe::hit]
fn can_fire(world: &World, e: Entity) -> bool {
    reload_progress(world, e) >= 0.4 && !flags::has(world, e, RESERVED4) && !crate::vehicle::siege::is_waterlogged(world, e)
}

/// port: Catapult.SERVER_WantsFire — anyone within 3 m: `Fire` with the progress as force, then
/// progress 0, `timeSinceLastFire`, `FireAnimation`'s reset invoke, the firing effect (broadcast)
/// and `CLIENT_Fire` to the group. `RefreshLastUseTime` is not modelled.
#[crate::probe::hit]
pub fn wants_fire(world: &mut World, player: Entity, e: Entity) {
    if !can_fire(world, e) {
        tracing::debug!(target: "rsf_server::validate", "SERVER_WantsFire: CanFire");
        return;
    }
    let force = reload_progress(world, e);
    fire(world, e, player, force);
    set_reload_progress(world, e, 0.0);
    let now = world.resource::<SimTime>().seconds();
    let time = crate::determinism::start::time(world);
    if let Some(mut c) = world.get_mut::<Catapult>(e) {
        c.last_fire = Some(time);
        c.zero_at = Some(now + 0.5);
    }
    if let Some(fx) = firing_effect(world, e) {
        crate::weapons::effects::run_broadcast_on(world, &fx, e, PVec3::ZERO, PVec3::UP);
    }
    let id = world.resource::<StringPool>().get("CLIENT_Fire");
    crate::entity::rpc::rpc_to_group(world, e, id, Vec::new());
}

/// port: Catapult.GetLoadedAmmoFiringEffect — the loaded ammo's `fireEffects` entry, else (none
/// loaded) `dryFireEffectPrefab`.
#[crate::probe::hit]
fn firing_effect(world: &World, e: Entity) -> Option<String> {
    let f = crate::vehicle::prefab(world, e)?.fields.vehicle.as_ref()?.catapult.as_ref()?;
    let Some(def) = world.get::<Catapult>(e)?.loaded_def else { return f.dry_fire_effect.clone() };
    let name = &world.resource::<ItemDefinitions>().get(def)?.shortname;
    f.fire_effects.iter().find(|(item, _)| item == name)?.1.clone()
}

/// `muzzle` (components.json `CatapultNodes`): world position and rotation.
fn muzzle(world: &World, e: Entity) -> (PVec3, Quat) {
    let (root, q) = crate::entity::bounds::world_frame(world, e);
    let pose = crate::vehicle::prefab(world, e).and_then(|i| i.components.named_poses.iter().find(|(k, _)| k == "muzzle").and_then(|(_, v)| v.first().copied()));
    let (p, r) = pose.unwrap_or((PVec3::ZERO, Quat::IDENTITY));
    (root + u::rotate(q, p), u::mul(q, r))
}

/// port: BaseVehicle.GetPassenger — the first non-driver seat's rider.
#[crate::probe::hit]
pub(crate) fn passenger(world: &mut World, e: Entity) -> Option<Entity> {
    let seats = crate::vehicle::seats_of(world, e);
    seats.into_iter().filter(|&s| !crate::vehicle::is_driver_seat(world, e, s)).find_map(|s| crate::vehicle::mount::mounted_on(world, s))
}

/// port: Catapult.Fire — `force` sets the launch speed (`30·Lerp(0.5, 1, f)`) and gravity
/// (`×Lerp(2, 1, f)`). A muzzle inside something (CheckSphere 1 m, then the trace up from the
/// base hits within 10 m) fires from under the hit and every projectile `ForceExplode`s. A
/// passenger is flung instead (`Ragdoll`: not modelled; nothing fires).
#[crate::probe::hit]
pub fn fire(world: &mut World, e: Entity, shooter: Entity, force: f32) -> bool {
    #[cfg(feature = "physx")]
    super::on_body::fire_recoil(world, e);
    let num = mathf::lerp_exact(2.0, 1.0, mathf::clamp01(force));
    let num2 = mathf::lerp_exact(0.5, 1.0, mathf::clamp01(force));
    let (mpos, mrot) = muzzle(world, e);
    let fwd = u::rotate(mrot, u::FORWARD);
    if passenger(world, e).is_some() {
        tracing::debug!(target: "rsf_server::validate", "Catapult.Fire: passenger ragdoll (not modelled)");
        return true;
    }
    let (mut at, mut flies) = (mpos, true);
    let game = world.resource::<crate::physics::Physics>().game();
    if game.check_sphere(mpos, 1.0, BLOCK_MASK) {
        let from = super::super::siege::pos(world, e) + v3(0.0, 2.0, 0.0);
        if let Some(h) = game.trace(from, u::normalized_v(mpos - from), 0.0, 10.0, BLOCK_MASK, None) {
            flies = false;
            at = h.point - v3(0.0, 1.0, 0.0);
        }
    }
    let speed = 30.0 * num2;
    let boulder = world.get::<Catapult>(e).and_then(|c| c.loaded_def).and_then(|d| world.resource::<ItemDefinitions>().get(d)?.catapult_boulder.clone());
    if let Some(b) = boulder {
        for shot in &b.shots {
            for _ in 0..shot.count {
                let x = crate::rand::range(world, "Catapult.Fire", 0.0 - b.spread_angle, b.spread_angle);
                let y = crate::rand::range(world, "Catapult.Fire", 0.0 - b.spread_angle, b.spread_angle);
                let dir = u::rotate(u::euler(v3(x, y, 0.0)), fwd);
                let p = crate::vehicle::fire_projectile::fire_projectile(world, e, shot.prefab, at, dir, Some(shooter), 0.25, speed);
                let Some(p) = p else { continue };
                launched(world, e, p, flies);
                let r = crate::rand::range(world, "Catapult.Fire", 1.0 - shot.gravity_modifier, 1.0 + shot.gravity_modifier);
                scale_gravity(world, p, (f64::from(num) * f64::from(r)) as f32);
                crate::guns::broadcast::mark_hostile_for(world, shooter);
            }
        }
        match world.get::<Catapult>(e).and_then(|c| c.loaded_item) {
            Some(uid) => {
                if let Some(s) = super::storage(world, e) {
                    crate::vehicle::engine::torpedo::use_storage_item(world, s, uid);
                }
            }
            None => tracing::debug!(target: "rsf_server::validate", "Catapult.Fire: loadedAmmoItem null after a load"),
        }
        return false;
    }
    let Some(s) = super::storage(world, e) else { return false };
    let items: Vec<i32> = world.get::<crate::loot::LootInventory>(s).map(|c| c.0.items.iter().map(|i| i.itemid).collect()).unwrap_or_default();
    let ammo: Vec<i32> = items.into_iter().filter(|&id| crate::guns::magazine::ammo_def(world, id).is_some_and(|a| a.is_ammo(CATAPULT_BOULDER))).collect();
    let fired = crate::vehicle::engine::torpedo::try_fire_projectile_ent(world, e, s, |id| ammo.contains(&id), at, fwd, Some(shooter), 0.25, speed);
    let Some(p) = fired else { return false };
    if let Some(p) = p {
        launched(world, e, p, flies);
        scale_gravity(world, p, num);
    }
    crate::guns::broadcast::mark_hostile_for(world, shooter);
    true
}

/// After `FireProjectile`: `ignoreEntity = catapult`, and a blocked muzzle's `ForceExplode`
/// (a dud's chance zeroed; nothing here is RF). A spawn hit check may have blown it up already.
fn launched(world: &mut World, catapult: Entity, p: Entity, flies: bool) {
    let Some(mut x) = world.get_mut::<Explosive>(p) else { return };
    x.ignore = Some(catapult);
    if !flies {
        x.dud_chance = 0.0;
        crate::weapons::explosive::explode_virtual(world, p);
    }
}

/// `projectile.gravityModifier *= by` (Mono: the product rounds once from double).
fn scale_gravity(world: &mut World, p: Entity, by: f32) {
    if let Some(mut b) = world.get_mut::<Body>(p)
        && let Some(sp) = b.def.server_projectile.as_mut()
    {
        sp.gravity_modifier = (f64::from(sp.gravity_modifier) * f64::from(by)) as f32;
    }
}

/// port: Catapult.fire (`catapult.fire`) — `SERVER_WantsFire` for the caller on every catapult
/// within 100 m (no distance guard).
#[crate::probe::hit]
pub fn fire_command(world: &mut World, arg: &Arg) -> String {
    let Some(player) = super::reload::caller(world, arg) else { return "Null player.".into() };
    for e in super::reload::near_catapults(world, player) {
        wants_fire(world, player, e);
    }
    String::new()
}
