//! RFManager with RFBroadcaster and RFReceiver. Listener sets are HashSets in vanilla; here they
//! notify in net-id order (equal unless one frequency has several listeners).

use crate::base;
use std::collections::{BTreeMap, BTreeSet};

use crate::graph::{Io, Node, ON, RESERVED3, RESERVED8, Send, World};
use crate::kind::{Kind, UNPORTED};
use crate::trace::{int, traced};

/// port: RFManager.ClampFrequency
pub fn clamp_frequency(f: i32) -> i32 {
    f.clamp(1, 999_999)
}

fn frequency(io: &Io, id: u64) -> i32 {
    match io.n(id).kind {
        Kind::RfBroadcaster { frequency } | Kind::RfReceiver { frequency } => frequency,
        _ => 0,
    }
}

/// `IRFObject.RFSignalUpdate` on a listener.
fn signal(io: &mut Io, id: u64, on: bool) {
    match io.nodes.get(&id).map(|n| &n.kind) {
        Some(Kind::RfReceiver { .. }) => receiver_signal_update(io, id, on),
        Some(k) => std::panic::panic_any(format!("{UNPORTED}rf listener {k:?}")),
        None => std::panic::panic_any(format!("{UNPORTED}rf listener outside the graph")),
    }
}

/// port: RFManager.GetListenerSet
fn listener_set(w: &mut World, freq: i32) -> &mut BTreeSet<u64> {
    crate::trace::mark("RFManager.GetListenerSet");
    w.rf_listeners.entry(clamp_frequency(freq)).or_default()
}

/// port: RFManager.GetBroadcasterSet
fn broadcaster_set(w: &mut World, freq: i32) -> &mut BTreeSet<u64> {
    crate::trace::mark("RFManager.GetBroadcasterSet");
    w.rf_broadcasters.entry(clamp_frequency(freq)).or_default()
}

/// `RemoveWhere(x => x == null || !x.IsValidEntityReference())`.
fn prune(set: &mut BTreeSet<u64>, nodes: &BTreeMap<u64, Node>) {
    set.retain(|x| nodes.get(x).is_none_or(|n| !n.destroyed));
}

/// port: RFManager.AddListener
pub fn add_listener(io: &mut Io, freq: i32, id: u64) {
    crate::trace::mark("RFManager.AddListener");
    let freq = clamp_frequency(freq);
    if listener_set(&mut io.world, freq).insert(id) {
        let on = io.world.rf_broadcasting.get(&freq).copied().unwrap_or(false);
        signal(io, id, on);
    }
}

/// port: RFManager.RemoveListener
pub fn remove_listener(io: &mut Io, freq: i32, id: u64) {
    crate::trace::mark("RFManager.RemoveListener");
    if listener_set(&mut io.world, freq).remove(&id) {
        signal(io, id, false);
    }
}

/// port: RFManager.UpdateListenersForFrequency
fn update_listeners(io: &mut Io, freq: i32, on: bool) {
    let set = listener_set(&mut io.world, freq);
    prune(set, &io.nodes);
    let ids: Vec<u64> = set.iter().copied().collect();
    for l in ids {
        signal(io, l, on);
    }
}

/// port: RFManager.AddBroadcaster
pub fn add_broadcaster(io: &mut Io, freq: i32, id: u64) {
    let freq = clamp_frequency(freq);
    let set = broadcaster_set(&mut io.world, freq);
    prune(set, &io.nodes);
    if set.insert(id) && !io.world.rf_broadcasting.get(&freq).copied().unwrap_or(false) {
        io.world.rf_broadcasting.insert(freq, true);
        update_listeners(io, freq, true);
    }
}

/// port: RFManager.RemoveBroadcaster
pub fn remove_broadcaster(io: &mut Io, freq: i32, id: u64) {
    crate::trace::mark("RFManager.RemoveBroadcaster");
    let freq = clamp_frequency(freq);
    let set = broadcaster_set(&mut io.world, freq);
    prune(set, &io.nodes);
    if set.remove(&id) && set.is_empty() {
        io.world.rf_broadcasting.insert(freq, false);
        update_listeners(io, freq, false);
    }
}

