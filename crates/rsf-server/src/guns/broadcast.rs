//! What a shot sends: the weapon's `Attack` signal (`SignalBroadcast` with a long-distance
//! fallback effect), the client-side projectile `Effect`, and the shooter's hostility.

use bevy_ecs::prelude::*;
use rsf_net::{Effect, EntityFlags, RpcMessage};
use rsf_physics::Vec3 as PVec3;
use rsf_proto::generated::global::{EffectData, NetworkableId};

use crate::entity::bounds::{eyes_position, position};
use crate::entity::groups::{Groups, SubscriberIndex};
use crate::entity::held::{Held, owner_player};
use crate::entity::player::Player;
use crate::entity::save::should_network_to;
use crate::entity::visibility::{NetworkRange, VisibilityGrid};
use crate::entity::Networkable;
use crate::net::{ConnId, Outbox, Priority, SendInfo, SendMethod, encode};
use crate::truth::StringPool;
use crate::world::WorldInfo;

/// `BaseEntity.Signal.Attack`.
pub const SIGNAL_ATTACK: i32 = 0;
/// `Effect.Type.Projectile`.
const EFFECT_PROJECTILE: u32 = 1;
/// `BasePlayer.MarkHostileFor`'s default.
const HOSTILE_SECONDS: f32 = 60.0;

fn v(p: PVec3) -> rsf_proto::generated::unityengine::Vector3 {
    rsf_proto::generated::unityengine::Vector3 {
        x: p.x,
        y: p.y,
        z: p.z,
    }
}

/// A held entity's world position: its owner's eyes (the hand bone is not modelled).
fn world_position(world: &World, e: Entity) -> PVec3 {
    match world.get::<Held>(e).and(owner_player(world, e)) {
        Some(p) => eyes_position(world, p),
        None => position(world, e).unwrap_or_default(),
    }
}

/// port: BaseEntity.SignalBroadcast(Signal,string,Connection,string,float) — with
/// `server.long_distance_sounds` (and no server occlusion): `SignalFromServerEx` to the group
/// subscribers it networks to, the fallback effect to the other subscribers and to players
/// within `max_distance` outside the group. Harmony patches on it run first (`plugins::route`).
#[crate::probe::hit]
pub fn signal_broadcast_with_fallback(
    world: &mut World,
    e: Entity,
    signal: i32,
    source: u64,
    fallback: Option<&str>,
    max_distance: f32,
) {
    if !crate::plugins::route::signal_broadcast(world, e, signal, source, fallback, max_distance) {
        signal_broadcast_unrouted(world, e, signal, source, fallback, max_distance);
    }
}

/// [`signal_broadcast_with_fallback`]'s body without Harmony routing.
pub fn signal_broadcast_unrouted(
    world: &mut World,
    e: Entity,
    signal: i32,
    source: u64,
    fallback: Option<&str>,
    max_distance: f32,
) {
    let Some(net) = world.get::<Networkable>(e).cloned() else {
        return;
    };
    let Some(g) = net.group else { return };
    let subs = world.resource::<Groups>().subscribers(g).to_vec();
    let index = world.resource::<SubscriberIndex>().0.clone();
    let (mut signal_to, mut effect_to) = (Vec::new(), Vec::new());
    for c in &subs {
        let Some(&viewer) = index.get(c) else { continue };
        if should_network_to(world, e, viewer) {
            signal_to.push(*c);
        } else if is_effect_visible_to(world, e, viewer) {
            effect_to.push(*c);
        }
    }
    let at = world_position(world, e);
    if max_distance > 0.0 {
        let mut near: Vec<(u64, ConnId, Entity)> = world
            .query::<(Entity, &Networkable, &Player, &crate::entity::Transform)>()
            .iter(world)
            .filter_map(|(viewer, n, p, t)| {
                let d = crate::entity::tick_history::magnitude(PVec3::from(t.position) - at);
                p.owner
                    .filter(|c| d <= max_distance && !subs.contains(c))
                    .map(|c| (n.id.0, c, viewer))
            })
            .collect();
        near.sort_unstable();
        effect_to.extend(near.into_iter().filter(|&(_, _, viewer)| is_effect_visible_to(world, e, viewer)).map(|(_, c, _)| c));
    }
    if !signal_to.is_empty() {
        let name = world.resource::<StringPool>().get("SignalFromServerEx");
        let mut args = signal.to_le_bytes().to_vec();
        args.extend(0u32.to_le_bytes());
        args.extend(source.to_le_bytes());
        let msg = RpcMessage {
            entity: net.id.0,
            name_id: name,
            args,
        };
        let info = SendInfo {
            method: SendMethod::Unreliable,
            priority: Priority::Immediate,
            channel: 0,
        };
        if let Some(data) = encode(&msg) {
            world
                .resource_mut::<Outbox>()
                .broadcast(signal_to, &data, info);
        }
    }
    if let (Some(fx), false) = (fallback, effect_to.is_empty()) {
        run_for(world, fx, at, source, effect_to);
    }
}

