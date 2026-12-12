//! What the animal drivers read from the network: every prefab entity's flags, and animal
//! montage RPCs queued for `anim::montage`.

use crate::anim::montage::{MontageKind, PendingMontages};
use bevy::prelude::*;
use rsf_client::rpc::ServerRpc;
use rsf_net::Packet;

/// The entity's latest `BaseEntity.flags` (prefab entities, not players).
#[derive(Component, Clone, Copy)]
pub struct NetFlags(pub i32);

/// Queues an animal montage RPC for the entity's instance root (`root_of` its network id).
pub fn queue_montage(
    p: &Packet,
    root_of: impl Fn(u64) -> Option<Entity>,
    montages: &mut PendingMontages,
    now: f32,
) {
    let Packet::RpcMessage(m) = p else { return };
    let kind = match ServerRpc::parse(m) {
        Ok(ServerRpc::PlayMontage { state, additive: false }) => MontageKind::Play(state),
        Ok(ServerRpc::PlayMontage { state, additive: true }) => MontageKind::Additive(state),
        Ok(ServerRpc::StopMontage) => MontageKind::Stop,
        _ => return,
    };
    if let Some(root) = root_of(m.entity) {
        montages.push(root, kind, now);
    }
}
