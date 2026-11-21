//! Time of day and weather for a scene. Time: EnvSync's `environment.dateTime` (`TOD_Sky` clock,
//! `DateTime.ToBinary`) and `engineTime` (the clouds' scroll clock), re-sent as a snapshot
//! (EnvSync.Save writes it; vanilla every 5 s). The client eases toward a synced time unless it
//! is 60+ min off (`fidelity::client_clock`), so a scene's syncs are: a detour 70 min to the far side of
//! the scene's time from the last one sent (a snap; the margin covers the client's lead), the
//! scene's time (a second snap, exact), then the time minus the client's lead, which holds its
//! running clock still at the scene's time.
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

const DETOUR_SECONDS: f64 = 70.0 * 60.0;

/// The restored EnvSync entity (net_env.prefab); absent without `+rsf.save`.
fn env_sync(world: &mut World) -> Option<Entity> {
    let mut q = world.query::<(Entity, &Restored)>();
    q.iter(world)
        .find(|(_, r)| r.0.environment.is_some())
        .map(|(e, _)| e)
}

/// Sends the scene's first time sync and its weather to every player.
pub fn apply_environment(world: &mut World, s: &Scene) {
    send_clock(world, s, 0);
    set_weather(world, s);
}

/// The scene's `n`-th time sync (module docs).
pub fn send_clock(world: &mut World, s: &Scene, n: u32) {
    let Some(e) = env_sync(world) else {
        if n == 0 {
            tracing::warn!("director: no EnvSync entity (start with +rsf.save); time of day not set");
        }
        return;
    };
    if let Some(mut r) = world.get_mut::<Restored>(e)
        && let Some(env) = r.0.environment.as_mut()
    {
        use fidelity::client_clock::client_lead_seconds;
        use fidelity::clock::{add_seconds, seconds_between, to_binary};
        let at = to_binary(s.date, s.time, env.date_time);
        let lead = client_lead_seconds(s.time.into(), super::ENV_RESEND_SECONDS.into());
        env.date_time = match n {
            0 => add_seconds(at, -DETOUR_SECONDS.copysign(seconds_between(env.date_time, at))),
            1 => at,
            _ => add_seconds(at, -lead),
        };
    }
    let set = world.get::<Restored>(e).and_then(|r| r.0.environment.as_ref()).map(|env| env.date_time);
    if let (Some(set), Some(mut c)) = (set, world.get_resource_mut::<crate::metabolism::tod::TodClock>()) {
        c.set_binary(set);
    }
    world
        .entity_mut(e)
        .insert((NetworkDirty, PinnedEngineTime(s.engine_time)));
}

/// Sets `weather.<key>` for every scene override and broadcasts the changed entries.
fn set_weather(world: &mut World, s: &Scene) {
    let mut changed = Vec::new();
    {
        let mut vars = world.resource_mut::<ReplicatedVars>();
        for (key, value) in &s.weather {
            let name = format!("weather.{key}");
            let value = rsf_vectors::cs_format::single(*value);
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