/// port: BaseEntity.IsEffectVisibleTo — an underground source's effect reaches underground players only.
#[crate::probe::hit]
fn is_effect_visible_to(world: &World, e: Entity, player: Entity) -> bool {
    !crate::entity::underground::is_underground(world, e, true) || crate::entity::underground::is_underground(world, player, true)
}

/// port: Effect.server.Run(string,Vector3,Vector3,Connection,bool,List,int,Effect.Type) with targets — a
/// generic effect at `at` facing up, to `to` only.
#[crate::probe::hit]
fn run_for(world: &mut World, path: &str, at: PVec3, source: u64, to: Vec<ConnId>) {
    let fx = EffectData {
        pooledstringid: world.resource::<StringPool>().get(path),
        origin: v(at),
        normal: v(PVec3::UP),
        source,
        ..Default::default()
    };
    if fx.pooledstringid == 0 {
        return tracing::debug!("String ID is 0 - unknown effect {path}");
    }
    if let Some(data) = encode(&Effect(fx)) {
        world
            .resource_mut::<Outbox>()
            .broadcast(to, &data, SendInfo::RELIABLE);
    }
}

/// port: BaseProjectile.CreateProjectileEffectClientside — a `Projectile` effect at the start
/// position carrying the velocity and seed, sourced from the weapon (`None`: BaseMelee.CLProject's
/// plain `Effect.Init`), to the Medium-range group of `pos`. Scale 1 (0 silenced; no weapon mods).
#[crate::probe::hit]
pub fn projectile_effect(
    world: &mut World,
    weapon: Option<Entity>,
    path: &str,
    pos: PVec3,
    velocity: PVec3,
    seed: i32,
    source: u64,
) {
    send_projectile_effect(world, weapon, path, pos, velocity, seed, source, 1.0, 0.0);
}

/// port: BaseProjectile.CreateProjectileEffectClientside as `ServerUse` calls it
/// (`forceClientsideEffects`: scale 2, no source connection, the last hit's distance).
#[crate::probe::hit]
pub fn forced_projectile_effect(world: &mut World, weapon: Entity, path: &str, pos: PVec3, velocity: PVec3, seed: i32, distance: f32) {
    send_projectile_effect(world, Some(weapon), path, pos, velocity, seed, 0, 2.0, distance);
}

#[allow(clippy::too_many_arguments)]
fn send_projectile_effect(
    world: &mut World,
    weapon: Option<Entity>,
    path: &str,
    pos: PVec3,
    velocity: PVec3,
    seed: i32,
    source: u64,
    scale: f32,
    distance_override: f32,
) {
    let id = weapon
        .and_then(|w| world.get::<Networkable>(w))
        .map_or(0, |n| n.id.0);
    let fx = EffectData {
        r#type: EFFECT_PROJECTILE,
        pooledstringid: world.resource::<StringPool>().get(path),
        number: seed,
        origin: v(pos),
        normal: v(velocity),
        scale,
        source,
        source_entity: NetworkableId(id),
        distance_override,
        ..Default::default()
    };
    if fx.pooledstringid == 0 {
        return tracing::debug!("String ID is 0 - unknown effect {path}");
    }
    let terrain = world.resource::<WorldInfo>().height.height(pos.x, pos.z);
    let g = world.resource::<VisibilityGrid>().group_id(
        crate::math::Vec3::new(pos.x, pos.y, pos.z),
        terrain,
        NetworkRange::Medium,
    );
    let subs = world.resource::<Groups>().subscribers(g).to_vec();
    if let Some(data) = encode(&Effect(fx)) {
        world
            .resource_mut::<Outbox>()
            .broadcast(subs, &data, SendInfo::RELIABLE);
    }
}

/// The shooter's `MarkHostileFor()` (combat::state::mark_hostile_for).
pub fn mark_hostile_for(world: &mut World, player: Entity) {
    crate::combat::state::mark_hostile_for(world, player, HOSTILE_SECONDS);
}

/// port: BaseEntity.SendNetworkUpdate_Flags — `EntityFlags` to the subscribers it networks to.
#[crate::probe::hit]
pub fn send_flags(world: &mut World, e: Entity, flags: i32) {
    if crate::entity::networkable_port::is_destroyed(world, e) || !crate::entity::networkable_port::is_fully_spawned(world, e) {
        return;
    }
    let Some(net) = world.get::<Networkable>(e).cloned() else {
        return;
    };
    crate::entity::rust_log::log_entry(world, e, crate::entity::rust_log::EntryType::Network, 3, &|| "SendNetworkUpdate_Flags".into());
    let Some(g) = net.group else { return };
    let index = world.resource::<SubscriberIndex>().0.clone();
    let subs = world.resource::<Groups>().subscribers(g).to_vec();
    let to: Vec<ConnId> = subs.into_iter().filter(|c| index.get(c).is_some_and(|&v| should_network_to(world, e, v))).collect();    let msg = EntityFlags {
        id: net.id.0,
        flags,
    };
    if let Some(data) = encode(&msg) {
        world
            .resource_mut::<Outbox>()
            .broadcast(to, &data, SendInfo::RELIABLE);
    }
}
