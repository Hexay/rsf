//! `BaseCombatEntity` damage: `OnAttacked` → `DoHitNotify` → `Hurt` (ScaleDamage, the
//! DirectionProperties, the convar scales, health, the attacker bookkeeping, `SetJustAttacked`).
//! Players override pieces (`combat::player`); what dying does is the caller's (`OnDied`).

use bevy_ecs::prelude::*;

use super::hit::HitInfo;
use super::state::{CombatState, health, mark_hostile_for, set_any_health, state};
use super::{convars, damage, is_considered_an_attack};
use crate::entity::player::Player;
use crate::entity::rpc::{client_rpc, rpc_to_group};
use crate::entity::saved::Restored;
use crate::entity::{NetworkDirty, Networkable};
use crate::net::Outbox;
use crate::sim::SimTime;
use crate::truth::fields::CombatFields;
use crate::truth::{Prefabs, StringPool};

/// `BaseCombatEntity.health` / `lifestate` of a non-player, mirrored into the network form's
/// `baseCombat`.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Combat {
    pub health: f32,
    pub dead: bool,
    /// `lastNotifyFrame`.
    pub last_notify_frame: u64,
}

/// `BaseCombatEntity.lastAttackedTime` (vanilla's `Time.time`, `determinism::start::time`; absent =
/// `NegativeInfinity`), set by `SetJustAttacked` on every attack.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct LastAttacked(pub f32);

/// port: BaseCombatEntity.get_SecondsSinceAttacked
#[crate::probe::hit]
pub fn seconds_since_attacked(world: &World, e: Entity) -> f32 {
    world.get::<LastAttacked>(e).map_or(f32::INFINITY, |a| crate::determinism::start::time(world) - a.0)
}

/// `health = value` of a non-player, with the network form's mirror (`baseCombat.health`).
pub fn set_health(world: &mut World, e: Entity, health: f32) {
    if let Some(old) = store_health(world, e, health).filter(|&o| o != health) {
        crate::vehicle::balloon_equip::on_health_changed(world, e, old, health);
        crate::vehicle::conditionals::on_health_changed(world, e, old, health);
        crate::vehicle::engine::car::on_health_changed(world, e);
    }
}

/// `_health = value` of a non-player (no `OnHealthChanged`), with its mirrors; the old value.
pub fn store_health(world: &mut World, e: Entity, health: f32) -> Option<f32> {
    let mut old = None;
    if let Some(mut c) = world.get_mut::<Combat>(e) {
        old = Some(std::mem::replace(&mut c.health, health));
    }
    if let Some(mut r) = world.get_mut::<Restored>(e)
        && let Some(bc) = r.0.base_combat.as_mut()
    {
        bc.health = health;
    }
    crate::farming::mirror_health(world, e, health);
    old
}

/// `lifestate = Dead|Alive` of a non-player, with the network form's `baseCombat.state`.
pub fn set_dead(world: &mut World, e: Entity, dead: bool) {
    if let Some(mut c) = world.get_mut::<Combat>(e) {
        c.dead = dead;
    }
    if let Some(mut r) = world.get_mut::<Restored>(e)
        && let Some(bc) = r.0.base_combat.as_mut()
    {
        bc.state = i32::from(dead);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Alive,
    Died,
    /// The hit went on to this entity (`BallistaGun.Hurt` → its Ballista), which died.
    PassedOnDied(Entity),
}

impl Outcome {
    /// Who the hit on `target` killed (whose `OnDied` runs).
    pub fn killed(self, target: Entity) -> Option<Entity> {
        match self {
            Self::Alive => None,
            Self::Died => Some(target),
            Self::PassedOnDied(e) => Some(e),
        }
    }
}

/// The prefab's `BaseCombatEntity` fields.
pub fn combat_fields(world: &World, e: Entity) -> Option<CombatFields> {
    let n = world.get::<Networkable>(e)?;
    world
        .resource::<Prefabs>()
        .get(n.prefab_id)?
        .fields
        .combat
        .clone()
}

/// Whether `info.WeaponPrefab` is of `type_name` (the weapon entity's prefab chain).
pub fn weapon_is(world: &World, info: &HitInfo, type_name: &str) -> bool {
    info.weapon
        .and_then(|w| world.get::<Networkable>(w))
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is(type_name))
}

