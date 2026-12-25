//! `Shield` on the worn shield's held entity: the block the owner asks for (`ServerToggleBlock`), its
//! power (`ShieldBlockTick`, every frame while blocking or recharging), the hits it takes and its
//! per-tick pose. In hand or on the back: `HeldEntity.UpdateShieldState` (`holster::update_shield_state`).

use bevy_ecs::prelude::*;
use rsf_net::NetReader;
use rsf_proto::generated::unityengine::Vector3;

use super::held::{Held, entity_flags, owner_item_lose_condition};
use super::held_port::{get_owner_player, held_has_flag as has_flag, is_shield};
use super::holster::update_shield_state;
use super::invoke::{Invoke, Invokes};
use super::invoke_lockstep::{cancel, invoke_repeating, pending, rearm};
use super::player::Player;
use super::player_held::get_held_entity;
use super::rpc_server::RpcError;
use super::{Networkable, Transform};
use crate::base::flags::{BROKEN, RESERVED6};
use crate::combat::hit::HitInfo;
use crate::deployable::ctx::{self, Args};
use crate::deployable::small::misc_port::{shield_on_flags_changed, shield_set_held};
use crate::determinism::start;
use crate::math::unity::{euler, euler_angles, lerp_v};
use crate::math::{Vec3, mathf};
use crate::truth::shield::ShieldFields;
use crate::truth::{Prefabs, Protections};

/// `Shield.ShieldBlockTick`, `InvokeRepeating(…, 0f, 0f)`: every frame.
pub const BLOCK_TICK: &str = "Shield.ShieldBlockTick";
/// `ModelState.Flag.Blocking`.
pub(crate) const MODEL_BLOCKING: i32 = 0x10000;

const MAX_LOCAL_POSITION: Vec3 = Vec3 { x: 0.39, y: 1.62, z: 0.41 };
const MIN_LOCAL_POSITION: Vec3 = Vec3 { x: -0.66, y: 0.66, z: -0.44 };
const MAX_LOCAL_ROTATION: Vec3 = Vec3 { x: 360.0, y: 360.0, z: 360.0 };
const MIN_LOCAL_ROTATION: Vec3 = Vec3 { x: 2.5, y: 2.14, z: 0.04 };

/// Shield's server fields; a `TimeSince` is the `Time.time` it was set at (default 0, as C#'s).
#[derive(Component, Debug, Clone, Default)]
pub struct Shield {
    /// `serverWantsBlock`
    wants_block: bool,
    /// `serverSideShieldBlockStarted`
    block_started: f32,
    /// `serverSideBlockPower`
    block_power: f32,
    /// `lastBlockTime` (`realtimeSinceStartup`)
    last_block_time: f32,
    /// `lastLocalPlayerUpdateTick`
    last_player_update: f32,
    /// `tickingHeldEntity`
    ticking_held: Option<Entity>,
    /// `lastAppliedShieldOnBack`
    applied_on_back: bool,
    /// `timeSinceShieldOnBackChanged`
    on_back_changed: f32,
}

fn fields(world: &World, e: Entity) -> Option<ShieldFields> {
    let id = world.get::<Networkable>(e)?.prefab_id;
    world.resource::<Prefabs>().get(id)?.fields.shield.clone()
}

/// A shield's state, where it is spawned or loaded. Gotcha: `Invokes` comes along, so no later insert
/// moves the archetype.
pub fn server_init(world: &mut World, e: Entity) {
    if fields(world, e).is_some() {
        world.entity_mut(e).insert((Shield::default(), Invokes::default()));
    }
}

/// port: Shield.IsBlocking
#[crate::probe::hit]
pub fn is_blocking(world: &World, e: Entity) -> bool {
    has_flag(world, e, RESERVED6)
}

/// A `StartSetFlags(SendNetworkUpdate)` scope over one flag.
fn set_flag(world: &mut World, e: Entity, flag: i32, on: bool) {
    let Some(old) = world.get::<Held>(e).map(|h| h.flags) else { return };
    if ctx::set_local(world, e, flag, on) {
        let next = world.get::<Held>(e).map_or(old, |h| h.flags);
        on_flags_changed(world, e, old, next);
        ctx::update(world, e);
    }
}

/// `Shield.OnFlagsChanged`'s effects on the world; nothing for another entity.
/// TODO(exact): the two colliders (held entities have none here).
pub fn on_flags_changed(world: &mut World, e: Entity, old: i32, next: i32) {
    if old == next || world.get::<Shield>(e).is_none() {
        return;
    }
    let r = shield_on_flags_changed(old, next);
    if r.broken_toggled {
        let Some(owner) = get_owner_player(world, e) else { return };
        let held = get_held_entity(world, owner);
        if let Some(held) = held {
            update_shield_state(world, held, true);
        }
        if next & BROKEN != 0 {
            destroy_shield(world, e);
            if let Some(held) = held {
                update_shield_state(world, held, false);
            }
        }
    } else if r.lowered {
        set_flag(world, e, RESERVED6, false);
        if let Some(mut s) = world.get_mut::<Shield>(e) {
            s.wants_block = false;
        }
    }
}

