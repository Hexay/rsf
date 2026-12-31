//! A vine's rider: how far they swung, and the vine they change to.

use bevy_ecs::prelude::*;

use super::swing::{get_target_destination, point, run, run_mut};
use super::trees::{self, FORWARD, vines};
use super::{is_vine, position, rotation};
use crate::entity::bounds;
use crate::entity::player::{Player, buttons};
use crate::math::mathf::round_to_int;
use crate::math::unity::{distance_2d, distance_v, rotate};

const DISTANCE: &str = "vine_distance";

/// port: VineMountable.OnPlayerMounted
#[crate::probe::hit]
pub fn on_player_mounted(world: &mut World, vine: Entity) {
    if is_vine(world, vine) {
        let at = position(world, vine);
        run_mut(world, vine).swung_from = Some(at);
    }
}

/// port: VineMountable.OnPlayerDismounted
#[crate::probe::hit]
pub fn on_player_dismounted(world: &mut World, vine: Entity, player: Entity) {
    if !is_vine(world, vine) {
        return;
    }
    let Some(from) = run_mut(world, vine).swung_from.take() else { return };
    if world.get::<Player>(player).is_none() || crate::entity::player_flags::is_bot(world, player) {
        return;
    }
    let far = round_to_int(distance_2d(from, position(world, vine)));
    if far > 0 {
        crate::entity::life_story::add_life_stat(world, player, DISTANCE, far);
        let life = world.get::<Player>(player).and_then(|p| p.life_story.as_ref());
        if life.is_some_and(|l| l.generic_stats.iter().any(|s| s.key.as_deref() == Some(DISTANCE) && s.value >= 250)) {
            crate::entity::player_state::give_achievement(world, player, "VINE_SWINGING");
        }
    }
}

/// port: VineMountable.PlayerServerInput — a rider past halfway holding USE changes to a vine at the far end.
/// `VineMountable.allowChaining` is true (convars.json default).
#[crate::probe::hit]
pub fn player_server_input(world: &mut World, player: Entity, vine: Entity) {
    if !is_vine(world, vine) {
        return;
    }
    let held = world.get::<Player>(player).map_or(0, |p| p.buttons.0);
    run_mut(world, vine).chain_target = None;
    let Some(r) = run(world, vine).cloned() else { return };
    let Some(to) = point(world, r.destination).filter(|_| !r.descending && r.current_time > 0.5) else { return };
    if held & buttons::USE == 0 {
        return;
    }
    let mut near = Vec::new();
    vines(world).grids.mountables.query(to.position.x, to.position.z, 5.0, &mut near);
    let (at, forward) = (position(world, vine), rotate(rotation(world, vine), FORWARD));
    let next = near.into_iter().filter_map(|id| trees::entity(world, id)).find(|&e| {
        e != vine
            && bounds::distance(world, e, to.position) < 5.0
            && get_target_destination(world, e, at, forward).is_some_and(|(_, angle)| angle < 90.0)
    });
    run_mut(world, vine).chain_target = next;
}

/// port: VineMountable.AntiHackVelocity
#[crate::probe::hit]
pub fn antihack_velocity(world: &World, vine: Entity) -> f32 {
    let Some(r) = run(world, vine) else { return 1.0 };
    let (Some(a), Some(b)) = (point(world, r.origin), point(world, r.destination)) else { return 1.0 };
    let speed = super::swing::float(world, vine, "moveSpeed");
    let time = if speed > 0.0 { 1.0 / speed } else { 1.0 };
    (distance_v(a.position, b.position) / time).clamp(1.0, 50.0)
}
