//! `BaseMelee.PlayerAttack`: the client's claim of a melee hit, its guard and checks (`check`),
//! then `DoAttackShared` — what the hit entity does with it (gathering, damage, death), the
//! impact effects, tool condition and the attack cooldown.

pub mod check;

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;
use rsf_net::{DestroyMode, NetError, NetReader};
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::PlayerAttack;

use crate::combat::effects::impact_effect;
use crate::combat::hit::HitInfo;
use crate::combat::hurt;
use crate::deployable::small::legacy_shelter;
use crate::entity::attack::start_attack_cooldown;
use crate::entity::held::{Held, owner_item_lose_condition, owner_player};
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::Player;
use crate::guns::verify::verify_client_attack;
use crate::entity::{NetworkDirty, Networkable, kill, torch};
use crate::gather::ore::{self, HotspotOwner};
use crate::gather::pins;
use crate::gather::resource;
use crate::truth::Prefabs;
use crate::truth::fields::MeleeFields;

pub const PLAYER_ATTACK: u32 = 4_088_326_849;

/// port: BaseEntity.RPC_Server.IsActiveItem.Test — the target is the sender's player, or the
/// held entity of the item it holds.
#[crate::probe::hit]
pub fn is_active_item(world: &World, player: Entity, ent: Entity) -> bool {
    if ent == player {
        return true;
    }
    let pid = world.get::<Networkable>(player).map(|n| n.id);
    let Some(h) = world.get::<Held>(ent) else {
        return false;
    };
    if h.owner != pid || pid.is_none() {
        return false;
    }
    let held_id = world.get::<Networkable>(ent).map_or(0, |n| n.id.0);
    world
        .get::<PlayerInventory>(player)
        .and_then(|i| i.active())
        .is_some_and(|item| item.held_entity == held_id)
}

fn melee_fields(world: &World, weapon: Entity) -> Option<MeleeFields> {
    let id = world.get::<Networkable>(weapon)?.prefab_id;
    world.resource::<Prefabs>().get(id)?.fields.melee.clone()
}

/// port: BaseMelee.PlayerAttack (guard `IsActiveItem`) — a decode failure is the handler
/// throwing (kick "RPC Error in PlayerAttack"); a failed check drops the attack.
#[crate::probe::hit]
pub fn player_attack(
    world: &mut World,
    player: Entity,
    weapon: Entity,
    args: &[u8],
) -> Result<(), NetError> {
    let hit = NetReader::new(args)
        .game_proto::<PlayerAttack>(Limits::rpc())
        .ok()
        .and_then(|a| a.attack)
        .map_or(0, |a| a.hit_id.0);
    pins::begin_action(world, hit);
    let r = player_attack_checked(world, player, weapon, args);
    pins::end_action(world);
    r
}

fn player_attack_checked(
    world: &mut World,
    player: Entity,
    weapon: Entity,
    args: &[u8],
) -> Result<(), NetError> {
    if !is_active_item(world, player, weapon) {
        tracing::debug!(target: "rsf_server::validate", "PlayerAttack: IsActiveItem failed");
        return Ok(());
    }
    if !verify_client_attack(world, player, weapon) {
        world.entity_mut(weapon).insert(NetworkDirty);
        return Ok(());
    }
    let msg: PlayerAttack = NetReader::new(args).game_proto(Limits::rpc())?;
    let attack = msg
        .attack
        .ok_or(NetError::Rejected("PlayerAttack without attack"))?;
    let Some(melee) = melee_fields(world, weapon) else {
        return Ok(());
    };
    let mut info = HitInfo::load_from_attack(world, &attack);
    info.initiator = Some(player);
    info.weapon = Some(weapon);
    info.source = world.get::<Player>(player).map_or(0, |p| p.userid);
    if crate::plugins::event_hooks::melee_attack(world, player, &mut info) {
        return Ok(());
    }
    if info.is_nan_or_infinity() {
        tracing::debug!(target: "rsf_server::validate", "AntiHack MeleeHack: Contains NaN");
        return Ok(());
    }
    if !check::validate(world, player, &info, melee.max_distance) {
        return Ok(());
    }
    crate::metabolism::get_mut(world, player).use_heart(melee.heart_stress * 0.2);
    do_attack_shared(world, weapon, &melee, &mut info);
    Ok(())
}

