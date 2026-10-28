//! Valid packets built from the server's own state, so a junk op before them cannot make them
//! invalid: a tick delta-encoded against the server's `lastReceivedTick` that stands still at
//! the player's server position.

use bevy_ecs::prelude::*;
use rsf_net::Tick;
use rsf_proto::generated::global::{InputMessage, ModelState, PlayerTick};
use rsf_proto::generated::unityengine::Vector3;
use rsf_server::entity::Transform;
use rsf_server::entity::groups::SubscriberIndex;
use rsf_server::entity::player::{Player, buttons};
use rsf_server::net::ConnId;

pub fn player(world: &World, conn: u64) -> Option<Entity> {
    world.resource::<SubscriberIndex>().0.get(&ConnId(conn)).copied()
}

/// The player exists and its snapshot is through (ticks before that are ignored).
pub fn loaded(world: &World, conn: u64) -> bool {
    player(world, conn)
        .and_then(|e| world.get::<Player>(e))
        .is_some_and(|p| !p.has(rsf_server::entity::player::flags::RECEIVING_SNAPSHOT))
}

pub fn awake(world: &World, conn: u64) -> bool {
    player(world, conn)
        .and_then(|e| world.get::<Player>(e))
        .is_some_and(|p| !p.has(rsf_server::entity::player::flags::SLEEPING))
}

fn finite(v: &Vector3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite() && v.x.abs() < 1e4 && v.y.abs() < 1e4 && v.z.abs() < 1e4
}

/// `None` without a player. `wake` presses JUMP (ends sleeping).
pub fn tick(world: &mut World, conn: u64, wake: bool) -> Option<Vec<u8>> {
    let e = player(world, conn)?;
    let pos = world.get::<Transform>(e)?.position;
    let p = world.get::<Player>(e)?;
    let base = p.ticks.baseline.clone();
    let mut t = base.clone();
    let at = Vector3 { x: pos.x, y: pos.y, z: pos.z };
    t.position = at.clone();
    t.eye_pos = Vector3 { y: pos.y + 1.5, ..at };
    let aim = t.input_state.as_ref().map(|i| i.aim_angles.clone()).filter(finite).unwrap_or_default();
    t.input_state = Some(Box::new(InputMessage {
        aim_angles: aim,
        buttons: if wake { buttons::JUMP } else { 0 },
        ..Default::default()
    }));
    t.model_state = Some(Box::new(ModelState { flags: 4, ..Default::default() }));
    t.parent_id = Default::default();
    t.delta_ms = 50;
    encode(&t, &base, p.last_tick_time.is_none())
}

/// Against the server's baseline; in full before the first tick, as the real client's first
/// tick is (a delta needs the previous nested messages: `DeltaPreviousMissing`).
pub fn encode(t: &PlayerTick, base: &PlayerTick, first: bool) -> Option<Vec<u8>> {
    Tick::encode(t, (!first).then_some(base)).ok()
}

/// Kills (`Die`) or wounds the connection's player, as damage would.
pub fn kill(world: &mut World, conn: u64, wounded: bool) {
    let Some(e) = player(world, conn) else { return };
    if wounded {
        rsf_server::combat::wounded::become_wounded(world, e, None);
    } else {
        rsf_server::combat::wounded::die(world, e, None);
    }
}
