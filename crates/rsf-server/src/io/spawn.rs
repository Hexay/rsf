//! IO nodes over an entity's life: `ServerInit` (+ `Load(fromDisk)`), `Spawn`/`PostServerLoad`'s
//! `Init`, and `DoServerDestroy`'s `Shutdown`.

use bevy_ecs::prelude::*;
use rsf_io::graph::Node;
use rsf_io::device::Device;
use rsf_io::kind::Kind;
use rsf_proto::generated::protobuf::{IOEntity as ProtoIo, IOEntityIOConnection as ProtoSlot};
use serde_json::{Map, Value};

use super::{IoState, with_io};
use crate::deployable::ctx;
use crate::entity::Networkable;
use crate::persist::load::SavedRecord;

/// The entity's `IOSlot`s as the network and disk forms carry them (wire visuals included);
/// connections and class fields come from the node when saving (`super::save`). `.1`: per output,
/// the far end its line was drawn to (`IOSlot.Clear` drops the line once that wire goes).
#[derive(Component, Debug, Clone, Default)]
pub struct IoProto(pub ProtoIo, pub Vec<Option<u64>>);

/// `WireTool.WireColour` by name.
fn colour(name: &str) -> i32 {
    const NAMES: [&str; 11] = ["Gray", "Red", "Green", "Blue", "Yellow", "Pink", "Purple", "Orange", "White", "LightBlue", "Invisible"];
    NAMES.iter().position(|n| *n == name).unwrap_or(0) as i32
}

fn io_type(name: &str) -> i32 {
    ["Electric", "Fluidic", "Kinetic", "Generic", "Industrial"].iter().position(|n| *n == name).unwrap_or(0) as i32
}

/// The prefab's slots, unwired.
/// port: CardReader.Save — accessLevel / accessDuration as genericInt1 / genericFloat1 (the
/// `IoProto` that `io::save` clones; a map reader's level: `init_flags::scene_access_level`).
#[crate::probe::hit]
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
    let num = |k: &str| fields.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    // DoorManipulator.Save's powerAction (DoorEffect), CardReader.Save's accessLevel/Duration
    let door = fields.get("powerAction").and_then(Value::as_str).and_then(|s| rsf_io::prefab::DOOR_EFFECT.iter().position(|n| *n == s));
    ProtoIo {
        inputs: slots("inputs"),
        outputs: slots("outputs"),
        generic_int1: door.map_or(num("accessLevel") as i32, |d| d as i32), // as-ok: JSON decode
        generic_float1: num("accessDuration") as f32,
        ..Default::default()
    }
}

/// The host half of a restored node's Load (the graph's is `load_class`): the saved slots' proto
/// (names, colours, line points), resized with the node's outputs; the classes' proto fields.
fn load_proto(node: &mut Node, saved: &ProtoIo, proto: &mut ProtoIo) {
    let n = saved.outputs.len();
    if n > 0 && n != node.outputs.len() {
        proto.outputs.resize_with(n, Default::default);
    }
    for (k, c) in saved.outputs.iter().enumerate() {
        if let Some(p) = proto.outputs.get_mut(k) {
            *p = c.clone();
        }
    }
    // vanilla rebuilds inputs from the far end's Init; a far end rsf-io lacks has none, so the
    // saved refs stand in (Init rewrites the same values where it runs)
    for (k, c) in saved.inputs.iter().enumerate() {
        let (Some(s), Some(p)) = (node.inputs.get_mut(k), proto.inputs.get_mut(k)) else { continue };
        s.connected = (c.connected_id.0 != 0).then_some(c.connected_id.0);
        s.connected_to_slot = c.connected_to_slot;
        p.origin_position = c.origin_position.clone();
        p.origin_rotation = c.origin_rotation.clone();
    }
    match &node.kind {
        Kind::CardReader => {
            if let Some((level, duration)) = rsf_io::loads::card_reader_load(Some(&super::load_class::io_msg(saved))) {
                (proto.generic_int1, proto.generic_float1) = (level, duration);
            }
        }
        Kind::CustomDoor(_) => proto.generic_int1 = saved.generic_int1,
        _ => {}
    }
}

