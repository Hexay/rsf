//! A window's mid-life brains. Vanilla saves no FSM state (a loaded animal starts over in
//! `WaitForNavmesh`), but a window opens on a running server: its animals are mid-roam, mid-idle.
//! With HerdTap's `gen2_state` records (each `SetState`, the pose and Random state before it),
//! ours re-enters each animal's last state before the start save as vanilla entered it: from that
//! pose, drawing from that Random state (roam destination, idle length, sleep chance), with the
//! FSM clock at the entry (the first tick's dt takes the elapsed time off a montage loop); then
//! the agent returns to the saved pose and re-paths to the same destination. Unrecorded animals
//! start fresh. docs/server/AI.md § Mid-life restore.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_ai::fsm::Fsm;

use super::host::Host;
use crate::clocks::pins::Tick;
use crate::rand::UnityRandom;

/// Per net id, the animal's last recorded state entry at or before the start save.
#[derive(Resource, Default)]
pub struct Pending(HashMap<u64, Tick>);

fn bits(a: [u32; 3]) -> [f32; 3] {
    a.map(f32::from_bits)
}

/// Startup: the entries the save's time already passed (later ones are vanilla's own decisions).
pub fn install(world: &mut World) {
    let loaded = world.get_resource::<crate::persist::clocks::LoadedAt>().map(|l| l.time);
    let Some((loaded, mut pins)) = loaded.zip(world.get_resource_mut::<crate::gather::pins::SpawnPins>()) else { return };
    let mut out = HashMap::new();
    for (k, q) in &mut pins.clocks.gen2_state {
        let (Ok(id), Some(last)) = (k.parse::<u64>(), q.iter().rfind(|t| t.tt.is_some_and(|tt| f32::from_bits(tt) <= loaded))) else { continue };
        out.insert(id, last.clone());
    }
    tracing::info!("ai restore: {} animals' states before the save", out.len());
    world.insert_resource(Pending(out));
}

/// Animal `uid`'s entry, once.
pub fn take(world: &mut World, uid: u64) -> Option<Tick> {
    world.get_resource_mut::<Pending>()?.0.remove(&uid)
}

/// port: Rust.Ai.Gen2.FSMComponent.SetState (vanilla's entry of `rec.state`, replayed)
#[crate::probe::hit]
pub(super) fn enter(fsm: &mut Fsm<Host>, h: &mut Host, rec: &Tick) {
    let (Some(name), Some(s0), Some(tt), Some(pos)) = (rec.state.as_deref(), rec.s0, rec.tt, rec.pos) else { return };
    if name == "Dead" {
        return;
    }
    let Some(id) = fsm.find(name) else { return tracing::warn!("ai restore: no state {name}") };
    let entered = f64::from(f32::from_bits(tt));
    let saved = h.parts.agent.as_ref().map(|a| a.position);
    if let (Some(a), Some(nav)) = (&mut h.parts.agent, &h.nav) {
        a.warp(nav, bits(pos));
        if let Some(r) = rec.rot {
            let e = bits(r);
            let q = crate::math::unity::euler(rsf_physics::v3(e[0], e[1], e[2]));
            a.rotation = [q.x, q.y, q.z, q.w];
        }
    }
    let now = std::mem::replace(&mut h.now, entered);
    h.forced = Some(UnityRandom::from_state(s0));
    fsm.set_state(h, id, (), None);
    h.forced = None;
    h.now = now;
    fsm.last_tick = Some(entered);
    fsm.next_refresh = entered;
    let (Some(a), Some(nav), Some(p)) = (&mut h.parts.agent, &h.nav, saved) else { return };
    let dest = a.following.then(|| a.destination());
    a.warp(nav, p);
    if let Some(d) = dest {
        a.set_destination(nav, d, h.now as f32);
    }
}
