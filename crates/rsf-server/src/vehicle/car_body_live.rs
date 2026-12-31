//! A live server's car Rigidbody shapes and mass (`Car::body`) from truth carbodies.json, as vanilla builds them
//! (research/vehicles/car-sim.md § d2, the CarShapesTap history capture): the car's colliders at its creation, then each
//! hierarchy parented under it appended, every collider in `GetComponentsInChildren<Collider>(true)` order, each attach
//! one mass round; AddMass/RemoveMass through Unity's mass and centre-of-mass setters.
//! TODO(exact): the actor pose is the car transform's, not PhysX integration's (no car simulation, step d2).
//! Detaches (destroyed hierarchies, hurt-trigger and flag toggles): car_body_detach.

use bevy_ecs::prelude::*;
use rsf_physics::library::Trs;
use rsf_physics::rigid::attach::{Primitive, owner_words, shape_words as primitive_words};
use rsf_physics::rigid::body::Body;
use rsf_physics::rigid::closest::Pose;

use super::conditionals::body_data::{BodyCollider, BodyPrefab, BodyShape};
use super::conditionals::data::{ModuleData, ModuleDef};
use super::engine::Engine;
use crate::entity::Networkable;

/// `c`'s shape words on the body (`collider`: the collider's transform chain, root first; `body`: the car's).
pub fn shape_words(c: &BodyCollider, collider: &[Trs], body: &[Trs]) -> Result<Vec<u32>, String> {
    if let Some(prim) = primitive(&c.shape) {
        return primitive_words(prim, c.trigger, collider, c.shape.center(), body);
    }
    match c.shape {
        BodyShape::Mesh { convex: true, hull: Some(ref tail), .. } => rsf_physics::rigid::attach::convex_shape_words(c.trigger, collider, tail, body),
        BodyShape::Mesh { .. } => Err(format!("{}: MeshCollider without a cooked convex hull", c.path)),
        _ => Err(format!("{}: a WheelCollider has no shape", c.path)),
    }
}

/// The pose Unity hands `c`'s shape, chains as [`shape_words`]'; the words hold it normalized.
#[cfg(feature = "physx")]
pub(super) fn shape_pose(c: &BodyCollider, collider: &[Trs], body: &[Trs]) -> (rsf_physics::Vec3, rsf_physics::Quat) {
    rsf_physics::rigid::attach::local_pose(primitive(&c.shape), collider, c.shape.center(), body)
}

fn primitive(shape: &BodyShape) -> Option<Primitive> {
    match *shape {
        BodyShape::Box { size, .. } => Some(Primitive::Box { size }),
        BodyShape::Sphere { radius, .. } => Some(Primitive::Sphere { radius }),
        BodyShape::Capsule { radius, height, direction, .. } => Some(Primitive::Capsule { radius, height, direction }),
        BodyShape::Mesh { .. } | BodyShape::Wheel => None,
    }
}

/// Each conditional of `def` holding collider `i` of `cols` (its GameObject at or above the collider's) with the
/// collider's index in that GameObject's `GetComponentsInChildren<Collider>(true)`: tools/tap PxShapes.Conditionals.
pub(super) fn collider_conditionals(def: Option<&ModuleDef>, cols: &[BodyCollider], i: usize) -> Vec<(u32, u32)> {
    let Some(def) = def else { return Vec::new() };
    let mut out = Vec::new();
    for (k, c) in def.conditionals.iter().enumerate() {
        let Some(go) = c.path.as_deref() else { continue };
        if under(&cols[i].path, go) {
            let order = cols[..i].iter().filter(|o| under(&o.path, go)).count();
            out.push((k as u32, order as u32));
        }
    }
    out
}

/// The orders (`collider_conditionals`') of the colliders under conditional `k`'s GameObject as its `SetActive(false)`
/// reaches them: each GameObject's after its descendants', siblings in order (gdb mass trace of car 11870's load,
/// research/vehicles/car-sim.md § d2 (f)). A GameObject is a run of colliders with equal path and chain.
pub(super) fn deactivation_order(def: &ModuleDef, cols: &[BodyCollider], k: usize) -> Vec<u32> {
    def.conditionals.get(k).and_then(|c| c.path.as_deref()).map_or(Vec::new(), |go| deactivation(cols, go))
}

/// Whether the GameObject at `path` is `up` or below it.
pub(super) fn under(path: &str, up: &str) -> bool {
    path == up || path.strip_prefix(up).is_some_and(|r| r.starts_with('/'))
}

