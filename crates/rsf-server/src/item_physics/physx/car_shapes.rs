//! A modular car's PhysX parts: `Car::body`'s shapes as rsf-physx shapes on their colliders' layers, and its
//! WheelColliders (carbodies.json) as PxVehicle wheels (research/vehicles/wheelcollider.md § Unity's live sim data).

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;
use rsf_physics::library::Trs;
use rsf_physics::rigid::body::Body;
use rsf_physics::rigid::bounds::Geom;
use rsf_physx::Shape;
use rsf_physx::vehicle::{Wheel, sprung_masses};
use rsf_unity::unity::transform::Local;
use rsf_unity::unity::wheel::{WheelSettings, suspension_frame};

use crate::entity::Networkable;
use crate::vehicle::conditionals::body_data::{BodyPrefab, BodyShape, WheelFields};
use crate::vehicle::conditionals::data::ModuleData;

/// Until carbodies.json carries WheelCollider settings (truthdata4): every modular car's, as CarWheelTap read them
/// (out/car-sim/hist17 `wp` lines) and the truthdata4 dump confirms (all 152 wheels alike).
const FALLBACK: WheelFields = WheelFields {
    center: Vec3::ZERO,
    radius: 0.35,
    mass: 25.0,
    suspension_distance: 0.25,
    force_app_point_distance: 0.0,
    damping_rate: 0.25,
    spring: 20500.0,
    damper: 2500.0,
    target_position: 0.25,
};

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

/// The car prefab's WheelColliders in `names`' order (`GetWheels()`); `None` if one is missing.
pub fn wheel_rigs(prefab: &BodyPrefab, names: &[&str]) -> Option<Vec<WheelRig>> {
    names
        .iter()
        .map(|n| {
            let c = prefab.colliders.iter().find(|c| c.shape == BodyShape::Wheel && c.path.rsplit('/').next() == Some(*n))?;
            Some(WheelRig { levels: c.levels.iter().map(local).collect(), layer: c.layer, fields: c.wheel.unwrap_or(FALLBACK) })
        })
        .collect()
}

/// The PxVehicle wheels at the car's pose (`car`: its transform chain), sprung masses at `mass` (ResetSprungMasses).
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
                radius: w.radius,
                width: 0.1,
                mass: w.mass,
                moi: 0.5 * w.mass * w.radius * w.radius,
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
    for (w, m) in wheels.iter_mut().zip(sprung_masses(&centres, [0.0; 3], mass, 1)?) {
        w.sprung_mass = m;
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

/// The simulated shapes of `body` (triggers left out), each on its collider's layer; the convex hulls' vertex
/// buffers the shapes point into come along.
pub fn actor_shapes(world: &mut World, car: Entity, body: &Body) -> (Vec<Shape>, Vec<Vec<f32>>) {
    let prefabs = hierarchy_prefabs(world, car);
    let Some(data) = world.get_resource::<ModuleData>() else { return (Vec::new(), Vec::new()) };
    let Ok(list) = rsf_physics::rigid::record::shape_list(&body.shapes) else { return (Vec::new(), Vec::new()) };
    let (mut shapes, mut verts) = (Vec::new(), Vec::new());
    for (s, owner) in list.iter().zip(&body.owners) {
        // PxShapeFlag: eSIMULATION_SHAPE 1, eTRIGGER_SHAPE 4
        if s.flags & 1 == 0 || s.flags & 4 != 0 {
            continue;
        }
        let layer = rsf_physics::rigid::shape_pose::owner(owner)
            .and_then(|o| {
                let prefab = data.bodies.get(prefabs.get(&o.entity)?)?;
                let c = prefab.colliders.iter().find(|c| c.attached() && c.shape.kind() == o.kind && c.shape.center() == o.center && c.levels == o.levels)?;
                Some(u32::from(c.layer))
            })
            .unwrap_or(15);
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
        shapes.push(out);
    }
    // the buffers are final now: point the convex shapes at them
    for (s, v) in shapes.iter_mut().filter(|s| s.kind == Shape::CONVEX).zip(&verts) {
        s.verts = v.as_ptr();
    }
    (shapes, verts)
}
