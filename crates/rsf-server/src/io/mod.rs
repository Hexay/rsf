//! IO entities (electricity) through rsf-io: one [`IoState`] resource holds vanilla's IO graph by
//! net id; the server creates nodes at `ServerInit` (`spawn`), runs the frame's queues and invokes
//! (`frame`, `late_update`), and after each call applies the graph's flags to the entities and
//! turns its recorded sends into messages ([`with_io`]). Classes rsf-io does not port get no node:
//! their wires are invisible to the graph. See docs/server/DEPLOYABLES.md § IO graph.

pub mod audio;
pub mod biofuel;
pub mod detector;
pub mod device;
pub mod disk_fields;
pub mod door;
pub mod fuse;
mod gearbox;
pub mod grid;
pub mod grid_decay;
pub mod grid_queue;
pub mod grid_spawn;
pub mod industrial;
mod laser;
pub mod liquid;
pub mod map_wires;
pub mod powergrid;
pub mod purifier;
pub mod queues;
pub mod save;
pub mod spawn;
mod splash;
pub mod splash_targets;
mod storage_monitor;
pub mod fog;
pub mod neon;
mod plugin_hooks;
pub mod tesla;
pub mod turret;
mod wheel;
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
    /// Each StorageMonitor's parent inventory as last seen (`storage_monitor::poll`).
    pub monitors: BTreeMap<u64, Vec<(u64, i32)>>,
}

/// The graph node's net id of `e`, when `e` has one.
pub fn node_id(world: &World, e: Entity) -> Option<u64> {
    let id = world.get::<Networkable>(e)?.id.0;
    world.get_resource::<IoState>()?.io.nodes.contains_key(&id).then_some(id)
}

/// port: CeilingLight.OnDeployed — marks it recently hit (its swing settles client-side).
#[crate::probe::hit]
pub fn ceiling_light_on_deployed(world: &mut World, e: Entity) {
    let Some(id) = node_id(world, e) else { return };
    if matches!(world.resource::<IoState>().io.n(id).kind, rsf_io::kind::Kind::CeilingLight { .. }) {
        with_io(world, |io| rsf_io::lights::mark_recently_hit(io, id));
    }
}

/// `rsf.call` for `+rsf.scenario`: OnDeployed (only the splash grid registration), CollectWater,
/// BiofuelGenerator.SetStirred(`on`).
pub fn scenario_call(world: &mut World, e: Entity, method: &str, on: bool) -> bool {
    match method {
        "OnDeployed" => splash_targets::register(world, e),
        "SetStirred" => match node_id(world, e).filter(|&id| matches!(world.resource::<IoState>().io.n(id).kind, rsf_io::kind::Kind::Biofuel(_))) {
            Some(id) => with_io(world, |io| rsf_io::biofuel_items::set_stirred(io, id, on)),
            None => return false,
        },
        "CollectWater" => match node_id(world, e) {
            Some(id) => queues::with_env(world, |io, env| rsf_io::catcher::collect_water(io, env, id)),
            None => return false,
        },
        _ => return false,
    }
    true
}

/// `f` on the graph at this frame's clocks, then [`flush`].
pub fn with_io<R>(world: &mut World, f: impl FnOnce(&mut Io) -> R) -> R {
    with_io_lent(world, false, f)
}

