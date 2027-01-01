//! The bodies vanilla gives each dropped entity type: its Rigidbody settings and colliders.
//! Values from DropOracle's runtime dumps (research/physx-spike.md § Facts, "What the server sets
//! per body").

use bevy_ecs::prelude::*;
use rsf_physics::library::{ColliderLibrary, PlacedPart};
use rsf_physics::{Quat, Vec3};
use rsf_physx::dropped::{DROPPED_LAYER, body_shapes, unity_body_parts};
use rsf_physx::statics::StaticActor;
use rsf_physx::{Body, Shape, body_flag};

use super::Scene;
use super::rb_flags::{ccd_flags, frozen_axes, lock_flags};
use crate::combat::corpse_box::CorpseBox;
use crate::entity::Networkable;
use crate::truth::{Prefabs, StringPool};
use crate::weapons::data::RigidbodyDef;

#[derive(Debug, Clone, Copy)]
pub enum Kind {
    /// `DroppedItem.SetupRigidbody` over the world model `PostInitShared` creates
    /// (`world_model::item_model`).
    Item(u32),
    /// The prefab's own Rigidbody (item_drop_backpack): ContinuousDynamic.
    Bag(u32),
    /// `BaseCorpse.SetupRigidBody`'s box.
    Corpse(CorpseBox),
    /// A `FireBall` prefab's own Rigidbody (box collider, mass 0.1, damping 0/0.05,
    /// ContinuousDynamic: rsf-assets-scan --prefab); `ignores`: a gib group it never touches
    /// (`gib::IgnoresGibs`, 0 = none).
    FireBall { prefab: u32, ignores: u32 },
    /// The Rigidbody `OnDied` adds to a wreck's crate (`events::heli::wreck::CrateDrop`; a loaded or
    /// console-spawned crate has none): mass 2, ContinuousDynamic.
    Crate { prefab: u32, ignores: u32 },
    /// `ServerGib.PhysicsInit`: the prefab's gib source piece `index` (worldmodels.bin), `group`'s
    /// pieces ignored (`item_physics::gib`).
    Gib { prefab: u32, index: u16, group: u32 },
    /// A thrown `TimedExplosive`'s own Rigidbody (`thrown`), while it has one.
    Thrown { prefab: u32, rb: RigidbodyDef },
    /// A dry boat's own Rigidbody (`boat`).
    Boat { prefab: u32, rb: super::boat::BoatRb },
    /// A hackable crate's own Rigidbody; `off`: the bone whose colliders are inactive (0 = none, `laptop_off`).
    HackableCrate { prefab: u32, rb: RigidbodyDef, off: u32 },
    /// An open parachute's own Rigidbody (`parachute`).
    Parachute { prefab: u32, rb: RigidbodyDef },
    /// A delivery drone's Rigidbody, which has no collider (`delivery_drone`).
    Bare(RigidbodyDef),
}

/// The crate's two server-side `EntityFlag_Toggle`s (components.json: Reserved1, then Reserved3) both `SetActive` its
/// `LaptopCollision`. The entity's first network update runs both, so the second decides: active only when fully
/// hacked. TODO(exact): a hack after the body joined (Reserved1 toggles it back on) attaches the shapes again.
fn laptop_off(world: &World, e: Entity) -> u32 {
    if crate::deployable::ctx::has(world, e, crate::base::flags::RESERVED3) { 0 } else { world.resource::<StringPool>().get("LaptopCollision") }
}

/// A free `HackableLockedCrate`'s dumped Rigidbody; `None` for a CH47's (`events::fall` moves it).
fn crate_body(world: &World, e: Entity, info: &crate::truth::PrefabInfo) -> Option<RigidbodyDef> {
    if crate::loot::hackable::was_dropped(world, e) || crate::entity::bounds::parent_entity(world, e).is_some() {
        return None;
    }
    root_rigidbody(info)
}

