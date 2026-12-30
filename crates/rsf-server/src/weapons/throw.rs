//! `BaseMelee.CLProject`: a melee weapon thrown as a projectile (the rock, spears). The throw
//! goes through the projectile record (`NoteFiredProjectile` with the thrown item as
//! `pickupItem`); its `OnProjectileAttack` hits like a shot and `CreateWorldProjectile` puts the
//! item back in the world (`weapons::world_projectile`). `CLEntityThrow`'s guard half too.

use bevy_ecs::prelude::*;
use rsf_net::{NetError, NetReader};
use rsf_physics::Vec3 as PVec3;
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::ProjectileShoot;

use crate::entity::NetworkDirty;
use crate::entity::held::Held;
use crate::entity::held_parent::on_left_player;
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::Player;
use crate::entity::tick_history::magnitude;
use crate::guns::broadcast::projectile_effect;
use crate::guns::fired::{FORGIVENESS, Modifier, Shot, cleanup_expired, has_fired, note_fired};
use crate::guns::verify::{log, short_name, verify_client_attack};
use crate::item::Item;
use crate::truth::ItemDefinitions;

fn v(p: &rsf_proto::generated::unityengine::Vector3) -> PVec3 {
    rsf_physics::v3(p.x, p.y, p.z)
}

fn melee_throw(world: &World, w: Entity) -> Option<crate::truth::weapon::MeleeThrowFields> {
    let id = world.get::<crate::entity::Networkable>(w)?.prefab_id;
    let p = world.resource::<crate::truth::Prefabs>().get(id)?;
    p.fields.weapon.melee_throw.clone()
}

/// port: BaseMelee.CLProject (guards `FromOwner`, `IsActiveItem`, one repeated element) — a
/// decode failure (or a second projectile) is the handler throwing: kick "RPC Error in
/// CLProject". No water (`IsHeadUnderwater`), mounts or parents.
#[crate::probe::hit]
pub fn cl_project(world: &mut World, player: Entity, w: Entity, args: &[u8]) -> Result<(), NetError> {
    if !verify_client_attack(world, player, w) {
        world.entity_mut(w).insert(NetworkDirty);
        return Ok(());
    }
    let name = short_name(world, w);
    let Some(throw) = melee_throw(world, w).filter(|t| t.can_throw_as_projectile) else {
        log("ProjectileHack", &format!("Not throwable ({name})"));
        return Ok(());
    };
    let uid = world.get::<Held>(w).map_or(0, |h| h.item_uid);
    let Some(item) = world
        .get::<PlayerInventory>(player)
        .and_then(|i| i.containers.item(uid))
        .cloned()
    else {
        log("ProjectileHack", &format!("Item not found ({name})"));
        return Ok(());
    };
    let Some(ammo) = world
        .resource::<ItemDefinitions>()
        .get(item.itemid)
        .and_then(|d| d.ammo.as_deref().cloned())
    else {
        log("ProjectileHack", &format!("Item mod not found ({name})"));
        return Ok(());
    };
    let limits = Limits {
        repeated_elements: Some(1),
        ..Limits::rpc()
    };
    let shoot: ProjectileShoot = NetReader::new(args).game_proto(limits)?;
    if shoot.projectiles.len() != 1 {
        log("ProjectileHack", &format!("Projectile count mismatch ({name})"));
        return Ok(());
    }
    cleanup_expired(world, player);
    crate::determinism::det_ids::next_guid(world); // projectileGroupId: see determinism::det_ids
    let source = world.get::<Player>(player).map_or(0, |p| p.userid);
    let mut noted = None;
    for p in &shoot.projectiles {
        if has_fired(world, player, p.projectile_id) {
            log("ProjectileHack", &format!("Duplicate ID ({})", p.projectile_id));
            continue;
        }
        let start = v(&p.start_pos);
        if !crate::guns::eye::validate_eye_pos(world, player, &name, start, true) {
            continue;
        }
        let speed = magnitude(v(&p.start_vel));
        let min = (ammo.projectile_velocity - ammo.projectile_velocity_spread) * (1.0 - FORGIVENESS);
        let max = (ammo.projectile_velocity + ammo.projectile_velocity_spread) * (1.0 + FORGIVENESS);
        if speed < min || speed > max {
            let (op, lim) = if speed < min { ("<", min) } else { (">", max) };
            log("ProjectileHack", &format!("Velocity ({name} with {speed} {op} {lim})"));
            continue;
        }
        // The full stack is the item itself, attached once it has left the inventory.
        let pickup = if throw.throw_full_stack {
            None
        } else {
            crate::gather::give::create(world, item.itemid, 1)
        };
        noted = Some(p.projectile_id);
        let shot = Shot {
            id: p.projectile_id,
            start_pos: start,
            start_vel: v(&p.start_vel),
            weapon: Some(w),
            velocity_scale: [1.0; 2],
            modifier: Modifier::DEFAULT,
            ammo_itemid: item.itemid,
            ammo: &ammo,
            position_offset: PVec3::ZERO,
            pickup_item: pickup,
        };
        note_fired(world, player, shot);
        let path = ammo.projectile_object.clone();
        projectile_effect(world, None, &path, start, v(&p.start_vel), p.seed, source);
    }
    let released = release_item(world, player, uid, throw.throw_full_stack);
    if let (true, Some(id), Some(item)) = (throw.throw_full_stack, noted, released)
        && let Some(mut rec) = crate::guns::fired::get(world, player, id)
    {
        rec.pickup_item = Some(item);
        crate::guns::fired::put(world, player, id, rec);
    }
    crate::animal::brain::noise::weapon_thrown(world, player, throw.can_ai_hear_it);
    let left = if throw.throw_full_stack { item.amount } else { item.amount - 1 };
    crate::plugins::item_hooks::melee_thrown(world, player, &item, left);
    Ok(())
}

