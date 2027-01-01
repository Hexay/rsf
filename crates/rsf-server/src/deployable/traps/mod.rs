//! Bear traps and landmines on `rsf_deploy::traps` (docs/server/DEPLOYABLES.md § Traps): ServerInit,
//! `RPC_Arm` / `RPC_Disarm`, the invokes, the bear trap's `OnAttacked` and the landmine's `OnDied`
//! hooks, Save. `ObjectEntered` / `OnEmpty` run from the trigger volume (`trigger`) and `+rsf.scenario`.

mod env;
pub mod scenario;
pub mod trigger;

use bevy_ecs::prelude::*;
use rsf_deploy::traps::{self, Kind, Trap};
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, Landmine as ProtoLandmine};

use super::Handler;
use crate::combat::hit::HitInfo;
use crate::deployable::ctx::{self, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::entity::save::SaveInfo;
pub use env::{WorldEnv, landmine_def};

pub fn handler(key: &str) -> Option<Handler> {
    Some(match key {
        "BearTrap.RPC_Arm" => rpc_arm,
        "Landmine.RPC_Disarm" => rpc_disarm,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    Arm,
    DelayedFire,
    TryExplode,
    Explode,
}

impl Timer {
    pub fn of(method: &str) -> Option<Self> {
        Some(match method {
            "Arm" => Self::Arm,
            "DelayedFire" => Self::DelayedFire,
            "TryExplode" => Self::TryExplode,
            "Explode" => Self::Explode,
            _ => return None,
        })
    }
}

/// `hurtTarget` (net id), `blocked`, `triggerPlayerID`: inserted only once one is set (a first
/// insert moves the entity's archetype).
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
pub struct TrapState {
    pub hurt_target: Option<u64>,
    pub blocked: bool,
    pub trigger_player: u64,
}

fn kind(world: &World, e: Entity) -> Option<Kind> {
    kind_of(ctx::prefab(world, e)?)
}

fn kind_of(p: &crate::truth::PrefabInfo) -> Option<Kind> {
    if p.is("BearTrap") {
        Some(Kind::BearTrap)
    } else if p.is("Landmine") {
        Some(Kind::Landmine)
    } else {
        None
    }
}

/// `e`'s trap now (`None`: not a trap).
pub fn model(world: &World, e: Entity) -> Option<Trap> {
    let pos = crate::entity::bounds::position(world, e).unwrap_or_default();
    let mut t = Trap::new(ctx::net_id(world, e), kind(world, e)?, [pos.x, pos.y, pos.z]);
    t.flags = ctx::flags(world, e);
    if let Some(s) = world.get::<TrapState>(e) {
        t.hurt_target = s.hurt_target;
        t.blocked = s.blocked;
        t.trigger_player = s.trigger_player;
    }
    Some(t)
}

fn store(world: &mut World, e: Entity, t: &Trap) {
    let s = TrapState { hurt_target: t.hurt_target, blocked: t.blocked, trigger_player: t.trigger_player };
    match world.get_mut::<TrapState>(e) {
        Some(mut cur) => *cur = s,
        None if s != TrapState::default() => {
            world.entity_mut(e).insert(s);
        }
        None => {}
    }
}

/// Runs `f` on `e`'s trap and stores what it changed; `None` when `e` is no (live) trap.
pub fn with_trap<R>(world: &mut World, e: Entity, f: impl FnOnce(&mut WorldEnv, &mut Trap) -> R) -> Option<R> {
    let mut t = model(world, e)?;
    let r = f(&mut WorldEnv(world), &mut t);
    if world.get_entity(e).is_ok() {
        store(world, e, &t);
    }
    Some(r)
}

/// port: BearTrap.ServerInit
/// port: Landmine.ServerInit (after `DecayEntity.ServerInit`).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    with_trap(world, e, |env, t| traps::server_init(env, t));
}

pub fn run_timer(world: &mut World, e: Entity, t: Timer) {
    let def = landmine_def(world, e);
    with_trap(world, e, |env, trap| match t {
        Timer::Arm => traps::arm(env, trap),
        Timer::DelayedFire => traps::delayed_fire(env, trap),
        Timer::TryExplode => traps::try_explode(env, trap, &def),
        Timer::Explode => traps::explode(env, trap, &def),
    });
}

/// port: BearTrap.RPC_Arm
#[crate::probe::hit]
fn rpc_arm(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    with_trap(world, rpc.target, |env, t| traps::rpc_arm(env, t));
    Ok(())
}

/// port: Landmine.RPC_Disarm
#[crate::probe::hit]
fn rpc_disarm(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let p = (ctx::net_id(world, rpc.player), ctx::userid(world, rpc.player));
    with_trap(world, rpc.target, |env, t| traps::rpc_disarm(env, t, p));
    Ok(())
}

/// The bear trap's `OnAttacked` before `BaseCombatEntity.OnAttacked`: a big hit springs it.
pub fn on_attacked(world: &mut World, e: Entity, info: &HitInfo) {
    if kind(world, e) != Some(Kind::BearTrap) {
        return;
    }
    let types: [f32; traps::damage::COUNT] = info.damage_types.0;
    let initiator = info.initiator.map_or(0, |i| ctx::net_id(world, i));
    let p = info.hit_position_world;
    with_trap(world, e, |env, t| traps::on_attacked(env, t, &types, initiator, [p.x, p.y, p.z]));
}

/// port: Landmine.OnDied — `true` when it took the death (no `Kill`: its `Explode` follows).
#[crate::probe::hit]
pub fn on_died(world: &mut World, e: Entity) -> bool {
    if kind(world, e) != Some(Kind::Landmine) {
        return false;
    }
    with_trap(world, e, |env, t| traps::on_died(env, t));
    true
}

/// port: Landmine.Save — `landmine.triggeredID` (network only).
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    if kind(world, e) != Some(Kind::Landmine) {
        return;
    }
    let t = world.get::<TrapState>(e).copied().unwrap_or_default();
    let trap = Trap { trigger_player: t.trigger_player, ..Trap::new(0, Kind::Landmine, [0.0; 3]) };
    if let Some(id) = traps::save(&trap, info.for_disk) {
        msg.landmine = Some(Box::new(ProtoLandmine { triggered_id: id }));
    }
}
