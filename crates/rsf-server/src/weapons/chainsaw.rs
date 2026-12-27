//! `Chainsaw` (and the chainsword) on the held entity: its fuel (`ammo`, networked as the primary
//! magazine's contents and mirrored into the item's `ammoCount`), the engine (`On`) and attack
//! (`Busy`) states with their 1 s fuel ticks, the hit-material flags (`Reserved6/7/8`), and the
//! reload/unload of low grade fuel. An NPC's paths: `chainsaw_npc.rs`.

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, RpcMessage};
use rsf_proto::generated::protobuf::{BaseProjectile as ProtoProjectile, Entity as ProtoEntity, Magazine as ProtoMagazine};

use crate::base::flags::{BUSY, ON, RESERVED6, RESERVED7, RESERVED8};
use crate::entity::held::{Held, owner_player};
use crate::entity::invoke::Invoke;
use crate::entity::invoke_lockstep::{cancel, invoke, invoke_repeating};
use crate::entity::rpc_server::RpcError;
use crate::entity::{NetworkDirty, Networkable};
use crate::truth::Prefabs;
use crate::truth::chainsaw::ChainsawFields;

#[path = "chainsaw_fuel.rs"]
mod fuel;
pub use fuel::{burn, collected_for_crafting, do_reload, server_command};
#[path = "chainsaw_npc.rs"]
mod npc;
pub use npc::{delayed_stop_attack, server_npc_start, server_use, server_use_on_hit};

pub const ENGINE_TICK: &str = "Chainsaw.EngineTick";
pub const ATTACK_TICK: &str = "Chainsaw.AttackTick";
pub const DISABLE_HIT_EFFECTS: &str = "Chainsaw.DisableHitEffects";
pub const DELAYED_STOP_ATTACK: &str = "Chainsaw.DelayedStopAttack";
/// `InvokeRepeating`'s period of `EngineTick` and `AttackTick`.
pub const TICK: f32 = 1.0;

/// `Chainsaw` RPCs.
pub const DO_RELOAD: u32 = 3_381_353_917;
pub const SET_ATTACKING: u32 = 706_698_034;
pub const START_ENGINE: u32 = 3_881_794_867;
pub const STOP_ENGINE: u32 = 841_093_980;
/// `BaseEntity.Signal.Reload`.
const SIGNAL_RELOAD: i32 = 3;

#[derive(Component, Debug, Clone)]
pub struct Chainsaw {
    pub ammo: i32,
    ammo_remainder: f32,
    failed_attempts: i32,
    /// `lastReloadSignalFromClient` as the time it was set; a default `TimeSince` counts from 0.
    last_reload_signal: f32,
}

/// `FlagsUpdateMode.Local` / `SendNetworkUpdate_Flags`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Local,
    Flags,
}

pub fn fields(world: &World, w: Entity) -> Option<ChainsawFields> {
    let id = world.get::<Networkable>(w)?.prefab_id;
    world.resource::<Prefabs>().get(id)?.fields.chainsaw.clone()
}

/// A new chainsaw's prefab fuel; a loaded one passes its saved contents.
pub fn server_init(world: &mut World, w: Entity, saved: Option<i32>) {
    let Some(f) = fields(world, w) else { return };
    let ammo = saved.unwrap_or(f.ammo);
    world.entity_mut(w).insert(Chainsaw { ammo, ammo_remainder: 0.0, failed_attempts: 0, last_reload_signal: 0.0 });
}

pub fn ammo(world: &World, w: Entity) -> Option<i32> {
    world.get::<Chainsaw>(w).map(|c| c.ammo)
}

fn flags(world: &World, w: Entity) -> i32 {
    world.get::<Held>(w).map_or(0, |h| h.flags)
}

fn engine_on(world: &World, w: Entity) -> bool {
    flags(world, w) & ON != 0
}

fn is_attacking(world: &World, w: Entity) -> bool {
    flags(world, w) & BUSY != 0
}

fn set_flag(world: &mut World, w: Entity, flag: i32, on: bool) {
    if let Some(mut h) = world.get_mut::<Held>(w) {
        h.flags = if on { h.flags | flag } else { h.flags & !flag };
    }
}

