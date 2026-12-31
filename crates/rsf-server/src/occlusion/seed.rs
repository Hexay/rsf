//! The window's opening: each player's `lastPlayerVisibility` as vanilla's start mark recorded it
//! (ClockTap `occl_seen`), so pairs seen within `POLL_RATE` before the opening stay valid untested.

use std::collections::HashMap;

use bevy_ecs::prelude::*;

use super::{EYE_OFFSET, Occlusion, OcclusionState};
use crate::clocks::vanilla::{Shift, sim_at};
use crate::entity::player::Player;
use crate::entity::{Networkable, Transform};
use crate::gather::pins::SpawnPins;
use crate::math::Vec3;

/// Seeds `OcclusionState::last_seen` (sim seconds) from each user's start-mark record: the last
/// one at or before the pins' origin. Needs `clocks::vanilla::start` to have run.
pub fn seed(world: &mut World) {
    if !world.contains_resource::<Shift>() || !world.contains_resource::<Occlusion>() {
        return;
    }
    let Some(c) = world.get_resource::<SpawnPins>().map(|p| &p.clocks) else { return };
    let Some(origin) = c.frame_origin else { return };
    let marks: Vec<(u64, Vec<[u64; 2]>)> = c
        .occl_seen
        .iter()
        .filter_map(|(user, ticks)| {
            let mark = ticks.iter().rev().find(|t| t.tt.is_some_and(|tt| f64::from(f32::from_bits(tt)) <= origin))?;
            Some((user.parse().ok()?, mark.pairs.clone()))
        })
        .collect();
    if marks.is_empty() {
        return;
    }
    let players: HashMap<u64, (Entity, u64, Vec3)> = world
        .query::<(Entity, &Networkable, &Player, &Transform)>()
        .iter(world)
        .map(|(e, n, p, tf)| (p.userid, (e, n.id.0, tf.position)))
        .collect();
    for (user, pairs) in marks {
        let Some(&(e, _, pos)) = players.get(&user) else {
            tracing::debug!("occlusion seed: {user} not found");
            continue;
        };
        let last_seen: HashMap<u64, f32> = pairs
            .iter()
            .filter_map(|&[other, bits]| {
                let id = players.get(&other)?.1;
                Some((id, sim_at(world, f64::from(f32::from_bits(bits as u32))) as f32))
            })
            .collect();
        if let Some(mut s) = world.get_mut::<OcclusionState>(e) {
            s.last_seen = last_seen;
            continue;
        }
        let sub = world.resource::<Occlusion>().grid.sub_grid(Vec3::new(pos.x, pos.y + EYE_OFFSET, pos.z));
        world.entity_mut(e).insert(OcclusionState { sub, last_seen, ..Default::default() });
    }
}
