//! A dry `BaseBoat` or `BaseSubmarine` as a PhysX body. `BaseBoat.ServerInit` makes its Rigidbody
//! non-kinematic; a submarine's prefab Rigidbody already is and nothing makes it kinematic (only
//! CargoShip, PlayerBoat and Tugboat call `SetToKinematic`), and riderless its `VehicleFixedUpdate`
//! returns at `!IsMovingOrOn`. So a fresh unparented one falls and settles on its own and its
//! children's colliders from the next FixedUpdate. Its Buoyancy and drag run before each step
//! (`buoyancy_cycle`, `buoyancy_defs`); a dry pool's stale water volume floats it too. TODO(exact):
//! thrust and correction forces; one spawned in water, a loaded one and a released one (`RHIB.Server_Release`)
//! stay kinematic actors. A replay's recorded track of it is a reference only (`reference`), as
//! `item_tracks` are: players can't push it (layer 17 collides with no vehicle layer).
//! TODO(exact): other dynamic vehicle classes (helis, bikes, snowmobiles) need their own FixedUpdates.

use bevy_ecs::entity::EntityHashSet;
use bevy_ecs::prelude::*;

use super::PhysxBody;
use crate::entity::Networkable;
use crate::item_physics::net_position;
use crate::truth::Prefabs;

/// The boat's Rigidbody (components.json) with `ServerInit`'s `centerOfMass`.
#[derive(Debug, Clone, Copy)]
pub struct BoatRb {
    pub mass: f32,
    pub drag: f32,
    pub angular_drag: f32,
    pub sleep: f32,
    pub max_angular: f32,
    pub iters: (u32, u32),
    /// `CollisionDetectionMode` as `kinds::ccd_flags` takes it.
    pub collision: u32,
    pub com: [f32; 3],
    /// Its `OnCollisionEnter` hears hits: a `BaseSubmarine` (`sub_collision`).
    pub reports: bool,
}

/// `e`'s Rigidbody if it is a free boat: a root `BaseBoat` (`centerOfMass`) or `BaseSubmarine`
/// (`centreOfMassTransform`) with a dumped Rigidbody and that centre of mass.
fn rigidbody(world: &World, e: Entity) -> Option<BoatRb> {
    let info = world.resource::<Prefabs>().get(world.get::<Networkable>(e)?.prefab_id)?;
    let com_field = if info.is("BaseBoat") {
        "centerOfMass"
    } else if info.is("BaseSubmarine") {
        "centreOfMassTransform"
    } else {
        return None;
    };
    if crate::entity::bounds::parent_entity(world, e).is_some() {
        return None;
    }
    let rb = info.components.root_body()?;
    let collision = match rb.collision.as_deref()? {
        "Discrete" => 0,
        "Continuous" => 1,
        "ContinuousDynamic" => 2,
        "ContinuousSpeculative" => 3,
        _ => return None,
    };
    let com = crate::deployable::ctx::field_point(world, e, com_field)?;
    Some(BoatRb {
        mass: rb.mass?,
        drag: rb.drag?,
        angular_drag: rb.angular_drag?,
        sleep: rb.sleep_threshold?,
        max_angular: rb.max_angular_velocity?,
        iters: rb.solver_iterations?,
        collision,
        com: [com.x, com.y, com.z],
        reports: info.is("BaseSubmarine"),
    })
}

/// A child entity's prefab and pose in its boat's frame: its colliders are the boat body's shapes
/// (no child of a boat prefab has its own Rigidbody: children.json × components.json).
pub type ChildPart = (u32, rsf_physics::Vec3, rsf_physics::Quat, rsf_physics::Vec3);

/// `boat`'s direct children, in net id order. TODO(exact): Unity attaches them in hierarchy order;
/// deeper descendants and children added or killed later are left out.
pub(super) fn child_parts(world: &mut World, boat: Entity) -> Vec<ChildPart> {
    let kids = crate::children::children_of(world, boat);
    kids.into_iter()
        .filter_map(|c| {
            let (pos, rot, parent) = crate::entity::bounds::local_frame(world, c);
            let prefab = world.get::<Networkable>(c)?.prefab_id;
            (parent == Some(boat)).then(|| (prefab, pos, rot, crate::entity::bounds::scale_of(world, c)))
        })
        .collect()
}

