//! OnEntityEnter / OnEntityLeave for the monuments' entity-less triggers (TriggerRadiation,
//! TriggerSafeZone): each physics step's contents, kept here only while a plugin listens. A
//! killed entity leaves without a hook (it is gone before the next step).

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use rsf_plugins::{Hook, subscribed};

use super::trigger_hooks::{TriggerKind, world_enter, world_leave};

/// Each (entity, kind)'s zone indices at the last step.
#[derive(Resource, Debug, Default)]
pub struct ZoneContents(BTreeMap<(Entity, u8), Vec<usize>>);

/// Per frame after `safe_zone_trigger::frame`, on a physics step.
pub fn frame(world: &mut World) {
    if !(subscribed(Hook::OnEntityEnter) || subscribed(Hook::OnEntityLeave)) || !crate::vehicle::hurt::physics_stepped(world) {
        return;
    }
    let safe = crate::world::safe_zone_trigger::overlaps(world);
    let centers: Vec<[f32; 3]> = world
        .get_resource::<crate::world::safe_zones::SafeZones>()
        .map(|z| z.0.iter().map(|z| [z.center.x, z.center.y, z.center.z]).collect())
        .unwrap_or_default();
    update(world, TriggerKind::SafeZone, safe, &centers);
    let (radiation, centers) = crate::metabolism::radiation::contents(world);
    update(world, TriggerKind::Radiation, radiation, &centers);
}

/// Leaves, then enters, of `kind`'s zones against the last step; `now` = (entity, zone) pairs.
fn update(world: &mut World, kind: TriggerKind, now: Vec<(Entity, usize)>, centers: &[[f32; 3]]) {
    let k = kind as u8;
    let mut now_by: BTreeMap<Entity, Vec<usize>> = BTreeMap::new();
    for (e, z) in now {
        now_by.entry(e).or_default().push(z);
    }
    let mut contents = world.remove_resource::<ZoneContents>().unwrap_or_default();
    let mut ents: Vec<Entity> = contents.0.keys().filter(|key| key.1 == k).map(|key| key.0).chain(now_by.keys().copied()).collect();
    ents.sort();
    ents.dedup();
    let center = |z: usize| centers.get(z).copied().unwrap_or_default();
    let (total, zones) = (now_by.values().map(Vec::len).sum::<usize>(), centers.len());
    let mut moved = 0;
    for e in ents {
        let before = contents.0.remove(&(e, k)).unwrap_or_default();
        let after = now_by.remove(&e).unwrap_or_default();
        if world.get_entity(e).is_err() {
            continue;
        }
        for &z in before.iter().filter(|z| !after.contains(z)) {
            world_leave(world, kind, z, center(z), e);
            moved += 1;
        }
        for &z in after.iter().filter(|z| !before.contains(z)) {
            world_enter(world, kind, z, center(z), e);
            moved += 1;
        }
        if !after.is_empty() {
            contents.0.insert((e, k), after);
        }
    }
    if moved > 0 {
        tracing::debug!("zone hooks: {kind:?} {moved} enter/leave, {total} inside, {zones} zones");
    }
    world.insert_resource(contents);
}
