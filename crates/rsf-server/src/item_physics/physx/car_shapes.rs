//! A modular car's PhysX parts: `Car::body`'s shapes as rsf-physx shapes on their colliders' layers, and its
//! WheelColliders (carbodies.json) as PxVehicle wheels (research/vehicles/wheelcollider.md § Unity's live sim data).

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;
use rsf_physics::library::{ColliderLibrary, PartShape, Trs};
use rsf_physics::rigid::body::Body;
use rsf_physics::rigid::bounds::Geom;
use rsf_physx::Shape;
use rsf_physx::vehicle::{Wheel, sprung_masses};
use rsf_unity::unity::transform::Local;
use rsf_unity::unity::wheel::{WheelSettings, moment_of_inertia, suspension_frame};

use crate::entity::Networkable;
use crate::vehicle::conditionals::body_data::{BodyCollider, BodyPrefab, BodyShape, WheelFields};
use crate::vehicle::conditionals::data::ModuleData;

/// What a car's new shape list asks of its actor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeChange {
    None,
    /// Only trigger colliders joined or left: the actor keeps its contacts and vehicle.
    MassRound,
    Rebuild,
}

/// A shape the actor holds: eSIMULATION_SHAPE (1) without eTRIGGER_SHAPE (4).
pub fn solid(w: &[u32]) -> bool {
    w.get(1).is_some_and(|f| f & 5 == 1)
}

pub fn shape_change(old: &[Vec<u32>], new: &[Vec<u32>]) -> ShapeChange {
    if old == new {
        ShapeChange::None
    } else if old.iter().filter(|w| solid(w)).eq(new.iter().filter(|w| solid(w))) {
        ShapeChange::MassRound
    } else {
        ShapeChange::Rebuild
    }
}

/// One WheelCollider: its levels below the car root, its GameObject's layer and its settings.
#[derive(Debug, Clone)]
pub struct WheelRig {
    pub levels: Vec<Local>,
    pub layer: u8,
    pub fields: WheelFields,
}

fn local(t: &Trs) -> Local {
    Local { position: t.position, rotation: t.rotation, scale: t.scale }
}

/// The car prefab's WheelColliders in `names`' order (`GetWheels()`); `None` if one or its settings are missing.
pub fn wheel_rigs(prefab: &BodyPrefab, names: &[&str]) -> Option<Vec<WheelRig>> {
    names
        .iter()
        .map(|n| {
            let c = prefab.colliders.iter().find(|c| c.shape == BodyShape::Wheel && c.path.rsplit('/').next() == Some(*n))?;
            Some(WheelRig { levels: c.levels.iter().map(local).collect(), layer: c.layer, fields: c.wheel? })
        })
        .collect()
}

/// The PxVehicle wheels at the car's pose (`car`: its transform chain). ResetSprungMasses (0x15be010) shares out `mass`,
/// the actor's `getMass`: 1 / its inverse mass, an ulp off `Rigidbody.mass` on some cars; one negative share makes all equal.
pub fn vehicle_wheels(car: &[Local], rigs: &[WheelRig], com: Vec3, mass: f32, mask: u32) -> Option<Vec<Wheel>> {
    let mut wheels: Vec<Wheel> = rigs
        .iter()
        .map(|r| {
            let w = r.fields;
            let settings = WheelSettings {
                center: w.center,
                radius: w.radius,
                suspension_distance: w.suspension_distance,
                target_position: w.target_position,
                force_app_point_distance: w.force_app_point_distance,
            };
            let chain: Vec<Local> = car.iter().chain(r.levels.iter()).copied().collect();
            let f = suspension_frame(&chain, car, com, &settings);
            let app = [f.force_app.x, f.force_app.y, f.force_app.z];
            Wheel {
                radius: f.radius,
                width: 0.1,
                mass: w.mass,
                moi: moment_of_inertia(w.mass, f.radius),
                damping: w.damping_rate,
                spring: w.spring,
                damper: w.damper,
                max_compression: f.max_compression,
                max_droop: f.max_droop,
                sprung_mass: 0.0,
                centre: [f.centre.x, f.centre.y, f.centre.z],
                susp_dir: [0.0, -1.0, 0.0],
                susp_app: app,
                tire_app: app,
                layer_mask: mask,
            }
        })
        .collect();
    let centres: Vec<[f32; 3]> = wheels.iter().map(|w| w.centre).collect();
    let shares = sprung_masses(&centres, [0.0; 3], mass, 1)?;
    let equal = shares.iter().any(|&m| m < 0.0).then(|| mass / shares.len() as f32);
    for (w, m) in wheels.iter_mut().zip(shares) {
        w.sprung_mass = equal.unwrap_or(m);
    }
    Some(wheels)
}

/// The car hierarchy's net ids → prefab ids (owner words name their entity by net id).
fn hierarchy_prefabs(world: &mut World, car: Entity) -> HashMap<u64, u32> {
    let mut out = HashMap::new();
    let mut stack = vec![car];
    while let Some(e) = stack.pop() {
        if let Some(n) = world.get::<Networkable>(e) {
            out.insert(n.id.0, n.prefab_id);
        }
        stack.extend(crate::children::parented_children(world, e));
    }
    out
}

