//! `LiquidWeapon` (water gun, water pistol): pressure, the `FireTick` repeat while firing, and
//! each tick's splash (`WaterBall.DoSplash`, `funWater`) plus `Fun_Water` radius damage where the
//! body ray lands. Gotcha: vanilla's cooldown runs on `realtimeSinceStartup`; ours on sim time.

use bevy_ecs::prelude::*;
use rsf_net::RpcMessage;
use rsf_physics::{QueryFilter, Vec3 as PVec3};
use rsf_proto::generated::protobuf::{BaseProjectile as ProtoProjectile, Entity as ProtoEntity, Magazine as ProtoMagazine};

use crate::entity::held::{Held, owner_player};
use crate::entity::inventory::PlayerInventory;
use crate::entity::invoke::{Invoke, cancel, schedule};
use crate::entity::network::send_network_update_immediate;
use crate::entity::player::{Player, model_flags};
use crate::entity::{NetworkDirty, Networkable};
use crate::sim::SimTime;
use crate::truth::Prefabs;
use crate::truth::liquid_weapon::LiquidWeaponFields;

/// `BaseEntity.Flags.On` / `Open`.
const ON: i32 = 0x2;
const OPEN: i32 = 0x8;
/// `FireTick`'s `Physics.Raycast` mask; `DoSplash`'s RadiusDamage mask (players).
const FIRE_MASK: i32 = 1_218_652_417;
const DAMAGE_MASK: i32 = 131_072;
/// `ModelState` Sprinting / OnLadder / Blocking.
const SPRINTING: i32 = 0x10;
const ON_LADDER: i32 = 0x20;
const BLOCKING: i32 = 0x10000;
/// `BaseEntity.Signal.Reload`.
const SIGNAL_RELOAD: i32 = 3;

/// `pressure` and `cooldownTime` (sim seconds).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct LiquidGun {
    pub pressure: i32,
    cooldown_time: f32,
}

pub fn fields(world: &World, e: Entity) -> Option<LiquidWeaponFields> {
    let id = world.get::<Networkable>(e)?.prefab_id;
    world.resource::<Prefabs>().get(id)?.fields.weapon.liquid.clone()
}

fn now(world: &World) -> f32 {
    world.resource::<SimTime>().seconds()
}

fn gun(world: &World, e: Entity) -> LiquidGun {
    world.get::<LiquidGun>(e).copied().unwrap_or_default()
}

fn set_pressure(world: &mut World, e: Entity, pressure: i32) {
    world.entity_mut(e).entry::<LiquidGun>().or_default().get_mut().pressure = pressure;
}

/// The vessel's item and its contents' slot 0 (uid, itemid, amount): `GetContents`.
fn contents(world: &World, owner: Entity, e: Entity) -> Option<(u64, u64, i32, i32)> {
    let item = world.get::<Held>(e)?.item_uid;
    let c = world.get::<PlayerInventory>(owner)?.containers.item(item)?.contents.as_deref()?;
    let s = &c.items[c.slot(0)?];
    Some((item, s.uid, s.itemid, s.amount))
}

fn has_flag(world: &World, e: Entity, f: i32) -> bool {
    world.get::<Held>(e).is_some_and(|h| h.flags & f != 0)
}

/// `FlagsUpdateScope(SendNetworkUpdate).Set(On, on)`: an update only on a change.
fn set_on(world: &mut World, e: Entity, on: bool) {
    let Some(mut h) = world.get_mut::<Held>(e) else { return };
    let flags = if on { h.flags | ON } else { h.flags & !ON };
    if flags != h.flags {
        h.flags = flags;
        world.entity_mut(e).insert(NetworkDirty);
    }
}

/// port: BasePlayer.CanAttack — TODO ensnare triggers; swimming by `WaterFactor ≥ 0.65` only.
#[crate::probe::hit]
fn can_attack(world: &World, player: Entity) -> bool {
    let Some(p) = world.get::<Player>(player) else { return false };
    let f = p.model_state.flags;
    let swimming = crate::metabolism::environment::water_factor(world, player) >= 0.65;
    f & (ON_LADDER | BLOCKING) == 0 && !swimming && f & model_flags::ON_GROUND != 0
}

