//! What a sprayed decal does once it is placed (`SprayCanSpray.OnDeployed`): it remembers who
//! sprayed it and when, and takes the sprayer's oldest away when there are too many.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Spray;

use super::Timer;
use crate::deployable::ctx;
use crate::entity::saved::Restored;
use crate::entity::{NetId, Networkable};

// TODO: the convars `global.MaxSpraysPerPlayer` and `global.SprayOutOfAuthMultiplier` (their defaults here).
const MAX_SPRAYS_PER_PLAYER: usize = 40;
const OUT_OF_AUTH_MULTIPLIER: f32 = 0.5;

/// `DateTime.UnixEpoch.Ticks`.
const UNIX_EPOCH_TICKS: i64 = 621_355_968_000_000_000;
const TICKS_PER_SECOND: i64 = 10_000_000;

/// `DateTime.Now.ToBinary()`: a local time's UTC ticks with the sign bit set.
// TODO(exact): whole seconds.
pub fn now_binary(world: &World) -> i64 {
    let unix = i64::from(crate::persist::epoch_now(world));
    (UNIX_EPOCH_TICKS + unix * TICKS_PER_SECOND) | i64::MIN
}

/// port: SprayCanSpray.OnDeployed — before `Spawn`, so the new decal is not in `AllSprays` yet.
#[crate::probe::hit]
pub fn on_deployed(world: &mut World, decal: Entity, player: Entity) {
    let user = world.get::<crate::entity::player::Player>(player).map_or(0, |p| p.userid);
    let timestamp = now_binary(world);
    if let Some(mut r) = world.get_mut::<Restored>(decal) {
        r.0.spray = Some(Box::new(Spray { sprayed_by: user, timestamp }));
    }
    if user != 0
        && let Some(oldest) = oldest_past_limit(world, decal, user)
    {
        crate::entity::kill::kill(world, oldest);
    }
    if !crate::privilege::lookup::is_building_authed(world, player) {
        ctx::invoke(world, decal, crate::deployable::Timer::Signs(Timer::SprayOutOfAuth), 1.0);
    }
    crate::io::splash_targets::register(world, decal);
}

/// `AllSprays` is in `ServerInit` order, the net ids'.
fn oldest_past_limit(world: &mut World, new: Entity, user: u64) -> Option<Entity> {
    let mut own: Vec<(NetId, i64, Entity)> = crate::entity::net_cached::with_query::<(Entity, &Networkable, &Restored), (), _>(world, |q, w| {
        q.iter(w)
            .filter(|&(e, ..)| e != new)
            .filter_map(|(e, n, r)| r.0.spray.as_ref().filter(|s| s.sprayed_by == user).map(|s| (n.id, s.timestamp, e)))
            .collect()
    });
    if own.len() < MAX_SPRAYS_PER_PLAYER {
        return None;
    }
    own.sort_unstable_by_key(|&(id, at, _)| (at, id));
    own.first().map(|&(.., e)| e)
}

/// port: SprayCanSpray.ApplyOutOfAuthConditionPenalty
#[crate::probe::hit]
pub fn out_of_auth_penalty(world: &mut World, decal: Entity) {
    let max = crate::combat::max_health::max_health(world, decal);
    crate::privilege::decay::hurt_decay(world, decal, max * (1.0 - OUT_OF_AUTH_MULTIPLIER), None, true);
}