/// [`rigidbody`] for a boat PhysX holds (`kinds::kind`).
pub(super) fn held(world: &World, e: Entity) -> Option<BoatRb> {
    world.get::<PhysxBody>(e)?;
    rigidbody(world, e)
}

/// port: BaseBoat.ServerInit — `rigidBody.isKinematic = false` on a PhysX scene, for a fresh boat
/// out of the water (`WaterFactor` 0): it joins at the next step at rest, its `syncPosition` tick
/// run by the fixed step.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !super::enabled(world) || world.contains_resource::<crate::stability::LoadingSave>() || rigidbody(world, e).is_none() {
        return;
    }
    if crate::vehicle::shore_drift::water_factor(world, e) > 0.0 {
        return;
    }
    world.entity_mut(e).insert(PhysxBody::Pending { v: [0.0; 3], w: [0.0; 3], asleep: false });
    let prefab = world.get::<Networkable>(e).map_or(0, |n| n.prefab_id);
    if let Some((rate, _)) = world.resource::<Prefabs>().get(prefab).and_then(|p| p.position_tick) {
        net_position::start_fixed_step(world, e, rate);
    }
}

/// The boats PhysX holds.
pub(super) fn bodies(world: &mut World) -> EntityHashSet {
    let mut q = world.query::<(Entity, &PhysxBody)>();
    let all: Vec<Entity> = q.iter(world).map(|(e, _)| e).collect();
    all.into_iter().filter(|&e| rigidbody(world, e).is_some()).collect()
}

/// Whether `e` hangs (at any depth) under one of `boats`.
pub(super) fn carried(world: &World, boats: &EntityHashSet, e: Entity) -> bool {
    let mut at = e;
    while let Some(p) = crate::entity::bounds::parent_entity(world, at) {
        if boats.contains(&p) {
            return true;
        }
        at = p;
    }
    false
}

/// Each boat body's fixed-time position tick (`net_position::fixed_step`), before the step
/// (`FixedUpdate` runs before the simulation).
pub(super) fn position_ticks(world: &mut World) {
    let mut boats: Vec<(u64, Entity)> = bodies(world).into_iter().filter_map(|e| Some((world.get::<Networkable>(e)?.id.0, e))).collect();
    boats.sort_unstable();
    for (_, e) in boats {
        net_position::fixed_step(world, e);
    }
}

/// A replay's pinned pose of a boat PhysX holds: not applied, logged against ours (`physx-boat`
/// lines). True when it took the pose.
pub fn reference(world: &World, e: Entity, t: f64, pos: [f32; 3]) -> bool {
    if held(world, e).is_none() {
        return false;
    }
    let ours = world.get::<crate::entity::Transform>(e).map_or(rsf_physics::Vec3::ZERO, |tf| tf.position.into());
    let uid = world.get::<Networkable>(e).map_or(0, |n| n.id.0);
    tracing::info!("physx-boat uid {uid} t {t:.3} dpos {:.4}", (ours - rsf_physics::v3(pos[0], pos[1], pos[2])).length());
    true
}

/// After a step (`bodies::write_back`): a boat's fresh sleep is logged against the unclaimed
/// recorded track of its prefab ending nearest. False for any other body.
pub(super) fn after_step(world: &World, e: Entity, p: [f32; 3], fell_asleep: bool) -> bool {
    if rigidbody(world, e).is_none() {
        return false;
    }
    if !fell_asleep {
        return true;
    }
    let (uid, prefab) = world.get::<Networkable>(e).map_or((0, 0), |n| (n.id.0, n.prefab_id));
    let d = |q: [f32; 3]| (0..3).map(|i| (p[i] - q[i]).powi(2)).sum::<f32>().sqrt();
    let last = world.get_resource::<crate::gather::pins::SpawnPins>().and_then(|pins| {
        let tracks = pins.vehicles.vehicle_tracks.iter().filter(|k| k.prefab == prefab);
        tracks.filter_map(|k| k.steps.back().map(|s| s.pos)).min_by(|a, b| d(*a).total_cmp(&d(*b)))
    });
    match last {
        Some(v) => tracing::info!("physx-boat-rest uid {uid} prefab {prefab} dpos {:.3e} pos {p:?} vanilla {v:?}", d(v)),
        None => tracing::info!("physx-boat-rest uid {uid} prefab {prefab} pos {p:?} (no recorded track)"),
    }
    true
}