/// port: BaseMelee.DoAttackShared — `GetAttackStats`, the hit entity's `OnAttacked`, the impact
/// effects (then NpcNoiseManager.OnMeleeHit), `UpdateItemCondition` and `StartAttackCooldown(repeatDelay)`.
#[crate::probe::hit]
fn do_attack_shared(world: &mut World, weapon: Entity, melee: &MeleeFields, info: &mut HitInfo) {
    if prefab_is(world, weapon, "Hammer") {
        return hammer_attack_shared(world, weapon, melee, info);
    }
    if prefab_is(world, weapon, "Handcuffs") {
        return handcuffs_attack_shared(world, info);
    }
    if let Some(owner) = owner_player(world, weapon)
        && crate::plugins::action_hooks::player_attack(world, owner, info)
    {
        return;
    }
    info.damage_types.add(&melee.damage_types);
    // TorchWeapon.GetAttackStats: a lit torch adds 1 Heat.
    if torch::is_lit_torch(world, weapon) {
        info.damage_types.add(&[(crate::combat::damage::HEAT, 1.0)]);
    }
    info.can_gather = melee
        .gathering
        .iter()
        .any(|g| g.gather_damage > 0.0 || g.condition_lost > 0.0);
    if let Some(t) = info.hit_entity {
        on_attacked(world, t, info);
    }
    if info.do_hit_effects {
        // TorchWeapon.GetStrikeEffectPath: lit, its litStrikeFX when set (no materialStrikeFX).
        let lit = torch::is_lit_torch(world, weapon).then_some(melee.lit_strike_fx.as_deref());
        impact_effect(world, info, lit.flatten().or(melee.strike_fx.as_deref()));
        if world.get_entity(weapon).is_ok() {
            crate::animal::brain::noise::melee_hit(world, weapon);
        }
    }
    if world.get_entity(weapon).is_err() {
        return;
    }
    update_item_condition(world, weapon, melee, info);
    let owner = owner_player(world, weapon);
    start_attack_cooldown(world, weapon, owner, melee.repeat_delay);
    crate::weapons::chainsaw::do_attack_shared(world, weapon, info.hit_material);
}

/// port: Handcuffs.DoAttackShared — no damage, effects, condition loss or attack cooldown: only
/// `SV_HandcuffVictim` on a hit player. TODO that (restraints are not ported).
#[crate::probe::hit]
fn handcuffs_attack_shared(world: &World, info: &HitInfo) {
    if info.hit_entity.is_some_and(|t| world.get::<Player>(t).is_some()) {
        tracing::debug!(target: "rsf_server::validate", "Handcuffs: SV_HandcuffVictim is not ported");
    }
}

fn prefab_is(world: &World, e: Entity, t: &str) -> bool {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is(t))
}

/// port: Hammer.DoAttackShared — no damage: a repair of the hit combat entity, the impact
/// effects without decals, the cooldown. TODO `BaseCombatEntity.DoRepair` (only entities with
/// `repair.enabled` repair; loot containers do not).
#[crate::probe::hit]
fn hammer_attack_shared(world: &mut World, weapon: Entity, melee: &MeleeFields, info: &mut HitInfo) {
    let combat = info.hit_entity.is_some_and(|t| world.get::<hurt::Combat>(t).is_some());
    if let Some(owner) = owner_player(world, weapon).filter(|_| combat)
        && crate::plugins::action_hooks::hammer_hit(world, owner, info)
    {
        return;
    }
    // TODO: ShouldRepairViaParent (BoatBuildingBlock: boats are not ported).
    if let (Some(owner), Some(target)) = (owner_player(world, weapon), info.hit_entity.filter(|_| combat)) {
        crate::combat::repair::do_repair(world, owner, target);
    }
    info.do_decals = false;
    impact_effect(world, info, melee.strike_fx.as_deref());
    let owner = owner_player(world, weapon);
    start_attack_cooldown(world, weapon, owner, melee.repeat_delay);
}

/// port: BaseMelee.UpdateItemCondition — a non-gathering hit costs `GetConditionLoss` (1; a lit
/// torch 7, TorchWeapon.GetConditionLoss) plus a fifth of the damage the target's protection
/// absorbed.
#[crate::probe::hit]
fn update_item_condition(world: &mut World, weapon: Entity, melee: &MeleeFields, info: &HitInfo) {
    if !info.did_hit || info.did_gather {
        return;
    }
    let base = if torch::is_lit_torch(world, weapon) {
        7.0
    } else {
        1.0
    };
    let absorbed: f32 = melee
        .damage_types
        .iter()
        .filter(|(_, a)| *a > 0.0)
        .map(|&(t, a)| (a - info.damage_types.get(t)).mono_clamp(0.0, a))
        .sum();
    owner_item_lose_condition(world, weapon, base + absorbed * 0.2);
}

pub const IGNITE: u32 = 3_010_584_743;
pub const EXTINGUISH: u32 = 2_235_491_565;

