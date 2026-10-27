//! Time of day and weather for a scene. Time: EnvSync's `environment.dateTime` (`TOD_Sky` clock,
//! `DateTime.ToBinary`) and `engineTime` (the clouds' scroll clock), re-sent as a snapshot
//! (EnvSync.Save writes it; vanilla every 5 s).
//! Weather: the `weather.*` replicated convars (ConVar.Weather, `[ReplicatedVar]`), changed and
//! broadcast as `ConsoleReplicatedVars` (ServerMgr.OnReplicatedVarChanged sends changed ones).

use bevy_ecs::prelude::*;
use fidelity::scenes::Scene;
use rsf_net::ConsoleReplicatedVars;

use crate::conn::replicated::ReplicatedVars;
use crate::entity::NetworkDirty;
use crate::entity::player::Player;
use crate::entity::save::PinnedEngineTime;
use crate::entity::saved::Restored;
use crate::net::{Outbox, SendInfo};

/// The restored EnvSync entity (net_env.prefab); absent without `+rsf.save`.
fn env_sync(world: &mut World) -> Option<Entity> {
    let mut q = world.query::<(Entity, &Restored)>();
    q.iter(world)
        .find(|(_, r)| r.0.environment.is_some())
        .map(|(e, _)| e)
}

/// Pins the scene's time and weather and sends both to every player.
pub fn apply_environment(world: &mut World, s: &Scene) {
    set_clock(world, s);
    set_weather(world, s);
}

fn set_clock(world: &mut World, s: &Scene) {
    let Some(e) = env_sync(world) else {
        tracing::warn!("director: no EnvSync entity (start with +rsf.save); time of day not set");
        return;
    };
    if let Some(mut r) = world.get_mut::<Restored>(e)
        && let Some(env) = r.0.environment.as_mut()
    {
        env.date_time = fidelity::clock::to_binary(s.date, s.time, env.date_time);
    }
    world
        .entity_mut(e)
        .insert((NetworkDirty, PinnedEngineTime(s.engine_time)));
}

/// Re-sends the EnvSync snapshot so clients snap back to the pinned time.
pub fn resend_clock(world: &mut World) {
    if let Some(e) = env_sync(world) {
        world.entity_mut(e).insert(NetworkDirty);
    }
}

/// Sets `weather.<key>` for every scene override and broadcasts the changed entries.
fn set_weather(world: &mut World, s: &Scene) {
    let mut changed = Vec::new();
    {
        let mut vars = world.resource_mut::<ReplicatedVars>();
        for (key, value) in &s.weather {
            let name = format!("weather.{key}");
            let value = value.to_string();
            match vars.0.iter_mut().find(|(k, _)| *k == name) {
                Some((_, v)) if *v == value => {}
                Some((_, v)) => {
                    v.clone_from(&value);
                    changed.push((name, value));
                }
                None => tracing::warn!("director: {name} is not a replicated convar; ignored"),
            }
        }
    }
    if changed.is_empty() {
        return;
    }
    tracing::info!("director: weather {changed:?}");
    let mut q = world.query::<&Player>();
    let conns: Vec<_> = q.iter(world).filter_map(|p| p.owner).collect();
    let msg = ConsoleReplicatedVars(changed);
    let mut out = world.resource_mut::<Outbox>();
    for c in conns {
        out.send_payload(c, &msg, SendInfo::RELIABLE);
    }
}
