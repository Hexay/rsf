//! A dropped item landing on a stack of the same item joins it (`DroppedItem.OnCollision` →
//! `OnDroppedOn`). In normal play a moving body touching another world item merges; a replay
//! with pins applies the recording's merges instead (`stream_pins` `merges`): which item touched
//! which is PhysX's contacts, no sphere's (docs/server/METABOLISM.md § Dropped items).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use crate::entity::invoke::{Invoke, schedule};
use crate::entity::world_item::{WorldItem, despawn_duration, idle_destroy};
use crate::entity::{NetId, NetIndex, Transform};
use crate::gather::stream_pins::MergePin;
use crate::truth::ItemDefinitions;

const STACK_FX: &str = "assets/bundled/prefabs/fx/notice/stack.world.fx.prefab";
/// Two item spheres touch within this of their summed radii.
const CONTACT_SKIN: f32 = 0.01;
/// How long (pins' clock) a recorded merge waits for its items: ours may drop a frame later.
const PIN_WAIT: f64 = 0.5;

/// A fresh world item matched to a recorded `impacts` body: the recording's uid.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PinnedBody(pub u64);

/// Recorded merges due but waiting for their items.
#[derive(Resource, Debug, Default)]
struct Waiting(Vec<MergePin>);

/// port: DroppedItem.OnDroppedOn — `from` landed on `into` and, if the stack takes it, joins it:
/// `from` destroyed, `into`'s amount summed, its despawn timer restarted, `stack.world.fx` on it.
/// No `NeverCombine` (only dug-up items set it), no `DropReason` (analytics), no re-drop when the
/// amount crosses a `worldModelOverrides` size (not in the truth dump). Returns whether it merged.
pub fn on_dropped_on(world: &mut World, into: Entity, from: Entity) -> bool {
    if into == from {
        return false;
    }
    let (Some(a), Some(b)) = (world.get::<WorldItem>(into), world.get::<WorldItem>(from)) else {
        return false;
    };
    let (mut a, mut b) = (a.0.clone(), b.0.clone());
    let sum = a.amount + b.amount;
    if !a.can_stack(world.resource::<ItemDefinitions>(), a.stackable, &b) || sum > a.stackable || sum == 0 {
        return false;
    }
    b.migrate_ownership(&mut a, b.amount);
    idle_destroy(world, from);
    a.amount = sum;
    let despawn = despawn_duration(world, &a);
    world.entity_mut(into).insert(WorldItem(a));
    // Item.MarkDirty → WorldItem.OnItemDirty → DoItemNetworking.
    schedule(world, into, Invoke::SendItemUpdate, 0.1);
    schedule(world, into, Invoke::IdleDestroy, despawn);
    crate::combat::effects::run_on(world, STACK_FX, into, 0, PVec3::ZERO, PVec3::ZERO, 0, 0);
    true
}

/// port: DroppedItem.OnCollision — each moving body whose item stacks (`MaxStackable() > 1`)
/// offers itself to every world item it touches (`OnDroppedOn` on the one hit), until one takes
/// it. Off in a replay with pins (`fire_pinned` applies the recording's).
pub fn on_contacts(world: &mut World, moved: &[(Entity, f32)]) {
    if world.contains_resource::<crate::gather::pins::SpawnPins>() {
        return;
    }
    for &(e, radius) in moved {
        let Some(p) = world.get::<Transform>(e).map(|t| PVec3::from(t.position)) else { continue };
        if world.get::<WorldItem>(e).is_none_or(|w| w.0.stackable <= 1) {
            continue;
        }
        let reach = radius + super::ITEM_RADIUS + CONTACT_SKIN;
        let mut q = world.query_filtered::<(Entity, &Transform), With<WorldItem>>();
        let mut touching: Vec<(f32, Entity)> = q
            .iter(world)
            .filter(|&(o, _)| o != e)
            .map(|(o, t)| ((PVec3::from(t.position) - p).length(), o))
            .filter(|&(d, _)| d <= reach)
            .collect();
        touching.sort_by(|x, y| x.0.total_cmp(&y.0));
        for (_, o) in touching {
            if on_dropped_on(world, o, e) {
                break;
            }
        }
    }
}

/// The recorded merges due by the pins' clock, applied to the matching items of ours; one whose
/// items are not there yet waits up to `PIN_WAIT`.
pub fn fire_pinned(world: &mut World) {
    let mut due = world.get_resource_mut::<Waiting>().map(|mut w| std::mem::take(&mut w.0)).unwrap_or_default();
    due.extend(crate::populate::pinned::merges_due(world));
    if due.is_empty() {
        return;
    }
    let now = crate::populate::pinned::clock(world).unwrap_or(0.0);
    let mut waiting = Vec::new();
    for m in due {
        match (resolve(world, m.into, m.into_fresh), resolve(world, m.from, m.from_fresh)) {
            (Some(into), Some(from)) => {
                if !on_dropped_on(world, into, from) {
                    tracing::debug!("item_physics: recorded merge {} → {} refused", m.from, m.into);
                }
            }
            _ if now - m.at < PIN_WAIT => waiting.push(m),
            _ => tracing::debug!("item_physics: recorded merge {} → {} unmatched", m.from, m.into),
        }
    }
    world.get_resource_or_init::<Waiting>().0 = waiting;
}

/// Ours for a recorded uid: a fresh one's `PinnedBody`, else the saved entity with that uid.
fn resolve(world: &mut World, uid: u64, fresh: bool) -> Option<Entity> {
    if fresh {
        let mut q = world.query::<(Entity, &PinnedBody)>();
        return q.iter(world).find(|(_, b)| b.0 == uid).map(|(e, _)| e);
    }
    let e = world.resource::<NetIndex>().0.get(&NetId(uid)).copied()?;
    (world.get::<WorldItem>(e).is_some() && world.get::<PinnedBody>(e).is_none()).then_some(e)
}
