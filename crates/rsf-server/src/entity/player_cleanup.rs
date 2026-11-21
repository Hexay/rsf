//! BasePlayer's teardown helpers: fired projectiles, loot, pools (breadth pass, unwired).

use bevy_ecs::prelude::*;

/// port: BasePlayer.FreeFiredProjectile — Analytics (not run) and the pool: nothing to free here.
#[crate::probe::hit]
pub fn free_fired_projectile(_world: &mut World, _player: Entity, _id: i32) {}

/// port: BasePlayer.ClearFiredProjectiles
#[crate::probe::hit]
pub fn clear_fired_projectiles(world: &mut World, player: Entity) {
    let ids: Vec<i32> = world.get::<crate::guns::fired::FiredProjectiles>(player).map_or_else(Vec::new, |f| f.0.keys().copied().collect());
    for id in ids {
        free_fired_projectile(world, player, id);
    }
    if let Some(mut f) = world.get_mut::<crate::guns::fired::FiredProjectiles>(player) {
        f.0.clear();
    }
}

/// `hasOpenedLoot`.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct OpenedLoot(pub bool);

/// port: BasePlayer.HasClosedLoot — cancels `InflictRadsFromContainer`, `hasOpenedLoot = false`.
#[crate::probe::hit]
pub fn has_closed_loot(world: &mut World, player: Entity) {
    // TODO(exact): needs the InflictRadsFromContainer invoke (not modelled).
    world.entity_mut(player).insert(OpenedLoot(false));
}

/// port: BasePlayer.FreeUnoccludedSubscribers — returns the list to the pool.
#[crate::probe::hit]
pub fn free_unoccluded_subscribers(_world: &mut World, _player: Entity) {
    // TODO(exact): ours keeps unoccluded subscribers in `occlusion::Occlusion` (private), cleared there.
}

/// port: BasePlayer.ResetArgumentArray
#[crate::probe::hit]
pub fn reset_argument_array<T>(target: &mut [Option<T>]) {
    for t in target.iter_mut() {
        *t = None;
    }
}

/// `BasePlayer.freeBotIds` / `botIdCounter`.
#[derive(Resource, Debug, Clone, Default)]
pub struct BotIds {
    pub free_bot_ids: Vec<u64>,
    pub bot_id_counter: u64,
}

/// port: BasePlayer.ReserveBotIds — the gaps below each used id are free; the counter goes past the last.
#[crate::probe::hit]
pub fn reserve_bot_ids(world: &mut World, used_ids: &mut [u64]) {
    used_ids.sort_unstable();
    let mut ids = world.get_resource_or_insert_with(BotIds::default);
    ids.free_bot_ids.clear();
    let mut num = 1u64;
    for &used in used_ids.iter() {
        // gotcha: a duplicate id is below `num` and never met — vanilla's loop spins on it too
        while num != used {
            ids.free_bot_ids.push(num);
            num += 1;
        }
        num = used + 1;
    }
    ids.bot_id_counter = num;
}

/// port: BasePlayer.ClearDesigningAIEntity
#[crate::probe::hit]
pub fn clear_designing_ai_entity(_world: &mut World, _player: Entity) {
    // TODO(exact): needs IAIDesign.StopDesigning (AI design mode isn't modelled: `designingAIEntity` is always null).
}
