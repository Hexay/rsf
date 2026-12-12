//! The lift's two server triggers. Boxes from the prefab dump (`rsf-assets-scan --prefab
//! assets/prefabs/deployable/elevator/elevator_lift.prefab`), the whitelist from truth's
//! `vehicleWhitelist`: `VehicleTrigger` (TriggerNotify on Vehicle_World) gates `CanMove`;
//! `HurtTrigger` (CrushTrigger, on only while the lift moves to a lower floor) hurts what is
//! under it.

use bevy_ecs::prelude::*;
use rsf_physics::layers::{bit, layer, mask};
use rsf_physics::{Obb, QueryFilter, Vec3, Volume, v3};

use crate::entity::bounds::rotation_of;
use crate::entity::{NetIndex, Networkable, Transform};
use crate::physics::Physics;
use crate::sim::SimTime;

/// `VehicleTrigger`'s BoxCollider: at the lift's origin, 2 m cube.
const VEHICLE_HALF: Vec3 = v3(1.0, 1.0, 1.0);
/// `HurtTrigger`'s transform and BoxCollider (2.2 × 0.13 × 2.2).
const CRUSH_AT: Vec3 = v3(0.0, -1.15, 0.0);
const CRUSH_HALF: Vec3 = v3(1.1, 0.065, 1.1);
/// `DamagePerSecond`, `DamageTickRate`.
const CRUSH_DPS: f32 = 300.0;
const CRUSH_RATE: f32 = 0.25;

/// The CrushTrigger's `entityContents` and its repeating `OnTick` (a lift whose trigger is
/// active).
#[derive(Component, Debug, Default, Clone)]
pub struct Crush {
    /// The overlap the previous physics step saw (it takes effect one step later, as
    /// `vehicle::hurt`'s).
    seen: Vec<Entity>,
    contents: Vec<Entity>,
    next_tick: Option<f32>,
}

fn obb(world: &World, l: Entity, at: Vec3, half: Vec3) -> Option<Obb> {
    let pos: Vec3 = world.get::<Transform>(l)?.position.into();
    let rot = rotation_of(world, l);
    Some(Obb { center: pos + rot.rotate(at), rotation: rot, half })
}

/// The entities whose colliders on `mask` overlap the box, by net id.
fn overlapping(world: &World, b: Obb, mask: i32) -> Vec<Entity> {
    let phys = world.resource::<Physics>();
    let mut refs = Vec::new();
    phys.world.trigger_overlap(&Volume::Box(b), &QueryFilter::mask(mask), &mut refs);
    let mut ids: Vec<u64> = refs.into_iter().filter_map(|r| phys.world.describe(r).map(|(_, o)| o)).collect();
    ids.sort_unstable();
    ids.dedup();
    let index = &world.resource::<NetIndex>().0;
    ids.into_iter().filter_map(|id| index.get(&crate::entity::NetId(id)).copied()).collect()
}

fn stem(path: &str) -> &str {
    let file = path.rsplit('/').next().unwrap_or(path);
    file.strip_suffix(".prefab").unwrap_or(file)
}

/// port: ElevatorLift.CanMove — every entity in the VehicleTrigger is a whitelisted prefab
/// (truth names them `Type:rootName`; a prefab's root is named as its file). Gotcha: the
/// overlap is taken at the call, not from the physics step's enter/leave.
#[crate::probe::hit]
pub fn can_move(world: &World, l: Entity) -> bool {
    let Some(b) = obb(world, l, Vec3::ZERO, VEHICLE_HALF) else { return true };
    let allowed: Vec<String> = crate::deployable::ctx::prefab(world, l)
        .and_then(|p| p.io.as_ref()?.get("vehicleWhitelist")?.as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|v| v.as_str()?.split_once(':').map(|(_, n)| n.to_ascii_lowercase()))
        .collect();
    overlapping(world, b, bit(layer::VEHICLE_WORLD)).into_iter().all(|e| {
        crate::deployable::ctx::prefab(world, e).is_some_and(|p| allowed.iter().any(|a| *a == stem(&p.path).to_ascii_lowercase()))
    })
}