/// A car actor's shapes without their meshes, and the convex hulls' vertex buffers in shape order.
#[derive(Default)]
pub struct CarShapes {
    shapes: Vec<Shape<'static>>,
    verts: Vec<Vec<f32>>,
}

impl CarShapes {
    pub fn shapes(&self) -> Vec<Shape<'_>> {
        let mut hulls = self.verts.iter();
        self.shapes.iter().map(|s| if s.kind == Shape::CONVEX { s.mesh(hulls.next().map_or(&[], Vec::as_slice), &[]) } else { *s }).collect()
    }
}

/// Collider `c`'s part of `prefab` in the collider library: same GameObject levels, layer and shape.
pub fn library_part(library: &ColliderLibrary, prefab: u32, c: &BodyCollider) -> Option<usize> {
    let same = |p: &PartShape| match (p, &c.shape) {
        (PartShape::Box { center, size }, BodyShape::Box { center: at, size: s }) => center == at && size == s,
        (PartShape::Sphere { center, radius }, BodyShape::Sphere { center: at, radius: r }) => center == at && radius == r,
        (PartShape::Capsule { center, radius, .. }, BodyShape::Capsule { center: at, radius: r, .. }) => center == at && radius == r,
        (PartShape::Mesh { .. }, BodyShape::Mesh { .. }) => true,
        _ => false,
    };
    let here = |chain: &[Trs]| chain.len() == c.levels.len() && chain.iter().zip(&c.levels).all(|(a, b)| a.position == b.position && a.scale == b.scale);
    library.prefab(prefab)?.iter().position(|p| p.layer == c.layer && here(&p.chain) && same(&p.shape))
}

/// Collider `c`'s own PhysicMaterial: `Some(None)` = the project default, `None` = no library part.
fn collider_material(library: &ColliderLibrary, prefab: u32, c: &BodyCollider) -> Option<Option<[f32; 5]>> {
    let part = library_part(library, prefab, c)?;
    Some(library.part_material(prefab, part).map(rsf_physx::statics::baked))
}

/// The simulated shapes of `body` (triggers left out), each on its collider's layer with its PhysicMaterial.
pub fn actor_shapes(world: &mut World, car: Entity, body: &Body) -> CarShapes {
    let prefabs = hierarchy_prefabs(world, car);
    let Some(data) = world.get_resource::<ModuleData>() else { return CarShapes::default() };
    let Ok(list) = rsf_physics::rigid::record::shape_list(&body.shapes) else { return CarShapes::default() };
    let library = world.get_non_send::<super::Scene>().map(|s| &*s.cells.library);
    let (mut shapes, mut verts, mut seen) = (Vec::new(), Vec::new(), HashMap::new());
    for (s, owner) in list.iter().zip(&body.owners) {
        // PxShapeFlag: eSIMULATION_SHAPE 1, eTRIGGER_SHAPE 4
        if s.flags & 1 == 0 || s.flags & 4 != 0 {
            continue;
        }
        let found = rsf_physics::rigid::shape_pose::owner(owner).and_then(|o| {
            let id = *prefabs.get(&o.entity)?;
            let prefab = data.bodies.get(&id).or_else(|| data.rides.get(&id).map(|r| &r.prefab))?;
            let mut twins = prefab.colliders.iter().filter(|c| c.attached() && !c.trigger && c.shape.kind() == o.kind && c.shape.center() == o.center && c.levels == o.levels);
            // twins in one place on other layers (a WorldCollider and its DetailedCollider): the n-th shape is the n-th collider's
            let nth = seen.entry(owner).and_modify(|n| *n += 1).or_insert(0usize);
            let first = twins.next()?;
            Some((id, nth.checked_sub(1).and_then(|n| twins.nth(n)).unwrap_or(first)))
        });
        let layer = found.map_or(15, |(_, c)| u32::from(c.layer));
        let mut out = match &s.geom {
            Geom::Sphere { radius } => Shape::new(Shape::SPHERE, *radius, 0.0, 0.0),
            Geom::Capsule { radius, half_height } => Shape::new(Shape::CAPSULE, *radius, *half_height, 0.0),
            Geom::Box { half } => Shape::new(Shape::BOX, half.x, half.y, half.z),
            Geom::Convex { vertices, scale, .. } => {
                verts.push(vertices.iter().flat_map(|v| [v.x, v.y, v.z]).collect::<Vec<f32>>());
                let mut c = Shape::new(Shape::CONVEX, 0.0, 0.0, 0.0);
                c.scale = [scale.x, scale.y, scale.z];
                c.nverts = vertices.len() as u32;
                c
            }
        };
        out.pose = [s.local.p.x, s.local.p.y, s.local.p.z, s.local.q.x, s.local.q.y, s.local.q.z, s.local.q.w];
        out.layer = layer;
        let own = found.zip(library).map(|((id, c), lib)| collider_material(lib, id, c));
        match own {
            Some(Some(m)) => rsf_physx::statics::material(&mut out, m),
            _ => {
                let o = rsf_physics::rigid::shape_pose::owner(owner).map(|o| (o.entity, prefabs.get(&o.entity).copied(), o.kind, o.center));
                tracing::debug!(target: "physx_trace", "car shape without a library part: {:?} owner {o:?}", found.map(|(id, c)| (id, &c.path)));
            }
        }
        shapes.push(out);
    }
    CarShapes { shapes, verts }
}
