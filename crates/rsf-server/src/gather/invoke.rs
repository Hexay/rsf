//! `MonoBehaviour.Invoke` for the gather entities: delayed calls, run every frame when due.

use bevy_ecs::prelude::*;

use super::{ore, tree};
use crate::entity::kill;
use crate::sim::SimTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Invoke {
    /// `TreeEntity.DelayedKill`
    Kill,
    /// `TreeEntity.StopBonusGame`
    StopBonusGame,
    /// `OreResourceEntity.RespawnBonus`
    RespawnBonus,
    /// `StagedResourceEntity.UpdateNetworkStage`
    UpdateNetworkStage,
}

#[derive(Component, Debug, Clone, Default)]
pub struct Invokes(pub Vec<(f32, Invoke)>);

/// `Invoke(action, delay)`. The callers that `CancelInvoke` first (`DelayedBonusSpawn`,
/// `StartBonusGame`) replace a pending call; `OnHealthChanged`'s stage update keeps the first.
pub fn schedule(world: &mut World, e: Entity, kind: Invoke, delay: f32) {
    let at = world.resource::<SimTime>().seconds() + delay;
    let mut inv = world.get::<Invokes>(e).cloned().unwrap_or_default();
    if kind == Invoke::UpdateNetworkStage && inv.0.iter().any(|(_, k)| *k == kind) {
        return;
    }
    inv.0.retain(|(_, k)| *k != kind);
    inv.0.push((at, kind));
    world.entity_mut(e).insert(inv);
}

/// Runs every due invoke (Inbound schedule), in entity-id then time order.
pub fn run_invokes(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let mut due: Vec<(u64, f32, Entity, Invoke)> = Vec::new();
    let mut q = world.query::<(Entity, &crate::entity::Networkable, &mut Invokes)>();
    for (e, net, mut inv) in q.iter_mut(world) {
        inv.0.retain(|&(at, kind)| {
            let fire = at <= now;
            if fire {
                due.push((net.id.0, at, e, kind));
            }
            !fire
        });
    }
    due.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    for (_, _, e, kind) in due {
        if world.get_entity(e).is_err() {
            continue;
        }
        match kind {
            Invoke::Kill => kill::kill(world, e),
            Invoke::StopBonusGame => tree::stop_bonus_game(world, e),
            Invoke::RespawnBonus => ore::respawn_bonus(world, e),
            Invoke::UpdateNetworkStage => super::stage::update_network_stage(world, e),
        }
    }
}
