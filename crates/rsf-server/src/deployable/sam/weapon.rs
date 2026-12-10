//! SamSite.WeaponTick's volleys: six rockets, then `timeBetweenBursts`; FireProjectile from the
//! current tube.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::scan::{self, live_target, target_type};
use super::{Sam, time};
use crate::deployable::ctx;
use crate::weapons::explosive::Explosive;
use crate::weapons::server_projectile;

/// `SamSite.autoreloaddelay`.
fn auto_reload_delay(world: &World) -> f32 {
    super::convar(world, "samsite.autoreloaddelay", 45.0)
}

/// port: SamSite.ReloadVolley
#[crate::probe::hit]
fn reload_volley(world: &mut World, e: Entity) {
    let now = time(world);
    let unknown = world.get_resource::<super::TargetTypes>().map(|t| t.unknown);
    let Some(mut s) = world.get_mut::<Sam>(e) else { return };
    if s.most_recent.is_none() {
        s.most_recent = unknown;
    }
    s.reload_volley_finish = now + s.most_recent.map_or(0.0, |t| t.time_between_bursts);
    s.fired_count = 0;
}

/// port: SamSite.WeaponTick
#[crate::probe::hit]
pub fn weapon_tick(world: &mut World, e: Entity) {
    let now = time(world);
    let Some(s) = world.get::<Sam>(e).cloned() else { return };
    if world.get::<crate::combat::hurt::Combat>(e).is_some_and(|c| c.dead) || now < s.reload_volley_finish {
        return;
    }
    if (s.fired_count > 0 && now - s.last_rocket > auto_reload_delay(world)) || s.fired_count >= 6 {
        return reload_volley(world, e);
    }
    if now < s.lock_on_time {
        return;
    }
    if !scan::is_powered(world, e) {
        if let Some(mut m) = world.get_mut::<Sam>(e) {
            m.fired_count = 0;
        }
        return;
    }
    // EnsureAmmoLoaded + HasAmmo: LoadAmmo's pick recomputed (ammoItem stays the first non-empty stack until it empties)
    let ammo = crate::io::device::sam_ammo(world, e);
    if !s.static_respawn && ammo.is_none_or(|a| a <= 0) {
        return;
    }
    let low = super::field_f32(world, e, "lowAmmoThreshold").map(|v| v as i32); // as-ok: JSON decode
    let at_low = !s.static_respawn && ammo.is_some() && ammo == low;
    if !s.static_respawn {
        use_ammo(world, e);
    }
    let mult = live_target(world, e).and_then(|t| target_type(world, t)).map_or(1.0, |t| t.speed_multiplier);
    let tube = s.current_tube.max(0) as usize;
    let origin = tube_position(world, e, tube, s.current_aim_dir);
    if let Some(mut m) = world.get_mut::<Sam>(e) {
        m.fired_count += 1;
        m.last_rocket = now;
    }
    fire_projectile(world, e, origin, s.current_aim_dir, mult);
    if let Some(path) = super::field_str(world, e, "muzzleFlashTest") {
        let bone = ctx::pooled(world, &format!("Tube {}", tube + 1));
        crate::combat::effects::run_on(world, &path, e, bone, Vec3::ZERO, Vec3::UP, 0, 0);
    }
    let count = world.get::<super::rig::Rig>(e).map_or(6, |r| r.tube_count()).max(1);
    if let Some(mut m) = world.get_mut::<Sam>(e) {
        m.current_tube = ((tube + 1) % count) as i32;
    }
    if at_low {
        scan::mark_io_dirty(world, e);
    }
}

/// `tubes[i].position` under the yaw/pitch as FixedUpdate left them, else as it poses `aim` (a
/// vector pre carries no transform pose); the root without a rig.
fn tube_position(world: &World, e: Entity, i: usize, aim: Vec3) -> Vec3 {
    let root = crate::vehicle::ballista::pose::entity_chain(world, e);
    let pose = world.get::<super::aim::Pose>(e).copied().unwrap_or_else(|| super::aim::pose_for(world, e, aim));
    world.get::<super::rig::Rig>(e).and_then(|r| r.tube(&root, i, pose.yaw, pose.pitch)).unwrap_or_else(|| crate::math::unity::transform::world_position(&root))
}

/// `ammoItem.UseItem()`: the first `ammoType` stack with ammo (LoadAmmo's pick).
fn use_ammo(world: &mut World, e: Entity) {
    let Some(name) = super::field_str(world, e, "ammoType").and_then(|n| n.strip_prefix("item:").map(str::to_owned)) else { return };
    let Some(itemid) = world.resource::<crate::truth::ItemDefinitions>().by_name(&name).map(|d| d.itemid) else { return };
    let Some(uid) = world.get::<crate::loot::LootInventory>(e).and_then(|inv| inv.0.items.iter().find(|i| i.itemid == itemid && i.amount > 0).map(|i| i.uid)) else { return };
    let n = crate::plugins::item_hooks::item_use_in(world, e, uid, 1);
    let Some(mut inv) = world.get_mut::<crate::loot::LootInventory>(e) else { return };
    let Some(i) = inv.0.find(uid) else { return };
    let gone = crate::item::take::use_item(&mut inv.0.items[i], n);
    inv.0.dirty = true;
    if gone {
        crate::item::removes::queue_loot(world, e, uid);
    }
}

/// port: SamSite.FireProjectile — `creatorEntity` this; inherited + aim × speed × multiplier.
#[crate::probe::hit]
pub fn fire_projectile(world: &mut World, e: Entity, origin: Vec3, direction: Vec3, speed_multiplier: f32) {
    let Some(path) = super::field_str(world, e, "projectileTest") else { return };
    let Some(prefab) = world.resource::<crate::truth::Prefabs>().id_of(&path) else { return };
    let one = crate::math::Vec3::new(1.0, 1.0, 1.0);
    let Some(rocket) = crate::entity::spawn::create_prefab(world, prefab, origin.into(), crate::math::Vec3::ZERO, one) else { return };
    let speed = super::aim::rocket_speed(world, e);
    let v =super::velocity::inherited_projectile_velocity(world, e, direction) + direction * speed * speed_multiplier;
    let body = server_projectile::initialize_velocity(world, rocket, v);
    world.entity_mut(rocket).insert((Explosive::new(Some(e)), body));
    server_projectile::spawn(world, rocket);
}
