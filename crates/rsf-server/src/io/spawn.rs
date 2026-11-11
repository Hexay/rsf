//! IO nodes over an entity's life: `ServerInit` (+ `Load(fromDisk)`), `Spawn`/`PostServerLoad`'s
//! `Init`, and `DoServerDestroy`'s `Shutdown`.

use bevy_ecs::prelude::*;
use rsf_io::graph::Node;
use rsf_io::kind::Kind;
use rsf_proto::generated::protobuf::{IOEntity as ProtoIo, IOEntityIOConnection as ProtoSlot};
use serde_json::{Map, Value};

use super::{IoState, with_io};
use crate::deployable::ctx;
use crate::entity::Networkable;
use crate::persist::load::SavedRecord;

/// The entity's `IOSlot`s as the network and disk forms carry them (wire visuals included);
/// connections and class fields come from the node when saving (`super::save`).
#[derive(Component, Debug, Clone, Default)]
pub struct IoProto(pub ProtoIo);

/// `WireTool.WireColour` by name.
fn colour(name: &str) -> i32 {
    const NAMES: [&str; 11] = ["Gray", "Red", "Green", "Blue", "Yellow", "Pink", "Purple", "Orange", "White", "LightBlue", "Invisible"];
    NAMES.iter().position(|n| *n == name).unwrap_or(0) as i32
}

fn io_type(name: &str) -> i32 {
    ["Electric", "Fluidic", "Kinetic", "Generic", "Industrial"].iter().position(|n| *n == name).unwrap_or(0) as i32
}

/// The prefab's slots, unwired.
fn template(fields: &Map<String, Value>) -> ProtoIo {
    let slots = |k: &str| -> Vec<ProtoSlot> {
        fields.get(k).and_then(Value::as_array).map_or_else(Vec::new, |a| {
            a.iter()
                .map(|s| ProtoSlot {
                    nice_name: Some(s.get("niceName").and_then(Value::as_str).unwrap_or("").to_owned()),
                    r#type: io_type(s.get("type").and_then(Value::as_str).unwrap_or("")),
                    colour: colour(s.get("wireColour").and_then(Value::as_str).unwrap_or("")),
                    line_thickness: s.get("lineThickness").and_then(Value::as_f64).unwrap_or(0.0) as f32,
                    ..Default::default()
                })
                .collect()
        })
    };
    ProtoIo { inputs: slots("inputs"), outputs: slots("outputs"), ..Default::default() }
}

/// port: IOEntity.Load(fromDisk) — outputs keep their wire unless it has no line points (inputs
/// are rebuilt by the far end's `Init`); then the classes' generic fields.
#[crate::probe::hit]
fn load(node: &mut Node, saved: &ProtoIo, proto: &mut ProtoIo) {
    for (k, c) in saved.outputs.iter().enumerate() {
        let (Some(s), Some(p)) = (node.outputs.get_mut(k), proto.outputs.get_mut(k)) else { continue };
        let id = c.connected_id.0;
        let wired = !c.line_point_list.is_empty() && id != 0;
        s.connected = wired.then_some(id);
        s.connected_to_slot = c.connected_to_slot;
        *p = c.clone();
    }
    let (i1, f1, f2) = (saved.generic_int1, saved.generic_float1, saved.generic_float2);
    match &mut node.kind {
        Kind::Battery(b) => b.rust_watt_seconds = f1,
        Kind::Timer(t) => (t.time_passed, t.timer_length) = (f1, f2),
        Kind::Branch { branch_amount } => *branch_amount = i1,
        Kind::RfBroadcaster { frequency } | Kind::RfReceiver { frequency } => *frequency = i1,
        Kind::PressButton(p) => p.press_duration = f1,
        Kind::DoorManipulator(d) => d.power_action = i1,
        _ => {}
    }
}

/// port: IOEntity.ServerInit (and ElectricBattery's `DischargeQueue.Add`) — a node for a class
/// rsf-io ports; `Spawn`'s `Init` unless a save is loading (then [`post_server_load`]).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id.0) else { return };
    let Some(p) = ctx::prefab(world, e) else { return };
    let Some(fields) = p.io.clone() else { return };
    let Some(mut node) = rsf_io::prefab::node_of_prefab(id, &p.type_name, &fields) else { return };
    node.flags = ctx::flags(world, e);
    let mut proto = template(&fields);
    let saved = world.get::<SavedRecord>(e).and_then(|r| r.0.io_entity.as_deref().cloned());
    if let Some(s) = &saved {
        load(&mut node, s, &mut proto);
    }
    let receiver = matches!(node.kind, Kind::RfReceiver { .. });
    let battery = matches!(node.kind, Kind::Battery(_));
    world.entity_mut(e).insert(IoProto(proto));
    world.get_resource_or_init::<IoState>().ents.insert(id, e);
    let loading = world.get_resource::<crate::stability::LoadingSave>().is_some();
    with_io(world, |io| {
        io.nodes.insert(id, node);
        if battery {
            io.discharge.push(id);
        }
        if receiver && saved.is_some() {
            rsf_io::rf::receiver_signal_update(io, id, false);
        }
        if !loading {
            rsf_io::conn::init(io, id);
        }
    });
}

/// port: IOEntity.PostServerLoad → Init, for every loaded node in net id order.
#[crate::probe::hit]
pub fn post_server_load(world: &mut World) {
    if world.get_resource::<IoState>().is_none() {
        return;
    }
    with_io(world, |io| {
        let ids: Vec<u64> = io.nodes.keys().copied().collect();
        // a wire into a slot its far end lacks would index out of range: dropped
        for &id in &ids {
            for k in 0..io.n(id).outputs.len() {
                let s = &io.n(id).outputs[k];
                let to = s.connected_to_slot;
                if s.connected.and_then(|c| io.nodes.get(&c)).is_some_and(|n| to < 0 || to as usize >= n.inputs.len()) {
                    io.m(id).outputs[k].clear();
                }
            }
        }
        for id in ids {
            rsf_io::conn::init(io, id);
        }
    });
}

/// port: IOEntity.DoServerDestroy → Shutdown; the node leaves the graph (its invokes and the
/// discharge queue with it).
#[crate::probe::hit]
pub fn on_kill(world: &mut World, e: Entity) {
    let Some(id) = super::node_id(world, e) else { return };
    with_io(world, |io| {
        rsf_io::rf::do_server_destroy(io, id);
        rsf_io::conn::shutdown(io, id);
        io.m(id).destroyed = true;
        io.invokes.forget(id);
        io.discharge.retain(|&b| b != id);
    });
    if let Some(mut s) = world.get_resource_mut::<IoState>() {
        s.io.nodes.remove(&id);
        s.ents.remove(&id);
    }
}
