//! State the pre saves record that ours' restore replaces or takes from entities outside the vector, put back after the
//! build and dropped by [`release`] (the shelter lists by the scope's own restore).

use bevy_ecs::prelude::{Entity, World};
use rsf_proto::generated::protobuf::Entity as ProtoEntity;
use rsf_vectors::Vector;
use rsf_vectors::format::Node;
use rsf_vehicle::car::SeatInputs;
use serde_json::Value;

use super::FromValue;
use crate::entity::{NetId, NetIds, NetIndex};
use crate::entity::saved::Restored;
use crate::loot::LootInventory;
use crate::persist::clocks::LoadedAt;
use crate::sim::SimTime;
use crate::vehicle::engine::Engine;

/// Orders `records` as a save lists them, each parent before its children, else as they were: a vector's nodes start at
/// `this`, and a restore links a child only to a parent already there.
pub fn parents_first(records: &mut [ProtoEntity]) {
    let uid = |r: &ProtoEntity| r.base_networkable.as_deref().map_or(0, |b| b.uid.0);
    let parents: std::collections::HashMap<u64, u64> =
        records.iter().map(|r| (uid(r), r.parent.as_deref().map_or(0, |p| p.uid.0))).collect();
    let depth = |r: &ProtoEntity| std::iter::successors(parents.get(&uid(r)), |p| parents.get(p)).take(parents.len()).count();
    records.sort_by_cached_key(depth);
}

/// The held entities a record's items name have taken their ids, though they have no node of their own.
pub fn held_ids(world: &mut World, r: &ProtoEntity) {
    fn take(ids: &mut NetIds, c: &rsf_proto::generated::protobuf::ItemContainer) {
        for i in &c.contents {
            if i.held_entity.0 != 0 {
                ids.register(NetId(i.held_entity.0));
            }
            if let Some(c) = i.contents.as_deref() {
                take(ids, c);
            }
        }
    }
    let mut ids = world.resource_mut::<NetIds>();
    for c in crate::persist::load::containers(r) {
        take(&mut ids, c);
    }
}

/// `ServerInit`'s container has no uid until Load or `OnInventoryFirstCreated` (it saves as 0); ours' restore gives one.
pub fn no_container_uid(world: &mut World, e: Entity, r: &ProtoEntity) {
    let unset = r.storage_box.as_deref().and_then(|s| s.contents.as_deref()).is_some_and(|c| c.uid.0 == 0);
    if unset && let Some(mut i) = world.get_mut::<LootInventory>(e) {
        i.0.uid = 0;
    }
}

/// `ProtoBuf.VendingMachine` goes back to its pool with "" strings (`ResetToPool`): only the first marker the entry
/// snapshot saved can lack the token, no later save does.
pub fn pooled_token(world: &mut World, e: Entity) {
    if !crate::deployable::ctx::is(world, e, "VendingMachineMapMarker") {
        return;
    }
    let record = world.get_mut::<Restored>(e);
    if let Some(vm) = record.and_then(|r| r.into_inner().0.vending_machine.as_deref_mut()) {
        vm.translation_token.get_or_insert_default();
    }
}

/// `SlotMachine.Load` clears the spinning flag: the recorded machine may be mid-spin.
pub fn spinning(world: &mut World, e: Entity, r: &ProtoEntity) {
    if r.slot_machine.as_deref().is_some_and(|s| s.is_spinning) {
        crate::deployable::ctx::set_local(world, e, crate::base::flags::RESERVED2, true);
    }
}

/// `BasePlayer.triggers` isn't recorded: the bench its craft level last came from is one of them.
pub fn in_bench(world: &mut World, e: Entity, n: &Node) {
    let bench = n.v.get("_cachedWorkbench").and_then(Value::as_u64);
    if let Some(b) = bench.and_then(|id| world.resource::<NetIndex>().0.get(&crate::entity::NetId(id)).copied()) {
        crate::craft::workbench::hold_in(world, e, b);
    }
}

/// A player saves a craft's `endTime - realtime`: it ends counted from its own save's realtime, not the call's.
pub fn craft_clock(world: &mut World, e: Entity, n: &Node, records: &[ProtoEntity]) {
    let Some(real) = n.save_rt.as_ref().and_then(<f32 as FromValue>::from_value) else { return };
    let own = |r: &&ProtoEntity| r.base_networkable.as_deref().is_some_and(|b| Some(b.uid.0) == n.id);
    let Some(saved) = records.iter().find(own).and_then(|r| r.base_player.as_deref()?.item_crafter.as_deref()) else { return };
    let Some(mut c) = world.get_mut::<crate::craft::crafter::ItemCrafter>(e) else { return };
    for t in c.queue.iter_mut().filter(|t| t.end_time != 0.0) {
        if let Some(s) = saved.queue.iter().find(|s| s.task_uid == t.task_uid) {
            t.end_time = real + s.remaining_time;
        }
    }
}

/// A placed OrnateFrame's null `FrameText`: its save writes "".
pub fn null_text(world: &mut World, e: Entity, n: &Node) -> Result<(), String> {
    const TEXT: &str = "__sync_FrameText";
    match n.v.get(TEXT) {
        Some(Value::Null) if n.ty == "OrnateFrame" => super::fields::set(world, e, TEXT, &Value::Null),
        _ => Ok(()),
    }
}

/// `sheltersPerPlayer` in a player's save: a shelter that is no node counts as net id 0.
pub fn shelters(world: &mut World, r: &ProtoEntity) {
    let Some(p) = r.base_player.as_deref().filter(|p| p.shelter_count > 0) else { return };
    let lists = &mut world.resource_mut::<NetIndex>().into_inner().1.shelters.lists;
    let list = lists.entry(p.userid).or_default();
    while i32::try_from(list.len()).is_ok_and(|n| n < p.shelter_count) {
        list.push(0);
    }
}

/// The driver's inputs: live state that Save writes and Load doesn't read (a submarine's does, `engine::init`).
/// A car's are its seats' sum, here in one seat; recorded fields set later win.
pub fn pedals(world: &mut World, e: Entity, r: &ProtoEntity) {
    let Some(mut engine) = world.get_mut::<Engine>(e) else { return };
    let v = &mut engine.0;
    if let Some(b) = r.bike.as_deref() {
        (v.ride.throttle, v.ride.brake) = (b.throttle_input, b.brake_input);
    } else if let Some(s) = r.snowmobile.as_deref() {
        (v.ride.steer, v.ride.throttle, v.ride.brake) = (s.steer_input, s.throttle_input, s.brake_input);
    } else if let Some(b) = r.battering_ram.as_deref() {
        (v.ride.steer, v.ride.throttle, v.ride.brake) = (b.steer_input, b.throttle_input, b.brake_input);
    } else if let Some(c) = r.modular_car.as_deref().filter(|c| c.throttle_input != 0.0 || c.brake_input != 0.0) {
        v.car.seats = vec![(0, SeatInputs { throttle: c.throttle_input, brake: c.brake_input, ..Default::default() })];
    }
}

pub fn release(world: &mut World) {
    world.remove_resource::<LoadedAt>();
}

/// A ResearchTable saves `researchFinishedTime - realtime`: the record's part counts from its own save's realtime.
pub fn research_clock(world: &mut World, v: &Vector, records: &[ProtoEntity]) {
    if !records.iter().any(|r| r.research_table.is_some()) {
        return;
    }
    let Some(real) = v.this().and_then(|n| n.save_rt.as_ref()).and_then(<f32 as FromValue>::from_value) else { return };
    let time = world.resource::<SimTime>().seconds();
    world.insert_resource(LoadedAt { time, real });
}