/// port: ToggleableLightWeapon.Ignite (guard `IsActiveItem`) — `CanInteract`,
/// then `SetIsOn`.
/// port: ToggleableLightWeapon.Extinguish
#[crate::probe::hit]
pub fn toggle_light(world: &mut World, player: Entity, weapon: Entity, on: bool) {
    if !is_active_item(world, player, weapon) {
        tracing::debug!(target: "rsf_server::validate", "Ignite/Extinguish: IsActiveItem failed");
        return;
    }
    if crate::loot::pickup::can_interact(world, player) {
        torch::set_is_on(world, weapon, on);
    }
}

/// `HitEntity.OnAttacked`, by type: resources gather; players take damage (`combat::player`);
/// an ore hotspot takes the hit then passes it to its node; an animal or player corpse is
/// gathered (`animal::corpse::on_attacked`); other combat entities are hurt and may die. The projectile path (W2) hands its validated hits here too.
pub fn on_attacked(world: &mut World, target: Entity, info: &mut HitInfo) {
    if prefab_is(world, target, "ResourceEntity") {
        return resource::on_attacked(world, target, info);
    }
    if world.get::<Player>(target).is_some() {
        return crate::combat::player::on_attacked(world, target, info);
    }
    if world.get::<crate::entity::shield::Shield>(target).is_some() {
        return crate::entity::shield::on_attacked(world, target, info);
    }
    if world.get::<hurt::Combat>(target).is_none() {
        return;
    }
    if crate::npc::is(world, target) {
        return crate::npc::damage::on_attacked(world, target, info);
    }
    if world.get::<crate::events::heli::PatrolHeli>(target).is_some() {
        return crate::events::heli::on_attacked(world, target, info);
    }
    if world.get::<crate::events::bradley::Bradley>(target).is_some() {
        return crate::events::bradley::on_attacked(world, target, info);
    }
    if crate::vehicle::car_damage::on_attacked(world, target, info) {
        return;
    }
    if world.get::<crate::animal::corpse::AnimalCorpse>(target).is_some()
        || world.get::<crate::combat::corpse::PlayerCorpse>(target).is_some()
    {
        return crate::animal::corpse::on_attacked(world, target, info);
    }
    let node = world.get::<HotspotOwner>(target).map(|h| h.0);
    crate::deployable::traps::on_attacked(world, target, info);
    crate::io::device::reactive_on_attacked(world, target, info);
    crate::loot::freeable::on_attacked(world, target, info);
    let animal = crate::animal::is(world, target);
    match hurt::on_attacked(world, target, info).killed(target) {
        Some(dead) => on_died(world, dead, info),
        None => {
            crate::base::firework::on_attacked(world, target, info);
            crate::deployable::display::confetti::on_attacked(world, target, info);
            crate::deployable::electric::tin_can::on_attacked(world, target, info);
            crate::clocks::sentry::on_attacked(world, target, info);
            crate::autoturret::on_attacked(world, target, info);
        }
    }
    if animal {
        crate::animal::life_stats::on_attacked(world, info);
    }
    if let Some(n) = node.filter(|&n| world.get_entity(n).is_ok()) {
        ore::on_attacked(world, n, info);
    }
}

/// `BaseCombatEntity.OnDied` by type: an animal drops its corpse (`animal::on_died`), a hotspot fires its finish effect, a loot container drops
/// its contents, a decay entity its debris (`DecayEntity.OnDied`); then `Kill(Gib)`, whose
/// removal hooks re-check stability and the building split.
pub fn on_died(world: &mut World, e: Entity, info: &HitInfo) {
    if world.get::<crate::events::bradley::Bradley>(e).is_some() {
        return crate::events::bradley::on_died(world, e, info);
    }
    if crate::deployable::traps::on_died(world, e) || crate::vehicle::boat_load::on_died(world, e) {
        return;
    }
    if crate::animal::is(world, e) {
        return crate::animal::on_died(world, e, Some(info));
    }
    crate::animal::corpse::on_died(world, e);
    if world.get::<HotspotOwner>(e).is_some() {
        ore::hotspot_died(world, e);
    }
    crate::gather::tree_addition::natural_beehive_on_died(world, e);
    crate::loot::on_died(world, e, info.initiator);
    if prefab_is(world, e, "DecayEntity") {
        crate::combat::structure::spawn_debris(world, e);
    }
    let shelter = legacy_shelter::shelter_of(world, e);
    kill::kill_mode(world, e, DestroyMode::GIB);
    legacy_shelter::door_died(world, shelter);
}