/// `info`'s root Rigidbody as its prefab has it.
pub(super) fn root_rigidbody(info: &crate::truth::PrefabInfo) -> Option<RigidbodyDef> {
    let rb = info.components.root_body()?;
    Some(RigidbodyDef { mass: rb.mass?, drag: rb.drag?, angular_drag: rb.angular_drag?, collision: rb.collision_mode()?, constraints: rb.constraints? })
}

pub fn kind(world: &World, e: Entity) -> Option<Kind> {
    if crate::item_physics::parented::is_kinematic(world, e) {
        return None;
    }
    if let Some(model) = crate::item_physics::world_model::model_of(world, e) {
        return Some(Kind::Item(model));
    }
    let prefab = world.get::<Networkable>(e)?.prefab_id;
    if let Some(b) = world.get::<crate::weapons::flight::Body>(e) {
        return super::thrown::rigidbody(world, e, b).map(|rb| Kind::Thrown { prefab, rb });
    }
    if let Some(rb) = super::boat::held(world, e) {
        return Some(Kind::Boat { prefab, rb });
    }
    if let Some(rb) = super::parachute::rigidbody(world, e) {
        return Some(Kind::Parachute { prefab, rb });
    }
    let bare = super::delivery_drone::rigidbody(world, e).map(Kind::Bare);
    if bare.is_some() { return bare }
    if let Some(g) = world.get::<crate::item_physics::gib::GibPiece>(e) {
        return Some(Kind::Gib { prefab, index: g.index, group: g.group });
    }
    let info = world.resource::<Prefabs>().get(prefab)?;
    if info.is("DroppedItemContainer") {
        return Some(Kind::Bag(prefab));
    }
    let ignores = world.get::<crate::item_physics::gib::IgnoresGibs>(e).map(|g| g.0);
    if info.is("FireBall") {
        // on a wreck's crate: kinematic, its collider off
        let held = world.get::<crate::weapons::world_object::Parented>(e).is_some();
        return (!held).then_some(Kind::FireBall { prefab, ignores: ignores.unwrap_or(0) });
    }
    if info.is("LockedByEntCrate") {
        return ignores.map(|ignores| Kind::Crate { prefab, ignores });
    }
    if info.is("HackableLockedCrate") {
        return crate_body(world, e, info).map(|rb| Kind::HackableCrate { prefab, rb, off: laptop_off(world, e) });
    }
    if info.is("BaseCorpse") {
        let data = world.get_resource::<crate::combat::data::CombatData>()?;
        return data.corpses.get(&prefab).map(|b| Kind::Corpse(*b));
    }
    None
}

fn rigidbody(mass: f32, damping: (f32, f32), sleep: f32, flags: u32, v: [f32; 3], w: [f32; 3]) -> Body {
    Body {
        mass,
        inertia: [1.0; 3],
        com_pose: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0],
        linear_damping: damping.0,
        angular_damping: damping.1,
        sleep_threshold: sleep,
        stabilization_threshold: 0.01,
        max_angular_velocity: 7.0,
        max_depenetration_velocity: 10.0,
        // Physics.defaultSolverIterations (Bootstrap.DedicatedServerStartup); some components.json prefabs say 6
        pos_iters: 3,
        vel_iters: 1,
        body_flags: flags,
        lin_vel: v,
        ang_vel: w,
        wake_counter: -1.0,
        compute_mass: 1,
        frozen: 0,
    }
}

/// port: ServerGib.PhysicsInit — `Clamp(|bounds.size|² · 20, 10, 2000)` of the collider's world
/// bounds at rotation `q` (the vertices' box; a body's motion against statics doesn't depend on it).
#[crate::probe::hit]
fn gib_mass(geom: &rsf_physics::Geom, q: [f32; 4]) -> f32 {
    let rsf_physics::Geom::Mesh { mesh, .. } = geom else { return 10.0 };
    let r = rsf_physics::quat(q[0], q[1], q[2], q[3]);
    let b = rsf_physics::Aabb::of_points(mesh.vertices().iter().map(|&v| r.rotate(v)));
    let size = f64::from(crate::math::unity::magnitude(b.max - b.min));
    ((size * size * 20.0) as f32).clamp(10.0, 2000.0)
}

