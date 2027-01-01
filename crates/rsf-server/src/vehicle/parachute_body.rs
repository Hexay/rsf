//! A parachute's Rigidbody without a PhysX scene: rsf-physics' free-body integrator over the prefab's own colliders.
//! TODO(exact): no contact solver, so a touch is found by overlapping the colliders at the step's end pose and the body
//! stays at the pose before it; the contact's point, normal and impulse are unknown (`parachute::Collision`).

use rsf_physics::library::{ColliderLibrary, PartShape, Trs};
use rsf_physics::rigid::attach::{Primitive, shape_words};
use rsf_physics::rigid::body::Body;
use rsf_physics::rigid::closest::Pose;
use rsf_physics::rigid::integrate::Step;
use rsf_physics::{ColliderRef, Geom,PhysicsWorld, Quat, QueryFilter, Vec3, Volume, v3};

use super::parachute_flight::FlightBody;

/// `Physics.gravity`
const GRAVITY: Vec3 = v3(0.0, -9.81, 0.0);
/// `Rigidbody.maxAngularVelocity` 7, squared.
const MAX_ANGULAR_SQ: f32 = 49.0;

/// The body and its damping as last set.
#[derive(Debug, Clone, PartialEq)]
pub struct FreeBody {
    body: Body,
    linear: f32,
    angular: f32,
}

impl FreeBody {
    /// `prefab`'s Rigidbody of `mass` at `p`, `q`; `None` without colliders.
    /// TODO(exact): the Animator's clips on "Shared" and "Server" move the six canopy boxes, and with them the centre of
    /// mass; here they stay at the prefab's pose (the clips: `rsf-assets-scan --animators`).
    pub fn new(lib: &ColliderLibrary, prefab: u32, mass: f32, p: Vec3, q: Quat) -> Option<FreeBody> {
        let root = Trs { position: p, rotation: q, scale: Vec3::ONE };
        let parts = lib.prefab(prefab)?;
        let solids = lib.instantiate_order(prefab).into_iter().filter(|&(trigger, _)| !trigger).filter_map(|(_, k)| parts.get(k as usize));
        let shapes: Vec<Vec<u32>> = solids
            .filter_map(|part| {
                let (primitive, center) = match part.shape {
                    PartShape::Box { center, size } => (Primitive::Box { size }, center),
                    PartShape::Sphere { center, radius } => (Primitive::Sphere { radius }, center),
                    PartShape::Capsule { center, radius, height, direction } => (Primitive::Capsule { radius, height, direction }, center),
                    PartShape::Mesh { .. } => return None,
                };
                let chain: Vec<Trs> = std::iter::once(root).chain(part.chain.iter().copied()).collect();
                shape_words(primitive, false, &chain, center, &[root]).ok()
            })
            .collect();
        if shapes.is_empty() {
            return None;
        }
        let mut body = Body { shapes: shapes.into(), ..Body::default() };
        body.set_global_pose(Pose { p, q });
        body.unity_set_mass(mass).ok()?;
        Some(FreeBody { body, linear: 0.0, angular: 0.0 })
    }

    /// A Rigidbody of `mass` at `p`, `q` without a collider (a delivery drone's).
    pub fn bare(mass: f32, p: Vec3, q: Quat) -> Option<FreeBody> {
        let mut body = Body::default();
        body.set_global_pose(Pose { p, q });
        body.unity_set_mass(mass).ok()?;
        Some(FreeBody { body, linear: 0.0, angular: 0.0 })
    }

    pub fn rigid(&self) -> &Body {
        &self.body
    }

    pub fn rigid_mut(&mut self) -> &mut Body {
        &mut self.body
    }

    pub fn pose(&self) -> (Vec3, Quat) {
        let g = self.body.global_pose();
        (g.p, g.q)
    }

    /// `Rigidbody.angularVelocity`
    pub fn angular_velocity(&self) -> Vec3 {
        self.body.ang_vel
    }

    /// `AddForce(f, ForceMode.Acceleration)`
    pub fn add_force_acceleration(&mut self, f: Vec3) {
        self.body.lin_acc = self.body.lin_acc + f;
    }

    /// The physics step after the FixedUpdate.
    pub fn step(&mut self, dt: f32) {
        self.body.apply_accumulated(dt);
        self.body.integrate(&Step { gravity: GRAVITY, dt, lin_damping: self.linear, ang_damping: self.angular, max_ang_vel_sq: MAX_ANGULAR_SQ });
    }
}

impl FlightBody for FreeBody {
    fn rotation(&self) -> Quat {
        self.body.global_pose().q
    }

    fn set_rotation(&mut self, q: Quat) {
        let p = self.body.global_pose().p;
        self.body.set_global_pose(Pose { p, q });
    }

    fn linear_velocity(&self) -> Vec3 {
        self.body.lin_vel
    }

    fn set_linear_velocity(&mut self, v: Vec3) {
        self.body.lin_vel = v;
    }

    fn set_mass(&mut self, mass: f32) {
        if let Err(e) = self.body.unity_set_mass(mass) {
            tracing::warn!("parachute: {e}");
        }
    }

    fn set_damping(&mut self, linear: f32, angular: f32) {
        (self.linear, self.angular) = (linear, angular);
    }

    fn add_velocity_change(&mut self, v: Vec3) {
        self.body.lin_dv = self.body.lin_dv + v;
    }

    fn add_torque_acceleration(&mut self, t: Vec3) {
        self.body.ang_acc = self.body.ang_acc + t;
    }
}

/// Whether one of `prefab`'s solid colliders at `p`, `q` meets a collider its layer collides with (`collides`) and
/// `ignore` doesn't name.
pub fn touches(world: &PhysicsWorld, lib: &ColliderLibrary, collides: &[u32; 32], prefab: u32, (p, q): (Vec3, Quat), ignore: &[u64]) -> bool {
    lib.placed_parts(prefab, p, q, Vec3::ONE).iter().any(|pp| {
        let volume = match &pp.geom {
            Geom::Box(obb) => Volume::Box(*obb),
            Geom::Capsule { a, b, radius, .. } => Volume::Capsule { a: *a, b: *b, radius: *radius },
            Geom::Sphere { center, radius } => Volume::Sphere { center: *center, radius: *radius },
            Geom::Mesh { .. } => return false,
        };
        let row = collides.get(usize::from(pp.part.layer)).copied().unwrap_or(0);
        let filter = QueryFilter::mask(row.cast_signed());
        let mut out = Vec::new();
        world.overlap(&volume, &filter, &mut out);
        out.iter().any(|c| matches!(c, ColliderRef::Terrain | ColliderRef::Static(_)))
            || (!out.is_empty() && world.overlap_owners(&volume, &filter).iter().any(|o| !ignore.contains(o)))
    })
}
