//! `Effect.server.Run(…, broadcast: true)`: EffectNetwork.Send's broadcast branch — to every
//! subscriber of the global network group (explosions), not the position's group.

use bevy_ecs::prelude::*;
use rsf_net::Effect;
use rsf_physics::Vec3 as PVec3;
use rsf_proto::generated::global::EffectData;

use crate::entity::groups::Groups;
use crate::net::{Outbox, SendInfo, encode};
use crate::truth::StringPool;

/// `BaseNetworkable.GlobalNetworkGroup`.
const GLOBAL_GROUP: u32 = 0;

fn v(p: PVec3) -> rsf_proto::generated::unityengine::Vector3 {
    rsf_proto::generated::unityengine::Vector3 {
        x: p.x,
        y: p.y,
        z: p.z,
    }
}

/// port: Effect.server.Run(string,Vector3,Vector3,Connection,bool,List,int,Type) with
/// `broadcast` — no source connection.
#[crate::probe::hit]
pub fn run_broadcast(world: &mut World, path: &str, pos: PVec3, normal: PVec3) {
    let fx = EffectData {
        origin: v(pos),
        normal: v(normal),
        ..Default::default()
    };
    broadcast(world, path, fx);
}

/// port: Effect.server.Run(string,BaseEntity,uint,Vector3,Vector3,Connection,bool,List,int,Type) with
/// `broadcast`: on `entity` (bone 0) at its local `pos`.
#[crate::probe::hit]
pub fn run_broadcast_on(world: &mut World, path: &str, entity: Entity, pos: PVec3, normal: PVec3) {
    let Some(id) = world.get::<crate::entity::Networkable>(entity).map(|n| n.id.0) else { return };
    let fx = EffectData {
        origin: v(pos),
        normal: v(normal),
        entity: rsf_proto::generated::global::NetworkableId(id),
        ..Default::default()
    };
    broadcast(world, path, fx);
}

fn broadcast(world: &mut World, path: &str, mut fx: EffectData) {
    fx.pooledstringid = world.resource::<StringPool>().get(path);
    if fx.pooledstringid == 0 {
        return tracing::debug!("String ID is 0 - unknown effect {path}");
    }
    let subs = world.resource::<Groups>().subscribers(GLOBAL_GROUP).to_vec();
    if let Some(data) = encode(&Effect(fx)) {
        world
            .resource_mut::<Outbox>()
            .broadcast(subs, &data, SendInfo::RELIABLE);
    }
}
