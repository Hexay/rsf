//! `EasterBasket` (the egg basket and the pumpkin basket): each throw spends one of its ammo items on a projectile.

use bevy_ecs::prelude::*;
use rsf_net::{NetError, NetReader};
use rsf_physics::math::unity::normalized_managed as normalized;
use rsf_physics::{QueryFilter, v3};

use super::launcher::{SPAWN_MASK, aim_cone_direction, launch_at};
use crate::deployable::ctx;
use crate::entity::held::owner_item_lose_condition;
use crate::entity::inventory::PlayerInventory;
use crate::guns::verify::{short_name, verify_client_attack};
use crate::item::moves::{BELT, MAIN};
use crate::math::unity as u;
use crate::physics::Physics;
use crate::truth::ItemDefinitions;

/// `EasterBasket.ThrowEgg`.
pub const THROW_EGG: u32 = 3_763_591_455;

const AIM_CONE: f32 = 2.0;

fn field(world: &World, basket: Entity, name: &str) -> Option<String> {
    Some(ctx::prefab(world, basket)?.io.as_ref()?.get(name)?.as_str()?.to_owned())
}

/// port: EasterBasket.GetAmmo — main, then belt.
#[crate::probe::hit]
fn get_ammo(world: &World, player: Entity, basket: Entity) -> Option<u64> {
    let ammo = field(world, basket, "ammoType")?;
    let id = world.resource::<ItemDefinitions>().by_name(ammo.strip_prefix("item:").unwrap_or(&ammo))?.itemid;
    let tops = &world.get::<PlayerInventory>(player)?.containers.0;
    [MAIN, BELT].into_iter().find_map(|c| tops.get(c)?.items.iter().find(|i| i.itemid == id)).map(|i| i.uid)
}

/// port: EasterBasket.ThrowEgg (guard `IsActiveItem`) — args origin, direction, "from my seat or eyes" bit; the
/// egg is spent before they are read. No attack cooldown starts.
#[crate::probe::hit]
pub fn throw_egg(world: &mut World, player: Entity, basket: Entity, args: &[u8]) -> Result<(), NetError> {
    if !verify_client_attack(world, player, basket) {
        ctx::update(world, basket);
        return Ok(());
    }
    let Some(egg) = get_ammo(world, player, basket) else { return Ok(()) };
    crate::building::pay::use_item(world, player, egg);
    let mut r = NetReader::new(args);
    let mut from = v3(r.f32()?, r.f32()?, r.f32()?);
    let mut dir = normalized(v3(r.f32()?, r.f32()?, r.f32()?));
    if r.bool()? {
        let mounted = crate::children::parent_of(world, player).or_else(|| crate::entity::player_flags::get_mounted(world, player));
        if let Some(m) = mounted {
            let (at, rot) = crate::entity::bounds::world_frame(world, m);
            from = u::rotate(rot, from) + at;
            dir = u::rotate(rot, dir);
        } else {
            from = crate::entity::bounds::eyes_position(world, player);
            dir = crate::combat::player::body_forward(world, player);
        }
    }
    if !crate::guns::eye::validate_eye_pos(world, player, &short_name(world, basket), from, true) {
        return Ok(());
    }
    let dir = aim_cone_direction(world, AIM_CONE, dir);
    let ahead = world.resource::<Physics>().world.raycast(from, dir, 1.0, &QueryFilter::mask(SPAWN_MASK)).map_or(1.0, |h| h.distance - 0.1);
    let Some(path) = field(world, basket, "eggProjectile") else { return Ok(()) };
    let inherited = crate::entity::player_held::get_inherited_projectile_velocity(world, player, dir);
    if launch_at(world, Some(player), &path, from + dir * ahead, |speed| inherited + dir * speed).is_some() {
        let loss = crate::rand::range(world, "EasterBasket.ThrowEgg", 1.0, 2.0);
        owner_item_lose_condition(world, basket, loss);
    }
    Ok(())
}
