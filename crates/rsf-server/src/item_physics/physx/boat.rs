//! A `BaseBoat` or `BaseSubmarine` as a PhysX body. `BaseBoat.ServerInit` makes its Rigidbody
//! non-kinematic; a submarine's prefab Rigidbody already is and nothing makes it kinematic (only
//! CargoShip, PlayerBoat and Tugboat call `SetToKinematic`), and riderless its `VehicleFixedUpdate`
//! returns at `!IsMovingOrOn`. So a fresh unparented one falls and settles on its own colliders (not its
//! children's: `kinds::build`) from the next FixedUpdate. Its Buoyancy and drag run before each step
//! (`buoyancy_cycle`, `buoyancy_defs`); a dry pool's stale water volume floats it too; its thrust and
//! correction forces: `boat_forces`. TODO(exact): a running server's saved one stays a kinematic
//! actor. A replay's recorded track of it is a reference only (`reference`), as
//! `item_tracks` are: players can't push it (layer 17 collides with no vehicle layer).
//! TODO(exact): other dynamic vehicle classes (helis, bikes, snowmobiles) need their own FixedUpdates.

use bevy_ecs::entity::EntityHashSet;
use bevy_ecs::prelude::*;

use super::PhysxBody;
use crate::entity::Networkable;
use crate::item_physics::net_position;
use crate::truth::Prefabs;
use crate::vehicle::attached_modules::live_save;
use crate::vehicle::switched_colliders::Switched;

/// Floats as the boats do: one Rigidbody, one Buoyancy.
const BOBBER: &str = "FishingBobber";
/// A dropped parachute: the same.
const CANOPY: &str = "ParachuteUnpacked";
/// No Buoyancy: its own forces (`balloon`).
const BALLOON: &str = "HotAirBalloon";
/// A `BaseMountable` with a Buoyancy (`dpv_drive`).
const SCOOTER: &str = "DiverPropulsionVehicle";

/// The boat's Rigidbody (components.json) with `ServerInit`'s `centerOfMass`.
#[derive(Debug, Clone, Copy)]
pub struct BoatRb {
    pub mass: f32,
    pub drag: f32,
    pub angular_drag: f32,
    pub sleep: f32,
    pub max_angular: f32,
    /// `CollisionDetectionMode` as `kinds::ccd_flags` takes it.
    pub collision: u32,
    /// None: Unity's, off the shapes.
    pub com: Option<[f32; 3]>,
    /// Its prefab's own `inertiaTensor` about `com` (a scooter); None: Unity's, off the shapes.
    pub tensor: Option<[f32; 3]>,
    /// A player boat's prefab mass, under which its parts join before `mass` is set (`player_boat`).
    pub prefab_mass: Option<f32>,
    /// Its `OnCollisionEnter` hears hits: a `BaseSubmarine` (`sub_collision`).
    pub reports: bool,
    /// Colliders its script switches, and whether they are on.
    pub switched: Option<(Switched, bool)>,
}

/// port: BaseEntity.OnParentSpawning — an entity nested in the boat's prefab (rhib.deepsea's storage drybox) spawns
/// and `SetParent(boat, worldPositionStays)`: its GameObject leaves its prefab parent for the boat's root, the local
/// pose re-derived from the world one. Its colliders stay on the boat's Rigidbody; Unity's next transform sync
/// re-places each. Per such part of `parts` (the body's shapes, attach order): shape index and new pose, the root at
/// `p`, `q`. TODO(exact): a save load destroys the nested GameObject instead (its shapes leave).
#[crate::probe::hit]
pub fn reparented_shapes(lib: &rsf_physics::library::ColliderLibrary, prefab: u32, parts: &[rsf_physics::library::PlacedPart], p: [f32; 3], q: [f32; 4]) -> Vec<(u32, [f32; 7])> {
    use crate::math::unity::transform::{Local, inverse_transform_point, local, local_for_world, world_position, world_rotation};
    use rsf_physics::library::Trs;
    let Some(all) = lib.prefab(prefab) else { return Vec::new() };
    let root = Trs { position: rsf_physics::v3(p[0], p[1], p[2]), rotation: rsf_physics::quat(q[0], q[1], q[2], q[3]), scale: rsf_physics::Vec3::ONE };
    let level = |t: &Trs| Local { position: t.position, rotation: t.rotation, scale: t.scale };
    let parts = parts.iter().enumerate().filter_map(|(i, pp)| {
        let index = all.iter().position(|part| std::ptr::eq(part, pp.part))?;
        let k = usize::from(lib.reroot_level(prefab, index));
        let (up, below) = pp.part.chain.split_at_checked(k)?;
        let entity = up.last()?;
        let levels: Vec<Local> = std::iter::once(&root).chain(up).map(level).collect();
        let (wp, wq) = (world_position(&levels), world_rotation(&levels));
        let lp = inverse_transform_point(&[level(&root)], wp);
        let lq = local(lp, local_for_world(&[level(&root), local(lp, wq)], wq)).rotation;
        let chain: Vec<Trs> = [root, Trs { position: lp, rotation: lq, scale: entity.scale }].into_iter().chain(below.iter().copied()).collect();
        Some((u32::try_from(i).ok()?, rsf_physx::dropped::unity_shape_pose(pp.part.shape, &chain, &[root])))
    });
    parts.collect()
}

