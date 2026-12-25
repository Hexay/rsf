//! `BaseLock` and its two kinds: the permission checks doors, boxes, ovens and the cupboard ask
//! (`OnTryToOpen`, `OnTryToClose`, `GetPlayerLockPermission`, `HasLockPermission`), the lock
//! RPCs (all `MaxDistance(3, CheckParent)`) and `RPC_TakeLock`.

use bevy_ecs::prelude::*;
use rsf_net::RpcMessage;

use super::code_lock::{self, Code};
use super::flags;
use super::key_lock::{self, Key};
use super::slots;
use crate::entity::flags_port::is_locked;
use crate::entity::{Networkable, kill};
use crate::gather::give::{GiveReason, create, give_item};
use crate::truth::base_fields::LockFields;
use crate::truth::{ItemDefinitions, Prefabs};

pub const RPC_TAKE_LOCK: u32 = 3_572_556_655;

/// A lock's state; `owner` is `OwnerID` (the deployer).
#[derive(Component, Debug, Clone)]
pub struct LockState {
    pub owner: u64,
    pub skin: u64,
    pub kind: Kind,
}

#[derive(Debug, Clone)]
pub enum Kind {
    Code(Box<Code>),
    Key(Key),
}

pub fn fields(world: &World, e: Entity) -> Option<LockFields> {
    let n = world.get::<Networkable>(e)?;
    world.resource::<Prefabs>().get(n.prefab_id)?.fields.base.lock.clone()
}

/// `ServerInit` of a lock no deployer attached (`entity.spawn`): its state with no owner and,
/// for a key lock, `keyCode` 0 (`OnDeployed` never ran). A restored lock loads its state from
/// its record (`lock_save::load`) and keeps its flags there.
pub fn server_init(world: &mut World, e: Entity) {
    if world.get::<LockState>(e).is_some() || fields(world, e).is_none() {
        return;
    }
    let Some(n) = world.get::<Networkable>(e) else { return };
    let key = world.resource::<Prefabs>().get(n.prefab_id).is_some_and(|p| p.is("KeyLock"));
    if let Some(r) = world.get::<crate::entity::saved::Restored>(e) {
        let s = super::lock_save::load(&r.0, key);
        world.entity_mut(e).insert(s);
        return;
    }
    let kind = if key { Kind::Key(Default::default()) } else { Kind::Code(Box::<Code>::default()) };
    world.entity_mut(e).insert(LockState { owner: 0, skin: 0, kind });
    if world.get::<crate::building::Placed>(e).is_none() && world.get::<flags::BaseFlags>(e).is_none() {
        world.entity_mut(e).insert(flags::BaseFlags::default());
    }
}

fn kind(world: &World, l: Entity) -> Option<Kind> {
    world.get::<LockState>(l).map(|s| s.kind.clone())
}

/// port: BaseLock.OnTryToOpen (CodeLock/KeyLock overrides) — CodeLock plays its effects.
#[crate::probe::hit]
pub fn on_try_to_open(world: &mut World, l: Entity, player: Entity) -> bool {
    let k = kind(world, l);
    if k.is_some()
        && let Some(answer) = crate::plugins::player_hooks::can_use_locked(world, l, player)
    {
        return answer;
    }
    match k {
        Some(Kind::Code(_)) => code_lock::on_try(world, l, player),
        Some(Kind::Key(_)) => {
            key_lock::has_lock_permission(world, l, player) || !is_locked(world, l)
        }
        None => !is_locked(world, l),
    }
}

/// port: BaseLock.OnTryToClose (overrides): CodeLock's equals its open check.
#[crate::probe::hit]
pub fn on_try_to_close(world: &mut World, l: Entity, player: Entity) -> bool {
    match kind(world, l) {
        None => true,
        Some(_) => on_try_to_open(world, l, player),
    }
}

/// port: BaseLock.GetPlayerLockPermission (CodeLock: no effects; KeyLock: `OnTryToOpen`).
#[crate::probe::hit]
pub fn get_player_lock_permission(world: &mut World, l: Entity, player: Entity) -> bool {
    match kind(world, l) {
        Some(Kind::Code(c)) => !is_locked(world, l) || c.is_authed(user(world, player)),
        _ => on_try_to_open(world, l, player),
    }
}

/// [`get_player_lock_permission`] of a locked lock, for a `Save`.
// TODO(exact): a key lock asks the plugins too (`can_use_locked`).
pub fn opens_locked(world: &World, l: Entity, player: Entity) -> bool {
    match world.get::<LockState>(l).map(|s| &s.kind) {
        Some(Kind::Code(c)) => c.is_authed(user(world, player)),
        Some(Kind::Key(_)) => key_lock::has_lock_permission(world, l, player),
        None => false,
    }
}