/// [`deactivation_order`] for the GameObject at `go`.
pub(super) fn deactivation(cols: &[BodyCollider], go: &str) -> Vec<u32> {
    let same = |a: &BodyCollider, b: &BodyCollider| a.path == b.path && a.levels == b.levels;
    let ancestor = |a: &BodyCollider, b: &BodyCollider| a.path != b.path && under(&b.path, &a.path) && b.levels.starts_with(&a.levels);
    let mut out = Vec::new();
    let mut stack: Vec<(&BodyCollider, Vec<u32>)> = Vec::new();
    for (order, c) in (0u32..).zip(cols.iter().filter(|c| under(&c.path, go))) {
        if let Some(top) = stack.last_mut().filter(|(t, _)| same(t, c)) {
            top.1.push(order);
            continue;
        }
        while let Some((_, done)) = stack.pop_if(|(t, _)| !ancestor(t, c)) {
            out.extend(done);
        }
        stack.push((c, vec![order]));
    }
    while let Some((_, orders)) = stack.pop() {
        out.extend(orders);
    }
    out
}

/// `e`'s collider record: carbodies.json's, else vehiclebodies.json's (a bike).
pub(super) fn data(world: &World, e: Entity) -> Option<(u64, BodyPrefab, Option<ModuleDef>)> {
    let n = world.get::<Networkable>(e)?;
    let d = world.get_resource::<ModuleData>()?;
    let prefab = d.bodies.get(&n.prefab_id).or_else(|| d.rides.get(&n.prefab_id).map(|r| &r.prefab))?;
    Some((n.id.0, prefab.clone(), d.modules.get(&n.prefab_id).cloned()))
}

/// The kinds whose Rigidbody is a live `Car::body`: modular cars, and bikes, magnet cranes and siege weapons in physx mode (`create`).
fn lives(kind: rsf_vehicle::Kind) -> bool {
    use rsf_vehicle::Kind;
    matches!(kind, Kind::ModularCar | Kind::Bike | Kind::Crane | Kind::Ram | Kind::Heli | Kind::Snowmobile | Kind::Horse) || kind.is_siege()
}

/// A bike's Rigidbody after `Bike.ServerInit` (`centerOfMass`, `inertiaTensor = customInertiaTensor`).
fn ride_frame(world: &World, e: Entity) -> Option<super::conditionals::ride_bodies::RideFrame> {
    Some(ride(world, e)?.frame)
}

fn ride(world: &World, e: Entity) -> Option<&super::conditionals::ride_bodies::RideBody> {
    world.get_resource::<ModuleData>()?.rides.get(&world.get::<Networkable>(e)?.prefab_id)
}

/// `e`'s own attached colliders appended to `body`, one mass round each; none when its shapes are there already. An
/// entity outside carbodies.json adds none.
/// TODO(exact): entities outside carbodies.json parented into a car (a camper's deployables) may carry colliders.
fn append_owner(world: &World, body: &mut Body, body_chain: &[Trs], e: Entity) -> Result<(), String> {
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id.0) else { return Ok(()) };
    let mut words = body.owners.iter().chain(body.detached.iter().map(|(_, o)| o));
    if words.any(|w| rsf_physics::rigid::shape_pose::owner(w).is_some_and(|o| o.entity == id)) {
        return Ok(());
    }
    append_colliders(world, body, body_chain, e, None)
}

/// `e`'s own attached colliders on the child Rigidbody at `part` (None: on its root), one mass round each.
pub(crate) fn append_colliders(world: &World, body: &mut Body, body_chain: &[Trs], e: Entity, part: Option<&str>) -> Result<(), String> {
    let Some((id, prefab, def)) = data(world, e) else { return Ok(()) };
    let owner_chain = super::car_sync::chain(world, e);
    // a collider under a child Rigidbody (a crane's magnet, a ram's door) is that body's
    let child_bodies = ride(world, e).map_or(&[][..], |r| &r.child_bodies);
    let own = |c: &BodyCollider| c.attached() && part.map_or_else(|| !child_bodies.iter().any(|b| under(&c.path, b)), |p| under(&c.path, p));
    for (i, c) in prefab.colliders.iter().enumerate().filter(|(_, c)| own(c)) {
        let levels = super::sliding_windows::stand(world, e, c.levels.clone());
        let chain: Vec<Trs> = owner_chain.iter().chain(&levels).copied().collect();
        body.shapes.push(shape_words(c, &chain, body_chain)?);
        body.owners.push(owner_words(id, c.shape.kind(), c.shape.center(), &levels,&collider_conditionals(def.as_ref(), &prefab.colliders, i)));
        body.update_mass_distribution_com(body.unity_com)?;
    }
    Ok(())
}