/// port: IOEntity.Spawn (and ElectricBattery.ServerInit's `DischargeQueue.Add`) — a node for a class
/// rsf-io ports; `Spawn`'s `Init` unless a save is loading (then [`post_server_load`]).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id.0) else { return };
    let Some(p) = ctx::prefab(world, e) else { return };
    if p.is("Door") {
        return super::door::server_init(world, e, id);
    }
    let Some(fields) = p.io.clone().map(|f| crate::entity::map_spawn::scene_io_fields(world, e, f)) else { return };
    let catcher = rsf_io::catcher::is_catcher(&p.type_name);
    let Some(mut node) = rsf_io::prefab::node_of_chain(id, &p.chain, &fields) else { return };
    if let Some(tf) = world.get::<crate::entity::Transform>(e) {
        let q = crate::math::unity::builtins::euler3(tf.rotation.x, tf.rotation.y, tf.rotation.z);
        (node.pos, node.rot) = ([tf.position.x, tf.position.y, tf.position.z], [q.x, q.y, q.z, q.w]);
    }
    let baked = p.flags;
    let saved = world.get::<SavedRecord>(e).and_then(|r| r.0.io_entity.as_deref().cloned());
    if world.get::<SavedRecord>(e).is_none() && baked != 0 {
        // the prefab's baked flags (a fresh instance; a restored one carries its own)
        ctx::set_local(world, e, baked, true);
    }
    node.flags = ctx::flags(world, e);
    super::powergrid::seed_generator(world, e, &mut node.kind);
    let restrictor = matches!(node.kind, Kind::FlowRestrictor { .. });
    let turret = matches!(node.kind, Kind::AutoTurret(_));
    if let Kind::AutoTurret(t) = &mut node.kind {
        super::turret::load(world, e, t);
    }
    super::fuse::server_init(world, e, &mut node.kind);
    super::disk_fields::load_kind(world, e, &mut node.kind);
    let mut proto = template(&fields);
    if let Some(s) = &saved {
        load_proto(&mut node, s, &mut proto);
    }
    let rec = world.get::<SavedRecord>(e);
    let extra = super::load_class::Extra {
        generic_int3: saved.as_ref().map_or(0, |s| s.generic_int3),
        generator_stage: rec.and_then(|r| r.0.electric_generator.as_deref()).map(|g| g.required_powergrid_stage),
    };
    let receiver = matches!(node.kind, Kind::RfReceiver { .. });
    // SeismicSensor.Load(fromDisk): SetVibrationLevel(0)
    let seismic = saved.is_some() && matches!(node.kind, Kind::Device(Device::Seismic(_)));
    super::queues::host_init(world, e, &mut node.kind);
    let liquid = matches!(node.kind, Kind::Liquid(_));
    let start = super::liquid::seed(world, e, &mut node.kind, world.get::<SavedRecord>(e).is_some());
    let (biofuel, restored, loading) = (matches!(node.kind, Kind::Biofuel(_)), world.get::<SavedRecord>(e).is_some(), world.contains_resource::<crate::stability::LoadingSave>());
    super::biofuel::seed(world, e, &mut node.kind, restored, loading);
    let windmill = if let Kind::Windmill(w) = &node.kind { Some(w.cached_height) } else { None };
    super::door::scene_target_door(world, e, &mut node.kind);
    world.entity_mut(e).insert(IoProto(proto, Vec::new()));
    world.get_resource_or_init::<IoState>().ents.insert(id, e);
    let loading = world.get_resource::<crate::stability::LoadingSave>().is_some();
    let mut owners = Vec::new();
    super::queues::with_env(world, |io, env| {
        io.nodes.insert(id, node);
        if let Some(s) = &saved {
            super::load_class::load(io, env, id, &super::load_class::io_msg(s), &extra);
        }
        owners = io.n(id).outputs.iter().map(|s| s.connected).collect();
        if liquid {
            super::liquid::server_init(io, id, start, restored);
        }
        if catcher {
            rsf_io::catcher::server_init(io, env, id, restored);
        }
        if biofuel {
            rsf_io::biofuel_items::server_init(io, id);
        }
        if restrictor {
            rsf_io::tick::restrictor_server_init(io, id);
        }
        super::life::server_init(io, id);
        rsf_io::tick::server_init(io, id);
        if let Some(h) = windmill {
            rsf_io::windmill::server_init(io, id, h);
        }
        if receiver && saved.is_some() {
            rsf_io::rf::receiver_signal_update(io, id, false);
        }
        if seismic {
            rsf_io::device::sensors::set_vibration_level(io, id, 0);
        }
        io_entity_spawn(io, id, loading);
    });
    if let Some(mut p) = world.get_mut::<IoProto>(e) {
        p.1 = owners;
    }
    if !loading {
        super::force_update::carry(world, id);
    }
    super::spawn_invokes::carry(world, e, id);
    super::tank::server_init(world, e);
    if liquid {
        super::liquid::refresh_water_level(world, e, false);
    }
    if !loading {
        super::door::setup_initial_door_connection(world, e, id);
    }
    if turret {
        super::turret::server_init_interference(world, id);
    }
    super::grid_queue::on_spawned(world, e);
    super::purifier::link_spawned(world, e, id);
    super::audio::load(world, e, id);
}

