//! The objectives a player's deeds count towards: kills, harvests, freed crates (`MissionObjective_KillEntity`,
//! `_Harvest`, `_FreeCrate`), and the container to open (`_OpenStorageContainer`).

use bevy_ecs::prelude::*;

use super::objective::{can_progress, complete_objective, is_completed, itemid, status, update};
use super::{MissionDef, MissionEventPayload, instance, pm};
use crate::entity::{NetId, NetIndex, Networkable};
use crate::math::unity;
use crate::truth::Prefabs;
use crate::truth::mission_objectives::{Counted, ObjectiveKind};

/// What an event adds to the count; `None`: not heard.
fn heard(world: &World, player: Entity, what: &Counted, kind: i32, payload: &MissionEventPayload, amount: f32) -> Option<f32> {
    match what {
        Counted::Kills(targets) if kind == pm::event::KILL_ENTITY => {
            let own = world.get::<Networkable>(player).is_some_and(|n| n.id.0 == payload.network_identifier);
            let prefabs = world.resource::<Prefabs>();
            let hit = targets.iter().any(|t| prefabs.id_of(t) == Some(payload.uint_identifier));
            (own && hit).then_some(payload.int_identifier as f32) // as-ok: C# float += int
        }
        Counted::Harvest(items) if kind == pm::event::HARVEST => {
            items.iter().any(|i| itemid(world, i) == Some(payload.int_identifier)).then(|| amount.trunc())
        }
        Counted::FreedCrates if kind == pm::event::FREE_CRATE => Some(amount.trunc()),
        _ => None,
    }
}

/// port: MissionObjective_KillEntity.ProcessMissionEvent — TODO(exact): `pingTargets` and `countExisting`, set on no mission.
/// port: MissionObjective_Harvest.ProcessMissionEvent
/// port: MissionObjective_FreeCrate.ProcessMissionEvent
/// port: MissionObjective_OpenStorageContainer.ProcessMissionEvent
#[allow(clippy::too_many_arguments)]
#[crate::probe::hit]
pub(super) fn process_mission_event(
    world: &mut World,
    player: Entity,
    i: usize,
    o: usize,
    def: &MissionDef,
    kind: i32,
    payload: &MissionEventPayload,
    amount: f32,
) {
    if is_completed(world, player, i, o) || !can_progress(world, player, i, o, def) {
        return;
    }
    match &def.objectives[o].kind {
        ObjectiveKind::Count { what, amount: target } => {
            let Some(n) = heard(world, player, what, kind, payload, amount) else { return };
            update(world, player, i, o, |s| s.progress_current += n);
            if status(world, player, i, o).progress_current >= *target as f32 {
                complete_objective(world, player, i, o, def);
            }
            pm::missions_dirty(world, player, true);
        }
        ObjectiveKind::OpenStorage { .. } if kind == pm::event::OPEN_STORAGE && opens_target(world, player, i, &def.objectives[o].kind, payload) => {
            complete_objective(world, player, i, o, def);
        }
        _ => {}
    }
}

fn opens_target(world: &World, player: Entity, i: usize, kind: &ObjectiveKind, payload: &MissionEventPayload) -> bool {
    let ObjectiveKind::OpenStorage { class, name, near, min_dist, .. } = kind else { return false };
    let is_target = world.resource::<Prefabs>().get(payload.uint_identifier).is_some_and(|p| {
        let file = p.path.rsplit('/').next().and_then(|f| f.strip_suffix(".prefab"));
        p.type_name == *class && file.is_some_and(|f| f.eq_ignore_ascii_case(name))
    });
    let Some(e) = world.resource::<NetIndex>().0.get(&NetId(payload.network_identifier)).copied().filter(|_| is_target) else { return false };
    if near.trim().is_empty() {
        return true;
    }
    let point = instance(world, player, i).and_then(|m| m.point(near)).unwrap_or_default();
    unity::sqr_magnitude(point - crate::entity::bounds::world_frame(world, e).0) <= min_dist * min_dist
}

/// port: BaseCombatEntity.Die — its part before `OnDied`: a player's kill. TODO(exact): the killer's team hears it too;
/// only the deep sea hunt counts a teammate's.
#[crate::probe::hit]
pub fn on_killed(world: &mut World, e: Entity, killer: Option<Entity>) {
    let Some(killer) = killer.filter(|&k| k != e && world.get::<crate::entity::player::Player>(k).is_some()) else { return };
    if crate::entity::hierarchy_port::is_npc(world, killer) {
        return;
    }
    let payload = MissionEventPayload {
        network_identifier: crate::deployable::ctx::net_id(world, killer),
        uint_identifier: world.get::<Networkable>(e).map_or(0, |n| n.prefab_id),
        int_identifier: 1,
        world_position: crate::entity::bounds::world_frame(world, e).0,
        ..Default::default()
    };
    pm::process_mission_event(world, killer, pm::event::KILL_ENTITY, &payload, 0.0);
}
