//! The bodies vanilla gives each dropped entity type: its Rigidbody settings and colliders.
//! Values from DropOracle's runtime dumps (research/physx-spike.md § Facts, "What the server sets
//! per body").

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3};
use rsf_physx::dropped::{DROPPED_LAYER, body_parts, body_shapes};
use rsf_physx::statics::StaticActor;
use rsf_physx::{Body, Shape, body_flag};

use super::Scene;
use crate::combat::corpse_box::CorpseBox;
use crate::entity::Networkable;
use crate::entity::world_item::WorldItem;
use crate::truth::Prefabs;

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
    /// `ServerGib.PhysicsInit`: the prefab's gib source piece `index` (worldmodels.bin), `group`'s
    /// pieces ignored (`item_physics::gib`).
    Gib { prefab: u32, index: u16, group: u32 },
    /// A thrown `TimedExplosive`'s own Rigidbody (`thrown`), while it has one.
    Thrown { prefab: u32, rb: crate::weapons::data::RigidbodyDef },
    /// A dry boat's own Rigidbody (`boat`).
    Boat { prefab: u32, rb: super::boat::BoatRb },
    /// A hackable crate's own Rigidbody.
    Crate { prefab: u32, rb: crate::weapons::data::RigidbodyDef },
}

/// A free `HackableLockedCrate`'s dumped Rigidbody; `None` for a CH47's (`events::fall` moves it).
fn crate_body(world: &World, e: Entity, info: &crate::truth::PrefabInfo) -> Option<crate::weapons::data::RigidbodyDef> {
    if crate::loot::hackable::was_dropped(world, e) || crate::entity::bounds::parent_entity(world, e).is_some() {
        return None;
    }
    let rb = info.components.root_body()?;
    Some(crate::weapons::data::RigidbodyDef { mass: rb.mass?, drag: rb.drag?, angular_drag: rb.angular_drag?, collision: rb.collision_mode()?, constraints: rb.constraints? })
}

pub fn kind(world: &World, e: Entity) -> Option<Kind> {
    if let Some(w) = world.get::<WorldItem>(e) {
        use crate::item_physics::world_model::{item_model, pickup_model};
        return Some(Kind::Item(pickup_model(world, e).unwrap_or_else(|| item_model(world, w.0.itemid, w.0.amount))));
    }
    let prefab = world.get::<Networkable>(e)?.prefab_id;
    if let Some(b) = world.get::<crate::weapons::flight::Body>(e) {
        return super::thrown::rigidbody(world, e, b).map(|rb| Kind::Thrown { prefab, rb });
    }
    if let Some(rb) = super::boat::held(world, e) {
        return Some(Kind::Boat { prefab, rb });
    }
    if let Some(g) = world.get::<crate::item_physics::gib::GibPiece>(e) {
        return Some(Kind::Gib { prefab, index: g.index, group: g.group });
    }
    let info = world.resource::<Prefabs>().get(prefab)?;
    if info.is("DroppedItemContainer") {
        return Some(Kind::Bag(prefab));
    }
    if info.is("FireBall") {
        let ignores = world.get::<crate::item_physics::gib::IgnoresGibs>(e).map_or(0, |g| g.0);
        return Some(Kind::FireBall { prefab, ignores });
    }
    if info.is("HackableLockedCrate") {
        return crate_body(world, e, info).map(|rb| Kind::Crate { prefab, rb });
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
        pos_iters: 3,
        vel_iters: 1,
        body_flags: flags,
        lin_vel: v,
        ang_vel: w,
        wake_counter: -1.0,
        compute_mass: 1,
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
    /// `PxRigidDynamicLockFlags` (`Rigidbody.constraints`).
    pub lock: u8,
    /// A script hears its collisions (`thrown::on_reports`).
    pub reports: bool,
    /// Unity's mass reruns as the colliders join (`rsf_physx::World::add_dynamic_synced`); empty
    /// for a kind whose creation path no trace has shown. TODO(exact): items, bags, gibs, thrown.
    pub sync: Vec<u8>,
    /// Shapes Unity re-places at its first transform sync after the spawn (`boat::reparented_shapes`): shape
    /// index and pose, each one mass round (`rsf_physx::World::move_shape`).
    pub moved: Vec<(u32, [f32; 7])>,
}

impl Built {
    pub fn shapes(&self) -> Vec<Shape<'_>> {
        self.lone.map_or_else(|| body_shapes(&self.parts), |s| vec![s])
    }
}

