//! `BaseProjectile.CLProject`: the client fired. Ammo, cooldown and count checks, the `Attack`
//! signal, each projectile's eye check and `NoteFiredProjectile` with its client-side effect,
//! then the attack cooldown, hostility and the barrel's condition loss.

use bevy_ecs::prelude::*;
use rsf_net::{NetError, NetReader};
use rsf_physics::Vec3 as PVec3;
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::ProjectileShoot;

use super::broadcast::{SIGNAL_ATTACK, mark_hostile_for, projectile_effect};
use super::broadcast::{send_flags, signal_broadcast_with_fallback};
use super::fired::{Shot, cleanup_expired, has_fired, note_fired};
use super::magazine::{Magazine, ammo_def, modify_ammo_count, weapon_fields};
use super::reload::{ReloadState, has_reload_cooldown};
use super::verify::{log, short_name, verify_client_attack};
use crate::combat::health_port::{ActionVolume, make_noise};
use crate::entity::NetworkDirty;
use crate::entity::attack::start_attack_cooldown;
use crate::entity::held::{Held, owner_item_lose_condition, owner_player};
use crate::entity::player::{Player, flags};
use crate::truth::projectile::WeaponFields;

/// `BaseEntity.Flags.Reserved6` (`BaseProjectile.BurstToggle`).
const BURST_TOGGLE: i32 = 0x4000;

fn v(p: &rsf_proto::generated::unityengine::Vector3) -> PVec3 {
    rsf_physics::v3(p.x, p.y, p.z)
}

/// port: HeldEntity.UsingInfiniteAmmoCheat — an admin/developer whose client info sets
/// `player.infiniteammo`.
#[crate::probe::hit]
pub fn infinite_ammo(world: &World, player: Entity) -> bool {
    let Some(p) = world.get::<Player>(player) else {
        return false;
    };
    if !p.has(flags::IS_ADMIN) && !p.has(flags::IS_DEVELOPER) {
        return false;
    }
    p.owner
        .and_then(|c| crate::conn::connection(world, c))
        .and_then(|c| c.info.get("player.infiniteammo"))
        .is_some_and(|v| v.eq_ignore_ascii_case("true") || v == "1")
}

/// port: BaseProjectile.CLProject (guards `FromOwner`, `IsActiveItem`, 64 repeated elements) —
/// a decode failure is the handler throwing (kick "RPC Error in CLProject").
#[crate::probe::hit]
pub fn cl_project(
    world: &mut World,
    player: Entity,
    w: Entity,
    args: &[u8],
) -> Result<(), NetError> {
    if !verify_client_attack(world, player, w) {
        world.entity_mut(w).insert(NetworkDirty);
        return Ok(());
    }
    let name = short_name(world, w);
    let reload = world.get::<ReloadState>(w).copied().unwrap_or_default();
    if reload.finished && has_reload_cooldown(world, w) {
        log("ProjectileHack", &format!("Reloading ({name})"));
        return Ok(());
    }
    if let Some(mut r) = world.get_mut::<ReloadState>(w) {
        r.started = false;
        r.finished = false;
    }
    let (Some(fields), Some(mag)) = (weapon_fields(world, w), world.get::<Magazine>(w).copied())
    else {
        return Ok(());
    };
    let infinite = infinite_ammo(world, player);
    if mag.contents <= 0 && !infinite {
        log(
            "ProjectileHack",
            &format!("Project magazine empty ({name})"),
        );
        return Ok(());
    }
    let shoot: ProjectileShoot = NetReader::new(args).game_proto(Limits::rpc())?;
    if shoot.projectiles.len() > 64 {
        return Err(NetError::Rejected("CLProject: too many projectiles"));
    }
    let ammo_type = super::snowball_gun::primary_magazine_ammo(world, w);
    if ammo_type != shoot.ammo_type {
        log("ProjectileHack", &format!("Ammo mismatch ({name})"));
        return Ok(());
    }
    if !infinite {
        modify_ammo_count(world, w, -1);
    }
    let Some(ammo) = ammo_def(world, ammo_type) else {
        log("ProjectileHack", &format!("Item mod not found ({name})"));
        return Ok(());
    };
    if shoot.projectiles.len() > ammo.num_projectiles.max(0) as usize {
        log("ProjectileHack", &format!("Count mismatch ({name})"));
        return Ok(());
    }
    if crate::entity::player_stall::in_gesture(world, player) {
        return Ok(());
    }
    let source = world.get::<Player>(player).map_or(0, |p| p.userid);
    let attack_fx = ammo
        .attack_effect_override
        .clone()
        .or(fields.attack_fx.clone());
    let reach = fields.max_attack_effect_distance;
    signal_broadcast_with_fallback(world, w, SIGNAL_ATTACK, source, attack_fx.as_deref(), reach);
    cleanup_expired(world, player);
    crate::determinism::det_ids::next_guid(world); // projectileGroupId: see determinism::det_ids
    let modifier = super::attachments::projectile_modifier(world, w, &fields);
    let velocity_scale = [false, true].map(|get_max| {
        super::compound_bow::get_projectile_velocity_scale(world, w, &fields, get_max).unwrap_or(fields.projectile_velocity_scale)
    });
    for p in &shoot.projectiles {
        if has_fired(world, player, p.projectile_id) {
            log(
                "ProjectileHack",
                &format!("Duplicate ID ({})", p.projectile_id),
            );
            continue;
        }
        let start = v(&p.start_pos);
        if !super::eye::validate_eye_pos(world, player, &name, start, true) {
            continue;
        }
        let shot = Shot {
            id: p.projectile_id,
            start_pos: start,
            start_vel: v(&p.start_vel),
            weapon: Some(w),
            velocity_scale,
            modifier,
            ammo_itemid: ammo_type,
            ammo: &ammo,
            position_offset: PVec3::ZERO,
            pickup_item: None,
        };
        note_fired(world, player, shot);
        if has_fired(world, player, p.projectile_id) {
            let path = ammo.projectile_object.clone();
            projectile_effect(world, Some(w), &path, start, v(&p.start_vel), p.seed, source);
        }
    }
    crate::plugins::combat_hooks::weapon_fired(world, w, player, ammo_type, args);
    // Steam stats and EAC logging have no subject yet.
    if let Some(at) = world.get::<crate::entity::Transform>(player).map(|t| t.position.into()) {
        make_noise(world, player, at, ActionVolume::Loud);
    }
    crate::animal::brain::noise::weapon_shot(world, player, Some(w));
    let fired = format!("{}_fired", ammo.category);
    crate::entity::life_story::add_life_stat(world, player, &fired, shoot.projectiles.len() as i32);
    crate::entity::player_life::life_story_shot_fired(world, player, w);
    let cooldown = scale_repeat_delay(world, w, &fields, fields.repeat_delay) + fields.animation_delay;
    start_attack_cooldown(world, w, Some(player), cooldown);
    mark_hostile_for(world, player);
    update_item_condition(world, w, ammo.barrel_condition_loss, infinite);
    super::projectile_port::did_attack_serverside(world, w);
    Ok(())
}