/// port: BaseMelee.CLEntityThrow (guards `FromOwner`, `IsActiveItem`) — args eye position and
/// direction; a refused attack sends the weapon's snapshot.
#[crate::probe::hit]
pub fn cl_entity_throw(world: &mut World, player: Entity, w: Entity, args: &[u8]) -> Result<(), NetError> {
    if !verify_client_attack(world, player, w) {
        world.entity_mut(w).insert(NetworkDirty);
        return Ok(());
    }
    if crate::entity::player_move::is_head_underwater(world, player) {
        return Ok(());
    }
    let name = short_name(world, w);
    let refuse = |why: &str| {
        log("ProjectileHack", &format!("{why} ({name})"));
        Ok(())
    };
    let Some(throw) = melee_throw(world, w).filter(|t| t.can_throw_as_entity) else { return refuse("Not throwable") };
    let uid = world.get::<Held>(w).map_or(0, |h| h.item_uid);
    let itemid = world.get::<PlayerInventory>(player).and_then(|i| i.containers.item(uid)).map(|i| i.itemid);
    let Some(itemid) = itemid else { return refuse("Item not found") };
    let entity_throw = world.resource::<ItemDefinitions>().get(itemid).and_then(|d| d.mod_fields("ItemModEntityThrow")).map(|m| {
        let path = m.get("entityPrefab").and_then(serde_json::Value::as_str).unwrap_or_default();
        (path.to_owned(), m.get("consumeOnThrow").and_then(serde_json::Value::as_bool).unwrap_or(true))
    });
    let Some((path, consume)) = entity_throw else { return refuse("Item mod not found") };
    let mut r = NetReader::new(args);
    let mut eye = super::thrown::v3(&mut r)?;
    let direction = crate::math::unity::normalized_v(super::thrown::v3(&mut r)?);
    let bounds_eye = crate::entity::player_flags::is_mounted(world, player) || crate::entity::bounds::parent_entity(world, player).is_some();
    if bounds_eye {
        eye = crate::entity::bounds::eyes_position(world, player);
    } else if !crate::guns::eye::validate_eye_pos(world, player, &name, eye, true) {
        return Ok(());
    }
    let Some(thrown) = super::boomerang::throw(world, player, w, &path, eye, direction) else { return Ok(()) };
    if consume {
        release_item(world, player, uid, throw.throw_full_stack);
    }
    crate::animal::brain::noise::weapon_thrown(world, player, throw.can_ai_hear_it);
    super::boomerang::on_entity_throw(world, w, thrown);
    Ok(())
}

/// The thrown item leaves the inventory (even when its projectile was refused): the whole
/// stack (`SetParent(null)`, its held entity unparented), else one used up (`UseItem`).
fn release_item(world: &mut World, player: Entity, uid: u64, full_stack: bool) -> Option<Item> {
    let n = if full_stack { 0 } else { crate::plugins::item_hooks::item_use(world, player, uid, 1) };
    let mut inv = world.get_mut::<PlayerInventory>(player)?;
    let (c, i) = inv.containers.find(uid)?;
    inv.containers.0[c].dirty = true;
    let removed: Option<Item> = if full_stack {
        inv.containers.0[c].remove(uid)
    } else {
        crate::item::take::use_item(&mut inv.containers.0[c].items[i], n);
        let left = inv.containers.0[c].items[i].amount;
        (left == 0).then(|| inv.containers.0[c].remove(uid)).flatten()
    };
    let mut item = removed?;
    on_left_player(world, &mut item);
    Some(item)
}
