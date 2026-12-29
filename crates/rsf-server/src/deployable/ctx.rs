//! What every deployable handler uses: the call, argument reads and writes, entity flags across
//! the components that hold them, network updates, client RPCs and delayed calls.

use bevy_ecs::prelude::*;
use rsf_net::NetReader;

use super::Timer;
use crate::entity::held::Held;
use crate::entity::invoke::Invoke;
use crate::entity::player::Player;
use crate::entity::rpc_server::RpcError;
use crate::entity::{NetworkDirty, Networkable};
use crate::net::{ConnId, Outbox};
use crate::truth::{PrefabInfo, Prefabs, StringPool};

/// One client call that passed its guards.
pub struct Rpc<'a> {
    pub player: Entity,
    pub target: Entity,
    /// `Class.Method` of the declaration it dispatched to.
    pub key: &'static str,
    pub args: &'a [u8],
}

impl<'a> Rpc<'a> {
    pub fn read(&self) -> NetReader<'a> {
        NetReader::new(self.args)
    }

    /// The generated handler's "RPC Error in <name>" kick.
    pub fn err(&self) -> RpcError {
        RpcError::InHandler(self.key.rsplit('.').next().unwrap_or(self.key))
    }

    /// A rejected call: logged where replays look for our first reason.
    pub fn reject(&self, why: &str) {
        tracing::debug!(target: "rsf_server::validate", "{}: {why}", self.key);
    }
}

/// Reads with the handler's kick on a short message.
pub trait ReadOr<T> {
    fn or_kick(self, rpc: &Rpc) -> Result<T, RpcError>;
}

impl<T> ReadOr<T> for rsf_net::NetResult<T> {
    fn or_kick(self, rpc: &Rpc) -> Result<T, RpcError> {
        self.map_err(|_| rpc.err())
    }
}

/// `NetWrite` of ClientRPC arguments.
#[derive(Default)]
pub struct Args(pub Vec<u8>);

impl Args {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn i32(mut self, v: i32) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    pub fn u32(mut self, v: u32) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    pub fn u64(mut self, v: u64) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    pub fn f32(mut self, v: f32) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    pub fn bool(mut self, v: bool) -> Self {
        self.0.push(u8::from(v));
        self
    }
    pub fn string(mut self, s: &str) -> Self {
        self.0.extend((s.len() as u32).to_le_bytes());
        self.0.extend(s.as_bytes());
        self
    }
    pub fn bytes(mut self, b: &[u8]) -> Self {
        self.0.extend((b.len() as u32).to_le_bytes());
        self.0.extend(b);
        self
    }
    pub fn vec3(mut self, v: [f32; 3]) -> Self {
        for f in v {
            self.0.extend(f.to_le_bytes());
        }
        self
    }
}

pub fn prefab(world: &World, e: Entity) -> Option<&PrefabInfo> {
    let id = world.get::<Networkable>(e)?.prefab_id;
    world.resource::<Prefabs>().get(id)
}

/// The root-relative position of the Transform/Component `e`'s prefab references in `field`
/// (fieldposes.json); `None`: no such field, a null reference, or no fieldposes.json.
pub fn field_point(world: &World, e: Entity, field: &str) -> Option<rsf_physics::Vec3> {
    let id = world.get::<Networkable>(e)?.prefab_id;
    Some(world.resource::<Prefabs>().field_poses.get(id, field)?.position)
}

/// World position and rotation of the Transform `e`'s prefab references in `field`.
pub fn field_world_pose(world: &World, e: Entity, field: &str) -> Option<(rsf_physics::Vec3, rsf_physics::Quat)> {
    use crate::math::unity::transform::{Local, transform_point};
    let at = world.resource::<Prefabs>().field_poses.get(prefab(world, e)?.id, field)?;
    let mut chain = crate::vehicle::ballista::pose::entity_chain(world, e);
    chain.push(Local { position: at.position, rotation: at.rotation, scale: at.lossy_scale });
    let turn = crate::entity::bounds::world_frame(world, e).1.mul_native(at.rotation);
    Some((transform_point(&chain, rsf_physics::Vec3::ZERO), turn))
}

/// `e is T` for the C# class `T`.
pub fn is(world: &World, e: Entity, class: &str) -> bool {
    prefab(world, e).is_some_and(|p| p.is(class))
}

pub fn net_id(world: &World, e: Entity) -> u64 {
    world.get::<Networkable>(e).map_or(0, |n| n.id.0)
}

pub fn userid(world: &World, player: Entity) -> u64 {
    world.get::<Player>(player).map_or(0, |p| p.userid)
}

pub fn conn(world: &World, player: Entity) -> Option<ConnId> {
    world.get::<Player>(player).and_then(|p| p.owner)
}

pub fn now(world: &World) -> f32 {
    world.resource::<crate::sim::SimTime>().seconds()
}

/// `BaseEntity.flags`, wherever the entity keeps them.
pub fn flags(world: &World, e: Entity) -> i32 {
    if let Some(h) = world.get::<Held>(e) {
        return h.flags;
    }
    crate::base::flags::get(world, e)
}