/// `FlagsUpdateScope.Dispose`: a change since `old` invalidates the cache, and is sent as
/// `EntityFlags` under `Mode::Flags`.
fn end_scope(world: &mut World, w: Entity, old: i32, mode: Mode) {
    let now = flags(world, w);
    if now == old {
        return;
    }
    crate::entity::net_cache::invalidate(world, w);
    if mode == Mode::Flags {
        crate::guns::broadcast::send_flags(world, w, now);
    }
}

fn owner_is_npc(world: &World, w: Entity) -> bool {
    owner_player(world, w).is_some_and(|p| crate::npc::is(world, p))
}

/// port: Chainsaw.SetEngineStatus — off also stops the attack (Local, inside the same scope);
/// `EngineTick` repeats every second while on.
#[crate::probe::hit]
pub fn set_engine_status(world: &mut World, w: Entity, status: bool, mode: Mode) {
    let old = flags(world, w);
    if !status {
        set_attack_status(world, w, false, Mode::Local);
    }
    set_flag(world, w, ON, status);
    end_scope(world, w, old, mode);
    cancel(world, w, Invoke::ChainsawEngineTick);
    if status {
        invoke_repeating(world, w, Invoke::ChainsawEngineTick, 0.0, TICK);
    }
}

/// port: Chainsaw.SetAttackStatus — never attacking with the engine off; `AttackTick` repeats
/// every second while attacking.
#[crate::probe::hit]
pub fn set_attack_status(world: &mut World, w: Entity, status: bool, mode: Mode) {
    let status = status && engine_on(world, w);
    let old = flags(world, w);
    set_flag(world, w, BUSY, status);
    end_scope(world, w, old, mode);
    cancel(world, w, Invoke::ChainsawAttackTick);
    if status {
        invoke_repeating(world, w, Invoke::ChainsawAttackTick, 0.0, TICK);
    }
}

/// port: Chainsaw.ReduceAmmo — whole units off `ammo` as the remainder passes 1; empty stops the
/// engine (its flags sent only when nothing was taken this time: else the update carries them).
#[crate::probe::hit]
pub fn reduce_ammo(world: &mut World, w: Entity, firing_time: f32) {
    if owner_is_npc(world, w) {
        return;
    }
    let Some(mut s) = world.get_mut::<Chainsaw>(w) else { return };
    let before = s.ammo;
    let (n, rest) = burn(s.ammo_remainder, firing_time);
    s.ammo_remainder = rest;
    if n > 0 {
        s.ammo = (s.ammo - n).max(0);
    }
    let after = s.ammo;
    if after <= 0 {
        let mode = if before == after { Mode::Flags } else { Mode::Local };
        set_engine_status(world, w, false, mode);
    }
    if before != after {
        world.entity_mut(w).insert(NetworkDirty);
    }
    fuel::mark_item_dirty(world, w);
}

/// port: Chainsaw.EngineTick — idle fuel; a sleeping owner turns it off.
#[crate::probe::hit]
pub fn engine_tick(world: &mut World, w: Entity) {
    reduce_ammo(world, w, 0.05);
    let sleeping = owner_player(world, w)
        .and_then(|p| world.get::<crate::entity::player::Player>(p))
        .is_some_and(|p| p.has(crate::entity::player::flags::SLEEPING));
    if sleeping {
        set_engine_status(world, w, false, Mode::Flags);
    }
}

/// port: Chainsaw.AttackTick
#[crate::probe::hit]
pub fn attack_tick(world: &mut World, w: Entity) {
    let per_sec = fields(world, w).map_or(1.0, |f| f.fuel_per_sec);
    reduce_ammo(world, w, per_sec);
}