/// `MaxHealth` (virtual) of a car or a vehicle module: its item's `condition.max`; None for other
/// entities.
pub(crate) fn vehicle_module_max_health(world: &World, prefab_id: u32) -> Option<f32> {
    world.get_resource::<crate::truth::ItemDefinitions>()?;
    let info = world.resource::<Prefabs>().get(prefab_id)?;
    if info.is("ModularCar") {
        car_max_health(world, prefab_id)
    } else if info.is("BaseVehicleModule") {
        module_max_health(world, prefab_id)
    } else {
        None
    }
}

/// `AssociatedItemDef.condition.max`; `AssociatedItemDef => repair.itemTarget` on both
/// (BaseVehicleModule.cs:93, ModularCar.cs:217).
fn associated_item_condition_max(world: &World, prefab_id: u32) -> Option<f32> {
    let defs = world.get_resource::<crate::truth::ItemDefinitions>()?;
    let name = world.resource::<Prefabs>().get(prefab_id)?.fields.repair.item.as_deref()?;
    defs.by_name(name.strip_prefix("item:").unwrap_or(name)).map(|d| d.condition_max).filter(|&m| m > 0.0)
}

/// port: ModularCar.MaxHealth — the chassis item's `condition.max`.
#[crate::probe::hit]
fn car_max_health(world: &World, prefab_id: u32) -> Option<f32> {
    associated_item_condition_max(world, prefab_id)
}

/// port: BaseVehicleModule.MaxHealth — the associated item's `condition.max`.
#[crate::probe::hit]
fn module_max_health(world: &World, prefab_id: u32) -> Option<f32> {
    associated_item_condition_max(world, prefab_id)
}

/// port: BaseCombatEntity.Load — the saved health (clamped to `MaxHealth`: the
/// saved `maxHealthOverride`, a vehicle module's item condition, else `startHealth`), or
/// `StartHealth` for a new entity.
/// port: BaseCombatEntity.PostServerLoad
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let Some((prefab_id, start)) = world
        .get::<Networkable>(e)
        .and_then(|n| Some((n.prefab_id, world.resource::<Prefabs>().get(n.prefab_id)?)))
        .filter(|(_, p)| p.is("BaseCombatEntity") && !p.is("BasePlayer"))
        .and_then(|(id, p)| Some((id, p.start_health?)))
    else {
        return;
    };
    let saved_combat = world.get::<Restored>(e).and_then(|r| r.0.base_combat.as_deref());
    let override_max = saved_combat.map(|c| c.max_health_override).filter(|&m| m > 0.0);
    let saved = saved_combat.map(|c| (c.health, c.state != 0));
    let module_max = vehicle_module_max_health(world, prefab_id).or_else(|| crate::truth::horse::record_max_health(world, prefab_id, world.get::<Restored>(e).and_then(|r| r.0.horse.as_deref())));
    let start = module_max.unwrap_or(start);
    let max = override_max.or(module_max).unwrap_or(start);
    let (health, dead) = saved.unwrap_or((start, false));
    let health = if health.is_nan() || health > max {
        max
    } else {
        health
    };
    world.entity_mut(e).insert(Combat {
        health,
        dead,
        last_notify_frame: 0,
    });
}

/// port: BaseCombatEntity.StartHealth — a vehicle module's is its item condition (`BaseVehicleModule`),
/// a car's its chassis item's (`ModularCar.StartHealth`).
#[crate::probe::hit]
pub fn start_health(world: &World, prefab_id: u32, info: &crate::truth::PrefabInfo) -> f32 {
    let module = (info.is("BaseVehicleModule") || info.is("ModularCar")).then(|| vehicle_module_max_health(world, prefab_id)).flatten();
    module.unwrap_or(info.start_health.unwrap_or_default())
}