/// What [`flags`] reads, as query data (`base::flags::Parts`).
pub type FlagParts = (Option<&'static Held>, crate::base::flags::Parts);

/// [`flags`] from its [`FlagParts`].
pub fn flags_of((held, parts): bevy_ecs::query::QueryItem<'_, '_, FlagParts>) -> i32 {
    held.map_or_else(|| crate::base::flags::of(parts), |h| h.flags)
}

pub fn has(world: &World, e: Entity, flag: i32) -> bool {
    flags(world, e) & flag != 0
}

/// An entity with nowhere to keep flags gets `BaseFlags`.
fn ensure_flags(world: &mut World, e: Entity) {
    let placed = world.get::<crate::building::Placed>(e).is_some()
        || world.get::<crate::base::flags::BaseFlags>(e).is_some()
        || world.get::<crate::entity::saved::Restored>(e).is_some();
    if !placed {
        world.entity_mut(e).insert(crate::base::flags::BaseFlags::default());
    }
}

/// `SetFlag(flag, on, networkupdate: false)`; `true` when it changed.
pub fn set_local(world: &mut World, e: Entity, flag: i32, on: bool) -> bool {
    if let Some(mut h) = world.get_mut::<Held>(e) {
        let new = if on { h.flags | flag } else { h.flags & !flag };
        let changed = new != h.flags;
        h.flags = new;
        return changed;
    }
    ensure_flags(world, e);
    crate::base::flags::set_local(world, e, flag, on)
}

/// All of `e`'s flags at once (`base::flags::replace_local`).
pub fn replace_local(world: &mut World, e: Entity, new: i32) {
    if let Some(mut h) = world.get_mut::<Held>(e) {
        h.flags = new;
        return;
    }
    ensure_flags(world, e);
    crate::base::flags::replace_local(world, e, new);
}

/// `SetFlag(flag, on)` (`FlagsUpdateMode.SendNetworkUpdate`).
pub fn set(world: &mut World, e: Entity, flag: i32, on: bool) {
    if set_local(world, e, flag, on) {
        update(world, e);
    }
}

/// `SendNetworkUpdate()`: queued for each viewer's next update.
pub fn update(world: &mut World, e: Entity) {
    world.entity_mut(e).insert(NetworkDirty);
}

/// `SendNetworkUpdateImmediate()`.
pub fn update_now(world: &mut World, e: Entity) {
    crate::entity::network::send_network_update_immediate(world, e);
}

pub fn pooled(world: &World, name: &str) -> u32 {
    world.resource::<StringPool>().get(name)
}

/// `ClientRPC(RpcTarget.Player(name, player), …)`.
pub fn rpc_player(world: &mut World, e: Entity, player: Entity, name: &str, args: Args) {
    let Some(c) = conn(world, player) else { return };
    let (id, name_id) = (net_id(world, e), pooled(world, name));
    let mut out = world.resource_mut::<Outbox>();
    crate::entity::rpc::client_rpc(&mut out, c, crate::entity::NetId(id), name_id, args.0);
}

/// `ClientRPC(RpcTarget.NetworkGroup(name), …)`.
pub fn rpc_group(world: &mut World, e: Entity, name: &str, args: Args) {
    let name_id = pooled(world, name);
    crate::entity::rpc::rpc_to_group(world, e, name_id, args.0);
}

/// `Invoke(action, delay)` (a pending one of the same kind is replaced).
pub fn invoke(world: &mut World, e: Entity, timer: Timer, delay: f32) {
    crate::entity::invoke_lockstep::invoke(world, e, Invoke::Deployable(timer), delay);
}

/// `InvokeRepeating(action, delay, repeat)`; the timer's run calls [`rearm`].
pub fn invoke_repeating(world: &mut World, e: Entity, timer: Timer, delay: f32, repeat: f32) {
    crate::entity::invoke_lockstep::invoke_repeating(world, e, Invoke::Deployable(timer), delay, repeat);
}

pub fn rearm(world: &mut World, e: Entity, timer: Timer, repeat: f32) {
    crate::entity::invoke_lockstep::rearm(world, e, Invoke::Deployable(timer), repeat);
}

pub fn invoke_randomized(world: &mut World, e: Entity, timer: Timer, delay: f32, repeat: f32, random: f32) {
    crate::entity::invoke_lockstep::invoke_randomized(world, e, Invoke::Deployable(timer), delay, repeat, random);
}

pub fn rearm_randomized(world: &mut World, e: Entity, timer: Timer, repeat: f32, jitter: (&str, f32)) {
    crate::entity::invoke_lockstep::rearm_randomized(world, e, Invoke::Deployable(timer), repeat, jitter);
}

pub fn cancel(world: &mut World, e: Entity, timer: Timer) {
    crate::entity::invoke_lockstep::cancel(world, e, Invoke::Deployable(timer));
}

pub fn is_invoking(world: &World, e: Entity, timer: Timer) -> bool {
    crate::entity::invoke_lockstep::pending(world, e, Invoke::Deployable(timer))
}

/// `BasePlayer.ShowToast(style, phrase)`.
pub fn toast(world: &mut World, player: Entity, style: i32, token: &str, english: &str) {
    crate::base::toast(world, player, style, (token, english));
}

/// port: BasePlayer.ShowBlockedByEntityToast
#[crate::probe::hit]
pub fn blocked_by_entity_toast(world: &mut World, player: Entity, by: Entity, fallback: (&str, &str)) {
    let args = Args::new().u64(net_id(world, by)).string(fallback.0).string(fallback.1);
    rpc_player(world, player, player, "CLIENT_ShowBlockedByToast", args);
}