/// port: BaseProjectile.ScaleRepeatDelay — the mods' `SelectRepeatDelay` and the internal burst
/// scale (`UsingInternalBurstMode`).
#[crate::probe::hit]
pub fn scale_repeat_delay(world: &mut World, gun: Entity, f: &WeaponFields, delay: f32) -> f32 {
    let entity_flags = world.get::<Held>(gun).map_or(0, |h| h.flags);
    let (scale, offset) = super::attachments::repeat_delay(world, gun);
    let burst = f.is_burst_weapon && !burst_disabled(f, entity_flags);
    delay * scale * if burst { f.internal_burst_fire_rate_scale } else { 1.0 } + offset
}

/// port: BaseProjectile.IsBurstDisabled — `Reserved6 == defaultOn`.
#[crate::probe::hit]
pub(crate) fn burst_disabled(f: &WeaponFields, entity_flags: i32) -> bool {
    (entity_flags & BURST_TOGGLE != 0) == f.default_on
}

/// port: BaseProjectile.UpdateItemCondition — `0.25 + barrelConditionLoss` off the weapon item and,
/// by their `ConditionLossMultiplier`, off its attachments; none under the infinite-ammo cheat.
/// TODO(exact): a gun this shot removes (maxCondition ≤ 5) still wears its attachments until DoRemoves.
#[crate::probe::hit]
fn update_item_condition(world: &mut World, w: Entity, barrel_loss: f32, infinite: bool) {
    if infinite {
        return;
    }
    let loss = 0.25 + barrel_loss;
    owner_item_lose_condition(world, w, loss);
    let (Some(player), Some(uid)) = (owner_player(world, w), world.get::<Held>(w).map(|h| h.item_uid)) else { return };
    let mods: Vec<(u64, u64)> = world
        .get::<crate::entity::inventory::PlayerInventory>(player)
        .and_then(|inv| inv.containers.item(uid)?.contents.as_ref())
        .map_or_else(Vec::new, |c| c.items.iter().rev().map(|i| (i.uid, i.held_entity)).collect());
    for (uid, held) in mods {
        let by = super::attachments::condition_loss_multiplier(world, held);
        crate::entity::held::item_lose_condition(world, player, uid, loss * by);
    }
}

/// port: BaseProjectile.ToggleFireMode (guards `IsActiveItem`, `CallsPerSecond(2)`) — only
/// burst-eligible weapons; `SendNetworkUpdate_Flags`.
#[crate::probe::hit]
pub fn toggle_fire_mode(world: &mut World, player: Entity, w: Entity) {
    let Some(f) = weapon_fields(world, w) else {
        return;
    };
    if !f.can_change_fire_modes || !super::attachments::is_burst_eligible(world, w, &f) || owner_player(world, w) != Some(player) {
        return;
    }
    let Some(mut h) = world.get_mut::<Held>(w) else {
        return;
    };
    h.flags ^= BURST_TOGGLE;
    let flags = h.flags;
    crate::entity::net_cache::invalidate(world, w);
    send_flags(world, w, flags);
}