/// `e`'s Rigidbody if it is a free boat: a root `BaseBoat` (`centerOfMass`) or `BaseSubmarine`
/// (`centreOfMassTransform`), a hot air balloon, a fishing bobber or a dropped canopy (`centreOfMassRoot`), with a dumped
/// Rigidbody and that centre of mass, or an untied underwater crate.
fn rigidbody(world: &World, e: Entity) -> Option<BoatRb> {
    let info = world.resource::<Prefabs>().get(world.get::<Networkable>(e)?.prefab_id)?;
    let com_field = if info.is("BaseBoat") {
        Some("centerOfMass")
    } else if info.is("BaseSubmarine") {
        Some("centreOfMassTransform")
    } else if info.is(BOBBER) || info.is(BALLOON) {
        Some("centerOfMass")
    } else if info.is(CANOPY) {
        Some("centreOfMassRoot")
    } else if info.is(SCOOTER) || crate::loot::freeable::untied(world, e) {
        None
    } else {
        return None;
    };
    if crate::entity::bounds::parent_entity(world, e).is_some() {
        return None;
    }
    let rb = info.components.root_body()?;
    let collision = rb.collision_mode()?;
    let com = match com_field {
        Some(f) => Some(crate::deployable::ctx::field_point(world, e, f).map(|c| [c.x, c.y - crate::vehicle::engine::rhib_release::lowered_by(world, e), c.z])?),
        None => rb.mass_frame.map(|m| m.0),
    };
    let own = if info.is("PlayerBoat") { Some(super::player_boat::mass(world, e)?) } else { None };
    Some(BoatRb {
        mass: own.or(rb.mass)?,
        prefab_mass: own.and(rb.mass),
        drag: rb.drag?,
        angular_drag: rb.angular_drag?,
        sleep: rb.sleep_threshold?,
        max_angular: rb.max_angular_velocity?,
        collision,
        com,
        tensor: com_field.is_none().then_some(rb.mass_frame).flatten().map(|m| m.1),
        reports: info.is("BaseSubmarine") || info.is("PlayerBoat"),
        switched: crate::vehicle::switched_colliders::state(world, e),
    })
}

/// `e`'s switched colliders on its body as its script has them now; a body yet to join is built so.
pub fn switch(world: &mut World, e: Entity) {
    let (Some(rb), Some(&PhysxBody::Live { id, .. })) = (held(world, e), world.get::<PhysxBody>(e)) else { return };
    let (Some((what, on)), Some(prefab)) = (rb.switched, world.get::<Networkable>(e).map(|n| n.prefab_id)) else { return };
    let Some(mut s) = world.get_non_send_mut::<super::Scene>() else { return };
    let index = super::kinds::switched(&super::kinds::own_colliders(s.cells.library(), prefab), what);
    s.world.switch_shapes(id, &index, on, rb.com, rb.tensor.is_some());
}

/// [`rigidbody`] for a boat PhysX holds (`kinds::kind`).
pub(super) fn held(world: &World, e: Entity) -> Option<BoatRb> {
    world.get::<PhysxBody>(e)?;
    rigidbody(world, e)
}

/// Whether PhysX holds the boat: a replay's pinned poses don't move it.
pub fn holds(world: &World, e: Entity) -> bool {
    held(world, e).is_some()
}

/// port: BaseBoat.ServerInit — `rigidBody.isKinematic = false` on a PhysX scene, for a fresh boat, afloat or not; a
/// loaded one's points start here, its body at the first step ([`adopt_loaded`]).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !super::enabled(world) {
        return;
    }
    if world.contains_resource::<crate::stability::LoadingSave>() {
        // a running server's save doesn't hold its boats' velocities and Buoyancy state
        if !live_save(world) {
            super::buoyancy_start::start_loaded(world, e);
        }
        return;
    }
    if rigidbody(world, e).is_some() {
        join(world, e);
    }
}