/// [`with_io`] with the world's draws lent to the graph for `f` (`always`, else only when a
/// RANDSwitch may roll: `queues::lend_draws`).
pub fn with_io_lent<R>(world: &mut World, always: bool, f: impl FnOnce(&mut Io) -> R) -> R {
    let mut s = world.remove_resource::<IoState>().unwrap_or_default();
    crate::probe::io_sink::attach(world, &mut s.io);
    s.io.clock = clock(world);
    queues::lend_draws(world, &mut s.io, always);
    let r = plugin_hooks::scope(world, &mut s.io, |io, _| f(io));
    queues::return_draws(world, &mut s.io);
    let missing = std::mem::take(&mut s.io.find_door);
    let host = std::mem::take(&mut s.io.host_invokes);
    let effects = std::mem::take(&mut s.io.effects);
    let frames = std::mem::take(&mut s.io.neon_frames);
    let speakers = std::mem::take(&mut s.io.audio.rpcs);
    flush(world, s);
    for (id, frame, send) in frames {
        if let Some(e) = world.resource::<IoState>().ents.get(&id).copied() {
            neon::set_frame(world, e, frame, send);
        }
    }
    audio::send(world, speakers);
    for (id, field) in effects {
        let reader = world.resource::<IoState>().ents.get(&id).copied();
        if !reader.is_some_and(|e| crate::deployable::electric::card_reader::run_effect(world, e, field)) {
            turret::run_effect(world, id, field);
        }
    }
    if !missing.is_empty() {
        door::find_requested(world, missing);
    }
    for (id, method) in host {
        let Some(e) = world.resource::<IoState>().ents.get(&id).copied() else { continue };
        match method {
            rsf_io::turret::SET_ONLINE_NOTIFY => crate::autoturret::spin::on_added_removed(world, e, true),
            rsf_io::turret::SET_OFFLINE_NOTIFY => crate::autoturret::spin::on_added_removed(world, e, false),
            // TODO: Hurt(DecayPerSplash) (every ported sprinkler has 0)
            rsf_io::sprinkler::HURT => {}
            rsf_io::igniter::IGNITE_IN_RANGE => crate::deployable::electric::igniter::ignite_in_range(world, e, id),
            rsf_io::lights::SEARCH_LIGHT_HURT => crate::combat::hurt_call::hurt_amount(world, e, 25.0, crate::combat::damage::GENERIC, None, true),
            rsf_io::lights::REFRESH_GROWABLES => crate::farming::artificial::ceiling_light_refresh(world, e),
            rsf_io::kind::UPDATE_RC_ACCESS => {
                let powered = world.resource::<IoState>().io.n(id).has(rsf_io::graph::RESERVED8);
                crate::deployable::electric::update_rc_access(world, e, powered);
            }
            rsf_io::crafter::CHECK_CRAFT | rsf_io::conveyor::SCHEDULE_MOVE | rsf_io::hopper::QUEUE_SCAN => industrial::add(world, id),
            rsf_io::crude::LOCK_ITEM | rsf_io::crude::SYNC_STACK => liquid::crude_request(world, e, id, method == rsf_io::crude::LOCK_ITEM),
            rsf_io::conveyor::SWITCHED_ON => industrial::conveyor::switched(world, e, true),
            rsf_io::conveyor::SWITCHED_OFF => industrial::conveyor::switched(world, e, false),
            rsf_io::adaptor::ADD_TO_QUEUE => industrial::adaptor::add_to_queue(world, id),
            rsf_io::crafter::COMPLETE_CRAFT => industrial::crafter::complete_craft(world, e, id),
            rsf_io::spooky::SEND_PLAY_SOUND => {
                let name = world.resource::<crate::truth::StringPool>().get("PlaySpookySound");
                crate::entity::rpc::rpc_to_group(world, e, name, Vec::new());
            }
            rsf_io::strobe::SELF_DAMAGE => {
                let f = rsf_io::strobe::self_damage(&mut world.resource_mut::<IoState>().io, id);
                let amount = f * crate::privilege::decay::max_health(world, e);
                crate::combat::hurt_call::hurt_amount(world, e, amount, crate::combat::damage::DECAY, Some(e), false);
            }
            rsf_io::purifier::CHECK_COOL_DOWN_METHOD => purifier::check_cool_down(world, e, id),
            rsf_io::tesla::DISCHARGE => tesla::discharge(world, e, id),
            rsf_io::fog::USE_FUEL => fog::use_fuel(world, e, id),
            rsf_io::clock::STOP_RINGING => crate::deployable::electric::clock::stop_ringing_rpc(world, e),
            rsf_io::elevator::CALL_ELEVATOR => crate::deployable::elevator::call_elevator(world, e),
            rsf_io::elevator::REFRESH_POWER_STATUS => crate::deployable::elevator::refresh_power_status(world, e),
            rsf_io::kinetic::ROTATE_CHECK => crate::deployable::electric::kinetic::rotate_progress(world, e, id),
            rsf_io::biofuel::DISMOUNT_ALL => biofuel::dismount_all(world, e),
            rsf_io::gearbox::DESTROY_ITEM => fuse::destroy_passthrough_item(world, e),
            rsf_io::tick::WIND_UPDATE
            | rsf_io::tick::UPDATE_PASSTHROUGH
            | rsf_io::tick::CREATE_WATER
            | rsf_io::tick::DO_SPLASH
            | rsf_io::laser::VISIBILITY_CHECK
            | rsf_io::fog::CHECK_TRIGGER => {
                queues::with_env(world, |io, env| {
                    rsf_io::tick::run_host_invoke(io, env, id, method);
                });
            }
            m if device::host_invoke(world, e, id, m) => {}
            _ => fuse::tick_decay(world, e),
        }
    }
    r
}