/// `kind`'s body at pose `p`, `q` launched at `v`, `w`.
pub fn build(s: &Scene, kind: Kind, p: [f32; 3], q: [f32; 4], v: [f32; 3], w: [f32; 3]) -> Result<Built, String> {
    let (actors, body) = match kind {
        Kind::Item(model) => {
            let parts = s.models.placed_parts(model, Vec3::ZERO, Quat::IDENTITY, Vec3::ONE);
            // DroppedItem's drag 0.1/0.1, sleepThreshold max(0.05, global); mass 1 (`UpdateItemMass`).
            (body_parts(&parts, p, q, DROPPED_LAYER), rigidbody(1.0, (0.1, 0.1), 0.05, body_flag::ENABLE_SPECULATIVE_CCD, v, w))
        }
        Kind::Bag(prefab) => {
            let parts = s.cells.library().placed_parts(prefab, Vec3::ZERO, Quat::IDENTITY, Vec3::ONE);
            let mut actors = body_parts(&parts, p, q, 0);
            for (a, pp) in actors.iter_mut().zip(&parts) {
                a.shape.layer = u32::from(pp.part.layer);
            }
            (actors, rigidbody(1.0, (1.0, 3.0), 0.01, body_flag::ENABLE_CCD, v, w))
        }
        Kind::FireBall { prefab, ignores } => {
            let parts = s.cells.library().placed_parts(prefab, Vec3::ZERO, Quat::IDENTITY, Vec3::ONE);
            let mut actors = body_parts(&parts, p, q, 0);
            for (a, pp) in actors.iter_mut().zip(&parts) {
                a.shape.layer = u32::from(pp.part.layer);
                a.shape.ignores = ignores;
            }
            // sleepThreshold = physics.sleepthreshold (no script sets it)
            (actors, rigidbody(0.1, (0.0, 0.05), 0.01, body_flag::ENABLE_CCD, v, w))
        }
        Kind::Gib { prefab, index, group } => {
            let parts = s.models.placed_parts(prefab, Vec3::ZERO, Quat::IDENTITY, Vec3::ONE);
            let part = parts.get(usize::from(index)).ok_or("no gib source piece (worldmodels.bin --gib-sources)")?;
            // Default layer; the group rides above the layer bits (rsf-physx filter shader)
            let actors = body_parts(std::slice::from_ref(part), p, q, group << 5);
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
            return Ok(Built { parts: Vec::new(), lone: Some(sh), body, lock: 0, reports: false, sync: Vec::new(), moved: Vec::new() });
        }
        Kind::Thrown { prefab, rb } | Kind::Crate { prefab, rb } => {
            let parts = s.cells.library().placed_parts(prefab, Vec3::ZERO, Quat::IDENTITY, Vec3::ONE);
            let mut actors = body_parts(&parts, p, q, 0);
            for (a, pp) in actors.iter_mut().zip(&parts) {
                a.shape.layer = u32::from(pp.part.layer);
            }
            // sleepThreshold = physics.sleepthreshold (no script sets it)
            let body = rigidbody(rb.mass, (rb.drag, rb.angular_drag), 0.01, ccd_flags(rb.collision), v, w);
            if actors.is_empty() {
                return Err("no colliders".into());
            }
            let reports = matches!(kind, Kind::Thrown { .. });
            return Ok(Built { parts: actors, lone: None, body, lock: lock_flags(rb.constraints), reports, sync: Vec::new(), moved: Vec::new() });
        }
        Kind::Boat { prefab, rb } => {
            let lib = s.cells.library();
            // Instantiate: one rerun per collider joining; SetActive: one for the Rigidbody and one per
            // collider (gdb on UnityPlayer 0x15c2aa0, research/thrown-handover.md)
            let all = super::cells::placed_instantiated(lib, prefab, Vec3::ZERO, Quat::IDENTITY, Vec3::ONE);
            let mut sync: Vec<u8> = all.iter().map(|&(_, trigger)| u8::from(!trigger)).collect();
            sync.extend(std::iter::repeat_n(0, 1 + all.len()));
            // The body holds the prefab's own colliders only (a spawned child entity's never join: gdb on
            // 0x15c2aa0 over a rhib.deepsea spawn shows 44 shapes throughout).
            let parts: Vec<_> = all.into_iter().filter(|&(_, trigger)| !trigger).map(|(pp, _)| pp).collect();
            let moved = super::boat::reparented_shapes(lib, prefab, &parts, p, q);
            let mut actors = rsf_physx::dropped::unity_body_parts(&parts, p, q, 0);
            for (a, pp) in actors.iter_mut().zip(&parts) {
                a.shape.layer = u32::from(pp.part.layer);
            }
            let mut body = rigidbody(rb.mass, (rb.drag, rb.angular_drag), rb.sleep, ccd_flags(rb.collision), v, w);
            (body.max_angular_velocity, (body.pos_iters, body.vel_iters)) = (rb.max_angular, rb.iters);
            (body.compute_mass, body.com_pose) = (2, [rb.com[0], rb.com[1], rb.com[2], 0.0, 0.0, 0.0, 1.0]);
            if actors.is_empty() {
                return Err("no colliders".into());
            }
            return Ok(Built { parts: actors, lone: None, body, lock: 0, reports: rb.reports, sync, moved });
        }
    };
    if actors.is_empty() {
        return Err("no colliders".into());
    }
    Ok(Built { parts: actors, lone: None, body, lock: 0, reports: false, sync: Vec::new(), moved: Vec::new() })
}

/// `CollisionDetectionMode` → body flags, as the kinds above map theirs: ContinuousDynamic CCD,
/// ContinuousSpeculative speculative CCD, Discrete none.
fn ccd_flags(mode: u32) -> u32 {
    match mode {
        // TODO(exact): Continuous (1) taken as ContinuousDynamic; no explosive prefab uses it
        1 | 2 => body_flag::ENABLE_CCD,
        3 => body_flag::ENABLE_SPECULATIVE_CCD,
        _ => 0,
    }
}

/// `RigidbodyConstraints` (FreezePosition X/Y/Z 2/4/8, FreezeRotation 16/32/64) → PhysX lock
/// flags (linear 1/2/4, angular 8/16/32).
/// TODO(exact): Unity's constraints setter not read in UnityPlayer.so; taken as the lock flags
fn lock_flags(constraints: u32) -> u8 {
    ((constraints >> 1) & 0x3f) as u8
}
