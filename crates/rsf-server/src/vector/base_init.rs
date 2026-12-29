//! `ServerInit` vectors of a fresh `DecayEntity`: vanilla's record spans the base chain, which ours runs elsewhere (the spawn).

use bevy_ecs::prelude::{Entity, World};

/// `DecayEntity.ServerInit` over the bench's mid-ServerInit save of a fresh spawn: BaseCombatEntity's
/// `InitializeHealth(StartHealth())` (saved health 0), then the `decayVariance` draw (restored, so
/// `draw_variance`'s gate skips it).
pub fn decay_entity(world: &mut World, e: Entity) -> Result<(), String> {
    let prefab = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id);
    let start = prefab.and_then(|p| world.resource::<crate::truth::Prefabs>().get(p)?.start_health).ok_or("no startHealth")?;
    crate::combat::hurt::server_init(world, e);
    crate::combat::hurt::set_health(world, e, start);
    crate::rand::unpinned_range(world, "DecayEntity.ServerInit", 0.95, 1.0);
    Ok(())
}