pub(super) fn clock(world: &World) -> Clock {
    let t = world.resource::<crate::sim::SimTime>();
    let time = t.seconds();
    let delta = t.delta;
    Clock { realtime: crate::sim::real_time(world, time), time, frame: t.frame as i32, delta }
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
            .map(|n| (n.id, n.flags))
            .filter_map(|(id, f)| s.ents.get(&id).map(|&e| (e, f)))
            .filter(|&(e, f)| q.get(e).is_ok_and(|p| ctx::flags_of(p) != f))
            .collect()
    });
    let ents: Vec<Option<Entity>> = sends.iter().map(|(id, _)| s.ents.get(id).copied()).collect();
    let liquids = liquid::take_dirty(&mut s);
    let bio = biofuel::take_dirty(&mut s);
    let gears = gearbox::take_dirty(&mut s);
    world.insert_resource(s);
    liquid::write_back(world, liquids);
    biofuel::write_back(world, bio);
    gearbox::write_back(world, gears);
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
    let Some(mut s) = world.get_resource_mut::<IoState>() else { return };
    if let Some(n) = s.io.nodes.get_mut(&id) {
        n.flags = flags;
    }
}

/// Per frame (Inbound), in `ServerMgr.Update`: the IO work queues and `IOEntity.ProcessQueue`
/// (rsf_io::tick::frame).
pub fn frame(world: &mut World) {
    crate::deployable::electric::cctv_tick::frame(world);
    let stage_queue = grid::frame(world);
    if world.get_resource::<IoState>().is_some_and(|s| !s.io.nodes.is_empty()) {
        fuse::poll(world);
        liquid::poll(world);
        biofuel::poll(world);
        crate::deployable::electric::igniter::poll(world);
        tesla::poll(world);
        storage_monitor::poll(world);
        fog::poll(world);
        device::poll(world);
        neon::poll(world);
        wheel::link_mountables(world);
        let c = clock(world);
        queues::frame(world, c);
        with_io(world, |_| {});
    }
    if let Some(stage) = stage_queue {
        grid_queue::run_stage_queue(world, stage);
    }
}

/// Per frame, last (`InvokeHandler.LateUpdate`): the IO entities' invokes.
pub fn late_update(world: &mut World) {
    grid::late_update(world);
    if world.get_resource::<IoState>().is_none_or(|s| s.io.invokes.is_empty()) {
        return;
    }
    biofuel::poll(world);
    let c = clock(world);
    // lockstep: the repeats' jitter is the shared stream's DoTick draw (queues::LentDraws)
    let lent = world.contains_resource::<crate::rand::shared::Shared>() || crate::rand::jitter::any(world);
    with_io_lent(world, lent, |io| rsf_io::tick::late_update(io, c, None));
}