/// port: LiquidWeapon.CanFire
#[crate::probe::hit]
fn can_fire(world: &World, e: Entity, f: &LiquidWeaponFields, player: Option<Entity>) -> bool {
    if f.requires_pumping && gun(world, e).pressure < f.pressure_loss_per_tick {
        return false;
    }
    let Some(player) = player else { return false };
    if has_flag(world, e, OPEN) || contents(world, player, e).is_none_or(|c| c.3 <= 0) {
        return false;
    }
    let running = world.get::<Player>(player).is_some_and(|p| p.model_state.flags & SPRINTING != 0);
    crate::loot::pickup::can_interact(world, player) && can_attack(world, player) && !running
}

fn start_cooldown(world: &mut World, e: Entity, duration: f32) {
    let t = now(world) + duration;
    let mut g = world.entity_mut(e);
    let mut g = g.entry::<LiquidGun>().or_default();
    if t > g.get().cooldown_time {
        g.get_mut().cooldown_time = t;
    }
}

fn on_cooldown(world: &World, e: Entity) -> bool {
    now(world) < gun(world, e).cooldown_time
}

/// port: LiquidWeapon.StartFiring
#[crate::probe::hit]
fn start_firing(world: &mut World, player: Entity, e: Entity, f: &LiquidWeaponFields) {
    if on_cooldown(world, e) {
        return;
    }
    if !f.requires_pumping {
        set_pressure(world, e, f.max_pressure);
    }
    if can_fire(world, e, f, Some(player)) {
        schedule(world, e, Invoke::LiquidFireTick, 0.0);
        set_on(world, e, true);
        start_cooldown(world, e, f.fire_rate);
        send_network_update_immediate(world, e);
    }
}

/// port: LiquidWeapon.StopFiring
#[crate::probe::hit]
pub fn stop_firing(world: &mut World, e: Entity) {
    let Some(f) = fields(world, e) else { return };
    cancel(world, e, Invoke::LiquidFireTick);
    if !f.requires_pumping {
        set_pressure(world, e, f.max_pressure);
    }
    set_on(world, e, false);
    send_network_update_immediate(world, e);
}

/// port: LiquidWeapon.PumpWater()
#[crate::probe::hit]
fn pump_water(world: &mut World, e: Entity, f: &LiquidWeaponFields) {
    let Some(owner) = owner_player(world, e) else { return };
    if on_cooldown(world, e) || has_flag(world, e, ON) {
        return;
    }
    let p = (gun(world, e).pressure + f.pressure_gained_per_pump).min(f.max_pressure);
    set_pressure(world, e, p);
    start_cooldown(world, e, f.pumping_block_duration);
    crate::entity::rpc::signal_broadcast_no_arg(world, owner, SIGNAL_RELOAD, 0);
    send_network_update_immediate(world, e);
}

/// port: LiquidWeapon.CurrentRange
#[crate::probe::hit]
fn current_range(world: &World, e: Entity, f: &LiquidWeaponFields) -> f32 {
    if !f.use_falloff_curve {
        return f.max_range;
    }
    let t = (f.max_pressure - gun(world, e).pressure) as f32 / f.max_pressure as f32;
    f.max_range * crate::math::curve::evaluate(&f.falloff_curve, t)
}

/// port: LiquidWeapon.FireTick — on `InvokeRepeating(FireTick, 0, FireRate)`.
#[crate::probe::hit]
pub fn fire_tick(world: &mut World, e: Entity) {
    let Some(f) = fields(world, e) else { return };
    let owner = owner_player(world, e);
    if !can_fire(world, e, &f, owner) {
        return stop_firing(world, e);
    }
    let Some(owner) = owner else { return };
    let held = contents(world, owner, e).map_or(0, |c| c.3);
    let n = f.fire_amount_ml.min(held);
    if n == 0 {
        return stop_firing(world, e);
    }
    let range = current_range(world, e, &f);
    let pressure = gun(world, e).pressure - f.pressure_loss_per_tick;
    set_pressure(world, e, pressure);
    if pressure <= 0 {
        stop_firing(world, e);
    }
    let eyes = crate::entity::bounds::eyes_position(world, owner);
    let dir = crate::combat::player::body_forward(world, owner);
    let phys = world.resource::<crate::physics::Physics>();
    if let Some(hit) = phys.world.raycast(eyes, dir, range, &QueryFilter::mask(FIRE_MASK)) {
        do_splash(world, owner, e, &f, hit.point, n);
    }
    lose_water(world, owner, e, n);
    world.entity_mut(e).insert(NetworkDirty);
}

