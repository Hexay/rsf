//! IO entities (electricity) through rsf-io: one [`IoState`] resource holds vanilla's IO graph by
//! net id; the server creates nodes at `ServerInit` (`spawn`), runs the frame's queues and invokes
//! (`frame`, `late_update`), and after each call applies the graph's flags to the entities and
//! turns its recorded sends into messages ([`with_io`]). Classes rsf-io does not port get no node:
//! their wires are invisible to the graph. See docs/server/DEPLOYABLES.md § IO graph.

pub mod door;
pub mod fuse;
pub mod powergrid;
pub mod save;
pub mod spawn;
pub mod turret;
pub mod wire;
mod wire_check;
mod wire_reconnect;

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use rsf_io::graph::{Clock, Io, Send};

use crate::deployable::ctx;
use crate::entity::Networkable;
use crate::entity::net_cached::with_query;

#[derive(Resource, Default)]
pub struct IoState {
    pub io: Io,
    pub ents: BTreeMap<u64, Entity>,
}

/// The graph node's net id of `e`, when `e` has one.
pub fn node_id(world: &World, e: Entity) -> Option<u64> {
    let id = world.get::<Networkable>(e)?.id.0;
    world.get_resource::<IoState>()?.io.nodes.contains_key(&id).then_some(id)
}

/// `f` on the graph at this frame's clocks, then [`flush`].
pub fn with_io<R>(world: &mut World, f: impl FnOnce(&mut Io) -> R) -> R {
    let mut s = world.remove_resource::<IoState>().unwrap_or_default();
    s.io.clock = clock(world);
    let r = f(&mut s.io);
    let missing = std::mem::take(&mut s.io.find_door);
    let host = std::mem::take(&mut s.io.host_invokes);
    let effects = std::mem::take(&mut s.io.effects);
    flush(world, s);
    for (id, field) in effects {
        turret::run_effect(world, id, field);
    }
    if !missing.is_empty() {
        door::find_requested(world, missing);
    }
    for (id, method) in host {
        let Some(e) = world.resource::<IoState>().ents.get(&id).copied() else { continue };
        match method {
            rsf_io::turret::SET_ONLINE_NOTIFY => crate::autoturret::spin::on_added_removed(world, e, true),
            rsf_io::turret::SET_OFFLINE_NOTIFY => crate::autoturret::spin::on_added_removed(world, e, false),
            _ => fuse::tick_decay(world, e),
        }
    }
    r
}

fn clock(world: &World) -> Clock {
    let t = world.resource::<crate::sim::SimTime>();
    let time = t.seconds();
    Clock { realtime: crate::sim::real_time(world, time), time, frame: t.frame as i32 }
}

/// The graph's flags onto the entities (`OnFlagsChanged` runs), then its sends in call order:
/// an EntityFlags message carries the flags as they end, not as they were mid-call.
fn flush(world: &mut World, mut s: IoState) {
    let mut sends = std::mem::take(&mut s.io.sends);
    // SendNetworkUpdate* return early while `isLoadingSave`
    if world.contains_resource::<crate::stability::LoadingSave>() {
        sends.clear();
    }
    let changed: Vec<(Entity, i32)> = with_query::<ctx::FlagParts, (), _>(world, |q, world| {
        let q = q.query(world);
        s.io.nodes
            .values()
            .filter_map(|n| s.ents.get(&n.id).map(|&e| (e, n.flags)))
            .filter(|&(e, f)| q.get(e).is_ok_and(|p| ctx::flags_of(p) != f))
            .collect()
    });
    let ents: Vec<Option<Entity>> = sends.iter().map(|(id, _)| s.ents.get(id).copied()).collect();
    world.insert_resource(s);
    for (e, new) in changed {
        let old = ctx::flags(world, e);
        ctx::set_local(world, e, new & !old, true);
        ctx::set_local(world, e, old & !new, false);
    }
    for ((_, send), e) in sends.into_iter().zip(ents) {
        let Some(e) = e.filter(|&e| world.get_entity(e).is_ok()) else { continue };
        match send {
            Send::Flags => {
                let f = ctx::flags(world, e);
                crate::guns::broadcast::send_flags(world, e, f);
            }
            Send::Update => ctx::update(world, e),
            Send::Immediate => ctx::update_now(world, e),
        }
    }
}

/// port: IOEntity.SendAdditionalData (+ GetPassthroughAmountForAnySlot), ElectricBattery's —
/// `(currentEnergy, passthrough, charge, drain)`.
#[crate::probe::hit]
pub fn additional_data(io: &mut Io, id: u64, slot: i32, input: bool) -> (i32, i32, f32, f32) {
    let n = io.n(id);
    let through = match usize::try_from(slot) {
        Ok(k) if input && k < n.inputs.len() => {
            let to = n.inputs[k].connected_to_slot;
            match io.connected(id, k, true) {
                Some(up) if to >= 0 && (to as usize) < io.n(up).outputs.len() => rsf_io::virt::get_passthrough_amount(io, up, to),
                _ => 0,
            }
        }
        Ok(k) if !input && k < n.outputs.len() => rsf_io::virt::get_passthrough_amount(io, id, slot),
        _ => 0,
    };
    let n = io.n(id);
    let (charge, drain) = match &n.kind {
        rsf_io::kind::Kind::Battery(b) => (b.rust_watt_seconds, b.active_drain as f32),
        _ => (0.0, 0.0),
    };
    (n.current_energy, through, charge, drain)
}

/// `BaseEntity.SetFlag` on an entity with a node: the graph sees the new flags.
pub fn mirror_flags(world: &mut World, e: Entity, flags: i32) {
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id.0) else { return };
    if let Some(mut s) = world.get_resource_mut::<IoState>()
        && let Some(n) = s.io.nodes.get_mut(&id)
    {
        n.flags = flags;
    }
}

/// Per frame (Inbound), as `ServerMgr.Update` ends: the battery discharge queue, then
/// `IOEntity.ProcessQueue`.
pub fn frame(world: &mut World) {
    if world.get_resource::<IoState>().is_none_or(|s| s.io.nodes.is_empty()) {
        return;
    }
    fuse::poll(world);
    let c = clock(world);
    with_io(world, |io| rsf_io::tick::frame(io, c));
}

/// Per frame, last (`InvokeHandler.LateUpdate`): the IO entities' invokes.
pub fn late_update(world: &mut World) {
    if world.get_resource::<IoState>().is_none_or(|s| s.io.invokes.is_empty()) {
        return;
    }
    let c = clock(world);
    if !world.contains_resource::<crate::rand::shared::Shared>() {
        return with_io(world, |io| rsf_io::tick::late_update(io, c, None));
    }
    // lockstep: the repeats' jitter is the shared stream's DoTick draw
    let mut s = world.remove_resource::<IoState>().unwrap_or_default();
    let mut jitter = |id: u64, name: &str, r: f32| {
        let key = crate::determinism::census::jitter_key(rsf_io::tick::method(name), id);
        crate::rand::keyed_range(world, crate::determinism::census::DO_TICK, &key, -r, r)
    };
    rsf_io::tick::late_update(&mut s.io, c, Some(&mut jitter));
    world.insert_resource(s);
    with_io(world, |_| {});
}
