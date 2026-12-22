//! `BasePlayer.botColliderWorkQueue`: bots' (NPC players') collider refresh, one pass a frame.

use bevy_ecs::prelude::*;

use super::colliders::{refresh_due_with, set_player_shape};

/// The queue's `ListHashSet` (insertion order, swap-remove) and its round-robin cursor.
#[derive(Resource, Default)]
pub struct BotColliderQueue {
    list: Vec<Entity>,
    current: usize,
}

/// port: PersistentObjectWorkQueue.Add — for a bot's ServerInit or EndSleeping.
#[crate::probe::hit]
pub fn add(world: &mut World, e: Entity) {
    let mut q = world.get_resource_or_insert_with(BotColliderQueue::default);
    if !q.list.contains(&e) {
        q.list.push(e);
    }
}

/// port: BotColliderWorkQueue.OnRemoved — a sleeping bot's forced refresh.
#[crate::probe::hit]
pub fn remove(world: &mut World, e: Entity) {
    let Some(mut q) = world.get_resource_mut::<BotColliderQueue>() else { return };
    let Some(i) = q.list.iter().position(|&x| x == e) else { return };
    q.list.swap_remove(i);
    let asleep = world.get::<super::player::Player>(e).is_some_and(|p| p.flags & super::player::flags::SLEEPING != 0);
    if asleep {
        super::colliders::refresh_player_collider(world, e);
    }
}

/// port: PersistentObjectWorkQueue.RunList(double) — `botColliderFrameBudgetMs` → ServerUpdateBots — every bot
/// from the cursor round; the 0.05 ms budget is taken as never hit (vanilla's draws fit one pass).
#[crate::probe::hit]
pub fn run(world: &mut World) {
    let Some(q) = world.get_resource::<BotColliderQueue>() else { return };
    let list = q.list.clone();
    let start = if q.current >= list.len() { 0 } else { q.current };
    for k in 0..list.len() {
        let e = list[(start + k) % list.len()];
        if world.get_entity(e).is_ok() {
            server_update_bots(world, e);
        }
    }
    world.resource_mut::<BotColliderQueue>().current = start;
}

/// port: BasePlayer.BotColliderWorkQueue.RunJob
/// port: BasePlayer.ServerUpdateBots — `RefreshColliderSize(false)`; a bot's collider is always enabled.
#[crate::probe::hit]
pub fn server_update_bots(world: &mut World, e: Entity) {
    if refresh_due_with(world, e, false, true) {
        let shape = super::colliders::PlayerShape::of(world, e);
        set_player_shape(world, e, shape);
    }
}