/// port: Shield.DestroyShield — what sticks in it comes loose where it is, in the order it was added.
/// TODO(exact): a child's world pose is the one last written, not followed through the owner's movement.
#[crate::probe::hit]
fn destroy_shield(world: &mut World, e: Entity) {
    let kids = crate::children::parented_children(world, e);
    for c in crate::children::links::in_add_order(world, e, kids) {
        crate::children::parenting::set_parent(world, c, None, 0, true, false);
    }
}

/// `Shield.SetHeld` after the base's; nothing for another entity.
pub fn on_set_held(world: &mut World, e: Entity) {
    if !is_shield(world, e) {
        return;
    }
    let Some(owner) = get_owner_player(world, e) else { return };
    if let Some(mut p) = world.get_mut::<Player>(owner) {
        p.model_state.flags = shield_set_held(p.model_state.flags);
    }
}

/// port: Shield.ServerToggleBlock
#[crate::probe::hit]
pub fn server_toggle_block(world: &mut World, _player: Entity, e: Entity, args: &[u8]) -> Result<(), RpcError> {
    let wants = NetReader::new(args).bool()?;
    let Some(mut s) = world.get_mut::<Shield>(e) else { return Ok(()) };
    s.wants_block = wants;
    if !pending(world, e, Invoke::ShieldBlockTick) {
        invoke_repeating(world, e, Invoke::ShieldBlockTick, 0.0, 0.0);
    }
    Ok(())
}

/// The invoke's run: the tick, then ours' clock re-armed unless the tick cancelled it.
pub fn run_block_tick(world: &mut World, e: Entity) {
    if shield_block_tick(world, e) {
        rearm(world, e, Invoke::ShieldBlockTick, 0.0);
    } else {
        cancel(world, e, Invoke::ShieldBlockTick);
    }
}

/// port: Shield.ShieldBlockTick — `false`: `CancelInvoke`. TODO(exact): `InfiniteShieldBlock` (default off).
#[crate::probe::hit]
fn shield_block_tick(world: &mut World, e: Entity) -> bool {
    let (Some(f), Some(mut s)) = (fields(world, e), world.get::<Shield>(e).cloned()) else { return false };
    let Some(owner) = get_owner_player(world, e).filter(|&p| !has_flag(world, e, entity_flags::DISABLED) && !has_flag(world, p, entity_flags::DISABLED)) else {
        return true;
    };
    let (now, real, dt) = (start::time(world), crate::sim::realtime(world), start::delta(world));
    let held = get_held_entity(world, owner);
    if held != s.ticking_held {
        s.ticking_held = held;
        s.block_power = 0.0;
    }
    let was = is_blocking(world, e);
    let mut blocking = was;
    if s.wants_block {
        if !blocking && s.block_power < f.max_block_time - f.min_block_time {
            s.block_started = now;
            blocking = true;
        }
    } else if blocking && now - s.block_started > f.min_block_time {
        blocking = false;
    }
    if let Some(mut p) = world.get_mut::<Player>(owner) {
        let m = p.model_state.flags;
        p.model_state.flags = if blocking { m | MODEL_BLOCKING } else { m & !MODEL_BLOCKING };
    }
    if blocking {
        s.last_block_time = real;
    }
    let target = if blocking {
        f.max_block_time
    } else if real >= s.last_block_time + f.charge_delay {
        0.0
    } else {
        s.block_power
    };
    s.block_power = mathf::move_towards(s.block_power, target, dt);
    if now - s.last_player_update > 0.5 {
        send_power(world, e, owner, s.block_power / f.max_block_time);
        s.last_player_update = now;
    }
    if blocking && s.block_power >= f.max_block_time {
        blocking = false;
    }
    let more = blocking || s.block_power > 0.0;
    if let Some(mut c) = world.get_mut::<Shield>(e) {
        *c = s;
    }
    if blocking != was {
        set_flag(world, e, RESERVED6, blocking);
    }
    more
}

fn send_power(world: &mut World, e: Entity, owner: Entity, power: f32) {
    ctx::rpc_player(world, e, owner, "ClientUpdateShieldPowerTime", Args::default().f32(power));
}

