//! The AntiHack state across a player's life: fresh per connection, only the tick path restarted
//! on respawn.

use bevy_ecs::prelude::*;
use rsf_antihack::AntiHackState;

use super::Transform;
use super::antihack::AntiHack;
use super::player::Player;

/// port: BasePlayer.PlayerInit's AddToPlayerCache (AntiHack.OnPlayerAddedToCache) and
/// `TickCache.Reset` — a fresh state where the player stands, once per connection.
pub fn reset(world: &mut World, e: Entity) {
    let (Some(pos), Some(model_flags)) = (
        world.get::<Transform>(e).map(|t| t.position),
        world.get::<Player>(e).map(|p| p.model_state.flags),
    ) else {
        return;
    };
    world.entity_mut(e).insert(AntiHack {
        state: AntiHackState::new(pos.into()),
        model_flags,
    });
}

/// port: BasePlayer.RespawnAt's `TickCache.Reset(position)`: only the tick path restarts; the
/// AntiHack states (violations, `LastAdminCheatTime`, flyhack) carry over within a connection.
pub fn respawn(world: &mut World, e: Entity) {
    let Some(pos) = world.get::<Transform>(e).map(|t| t.position) else {
        return;
    };
    match world.get_mut::<AntiHack>(e) {
        Some(mut ah) => ah.state.teleport(pos.into()),
        None => reset(world, e),
    }
}

/// port: BasePlayer.DismountObject's AntiHack part — speedhack and tick-distance checks paused 5 s.
pub fn on_dismount(world: &mut World, e: Entity) {
    if let Some(mut ah) = world.get_mut::<AntiHack>(e) {
        ah.state.pause_speedhack(5.0);
        ah.state.pause_tick_distance(5.0);
    }
}

/// port: BasePlayer.EndSleeping's `TestNoClipping(position, position)` → `ForceCastNoClip()`: a
/// player waking inside a collider gets 1 s of cast-only noclip checks to walk out of it.
pub fn on_end_sleeping(world: &mut World, e: Entity) {
    let Some(pos) = world.get::<Transform>(e).map(|t| rsf_physics::Vec3::from(t.position)) else {
        return;
    };
    let Some(phys) = world.get_resource::<crate::physics::Physics>().cloned() else {
        return;
    };
    let cfg = world.get_resource_or_init::<super::antihack::AntiHackConfig>().0.clone();
    let env = super::antihack_env::ServerEnv::snapshot(world);
    let Some(c) = rsf_antihack::noclip::test_no_clipping(&cfg, &phys.game(), &env, pos, pos) else {
        return;
    };
    let id = world.get::<super::Networkable>(e).map_or(0, |n| n.id.0);
    if let Some(mut ah) = world.get_mut::<AntiHack>(e) {
        ah.state.force_cast_noclip(1.0);
        tracing::debug!(
            target: "rsf_server::validate",
            "AntiHack ForceCastNoClip at wake, inside {:?} [player {id}]",
            phys.world.describe(c)
        );
    }
}