/// The boats of a booted save: vanilla's Rigidbodies are awake at load, afloat or not.
/// TODO(exact): PlayerBoat (its `SetToKinematic`).
pub(super) fn adopt_loaded(world: &mut World) {
    let mut q = world.query_filtered::<(Entity, &crate::vehicle::Vehicle), Without<PhysxBody>>();
    let mut loaded: Vec<Entity> = q.iter(world).filter(|(_, v)| !v.buoyancy_offsets.is_empty()).map(|(e, _)| e).collect();
    if !live_save(world) {
        let mut engines = world.query_filtered::<(Entity, &crate::vehicle::engine::Engine), Without<PhysxBody>>();
        let joins = |k| matches!(k, rsf_vehicle::Kind::Balloon | rsf_vehicle::Kind::Dpv);
        loaded.extend(engines.iter(world).filter(|(_, en)| joins(en.0.kind)).map(|(e, _)| e));
    }
    for e in loaded {
        if !crate::deployable::ctx::is(world, e, "PlayerBoat") && rigidbody(world, e).is_some() {
            join(world, e);
        }
    }
}

/// `e` joins at the next step at rest, its `syncPosition` tick run by the fixed step.
pub(super) fn join(world: &mut World, e: Entity) {
    world.entity_mut(e).insert(PhysxBody::Pending { v: [0.0; 3], w: [0.0; 3], asleep: false });
    let prefab = world.get::<Networkable>(e).map_or(0, |n| n.prefab_id);
    if let Some((rate, _)) = world.resource::<Prefabs>().get(prefab).and_then(|p| p.position_tick) {
        net_position::start_fixed_step(world, e, rate);
    }
}

/// port: FishingBobber.ServerInit — its non-kinematic Rigidbody with `centerOfMass`; its `syncPosition` tick runs in frame
/// time (the caller's).
#[crate::probe::hit]
pub fn bobber_server_init(world: &mut World, e: Entity) {
    joins_at_rest(world, e);
}

/// `e`'s Rigidbody, no longer kinematic, joins at the next step at rest; its `syncPosition` tick is the caller's.
pub fn joins_at_rest(world: &mut World, e: Entity) {
    if super::enabled(world) && rigidbody(world, e).is_some() {
        world.entity_mut(e).insert(PhysxBody::Pending { v: [0.0; 3], w: [0.0; 3], asleep: false });
    }
}

/// port: ParachuteUnpacked.ServerInit — `centerOfMass` on its Rigidbody, launched at `v`; its `syncPosition` tick runs
/// in frame time. False when PhysX doesn't take it.
#[crate::probe::hit]
pub fn launch_canopy(world: &mut World, e: Entity, v: rsf_physics::Vec3) -> bool {
    if !super::enabled(world) || rigidbody(world, e).is_none() {
        return false;
    }
    super::launch_spinning(world, e, v, rsf_physics::Vec3::ZERO);
    net_position::start_synced(world, e);
    super::claim_reference(world, e);
    true
}

/// Unity's transform sync before a step: a bobber's scripts assign its Transform, which teleports the body and keeps its
/// velocity.
pub(super) fn follow_bobbers(world: &mut World) {
    let mut q = world.query::<(Entity, &PhysxBody)>();
    let live: Vec<(Entity, u32)> = q
        .iter(world)
        .filter_map(|(e, b)| match *b {
            PhysxBody::Live { id, .. } if crate::deployable::ctx::is(world, e, BOBBER) => Some((e, id)),
            _ => None,
        })
        .collect();
    let Some(s) = world.get_non_send::<super::Scene>() else { return };
    let last: Vec<(Entity, super::actor_pose::Pose)> = live
        .iter()
        .map(|&(e, id)| {
            let st = s.world.state(id);
            let q = st.transform_q();
            let turned = crate::math::unity::euler_angles(rsf_physics::quat(q[0], q[1], q[2], q[3]));
            (e, (rsf_physics::v3(st.p[0], st.p[1], st.p[2]), turned))
        })
        .collect();
    let moved = super::actor_pose::moved(world, &last);
    for ((e, id), to) in live.into_iter().zip(moved) {
        let Some((_, pose)) = to else { continue };
        if let Some(mut s) = world.get_non_send_mut::<super::Scene>() {
            s.world.set_body_pose(id, pose, true);
        }
        world.entity_mut(e).insert(PhysxBody::Live { id, asleep: false });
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

/// A replay's pinned pose of a boat PhysX holds: not applied, logged against ours (`physx-boat`
/// lines). True when it took the pose.
pub fn reference(world: &World, e: Entity, t: f64, pos: [f32; 3]) -> bool {
    if !holds(world, e) {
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