/// `e` and its parented descendants depth first. TODO(exact): children in net id order; vanilla's is their parenting
/// order (a load's file order).
fn append_hierarchy(world: &mut World, body: &mut Body, body_chain: &[Trs], e: Entity) -> Result<(), String> {
    append_owner(world, body, body_chain, e)?;
    for c in crate::children::parented_children(world, e) {
        append_hierarchy(world, body, body_chain, c)?;
    }
    Ok(())
}

/// What it gained is built from the transforms as they stand, so synced now; older boxes keep their pending sync.
fn store(world: &mut World, car: Entity, body: Body) {
    let unsynced = super::car_sync::unsynced_boxes(world, car);
    let tick = world.increment_change_tick().get();
    if let Some(mut en) = world.get_mut::<Engine>(car).filter(|en| lives(en.0.kind)) {
        en.0.car.body = body;
        en.0.car.live_body = true;
        en.0.car.synced_tick = tick;
        en.0.car.unsynced = unsynced;
    }
}

pub(super) fn car_body(world: &World, car: Entity) -> Option<Body> {
    world.get::<Engine>(car).filter(|en| lives(en.0.kind)).map(|en| en.0.car.body.clone())
}

/// A modular car's or bike's Rigidbody as its instantiation leaves it: the prefab's mass, the actor at the car's pose,
/// its own colliders and those of the hierarchies already parented under it; a bike's ServerInit then sets its
/// centre of mass and tensor (vehiclebodies.json `live`), a crane's only its centre: the tensor stays automatic. A car
/// without a truth body keeps the default.
/// A modular car's chassis is kinematic until ServerInit, so its own colliders and InitShared's AddMass run no mass
/// update; ServerInit's `isKinematic = false` runs the first, then each parented hierarchy's colliders join, one each.
/// TODO(exact): a `disablePhysics` chassis stays kinematic.
pub fn create(world: &mut World, car: Entity) {
    let Some((_, prefab, _)) = data(world, car) else { return };
    let frame = ride_frame(world, car);
    let modular = world.get::<Engine>(car).is_some_and(|en| en.0.kind == rsf_vehicle::Kind::ModularCar);
    let chain = super::car_sync::chain(world, car);
    let mut body = Body { kinematic: modular, ..Body::default() };
    if let Some(root) = chain.first() {
        body.set_global_pose(Pose { q: root.rotation, p: root.position });
    }
    let built = prefab
        .rigidbody_mass
        .or(frame.map(|f| f.mass))
        .ok_or_else(|| "car prefab: no rigidbody mass".to_owned())
        .and_then(|m| body.unity_set_mass(m))
        .and_then(|()| if modular { append_owner(world, &mut body, &chain, car) } else { append_hierarchy(world, &mut body, &chain, car) });
    let kind = world.get::<Engine>(car).map(|en| en.0.kind);
    let (crane, ram) = (kind == Some(rsf_vehicle::Kind::Crane), kind == Some(rsf_vehicle::Kind::Ram));
    // TODO(exact): a bike's or trike's rounds aren't measured; a kinematic chassis runs none
    let siege = kind.is_some_and(rsf_vehicle::Kind::is_siege);
    let built = built.and_then(|()| if crane || ram || siege { body.unity_awake_from_load() } else { Ok(()) });
    let built = built.and_then(|()| match frame {
        Some(f) if crane => super::ride_server_init::crane(&mut body, &prefab, f.centre_of_mass),
        Some(f) if ram => super::embedded::ram(&mut body, &prefab, &chain, f.centre_of_mass),
        Some(f) if kind == Some(rsf_vehicle::Kind::SiegeTower) => super::embedded::tower(&mut body, &prefab, &chain, f.centre_of_mass),
        // BaseSiegeWeapon.ServerInit
        Some(f) if siege => body.unity_set_center_of_mass(f.centre_of_mass),
        Some(f) => {
            body.set_cmass_local_pose(Pose { q: f.inertia_rotation, p: f.centre_of_mass });
            body.set_mass_space_inertia_tensor(f.inertia);
            Ok(())
        }
        None => Ok(()),
    });
    match built {
        Ok(()) => store(world, car, body),
        Err(why) => tracing::debug!("car body: {why}"),
    }
    // InitShared's AddMass(Mass, CentreOfMass, transform.position): a chassis' Mass is its rigidBody.mass
    change_mass(world, car, car, true);
    if modular {
        server_init(world, car);
    }
}