/// The body's shapes (in its frame) and its Rigidbody.
pub struct Built {
    parts: Vec<StaticActor>,
    /// A shape with no mesh, in place of `parts`.
    lone: Option<Shape<'static>>,
    pub body: Body,
    /// `PxRigidDynamicLockFlags` (`Rigidbody.constraints`' positions).
    pub lock: u8,
    /// A script hears its collisions (`thrown::on_reports`, `impacts::on_reports`).
    pub reports: bool,
    /// Unity's mass reruns as the colliders join (`rsf_physx::World::add_dynamic_synced`); empty
    /// for a kind whose creation path no trace has shown. TODO(exact): items, bags, gibs, thrown.
    pub sync: Vec<u8>,
    /// Shapes Unity re-places at its first transform sync after the spawn (`boat::reparented_shapes`): shape
    /// index and pose, each one mass round (`rsf_physx::World::move_shape`).
    pub moved: Vec<(u32, [f32; 7])>,
    /// Shapes whose colliders a script disables as the entity spawns, in turn (`rsf_physx::World::detach_shape`).
    pub detached: Vec<u32>,
    /// Shapes a script has switched off (`rsf_physx::World::switch_shapes`).
    pub off: Vec<u32>,
    /// Then `Rigidbody.mass` assignments, a mass round each (`player_boat`).
    pub masses: Vec<f32>,
}

impl Built {
    fn new(parts: Vec<StaticActor>, body: Body) -> Built {
        Built { parts, lone: None, body, lock: 0, reports: false, sync: Vec::new(), moved: Vec::new(), detached: Vec::new(), off: Vec::new(), masses: Vec::new() }
    }

    /// A prefab's own Rigidbody with its constraints; sleepThreshold = physics.sleepthreshold (no script sets it).
    fn constrained(parts: Vec<StaticActor>, rb: RigidbodyDef, v: [f32; 3], w: [f32; 3]) -> Built {
        let body = Body { frozen: frozen_axes(rb.constraints), ..rigidbody(rb.mass, (rb.drag, rb.angular_drag), 0.01, ccd_flags(rb.collision), v, w) };
        Built { lock: lock_flags(rb.constraints), ..Built::new(parts, body) }
    }

    pub fn shapes(&self) -> Vec<Shape<'_>> {
        self.lone.map_or_else(|| body_shapes(&self.parts), |s| vec![s])
    }
}

/// The body's own prefab colliders, each on its own layer.
fn own_parts(parts: &[PlacedPart], p: [f32; 3], q: [f32; 4]) -> Vec<StaticActor> {
    let mut actors = unity_body_parts(parts, p, q, 0);
    for (a, pp) in actors.iter_mut().zip(parts) {
        a.shape.layer = u32::from(pp.part.layer);
    }
    actors
}

/// `prefab`'s solid colliders in the order they join its own Rigidbody, and the mass reruns (`Built::sync`):
/// Instantiate: one rerun per collider joining; SetActive: one for the Rigidbody and one per collider (gdb on
/// UnityPlayer 0x15c2aa0, research/thrown-handover.md). The body holds the prefab's own colliders only (a spawned
/// child entity's never join: a rhib.deepsea spawn shows 44 shapes throughout).
fn instantiated(lib: &ColliderLibrary, prefab: u32) -> (Vec<PlacedPart<'_>>, Vec<u8>) {
    let all = super::cells::placed_instantiated(lib, prefab, Vec3::ZERO, Quat::IDENTITY, Vec3::ONE);
    let mut sync: Vec<u8> = all.iter().map(|&(_, trigger)| u8::from(!trigger)).collect();
    sync.extend(std::iter::repeat_n(0, 1 + all.len()));
    (all.into_iter().filter(|&(_, trigger)| !trigger).map(|(pp, _)| pp).collect(), sync)
}