/// port: IOEntity.Spawn — `Init` unless a save is loading.
#[crate::probe::hit]
fn io_entity_spawn(io: &mut rsf_io::graph::Io, id: u64, loading: bool) {
    if !loading {
        rsf_io::virt::init(io, id);
    }
}

/// One node's IO base chain of PostServerLoad: `Init`, the door connection.
fn base_post_server_load(world: &mut World, id: u64) {
    super::force_update::init(world, id);
    if let Some(e) = world.resource::<IoState>().ents.get(&id).copied() {
        super::door::setup_initial_door_connection(world, e, id);
    }
}

/// port: IOEntity.PostServerLoad → Init, for every loaded node in net id order.
#[crate::probe::hit]
pub fn post_server_load(world: &mut World) {
    if world.get_resource::<IoState>().is_none() {
        return;
    }
    let saved: Vec<(u64, i32)> = world.resource::<IoState>().io.nodes.iter().map(|(&id, n)| (id, n.flags)).collect();
    let ids = with_io(world, |io| {
        let ids: Vec<u64> = io.nodes.iter().filter(|(_, n)| n.ty != "Door").map(|(&id, _)| id).collect();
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
        ids
    });
    let live = world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save);
    for id in ids {
        let turret = matches!(world.resource::<IoState>().io.nodes.get(&id).map(|n| &n.kind), Some(Kind::AutoTurret(_)));
        match (turret, live) {
            (true, false) => super::turret::post_server_load(world, id, base_post_server_load),
            // a live snapshot ran no PostServerLoad: only the unsaved neighbour list is rebuilt
            (true, true) => {
                base_post_server_load(world, id);
                super::turret::add_nearby_turrets(world, id);
            }
            (false, _) => base_post_server_load(world, id),
        }
    }
    with_io(world, |io| {
        // a cold load (vanilla's boot from this save) settles nothing: its first push is Init's root invoke
        if live {
            rsf_io::tick::settle(io);
            // the live server's flags (see settle): Init's door actions ran on unrestored energies
            for (id, f) in saved {
                if let Some(n) = io.nodes.get_mut(&id) {
                    n.flags = f;
                }
            }
        }
        rsf_io::spooky::post_server_load(io);
    });
    if !live {
        with_io(world, rsf_io::oil::post_server_load_all);
        with_io(world, super::life::post_server_load);
    }
    super::fog::post_server_load(world);
    super::biofuel::post_server_load(world);
    super::purifier::link_restored(world);
    super::grid::post_server_load(world);
    super::grid_queue::post_server_load(world);
}

/// port: IOEntity.DoServerDestroy → Shutdown; the node leaves the graph (its invokes and the
/// discharge queue with it).
#[crate::probe::hit]
pub fn on_kill(world: &mut World, e: Entity) {
    let Some(id) = super::node_id(world, e) else { return };
    with_io(world, |io| {
        if matches!(io.n(id).kind, Kind::AutoTurret(_)) {
            rsf_io::turret::remove_from_nearby_turrets(io, id);
        }
        rsf_io::rf::do_server_destroy(io, id);
        rsf_io::conn::shutdown(io, id);
        super::life::do_server_destroy(io, id);
        io.m(id).destroyed = true;
        io.invokes.forget(id);
        io.work.forget(id);
        // the client has its EntityDestroy; SendNetworkUpdate* skip a destroyed entity
        io.sends.retain(|&(s, _)| s != id);
    });
    if let Some(mut s) = world.get_resource_mut::<IoState>() {
        s.io.nodes.remove(&id);
        s.ents.remove(&id);
    }
}