/// port: ElevatorLift.ToggleHurtTrigger — `SetActive`: on, the trigger starts empty; off
/// (`OnDisable`), its contents leave and `OnEmpty` cancels the tick.
#[crate::probe::hit]
pub fn toggle_hurt_trigger(world: &mut World, l: Entity, on: bool) {
    if world.get_entity(l).is_err() {
        return;
    }
    if on {
        if world.get::<Crush>(l).is_none() {
            world.entity_mut(l).insert(Crush::default());
        }
    } else {
        world.entity_mut(l).remove::<Crush>();
    }
}

/// port: TriggerBase.OnEntityEnter for the lifts'
/// CrushTriggers: contents each physics step, `InvokeRepeating(OnTick, 0, 1 / DamageTickRate)`
/// while any.
/// port: TriggerBase.OnEntityLeave
/// port: TriggerHurt.OnObjects
/// port: TriggerHurt.OnEmpty
/// port: TriggerHurt.OnTick
#[crate::probe::hit]
pub fn frame(world: &mut World) {
    let mut lifts: Vec<(u64, Entity)> = crate::entity::net_cached::with_query::<(Entity, &Networkable), With<Crush>, _>(world, |q, world| {
        q.iter(world).map(|(e, n)| (n.id.0, e)).collect()
    });
    lifts.sort_unstable();
    if lifts.is_empty() {
        return;
    }
    let stepped = crate::vehicle::hurt::physics_stepped(world);
    let now = world.resource::<SimTime>().seconds();
    for (_, l) in lifts {
        // SetHurtTriggerActive's `DescendingHurtTrigger != null`: no trigger, no OnTick
        let Some(layers) = crate::entity::trigger_port::prefab_layers(world, l, "DescendingHurtTrigger") else { continue };
        let Some(mut s) = world.get::<Crush>(l).cloned() else { continue };
        if stepped {
            let inside = obb(world, l, CRUSH_AT, CRUSH_HALF).map_or(Vec::new(), |b| overlapping(world, b, layers));
            s.contents = std::mem::replace(&mut s.seen, inside);
        }
        // a dead player's colliders go (`RemoveFromTriggers`): it leaves at once
        s.contents.retain(|&e| {
            world.get_entity(e).is_ok()
                && (world.get::<crate::entity::player::Player>(e).is_none() || world.get::<crate::entity::colliders::EntityColliders>(e).is_some())
        });
        if s.contents.is_empty() {
            s.next_tick = None;
        } else if *s.next_tick.get_or_insert(now) <= now {
            s.next_tick = s.next_tick.map(|t| t + 1.0 / CRUSH_RATE);
            for e in s.contents.clone() {
                on_tick(world, l, e);
            }
        }
        if world.get_entity(l).is_ok() && world.get::<Crush>(l).is_some() {
            world.entity_mut(l).insert(s);
        }
    }
}

/// port: CrushTrigger.CanHurt for one occupant: its centre at or below the
/// trigger, in sight of it (`GamePhysics.LineOfSight`, Solid, the occupant ignored), then
/// `Hurt(DamagePerSecond / DamageTickRate, BluntTrauma, lift)`.
/// port: TriggerHurt.OnTick
#[crate::probe::hit]
fn on_tick(world: &mut World, l: Entity, e: Entity) {
    if world.get_entity(e).is_err() || world.get_entity(l).is_err() {
        return;
    }
    let Some(at) = obb(world, l, CRUSH_AT, CRUSH_HALF).map(|b| b.center) else { return };
    let centre = crate::entity::bounds::center_point(world, e);
    if centre.y > at.y {
        return;
    }
    let ignore = world.get::<Networkable>(e).map(|n| n.id.0);
    if !world.resource::<Physics>().game().line_of_sight(centre, at, mask::SOLID, 0.0, 0.0, ignore) {
        return;
    }
    crate::combat::hurt_call::hurt_amount(world, e, CRUSH_DPS / CRUSH_RATE, crate::combat::damage::BLUNT, Some(l), true);
}
