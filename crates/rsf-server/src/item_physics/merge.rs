//! A dropped item landing on a stack of the same item joins it (`DroppedItem.OnCollision` →
//! `OnDroppedOn`). In normal play a moving body touching another world item merges; a replay
//! with pins applies the recording's merges instead (`stream_pins` `merges`): which item touched
//! which is PhysX's contacts, no sphere's (docs/server/METABOLISM.md § Dropped items).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use crate::entity::invoke::Invoke;
use crate::entity::world_item::{WorldItem, despawn_duration, idle_destroy};
use crate::entity::Transform;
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
/// A sum crossing a `worldModelOverrides` size re-drops the stack (`redrop`). No `NeverCombine`
/// (only dug-up items set it), no `DropReason` (analytics). Returns whether it merged.
#[crate::probe::hit]
pub fn on_dropped_on(world: &mut World, into: Entity, from: Entity) -> bool {
    if into == from {
        return false;
    }
    let (Some(a), Some(b)) = (world.get::<WorldItem>(into), world.get::<WorldItem>(from)) else {
        return false;
    };
    let (mut a, mut b) = (a.0.clone(), b.0.clone());
    if crate::plugins::interact_hooks::combine_dropped(world, (into, &a), (from, &b)) {
        return false;
    }
    let sum = a.amount + b.amount;
    let defs = world.resource::<ItemDefinitions>();
    if !a.can_stack(defs, a.stackable, &b) || sum > a.stackable || sum == 0 {
        return false;
    }
    let model = |n: i32| defs.get(a.itemid).map_or(-1, |d| d.world_model_index(n));
    let new_model = model(a.amount) != model(sum);
    b.migrate_ownership(&mut a, b.amount);
    idle_destroy(world, from);
    a.amount = sum;
    let despawn = despawn_duration(world, &a);
    world.entity_mut(into).insert(WorldItem::new(a));
    // Item.MarkDirty → WorldItem.OnItemDirty: InvalidateNetworkCache, DoItemNetworking.
    crate::entity::net_cache::invalidate(world, into);
    crate::entity::invoke_lockstep::send_item_update(world, into);
    crate::entity::invoke_lockstep::invoke(world, into, Invoke::IdleDestroy, despawn);
    crate::combat::effects::run_on(world, STACK_FX, into, 0, PVec3::ZERO, PVec3::ZERO, 0, 0);
    let uid = world.get::<crate::entity::Networkable>(into).map_or(0, |n| n.id.0);
    tracing::debug!("item_physics: merged into {uid} (amount {sum}, redrop {new_model})");
    if new_model {
        redrop(world, into);
    }
    true
}

/// OnDroppedOn's `item.Drop(transform.position, Vector3.zero, transform.rotation)`: the stack's
/// world model changed, so the item leaves `e` (`RemoveFromWorld`: killed, item kept) for a fresh
/// DroppedItem at rest in the same pose.
fn redrop(world: &mut World, e: Entity) {
    let Some(item) = world.get::<WorldItem>(e).map(|w| w.0.clone()) else { return };
    let Some(pos) = world.get::<Transform>(e).map(|t| t.position) else { return };
    let rotation = crate::entity::bounds::rotation_of(world, e);
    crate::entity::kill::kill(world, e);
    crate::entity::world_item::drop_turned(world, item, pos, PVec3::ZERO, Some(rotation));
}

/// port: DroppedItem.OnCollision — `me` hit `hit`: if `me`'s item stacks (`MaxStackable() > 1`)
/// and `hit` is a world item, `hit.OnDroppedOn(me)`. Returns whether it merged.
#[crate::probe::hit]
pub fn on_collision(world: &mut World, me: Entity, hit: Entity) -> bool {
    if world.get::<WorldItem>(me).is_none_or(|w| w.0.stackable <= 1) || world.get::<WorldItem>(hit).is_none() {
        return false;
    }
    on_dropped_on(world, hit, me)
}

/// The sphere's contacts: each moving body offers itself (`on_collision`) to every world item
/// it touches, nearest first, until one takes it. Off in a replay with pins (`fire_pinned`
/// applies the recording's).
pub fn on_contacts(world: &mut World, moved: &[(Entity, f32)]) {
    if crate::populate::pinned::active(world) {
        return;
    }
    // a world model without colliders touches nothing (`world_model::item_sphere`)
    let centre = |world: &World, w: &WorldItem, t: &Transform| {
        let (radius, offset) = super::world_model::item_sphere(world, w.0.itemid, w.0.amount)?;
        Some((PVec3::from(t.position) + rsf_physics::v3(0.0, offset, 0.0), radius))
    };
    for &(e, _) in moved {
        let (Some(t), Some(w)) = (world.get::<Transform>(e), world.get::<WorldItem>(e)) else { continue };
        if w.0.stackable <= 1 {
            continue;
        }
        let Some((p, radius)) = centre(world, w, t) else { continue };
        let mut q = world.query::<(Entity, &Transform, &WorldItem)>();
        let mut touching: Vec<(f32, Entity)> = q
            .iter(world)
            .filter(|&(o, ..)| o != e)
            .filter_map(|(o, t, w)| {
                let (c, r) = centre(world, w, t)?;
                Some(((c - p).length() - r, o))
            })
            .filter(|&(d, _)| d <= radius + CONTACT_SKIN)
            .collect();
        touching.sort_by(|x, y| x.0.total_cmp(&y.0));
        for (_, o) in touching {
            if on_collision(world, e, o) {
                break;
            }
        }
    }
}

/// `RSF_PX_MERGES=1` (with `+rsf.physx 1`): a pinned replay takes merges from PhysX's touches,
/// not the recording (docs/server/PHYSX.md § Merges).
pub fn physx_drives_pinned() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("RSF_PX_MERGES").is_ok_and(|v| v == "1"))
}

/// The recorded merges due by the pins' clock, applied to the matching items of ours; one whose
/// items are not there yet waits up to `PIN_WAIT`.
pub fn fire_pinned(world: &mut World) {
    if physx_drives_pinned() && world.get_resource::<crate::config::ServerConfig>().is_some_and(|c| c.physx) {
        return;
    }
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
    let e = crate::entity::id_pins::pinned_entity(world, uid)?;
    (world.get::<WorldItem>(e).is_some() && world.get::<PinnedBody>(e).is_none()).then_some(e)
}
