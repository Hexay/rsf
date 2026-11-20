//! Industrial entities' host side: `IndustrialEntity.Queue` (an `ObjectWorkQueue`: FIFO, each
//! entity once), the crafter (`crafter`, its RPCs `crafter_rpc`) and the conveyor (`conveyor`).
//! The IO side is rsf-io's. See docs/server/DEPLOYABLES.md § Industrial.

pub mod adaptor;
pub mod adaptor_name;
pub mod adaptor_sort;
pub mod conveyor;
pub mod conveyor_filter;
pub mod conveyor_frames;
pub mod conveyor_move;
pub mod conveyor_rpc;
pub mod crafter;
pub mod crafter_rpc;
pub mod hopper;
pub mod storage;

use std::collections::VecDeque;

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;

use super::IoState;

/// `IndustrialEntity.Queue` by net id.
#[derive(Resource, Debug, Default)]
pub struct IndustrialQueue(VecDeque<u64>);

/// port: ObjectWorkQueue.Add — once while queued.
#[crate::probe::hit]
pub fn add(world: &mut World, id: u64) {
    let q = &mut world.get_resource_or_init::<IndustrialQueue>().0;
    if !q.contains(&id) {
        q.push_back(id);
    }
}

/// port: ObjectWorkQueue.RunQueue (`IndustrialEntity.RunQueue`, ServerMgr after the life story
/// queue) — every queued job: the budget is wall time, so the whole queue runs, as the tap's
/// RSF_DETERMINISM does.
#[crate::probe::hit]
pub fn run_queue(world: &mut World) {
    while let Some(id) = world.get_resource_mut::<IndustrialQueue>().and_then(|mut q| q.0.pop_front()) {
        let Some((e, kind)) = node(world, id) else { continue };
        match kind {
            Kind::Crafter => crafter::run_job(world, e, id),
            Kind::Conveyor(_) => conveyor::run_conveyor(world, e, id),
            Kind::Hopper => hopper::run_job(world, id),
            _ => {}
        }
    }
}

/// The live node's entity and kind.
fn node(world: &World, id: u64) -> Option<(Entity, Kind)> {
    let s = world.get_resource::<IoState>()?;
    let n = s.io.nodes.get(&id).filter(|n| !n.destroyed)?;
    Some((*s.ents.get(&id)?, n.kind.clone()))
}

/// The industrial classes' `Save` parts (`io::save`).
pub fn save(world: &World, e: Entity, kind: &Kind, for_disk: bool, msg: &mut rsf_proto::generated::protobuf::Entity) {
    match kind {
        Kind::Crafter => crafter::save(world, e, for_disk, msg),
        Kind::StorageAdaptor { .. } => adaptor::save(world, e, msg),
        Kind::Conveyor(_) => conveyor_rpc::save(world, e, msg),
        _ => {}
    }
}

/// The industrial classes' `ServerInit` / `Load(fromDisk)` after their node exists.
pub fn server_init(world: &mut World, e: Entity) {
    let Some(id) = super::node_id(world, e) else { return };
    match node(world, id) {
        Some((_, Kind::Crafter)) => crafter::server_init(world, e, id),
        Some((_, Kind::StorageAdaptor { .. })) => adaptor::server_init(world, e),
        Some((_, Kind::Conveyor(_))) => conveyor_rpc::server_init(world, e, id),
        _ => {}
    }
}