/// A body held kinematic stands at its transform: the instantiation's mass rounds leave ours 5.6 mm off, a held siege
/// tower of vanilla's is within 0.07 mm (data/repro/siege-bodies.txt). TODO(exact): which native write puts it there isn't read.
pub fn stand_at_transform(world: &mut World, car: Entity) {
    let chain = super::car_sync::chain(world, car);
    if let (Some(root), Some(mut en)) = (chain.first(), world.get_mut::<Engine>(car)) {
        en.0.car.body.set_global_pose(Pose { q: root.rotation, p: root.position });
    }
}

/// BaseModularVehicle.ServerInit's `rigidBody.isKinematic = false`, then the hierarchies already parented under `car`.
fn server_init(world: &mut World, car: Entity) {
    let Some(mut body) = car_body(world, car).filter(|_| world.get::<Engine>(car).is_some_and(|en| en.0.car.live_body)) else { return };
    let chain = super::car_sync::chain(world, car);
    let mut built = body.unity_set_kinematic(false);
    for c in crate::children::parented_children(world, car) {
        built = built.and_then(|()| append_hierarchy(world, &mut body, &chain, c));
    }
    match built {
        Ok(()) => store(world, car, body),
        Err(why) => super::car_sync::failed(world, car, &why),
    }
}

/// `e` itself or its nearest ancestor that is a modular car with a model, or a bike or crane with a live body.
pub fn car_above(world: &World, mut e: Entity) -> Option<Entity> {
    let holds = |en: &Engine| en.0.kind == rsf_vehicle::Kind::ModularCar || (lives(en.0.kind) && en.0.car.live_body);
    for _ in 0..8 {
        if world.get::<Engine>(e).is_some_and(holds) {
            return Some(e);
        }
        e = crate::entity::bounds::parent_entity(world, e)?;
    }
    None
}

/// `child`'s hierarchy now parented under `car` (`BaseEntity.SetParent`): its colliders join the car's actor.
pub fn attach(world: &mut World, car: Entity, child: Entity) {
    let Some(mut body) = car_body(world, car).filter(|b| !b.shapes.is_empty() && world.get::<Engine>(car).is_some_and(|en| en.0.car.live_body)) else {
        return;
    };
    let chain = super::car_sync::chain(world, car);
    match append_hierarchy(world, &mut body, &chain, child) {
        Ok(()) => store(world, car, body),
        Err(why) => super::car_sync::failed(world, car, &why),
    }
}

/// `GetCOMMultiplier()`: airborne unless `carPhysics.IsGrounded() && IsOn()`.
pub fn com_multiplier(grounded_and_on: bool) -> [f32; 3] {
    if grounded_and_on { [0.25, 0.3, 0.25] } else { [0.25, 0.75, 0.25] }
}

/// AddMass (`add`) or RemoveMass of `e` (`Mass`, `CentreOfMass`, `transform.position`) on `car`: SetMass, then SetCOM's
/// `rigidBody.centerOfMass = Scale(realLocalCOM, GetCOMMultiplier())`.
pub fn change_mass(world: &mut World, car: Entity, e: Entity, add: bool) {
    let Some((_, prefab, _)) = data(world, e) else { return };
    let (Some(mass), Some(com)) = (prefab.mass.or(prefab.rigidbody_mass), prefab.centre_of_mass) else { return };
    let Some(en) = world.get::<Engine>(car).filter(|en| en.0.kind == rsf_vehicle::Kind::ModularCar) else { return };
    let (total, real) = (en.0.car.total_mass, en.0.car.real_local_com);
    let at = crate::math::unity::transform::world_position(&super::ballista::pose::entity_chain(world, e));
    let local = crate::math::unity::transform::inverse_transform_point(&super::ballista::pose::entity_chain(world, car), at);
    let f = if add { rsf_vehicle::vehicle_base::add_mass } else { rsf_vehicle::vehicle_base::remove_mass };
    let (total, real) = f(total, real, mass, [com.x, com.y, com.z], [local.x, local.y, local.z]);
    // TODO(exact): a car without CarPhysics (PhysX off) counts as grounded
    let grounded = en.0.car.physics.as_ref().is_none_or(rsf_vehicle::car_physics_update::is_grounded);
    let m = com_multiplier(grounded && crate::entity::flags_port::is_on(world, car));
    let Some(mut en) = world.get_mut::<Engine>(car) else { return };
    let car_state = &mut en.0.car;
    car_state.total_mass = total;
    car_state.real_local_com = real;
    if !car_state.live_body {
        return;
    }
    let scaled = rsf_physics::v3(real[0] * m[0], real[1] * m[1], real[2] * m[2]);
    let set = car_state.body.unity_set_mass(total).and_then(|()| car_state.body.unity_set_center_of_mass(scaled));
    if let Err(why) = set {
        super::car_sync::failed(world, car, &why);
    }
}