/// port: Shield.OnAttacked
/// port: Shield.ServerSideAttack — the hit costs block power; the owner takes what `Protection` and the
/// mitigation leave, the item loses the mitigated rest.
/// TODO(exact): after a hit that kills the owner the item is in the corpse and keeps its condition here.
#[crate::probe::hit]
pub fn on_attacked(world: &mut World, e: Entity, info: &mut HitInfo) {
    let Some(f) = fields(world, e) else { return };
    let owner = get_owner_player(world, e);
    if let Some(owner) = owner.filter(|_| is_blocking(world, e))
        && let Some(mut s) = world.get_mut::<Shield>(e)
    {
        s.block_power = mathf::clamp(s.block_power + info.damage_types.total() / f.damage_to_lose_one_second, 0.0, f.max_block_time);
        let power = s.block_power / f.max_block_time;
        send_power(world, e, owner, power);
    }
    if has_item(world, e) {
        if let Some(p) = f.protection.as_deref().and_then(|n| world.resource::<Protections>().get(n)).copied() {
            crate::combat::protection::scale(&p.0, info);
        }
        info.hit_bone = 0;
        let before = info.damage_types.total();
        info.damage_types.scale_all(mathf::clamp01(1.0 - f.damage_mitigation_factor));
        let amount = before - info.damage_types.total();
        if let Some(owner) = owner {
            crate::melee::on_attacked(world, owner, info);
        }
        lose_condition(world, e, amount);
    }
    if owner.is_some() {
        let melee = info.weapon.is_some_and(|w| ctx::is(world, w, "BaseMelee"));
        let by = info.initiator.and_then(|i| world.get::<Player>(i)).map_or(0, |p| p.userid);
        ctx::rpc_group(world, e, "ClientShieldHit", Args::default().bool(melee).u64(by));
    }
}

fn item(world: &World, e: Entity) -> Option<&crate::item::Item> {
    let uid = world.get::<Held>(e)?.item_uid;
    let owner = super::held::owner_player(world, e)?;
    world.get::<super::inventory::PlayerInventory>(owner)?.containers.item(uid)
}

/// `GetItem() != null`.
fn has_item(world: &World, e: Entity) -> bool {
    item(world, e).is_some()
}

/// `Item.LoseCondition`, and `OnBroken`'s Broken flag. TODO(exact): OnBroken's break effect.
fn lose_condition(world: &mut World, e: Entity, amount: f32) {
    let was = item(world, e).is_none_or(crate::item::Item::is_broken);
    owner_item_lose_condition(world, e, amount);
    if !was && item(world, e).is_some_and(crate::item::Item::is_broken) {
        set_flag(world, e, BROKEN, true);
    }
}

/// port: Shield.ServerTick — the shield moves to or off the back as the client's setting asks (3 s
/// apart), and stands where the last tick's model state holds it, within the prefab's limits.
#[crate::probe::hit]
pub fn server_tick(world: &mut World, e: Entity, by_player: Entity) {
    if has_flag(world, e, entity_flags::DISABLED) || has_flag(world, by_player, entity_flags::DISABLED) {
        return;
    }
    let Some(f) = fields(world, e) else { return };
    let on_back = wants_on_back(world, by_player);
    let now = start::time(world);
    let Some(mut s) = world.get_mut::<Shield>(e) else { return };
    if on_back != s.applied_on_back && now - s.on_back_changed > f.on_back_toggle_cooldown {
        s.applied_on_back = on_back;
        s.on_back_changed = now;
        if let Some(held) = get_held_entity(world, by_player) {
            update_shield_state(world, held, true);
        }
    }
    let Some(m) = world.get::<Player>(by_player).map(|p| &p.model_state) else { return };
    let position = within(&m.local_shield_pos, MIN_LOCAL_POSITION, MAX_LOCAL_POSITION);
    let rotation = within(&m.local_shield_rot, MIN_LOCAL_ROTATION, MAX_LOCAL_ROTATION);
    if let Some(mut t) = world.get_mut::<Transform>(e) {
        t.position = position;
        t.rotation = euler_angles(euler(rotation.into())).into();
    }
}

/// port: BasePlayer.WantsShieldOnBack
#[crate::probe::hit]
pub fn wants_on_back(world: &World, player: Entity) -> bool {
    super::player_lookup::get_info_bool(world, player, "client.shieldonback", false)
}

fn within(v: &Vector3, min: Vec3, max: Vec3) -> Vec3 {
    let v = if v.x.is_finite() && v.y.is_finite() && v.z.is_finite() {
        Vec3::from_proto(v)
    } else {
        lerp_v(min.into(), max.into(), 0.5).into()
    };
    Vec3 { x: mathf::clamp(v.x, min.x, max.x), y: mathf::clamp(v.y, min.y, max.y), z: mathf::clamp(v.z, min.z, max.z) }
}