/// The colliders of `prefab`'s own body, by shape index.
pub(super) fn own_colliders(lib: &ColliderLibrary, prefab: u32) -> Vec<PlacedPart<'_>> {
    instantiated(lib, prefab).0
}

/// The shape indices of `what` among a body's own `parts`.
pub(super) fn switched(parts: &[PlacedPart<'_>], what: crate::vehicle::switched_colliders::Switched) -> Vec<u32> {
    (0u32..).zip(parts).filter(|(_, pp)| what.holds(pp.part)).map(|(i, _)| i).collect()
}

/// `kind`'s body at pose `p`, `q` launched at `v`, `w`; `carried`: a player boat's children's shapes.
pub fn build(s: &Scene, kind: Kind, carried: Vec<StaticActor>, (p, q): ([f32; 3], [f32; 4]), v: [f32; 3], w: [f32; 3]) -> Result<Built, String> {
    let (actors, body) = match kind {
        Kind::Item(model) => {
            let parts = s.models.placed_parts(model, Vec3::ZERO, Quat::IDENTITY, Vec3::ONE);
            // DroppedItem's drag 0.1/0.1, sleepThreshold max(0.05, global); mass 1 (`UpdateItemMass`).
            let body = rigidbody(1.0, (0.1, 0.1), 0.05, body_flag::ENABLE_SPECULATIVE_CCD, v, w);
            return Ok(Built { reports: true, ..Built::new(unity_body_parts(&parts, p, q, DROPPED_LAYER), body) });
        }
        Kind::Bag(prefab) => {
            let parts = s.cells.library().placed_parts(prefab, Vec3::ZERO, Quat::IDENTITY, Vec3::ONE);
            (own_parts(&parts, p, q), rigidbody(1.0, (1.0, 3.0), 0.01, body_flag::ENABLE_CCD, v, w))
        }
        Kind::FireBall { prefab, ignores } | Kind::Crate { prefab, ignores } => {
            let parts = s.cells.library().placed_parts(prefab, Vec3::ZERO, Quat::IDENTITY, Vec3::ONE);
            let mut actors = own_parts(&parts, p, q);
            for a in &mut actors {
                a.shape.ignores = ignores;
            }
            // sleepThreshold = physics.sleepthreshold (no script sets it)
            let (mass, damping) = match kind {
                Kind::Crate { .. } => (2.0, (0.5 * (2.0 / 5.0), 0.2 * (2.0 / 5.0))),
                _ => (0.1, (0.0, 0.05)),
            };
            (actors, rigidbody(mass, damping, 0.01, body_flag::ENABLE_CCD, v, w))
        }
        Kind::Gib { prefab, index, group } => {
            let parts = s.models.placed_parts(prefab, Vec3::ZERO, Quat::IDENTITY, Vec3::ONE);
            let part = parts.get(usize::from(index)).ok_or("no gib source piece (worldmodels.bin --gib-sources)")?;
            // Default layer; the group rides above the layer bits (rsf-physx filter shader)
            let actors = unity_body_parts(std::slice::from_ref(part), p, q, group << 5);
            // Discrete (`useContinuousCollision` 0), drag 0.1/0.1, physics.sleepthreshold
            (actors, rigidbody(gib_mass(&part.geom, q), (0.1, 0.1), 0.01, 0, v, w))
        }
        Kind::Corpse(b) => {
            let mut sh = Shape::new(Shape::BOX, b.half.x, b.half.y, b.half.z);
            let c = rsf_physx::local_pose::unity(p, q, [b.center.x, b.center.y, b.center.z]);
            sh.pose = [c[0], c[1], c[2], 0.0, 0.0, 0.0, 1.0];
            // The ragdoll pelvis box's PhysicMaterial: 0.4/0.4, bounciness 0, Average/Average.
            (sh.static_friction, sh.dynamic_friction) = (0.4, 0.4);
            sh.layer = u32::from(b.layer);
            let body = rigidbody(10.0, (0.5, 0.5), 0.05, body_flag::ENABLE_SPECULATIVE_CCD, v, w);
            return Ok(Built { lone: Some(sh), ..Built::new(Vec::new(), body) });
        }
        Kind::Thrown { prefab, rb } => {
            let parts = s.cells.library().placed_parts(prefab, Vec3::ZERO, Quat::IDENTITY, Vec3::ONE);
            let actors = own_parts(&parts, p, q);
            if actors.is_empty() {
                return Err("no colliders".into());
            }
            return Ok(Built { reports: true, ..Built::constrained(actors, rb, v, w) });
        }
        Kind::HackableCrate { prefab, rb, off } => {
            let lib = s.cells.library();
            let (parts, sync) = instantiated(lib, prefab);
            let actors = own_parts(&parts, p, q);
            if actors.is_empty() {
                return Err("no colliders".into());
            }
            let all = lib.prefab(prefab).unwrap_or_default();
            let bone = |pp: &PlacedPart| all.iter().position(|part| std::ptr::eq(part, pp.part)).and_then(|i| lib.part_bone(prefab, i as u32));
            // each leaves by `detach_shape`, the last shape taking its place
            let mut left: Vec<usize> = (0..parts.len()).collect();
            let mut detached = Vec::new();
            for i in (0..parts.len()).filter(|&i| off != 0 && bone(&parts[i]) == Some(off)) {
                let at = left.iter().position(|&k| k == i).ok_or("shape gone")?;
                left.swap_remove(at);
                detached.push(at as u32);
            }
            return Ok(Built { sync, detached, ..Built::constrained(actors, rb, v, w) });
        }
        Kind::Parachute { prefab, rb } => {
            let (parts, sync) = instantiated(s.cells.library(), prefab);
            let actors = own_parts(&parts, p, q);
            if actors.is_empty() {
                return Err("no colliders".into());
            }
            return Ok(Built { reports: true, sync, ..Built::constrained(actors, rb, v, w) });
        }
        Kind::Bare(rb) => {
            // Unity's mass distribution without a shape: tensor (1, 1, 1) about the origin, as `rigidbody` starts out
            let built = Built::constrained(Vec::new(), rb, v, w);
            return Ok(Built { body: Body { compute_mass: 0, ..built.body }, ..built });
        }
        Kind::Boat { prefab, rb } => {
            let lib = s.cells.library();
            let (parts, sync) = instantiated(lib, prefab);
            let moved = super::boat::reparented_shapes(lib, prefab, &parts, p, q);
            let mut actors = own_parts(&parts, p, q);
            actors.extend(carried);
            let mut body = rigidbody(rb.prefab_mass.unwrap_or(rb.mass), (rb.drag, rb.angular_drag), rb.sleep, ccd_flags(rb.collision), v, w);
            body.max_angular_velocity = rb.max_angular;
            if let Some([x, y, z]) = rb.com { (body.compute_mass, body.com_pose) = (2, [x, y, z, 0.0, 0.0, 0.0, 1.0]) }
            if let Some(tensor) = rb.tensor { (body.compute_mass, body.inertia) = (0, tensor) }
            let sync = if rb.tensor.is_some() { Vec::new() } else { sync };
            if actors.is_empty() {
                return Err("no colliders".into());
            }
            // CalculateMass, then OnAnchoredChanged
            let masses = rb.prefab_mass.map_or_else(Vec::new, |_| vec![rb.mass; 2]);
            let off = rb.switched.filter(|s| !s.1).map_or_else(Vec::new, |s| switched(&parts, s.0));
            return Ok(Built { reports: rb.reports, sync, moved, off, masses, ..Built::new(actors, body) });
        }
    };
    if actors.is_empty() {
        return Err("no colliders".into());
    }
    Ok(Built::new(actors, body))
}