/// port: RFManager.ChangeFrequency
pub fn change_frequency(io: &mut Io, old: i32, new: i32, id: u64, listener: bool, on: bool) {
    let new = clamp_frequency(new);
    if listener {
        remove_listener(io, old, id);
        if on {
            add_listener(io, new, id);
        }
    } else {
        remove_broadcaster(io, old, id);
        if on {
            add_broadcaster(io, new, id);
        }
    }
}

/// port: RFBroadcaster.UpdateFromInput — `SendNetworkUpdate_Flags` is the host's.
pub fn broadcaster_update_from_input(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "RFBroadcaster.UpdateFromInput", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        base::update_from_input(io, id, amount, slot);
        let f = frequency(io, id);
        if amount > 0 {
            add_broadcaster(io, f, id);
            io.m(id).set(RESERVED3, true);
            io.send(id, Send::Flags);
        } else {
            broadcaster_stop(io, id);
        }
    })
}

/// port: RFBroadcaster.StopBroadcasting
pub fn broadcaster_stop(io: &mut Io, id: u64) {
    traced(io, "RFBroadcaster.StopBroadcasting", Some(id), Vec::new, |io| {
        io.m(id).set(RESERVED3, false);
        io.send(id, Send::Flags);
        let f = frequency(io, id);
        remove_broadcaster(io, f, id);
    })
}

/// port: RFBroadcaster.SetFrequency
/// port: RFReceiver.SetFrequency
pub fn set_frequency(io: &mut Io, id: u64, freq: i32) {
    let listener = matches!(io.n(id).kind, Kind::RfReceiver { .. });
    let name = if listener { "RFReceiver.SetFrequency" } else { "RFBroadcaster.SetFrequency" };
    traced(io, name, Some(id), || vec![("freq", int(freq))], |io| {
        let freq = clamp_frequency(freq);
        let old = frequency(io, id);
        let powered = io.n(id).has(RESERVED8);
        change_frequency(io, old, freq, id, listener, powered);
        if let Kind::RfBroadcaster { frequency } | Kind::RfReceiver { frequency } = &mut io.m(id).kind {
            *frequency = freq;
        }
        base::mark_dirty(io, id);
        io.send(id, Send::Update);
    })
}

/// port: RFBroadcaster.DoServerDestroy — leaving RFManager.
/// port: RFReceiver.DoServerDestroy
pub fn do_server_destroy(io: &mut Io, id: u64) {
    let f = frequency(io, id);
    match io.n(id).kind {
        Kind::RfBroadcaster { .. } => {
            crate::trace::mark("RFBroadcaster.DoServerDestroy");
            remove_broadcaster(io, f, id)
        }
        Kind::RfReceiver { .. } => {
            crate::trace::mark("RFReceiver.DoServerDestroy");
            remove_listener(io, f, id)
        }
        _ => {}
    }
}

/// port: RFReceiver.RFSignalUpdate
pub fn receiver_signal_update(io: &mut Io, id: u64, on: bool) {
    traced(io, "RFReceiver.RFSignalUpdate", Some(id), || vec![("on", crate::trace::flag(on))], |io| {
        let n = io.n(id);
        if !n.destroyed && n.has(ON) != on && !(!n.has(RESERVED8) && on) {
            io.m(id).set(ON, on);
            io.send(id, Send::Flags);
            base::mark_dirty(io, id);
        }
    })
}

/// port: RFReceiver.UpdateFromInput
pub fn receiver_update_from_input(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "RFReceiver.UpdateFromInput", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        base::update_from_input(io, id, amount, slot);
        let f = frequency(io, id);
        if amount > 0 && !io.n(id).has(ON) {
            add_listener(io, f, id);
        } else if amount == 0 {
            remove_listener(io, f, id);
            io.m(id).set(ON, false);
            io.send(id, Send::Flags);
        }
    })
}

/// port: RFReceiver.GetPassthroughAmount
pub fn receiver_get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "RFReceiver.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| {
        if io.n(id).has(ON) { crate::virt::get_current_energy(io, id) } else { 0 }
    })
}