/// port: BaseCombatEntity.OnAttacked(HitInfo) — `DoHitNotify` while alive, then `Hurt` (a non-player).
#[crate::probe::port(this = e)]
pub fn on_attacked(world: &mut World, e: Entity, info: &mut HitInfo) -> Outcome {
    if world.get::<Combat>(e).is_some_and(|c| !c.dead) {
        do_hit_notify(world, e, info);
    }
    super::structure::hurt(world, e, info)
}

fn notify_frame(world: &mut World, e: Entity, frame: u64) -> bool {
    if let Some(mut c) = world.get_mut::<Combat>(e) {
        return std::mem::replace(&mut c.last_notify_frame, frame) != frame;
    }
    let mut s = state(world, e);
    std::mem::replace(&mut s.last_notify_frame, frame) != frame
}

/// port: BaseCombatEntity.DoHitNotify — `HitNotify(predicted)` to the attacking player once a
/// frame (`sendsHitNotification`; not for a headshot on a player; a melee weapon only with
/// `sendsMeleeHitNotification`). No spectators.
#[crate::probe::hit]
pub fn do_hit_notify(world: &mut World, e: Entity, info: &HitInfo) {
    let Some(f) = combat_fields(world, e) else {
        return;
    };
    let Some(attacker) = info.initiator.filter(|&a| world.get::<Player>(a).is_some()) else {
        return;
    };
    let headshot_on_player =
        super::skeleton::is_headshot(world, info) && world.get::<Player>(e).is_some();
    if !f.sends_hit_notification || attacker == e || headshot_on_player {
        return;
    }
    let frame = world.resource::<SimTime>().frame;
    if !notify_frame(world, e, frame) {
        return;
    }
    if weapon_is(world, info, "BaseMelee") && !f.sends_melee_hit_notification {
        return;
    }
    let (Some(conn), Some(id)) = (
        world.get::<Player>(attacker).and_then(|p| p.owner),
        world.get::<Networkable>(e).map(|n| n.id),
    ) else {
        return;
    };
    let name = world.resource::<StringPool>().get("HitNotify");
    let args = vec![u8::from(info.source != 0)];
    client_rpc(&mut world.resource_mut::<Outbox>(), conn, id, name, args);
}

/// port: BaseCombatEntity.Hurt(HitInfo) — `scale` is the entity's `ScaleDamage`. Returns `Health() <= 0`
/// (the caller runs its `Die`). No raid windows, game modes or paintball overalls.
#[crate::probe::port(this = e)]
pub fn base_hurt(
    world: &mut World,
    e: Entity,
    info: &mut HitInfo,
    scale: impl FnOnce(&mut World, &mut HitInfo),
) -> bool {
    // Players' hook is BasePlayer.Hurt's (`combat::player::hurt`).
    if world.get::<Player>(e).is_none() && crate::plugins::hooks::take_damage(world, e, info) {
        return false;
    }
    let num = health(world, e);
    scale(world, info);
    if info.point_start != rsf_physics::Vec3::ZERO {
        super::direction::scale(world, e, info);
    }
    let d = &mut info.damage_types;
    d.scale(damage::ARROW, convars::ARROW_DAMAGE);
    d.scale(damage::BULLET, convars::BULLET_DAMAGE);
    for t in [damage::SLASH, damage::BLUNT, damage::STAB] {
        d.scale(t, convars::MELEE_DAMAGE);
    }
    d.scale(damage::BLEEDING, convars::BLEEDING_DAMAGE);
    crate::animal::brain::components_hurt(world, e, info);
    let d = &mut info.damage_types;
    if world.get::<Player>(e).is_none() {
        d.scale(damage::FUN_WATER, 0.0);
    }
    let total = info.damage_types.total();
    set_any_health(world, e, num - total);
    // Gotcha: a puppet's pinned snapshot steps are vanilla's deliveries, this SendNetworkUpdate's among them
    if !world.get::<crate::entity::Networkable>(e).is_some_and(|n| crate::animal::puppet::is_puppet(world, n.id.0)) {
        world.entity_mut(e).insert(NetworkDirty);
    }
    let left = health(world, e);
    crate::entity::rust_log::log_entry(world, e, crate::entity::rust_log::EntryType::Combat, 2, &|| format!("hurt {}/{total} - {left} health left", info.damage_types.majority()));
    let last_damage = info.damage_types.majority();
    let attacker = info.initiator.filter(|a| world.get_entity(*a).is_ok());
    let now = crate::determinism::start::time(world);
    {
        let mut s = state(world, e);
        s.last_damage = last_damage;
        s.last_attacker = attacker;
    }
    let mark = combat_fields(world, e).is_some_and(|f| f.mark_attacker_hostile);
    attacker_dealt_damage(world, attacker, Some(e), mark, now);
    if is_considered_an_attack(last_damage) {
        set_just_attacked(world, e);
        let at = |w: &World, x: Entity| w.get::<crate::entity::Transform>(x).map(|t| rsf_physics::Vec3::from(t.position));
        if let (Some(a), Some(me)) = (attacker.and_then(|a| at(world, a)), at(world, e)) {
            state(world, e).last_attacked_dir = Some(rsf_physics::math::unity::normalized_managed(a - me));
        }
    }
    health(world, e) <= 0.0
}