pub fn user(world: &World, player: Entity) -> u64 {
    world
        .get::<crate::entity::player::Player>(player)
        .map_or(0, |p| p.userid)
}

/// port: Door.GetPlayerLockPermission / StorageContainer's lock check — no lock: allowed.
#[crate::probe::hit]
pub fn entity_lock_permission(world: &mut World, e: Entity, player: Entity) -> bool {
    match slots::get_lock(world, e) {
        Some(l) => get_player_lock_permission(world, l, player),
        None => true,
    }
}

/// port: BuildingPrivlidge.CanAdministrate / StorageContainer.CanOpenLootPanel's lock part —
/// no lock, or its `OnTryToOpen`.
#[crate::probe::hit]
pub fn entity_can_open(world: &mut World, e: Entity, player: Entity) -> bool {
    match slots::get_lock(world, e) {
        Some(l) => on_try_to_open(world, l, player),
        None => true,
    }
}

/// Routes a lock RPC; `Ok(false)` when `target` is no lock or the RPC is not one of its own.
/// A read failure is the caller's "RPC Error in <name>" kick.
pub fn on_rpc(
    world: &mut World,
    player: Entity,
    target: Entity,
    msg: &RpcMessage,
) -> Result<bool, &'static str> {
    let Some(k) = kind(world, target) else {
        return Ok(false);
    };
    let name = match (&k, msg.name_id) {
        (_, RPC_TAKE_LOCK) => "RPC_TakeLock",
        (Kind::Code(_), id) => match code_lock::rpc_name(id) {
            Some(n) => n,
            None => return Ok(false),
        },
        (Kind::Key(_), id) => match key_lock::rpc_name(id) {
            Some(n) => n,
            None => return Ok(false),
        },
    };
    let guard = crate::rpc_surface::Guard::MaxDistance { max: 3.0, check_parent: true };
    if !crate::rpc_surface::guards::test(world, player, target, msg.name_id, guard) {
        use crate::entity::bounds::{distance, eyes_position};
        let eyes = eyes_position(world, player);
        let parent = slots::parent_of(world, target).map(|p| distance(world, p, eyes));
        tracing::debug!(target: "rsf_server::validate",
            "{name}: MaxDistance(3, CheckParent) (eyes {eyes:?}, lock {}, parent {parent:?})",
            distance(world, target, eyes));
        return Ok(true);
    }
    match (k, msg.name_id) {
        (_, RPC_TAKE_LOCK) => take_lock(world, player, target),
        (Kind::Code(_), id) => code_lock::on_rpc(world, player, target, id, &msg.args)
            .map_err(|_| name)?,
        (Kind::Key(_), id) => key_lock::on_rpc(world, player, target, id),
    }
    Ok(true)
}

/// port: BaseLock.RPC_TakeLock — `CanInteract`, `CanRemove`, unlocked: the lock's item (with
/// its skin) given, the parent's slot cleared, `Kill()`.
#[crate::probe::hit]
fn take_lock(world: &mut World, player: Entity, l: Entity) {
    let Some(f) = fields(world, l) else {
        return;
    };
    if !crate::loot::pickup::can_interact(world, player)
        || !f.can_remove
        || crate::deployable::small::legacy_shelter::cannot_remove(world, l)
        || is_locked(world, l)
        || crate::plugins::world_hooks::can_pickup_lock(world, player, l)
    {
        return;
    }
    let item = f
        .item_type
        .as_deref()
        .and_then(|n| world.resource::<ItemDefinitions>().by_name(n).map(|d| d.itemid))
        .and_then(|id| create(world, id, 1));
    if let Some(mut item) = item {
        item.skin = world.get::<LockState>(l).map_or(0, |s| s.skin);
        give_item(world, player, item, GiveReason::Generic);
    }
    detach(world, l);
    kill::kill(world, l);
}

/// The parent's lock slot cleared, if it is this lock.
pub fn detach(world: &mut World, l: Entity) {
    let Some(id) = world.get::<Networkable>(l).map(|n| n.id) else {
        return;
    };
    if let Some(p) = slots::parent_of(world, l)
        && slots::get_slot(world, p, slots::LOCK)
            .and_then(|e| world.get::<Networkable>(e).map(|n| n.id))
            == Some(id)
    {
        slots::set_slot(world, p, slots::LOCK, None);
    }
}

/// port: CodeLock.DoEffect — `Effect.server.Run(effect, this, 0, zero, forward)`.
#[crate::probe::hit]
pub fn effect(world: &mut World, l: Entity, path: Option<&str>) {
    if let Some(p) = path {
        let (zero, fwd) = (rsf_physics::Vec3::ZERO, rsf_physics::v3(0.0, 0.0, 1.0));
        crate::combat::effects::run_on(world, p, l, 0, zero, fwd, 0, 0);
    }
}
