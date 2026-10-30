//! Growables and planters, mixing and cooking tables, chicken coops and farm animals; research
//! tables, repair benches, workbenches.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::Handler;
use crate::entity::save::SaveInfo;

pub fn handler(key: &str) -> Option<Handler> {
    Some(match key {
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {}

pub fn run_timer(_world: &mut World, _e: Entity, t: Timer) {
    match t {}
}

pub fn server_init(_world: &mut World, _e: Entity) {}

pub fn save(_world: &World, _e: Entity, _info: SaveInfo, _msg: &mut ProtoEntity) {}
