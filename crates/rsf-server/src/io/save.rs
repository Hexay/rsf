//! `IOEntity.Save` and the classes' generic fields, from the node and the entity's [`IoProto`].

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, IOEntityIOConnection as ProtoSlot};

use super::IoState;
use super::spawn::IoProto;
use crate::entity::Networkable;
use crate::entity::save::SaveInfo;

fn connect(p: &mut ProtoSlot, s: &rsf_io::graph::Slot) {
    p.connected_id = NetworkableId(s.connected.unwrap_or(0));
    p.connected_to_slot = s.connected_to_slot;
    p.in_use = s.connected.is_some();
}

/// port: IOEntity.Save, ElectricBattery.Save, TimerSwitch.Save, ElectricalBranch.Save,
/// PressButton.Save, RFBroadcaster.Save, RFReceiver.Save, DoorManipulator.Save
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id.0) else { return };
    let Some(n) = world.get_resource::<IoState>().and_then(|s| s.io.nodes.get(&id)) else { return };
    let Some(proto) = world.get::<IoProto>(e) else { return };
    let mut io = proto.0.clone();
    for (p, s) in io.inputs.iter_mut().zip(&n.inputs) {
        connect(p, s);
    }
    for (k, (p, s)) in io.outputs.iter_mut().zip(&n.outputs).enumerate() {
        connect(p, s);
        if proto.1.get(k).copied().flatten() != s.connected {
            p.line_point_list.clear();
            p.line_anchor_list.clear();
        }
    }
    match &n.kind {
        Kind::Battery(b) => io.generic_float1 = b.rust_watt_seconds,
        Kind::Timer(t) => (io.generic_float1, io.generic_float2) = (t.time_passed, t.timer_length),
        Kind::Branch { branch_amount } => io.generic_int1 = *branch_amount,
        Kind::PressButton(p) => io.generic_float1 = p.press_duration,
        Kind::RfBroadcaster { frequency } | Kind::RfReceiver { frequency } if info.for_disk => io.generic_int1 = *frequency,
        Kind::DoorManipulator(d) => {
            io.generic_ent_ref1 = NetworkableId(d.target_door.unwrap_or(0));
            io.generic_int1 = d.power_action;
        }
        Kind::CustomDoor(c) => io.generic_ent_ref1 = NetworkableId(c.target_door.unwrap_or(0)),
        _ => {}
    }
    msg.io_entity = Some(Box::new(io));
}
