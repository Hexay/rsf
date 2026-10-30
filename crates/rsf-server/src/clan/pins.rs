//! A replay's `clans` pin: vanilla's clans live in its `clans.289.db`, not the window's `.sav`,
//! so the replay pins what its stream showed of the clans that existed when the window opened
//! (each clan's first `ClanInfo`, with its members, or a leaderboard entry).

use super::backend::{Clan, Clans, Role};

/// A pinned clan: the backend's own record (`ClanInfo` fields; no logs or score events).
pub type ClanPin = Clan;

/// The pinned clans put into a fresh backend; a leaderboard-only clan gets the default roles.
pub fn apply(world: &bevy_ecs::world::World, clans: &mut Clans) {
    let Some(pins) = world.get_resource::<crate::gather::pins::SpawnPins>() else {
        return;
    };
    for c in &pins.clans {
        let mut c = c.clone();
        if c.roles.is_empty() {
            c.roles = vec![
                Role { id: 1, rank: 1, name: "Leader".into(), ..Default::default() },
                Role { id: 2, rank: 2, name: "Member".into(), can_access_score_events: true, ..Default::default() },
            ];
        }
        c.sort();
        clans.last_id = clans.last_id.max(c.id);
        clans.clans.insert(c.id, c);
    }
}