/// port: LiquidWeapon.DoSplash
#[crate::probe::hit]
fn do_splash(world: &mut World, owner: Entity, e: Entity, f: &LiquidWeaponFields, at: PVec3, amount: i32) {
    let Some((_, _, itemid, held)) = contents(world, owner, e) else { return };
    if held <= 0 {
        return;
    }
    super::splash::do_splash_fun(world, at, f.splash_radius, itemid, amount);
    let p = crate::weapons::radius_damage::RadiusDamage {
        attacker: Some(owner),
        weapon: Some(e),
        pos: at,
        min_radius: f.min_dmg_radius,
        radius: f.max_dmg_radius,
        damage: f.damage.clone(),
        layers: DAMAGE_MASK,
        ..Default::default()
    };
    crate::weapons::radius_damage::radius_damage(world, &p);
}

/// port: BaseLiquidVessel.LoseWater — `UseItem` on the contents, then an immediate update.
#[crate::probe::hit]
fn lose_water(world: &mut World, owner: Entity, e: Entity, n: i32) {
    let Some((item, uid, _, _)) = contents(world, owner, e) else { return };
    crate::item_mod::use_content(world, owner, item, uid, n);
    if let Some((c, _)) = world.get::<PlayerInventory>(owner).and_then(|i| i.containers.find(item)) {
        crate::item::removes::queue(world, owner, c);
    }
    send_network_update_immediate(world, e);
}

/// port: LiquidWeapon.OnHeldChanged (after BaseLiquidVessel's, by the caller)
#[crate::probe::hit]
pub fn on_held_changed(world: &mut World, e: Entity) {
    if fields(world, e).is_some() {
        stop_firing(world, e);
    }
}

/// The `LiquidWeapon` RPCs (`IsActiveItem`); `false` for another target or RPC.
pub fn on_rpc(world: &mut World, player: Entity, e: Entity, msg: &RpcMessage) -> bool {
    let Some(f) = fields(world, e) else { return false };
    let pool = world.resource::<crate::truth::StringPool>();
    let (start, stop, pump) = (pool.get("StartFiring"), pool.get("StopFiring"), pool.get("PumpWater"));
    if ![start, stop, pump].contains(&msg.name_id) {
        return false;
    }
    if !crate::melee::is_active_item(world, player, e) {
        return true;
    }
    match msg.name_id {
        id if id == start => start_firing(world, player, e, &f),
        id if id == stop => stop_firing(world, e),
        _ => pump_water(world, e, &f),
    }
    true
}

/// port: LiquidWeapon.Load — the saved magazine's contents back as the pressure.
#[crate::probe::hit]
pub fn load(world: &mut World, e: Entity, saved: Option<i32>) {
    if let Some(p) = saved.filter(|_| fields(world, e).is_some()) {
        set_pressure(world, e, p);
    }
}

/// port: LiquidWeapon.Save — the pressure as the primary magazine's contents. A loaded gun not
/// yet rehydrated (in a box, on the ground) keeps its record's pressure.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if fields(world, e).is_none() {
        return;
    }
    let saved = || msg.base_projectile.as_deref()?.primary_magazine.as_deref().map(|m| m.contents);
    let contents = world.get::<LiquidGun>(e).map(|g| g.pressure).or_else(saved).unwrap_or(0);
    msg.base_projectile = Some(Box::new(ProtoProjectile {
        primary_magazine: Some(Box::new(ProtoMagazine { capacity: 0, contents, ammo_type: 0 })),
    }));
}
