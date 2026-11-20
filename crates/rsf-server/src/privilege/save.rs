//! `BuildingPrivlidge.Save` (network form): upkeep period, protected minutes, cost fractions and
//! the viewer's auth state; the authorised list only for an authorised viewer.

use std::sync::atomic::{AtomicUsize, Ordering};

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{BuildingPrivilege, Entity as ProtoEntity, PlayerNameID};

use super::cupboard::Privilege;
use crate::config::ServerConfig;
use crate::entity::groups::SubscriberIndex;
use crate::entity::player::Player;
use crate::entity::save::SaveInfo;
use crate::sim::SimTime;

/// `Facepunch.Pool` of `PlayerNameID`: a fresh one has a null `username` (not written), a
/// pooled one `""` (`ResetToPool`), so only the users beyond the pool's size omit the field.
#[derive(Resource, Debug, Default)]
pub struct NameIdPool(pub AtomicUsize);

/// `Pool.Get<PlayerNameID>()` per user (`userid` set, `username` as the pool leaves it); the
/// pool then holds at least this many (the message goes back to it).
pub fn pooled_name_ids(world: &World, users: impl IntoIterator<Item = u64>) -> Vec<PlayerNameID> {
    let pool = world.get_resource::<NameIdPool>();
    let pooled = pool.map_or(0, |n| n.0.load(Ordering::Relaxed));
    let ids: Vec<PlayerNameID> = users.into_iter().enumerate().map(|(i, userid)| PlayerNameID { username: (i < pooled).then(String::new), userid }).collect();
    if let Some(n) = pool {
        n.0.fetch_max(ids.len(), Ordering::Relaxed);
    }
    ids
}

/// A loaded save's lists were pooled when vanilla wrote it: the pool holds at least that many.
pub fn prime_name_id_pool(world: &mut World, n: usize) {
    world.get_resource_or_init::<NameIdPool>().0.fetch_max(n, Ordering::Relaxed);
}

fn viewer_userid(world: &World, info: SaveInfo) -> u64 {
    world
        .resource::<SubscriberIndex>()
        .0
        .get(&info.for_connection)
        .and_then(|&p| world.get::<Player>(p))
        .map_or(0, |p| p.userid)
}

/// port: BuildingPrivlidge.Save (network branch; `GetOrUpdateProtectedMinutes` reads the cache
/// `refresh_protected_minutes` keeps). Called from `entity::save::save`.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(p) = world.get::<Privilege>(e) else {
        return;
    };
    let cv = &world.resource::<ServerConfig>().upkeep;
    let period = cv.period_minutes();
    let (period, minutes) = if cv.scale > 0.01 {
        (period / cv.scale, p.protected_minutes / cv.scale)
    } else {
        (period, p.protected_minutes)
    };
    let authed = p.is_authed(viewer_userid(world, info));
    let mut bp = BuildingPrivilege {
        upkeep_period_minutes: period,
        protected_minutes: minutes,
        cost_fraction: super::upkeep::cost_fraction(world, e, false),
        door_cost_fraction: super::upkeep::cost_fraction(world, e, true),
        client_authed: authed,
        client_any_authed: p.any_authed(),
        group_upkeep_multiplier: p.group_multiplier,
        group_auth_count: p.group_auth_count,
        ..Default::default()
    };
    if authed {
        bp.users = pooled_name_ids(world, p.authorized.iter());
    }
    msg.building_privilege = Some(Box::new(bp));
}

/// The protected-minutes cache as `Save`'s `GetOrUpdateProtectedMinutes` leaves it: recomputed
/// when due for the cupboards about to send an update. Runs before the Network schedule sends.
pub fn refresh_protected_minutes(world: &mut World) {
    world.get_resource_or_init::<NameIdPool>();
    let now = world.resource::<SimTime>().seconds();
    let due: Vec<Entity> = crate::entity::net_cached::with_query::<(Entity, &Privilege), With<crate::entity::NetworkDirty>, _>(world, |q, w| {
        q.iter(w).filter(|(_, p)| now >= p.next_protected_calc).map(|(e, _)| e).collect()
    });
    for e in due {
        super::upkeep::protected_minutes(world, e, true);
    }
}