/// port: Chainsaw.Server_StartEngine — a pull costs 0.25 s of fuel and starts it with
/// `engineStartChance`, or on the third failure.
#[crate::probe::hit]
fn server_start_engine(world: &mut World, w: Entity) {
    let Some(f) = fields(world, w) else { return };
    if ammo(world, w).unwrap_or(0) <= 0 || engine_on(world, w) {
        return;
    }
    reduce_ammo(world, w, 0.25);
    let ok = crate::rand::range(world, "Chainsaw.Server_StartEngine", 0.0, 1.0) <= f.engine_start_chance;
    let Some(mut s) = world.get_mut::<Chainsaw>(w) else { return };
    if !ok {
        s.failed_attempts += 1;
    }
    let start = ok || s.failed_attempts >= 3;
    if start {
        s.failed_attempts = 0;
        set_engine_status(world, w, true, Mode::Flags);
    }
}

/// port: Chainsaw.Server_SetAttacking
#[crate::probe::hit]
fn server_set_attacking(world: &mut World, w: Entity, on: bool) {
    if is_attacking(world, w) != on && engine_on(world, w) {
        set_attack_status(world, w, on, Mode::Flags);
    }
}

/// The `Chainsaw` RPCs (each guarded by `IsActiveItem`, checked by the caller).
pub fn on_rpc(world: &mut World, w: Entity, msg: &RpcMessage) -> Result<(), RpcError> {
    match msg.name_id {
        START_ENGINE => server_start_engine(world, w),
        STOP_ENGINE => set_engine_status(world, w, false, Mode::Flags),
        SET_ATTACKING => {
            let on = NetReader::new(&msg.args).bool().map_err(|_| RpcError::InHandler("Server_SetAttacking"))?;
            server_set_attacking(world, w, on);
        }
        DO_RELOAD => do_reload(world, w),
        _ => {}
    }
    Ok(())
}

/// port: Chainsaw.OnReceivedSignalServer — a client `Reload` signal opens `DoReload`'s window.
#[crate::probe::hit]
pub fn on_received_signal_server(world: &mut World, w: Entity, signal: i32) {
    let now = crate::determinism::start::time(world);
    if signal == SIGNAL_RELOAD
        && let Some(mut s) = world.get_mut::<Chainsaw>(w)
    {
        s.last_reload_signal = now;
    }
}

/// port: Chainsaw.SetHeld — holstering stops the engine first (then HeldEntity's, by the caller).
#[crate::probe::hit]
pub fn set_held(world: &mut World, w: Entity, held: bool) {
    if !held && world.get::<Chainsaw>(w).is_some() {
        set_engine_status(world, w, false, Mode::Flags);
    }
}

/// port: Chainsaw.DoAttackShared — after BaseMelee's, `EnableHitEffect(HitMaterial)`.
#[crate::probe::hit]
pub fn do_attack_shared(world: &mut World, w: Entity, hit_material: u32) {
    if world.get::<Chainsaw>(w).is_some() {
        enable_hit_effect(world, w, hit_material);
    }
}

/// port: Chainsaw.EnableHitEffect — Reserved8 flesh, Reserved7 wood, Reserved6 anything else;
/// `DisableHitEffects` 0.5 s later.
#[crate::probe::hit]
fn enable_hit_effect(world: &mut World, w: Entity, hit_material: u32) {
    let pool = world.resource::<crate::truth::StringPool>();
    let flag = if hit_material == pool.get("Flesh") {
        RESERVED8
    } else if hit_material == pool.get("Wood") {
        RESERVED7
    } else {
        RESERVED6
    };
    let old = flags(world, w);
    set_flag(world, w, RESERVED6 | RESERVED7 | RESERVED8, false);
    set_flag(world, w, flag, true);
    end_scope(world, w, old, Mode::Flags);
    invoke(world, w, Invoke::ChainsawDisableHitEffects, 0.5);
}

/// port: Chainsaw.DisableHitEffects
#[crate::probe::hit]
pub fn disable_hit_effects(world: &mut World, w: Entity) {
    let old = flags(world, w);
    set_flag(world, w, RESERVED6 | RESERVED7 | RESERVED8, false);
    end_scope(world, w, old, Mode::Flags);
}

/// port: Chainsaw.Save — the fuel as the primary magazine's contents, to everyone.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    let Some(n) = ammo(world, e) else { return };
    msg.base_projectile = Some(Box::new(ProtoProjectile {
        primary_magazine: Some(Box::new(ProtoMagazine { capacity: 0, contents: n, ammo_type: 0 })),
    }));
}
