//! `IOEntity.Save` from the node and the entity's [`IoProto`], then each class's override
//! (`save_class`).

use bevy_ecs::prelude::*;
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

/// port: IOEntity.Save
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    crate::entity::save_chain::base(world, e, info, msg, "IOEntity");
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
    super::save_class::save(world, e, id, n, info, &mut io, msg);
    if info.for_disk {
        super::disk_fields::save(world, e, &n.kind, msg);
    }
    super::industrial::save(world, e, &n.kind, info.for_disk, msg);
    super::audio::save(world, e, id, msg);
    super::save_class::sphere_radius(&n.kind, msg);
    msg.io_entity = Some(Box::new(io));
}

crate::probe::inventory::submit! { crate::entity::save_chain::SaveLink { class: "IOEntity", run: save } }
