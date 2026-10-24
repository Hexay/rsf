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
use crate::entity::{Networkable, rpc};
use crate::net::{ConnId, Outbox, Priority, SendInfo, SendMethod, encode};
use crate::sim::SimTime;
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
/// within `max_distance` outside the group.
pub fn signal_broadcast_with_fallback(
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
        match index.get(c) {
            Some(&viewer) if should_network_to(world, e, viewer) => signal_to.push(*c),
            Some(_) => effect_to.push(*c),
            None => {}
        }
    }
    let at = world_position(world, e);
    if max_distance > 0.0 {
        let mut near: Vec<(u64, ConnId)> = world
            .query::<(&Networkable, &Player, &crate::entity::Transform)>()
            .iter(world)
            .filter_map(|(n, p, t)| {
                let d = crate::entity::tick_history::magnitude(PVec3::from(t.position) - at);
                p.owner
                    .filter(|c| d <= max_distance && !subs.contains(c))
                    .map(|c| (n.id.0, c))
            })
            .collect();
        near.sort_unstable();
        effect_to.extend(near.into_iter().map(|(_, c)| c));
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

/// port: Effect.server.Run(string,Vector3,Vector3,Connection,bool,List) with targets — a
/// generic effect at `at` facing up, to `to` only.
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
pub fn projectile_effect(
    world: &mut World,
    weapon: Option<Entity>,
    path: &str,
    pos: PVec3,
    velocity: PVec3,
    seed: i32,
    source: u64,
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
        scale: 1.0,
        source,
        source_entity: NetworkableId(id),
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

/// `BasePlayer.State.unHostileTimestamp` (sim seconds).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Hostile {
    pub until: f32,
}

/// port: BasePlayer.MarkHostileFor → SetHostileDuration — `max(60, remaining)`, then
/// `SetHostileLength(duration)` to the player. No safe zones or hostile pauses yet.
pub fn mark_hostile_for(world: &mut World, player: Entity) {
    let now = world.resource::<SimTime>().seconds();
    let left = world.get::<Hostile>(player).map_or(0.0, |h| h.until - now);
    let duration = HOSTILE_SECONDS.max(left).max(0.0);
    world.entity_mut(player).insert(Hostile {
        until: now + duration,
    });
    let (Some(conn), Some(id)) = (
        world.get::<Player>(player).and_then(|p| p.owner),
        world.get::<Networkable>(player).map(|n| n.id),
    ) else {
        return;
    };
    let name = world.resource::<StringPool>().get("SetHostileLength");
    let mut out = world.resource_mut::<Outbox>();
    rpc::client_rpc(&mut out, conn, id, name, duration.to_le_bytes().to_vec());
}

/// port: BaseEntity.SendNetworkUpdate_Flags — `EntityFlags` to the subscribers it networks to.
pub fn send_flags(world: &mut World, e: Entity, flags: i32) {
    let Some(net) = world.get::<Networkable>(e).cloned() else {
        return;
    };
    let Some(g) = net.group else { return };
    let index = world.resource::<SubscriberIndex>().0.clone();
    let to: Vec<ConnId> = world
        .resource::<Groups>()
        .subscribers(g)
        .iter()
        .copied()
        .filter(|c| {
            index
                .get(c)
                .is_some_and(|&v| should_network_to(world, e, v))
        })
        .collect();
    let msg = EntityFlags {
        id: net.id.0,
        flags,
    };
    if let Some(data) = encode(&msg) {
        world
            .resource_mut::<Outbox>()
            .broadcast(to, &data, SendInfo::RELIABLE);
    }
}