/// BaseCombatEntity.Hurt's attacker side: `lastDealtDamageTime` / `lastDealtDamageTo` (`target`;
/// `None` for a destroyed one) and, with the target's `markAttackerHostile`, a minute's hostility.
pub fn attacker_dealt_damage(world: &mut World, attacker: Option<Entity>, target: Option<Entity>, mark: bool, now: f32) {
    let Some(a) = attacker.filter(|&a| world.get_entity(a).is_ok() && super::skeleton::is_combat_entity(world, a)) else { return };
    let mut s = state(world, a);
    s.last_dealt_damage = Some(now);
    s.last_dealt_damage_to = target;
    if mark && target != Some(a) {
        mark_hostile_for(world, a, 60.0);
    }
}

/// port: BaseCombatEntity.SetJustAttacked — `Client_SetJustAttacked` to the group.
#[crate::probe::port(this = e)]
pub fn set_just_attacked(world: &mut World, e: Entity) {
    let now = crate::determinism::start::time(world);
    world.entity_mut(e).insert(LastAttacked(now));
    let name = world.resource::<StringPool>().get("Client_SetJustAttacked");
    rpc_to_group(world, e, name, Vec::new());
}

/// [`die_unrouted`] through Harmony routing (`plugins::route::combat_die`); false also when a
/// prefix skipped it, or for a static SAM (`SamSite.Die`, no base call).
pub fn die(world: &mut World, e: Entity) -> bool {
    if crate::deployable::sam::heal::die(world, e) {
        return false;
    }
    let mut died = false;
    crate::plugins::route::combat_die(world, e, None, |w| died = die_unrouted(w, e));
    died
}

/// port: BaseCombatEntity.Die (a non-player) — health 0, lifestate Dead; `OnDied` is the
/// caller's. `false` when it was already dead.
#[crate::probe::port(this = e)]
pub fn die_unrouted(world: &mut World, e: Entity) -> bool {
    if world.get::<Combat>(e).is_none_or(|c| c.dead) {
        return false;
    }
    crate::plugins::hooks::entity_death(world, e, None);
    let Some(mut c) = world.get_mut::<Combat>(e) else { return false };
    c.dead = true;
    c.health = 0.0;
    if let Some(mut r) = world.get_mut::<Restored>(e)
        && let Some(bc) = r.0.base_combat.as_mut()
    {
        bc.health = 0.0;
        bc.state = 1;
    }
    crate::vehicle::horse_hitch::try_leave_hitch(world, e);
    #[cfg(feature = "physx")]
    crate::vehicle::horse_tow::tow_detach(world, e);
    true
}

/// `lastAttacker` / `lastDamage` of `e`.
pub fn last_hit(world: &World, e: Entity) -> (Option<Entity>, usize) {
    world
        .get::<CombatState>(e)
        .map_or((None, 0), |s| (s.last_attacker, s.last_damage))
}
