//! `GamePhysics` (Assembly-CSharp/GamePhysics.cs) over a `PhysicsWorld`: the vanilla wrappers the
//! server's validation calls, with their padding, Verify and ignore-volume semantics.

use crate::layers::{layer, mask};
use crate::math::unity::normalized_managed;
use crate::math::{Aabb, Vec3, v3};
use crate::narrow::gjk::Obb;
use crate::shape::{Owner, Volume};
use crate::terrain::POSITION_Y;
use crate::world::{ColliderRef, Hit, PhysicsWorld, QueryFilter};

/// `TerrainCollision.GetIgnore` / `WaterCollision.GetIgnore`: whether a point is inside a volume
/// that switches terrain (or water) collision off — cave entrances, tunnels.
pub type IgnoreVolumes<'a> = &'a (dyn Fn(Vec3) -> bool + Sync);

pub struct GamePhysics<'w> {
    pub world: &'w PhysicsWorld,
    /// `ValidBounds.worldBounds` grown by the tutorial margin, as `IsInsideOuterBounds` tests it.
    /// `None` accepts every finite point above the terrain box.
    pub outer_bounds: Option<Aabb>,
    /// Overrides the world's baked `TerrainCollisionTrigger` volumes (tests).
    pub terrain_ignore: Option<IgnoreVolumes<'w>>,
}

/// `TerrainCollision.IgnoreRadius`.
const IGNORE_RADIUS: f32 = 0.01;

impl<'w> GamePhysics<'w> {
    pub fn new(world: &'w PhysicsWorld) -> GamePhysics<'w> {
        GamePhysics {
            world,
            outer_bounds: world.outer_bounds,
            terrain_ignore: None,
        }
    }

    fn ignores_terrain(&self, p: Vec3) -> bool {
        self.terrain_ignore.map_or_else(|| self.world.terrain_ignored(p, IGNORE_RADIUS), |f| f(p))
    }

    /// port: GamePhysics.HandleIgnoreCollision(Vector3,Int32) (GamePhysics.cs:1416). Water collision volumes are
    /// not modelled, so the water bit is left as given.
    pub fn handle_ignore_collision(&self, position: Vec3, layer_mask: i32) -> i32 {
        if layer_mask & mask::TERRAIN != 0 && self.ignores_terrain(position) {
            return layer_mask & !mask::TERRAIN;
        }
        layer_mask
    }

    /// port: GamePhysics.CheckSphere(Vector3,Single,Int32,QueryTriggerInteraction) (GamePhysics.cs:47); triggers ignored.
    pub fn check_sphere(&self, position: Vec3, radius: f32, layer_mask: i32) -> bool {
        let m = self.handle_ignore_collision(position, layer_mask);
        self.world
            .check_sphere(position, radius, &QueryFilter::mask(m))
    }

    /// [`Self::check_sphere`] with vanilla's default `UseGlobal`: triggers hit.
    pub fn check_sphere_global(&self, position: Vec3, radius: f32, layer_mask: i32) -> bool {
        let m = self.handle_ignore_collision(position, layer_mask);
        self.world.check_sphere(position, radius, &QueryFilter::mask(m).with_triggers())
    }

    /// port: GamePhysics.CheckCapsule(Vector3,Vector3,Single,Int32,QueryTriggerInteraction,BaseEntity) (GamePhysics.cs:74), with `ignoreEntity` as an owner.
    pub fn check_capsule(
        &self,
        start: Vec3,
        end: Vec3,
        radius: f32,
        layer_mask: i32,
        ignore: Option<Owner>,
    ) -> bool {
        let m = self.handle_ignore_collision((start + end) * 0.5, layer_mask);
        let filter = QueryFilter { mask: m, ignore_owner: ignore, hit_triggers: false };
        self.world.check_capsule(start, end, radius, &filter)
    }

    /// port: GamePhysics.Verify(RaycastHit, Vector3, BaseEntity) (GamePhysics.cs:1368-1401).
    /// A water hit passes (no water-collision ignore volumes); every world collider is enabled.
    pub fn verify(&self, hit: &Hit, ray_origin: Vec3, ignore: Option<Owner>) -> bool {
        if hit.collider == ColliderRef::Terrain {
            let point = if hit.point == Vec3::ZERO && hit.distance == 0.0 {
                ray_origin
            } else {
                hit.point
            };
            return !self.ignores_terrain(point);
        }
        !(hit.owner != 0 && ignore == Some(hit.owner))
    }

    /// port: GamePhysics.OBBSweep — the colliders hit, triggers ignored. `BoxCastNonAlloc` also reports what the
    /// box touches at the start (distance 0).
    // TODO(exact): PhysX's order of the hits; here the ones touched at the start come first.
    pub fn obb_sweep(&self, obb: &Obb, direction: Vec3, distance: f32, layer_mask: i32) -> Vec<ColliderRef> {
        let filter = QueryFilter::mask(self.handle_ignore_collision(obb.center, layer_mask));
        let (mut touched, mut hits) = (Vec::new(), Vec::new());
        self.world.overlap(&Volume::Box(*obb), &filter, &mut touched);
        self.world.box_cast_all(obb.center, obb.half, direction, obb.rotation, distance, &filter, &mut hits);
        touched.extend(hits.into_iter().map(|h| h.collider));
        touched
    }

    /// port: GamePhysics.CapsuleSweep — whether it lists any hit; triggers ignored.
    pub fn capsule_sweep_any(&self, a: Vec3, b: Vec3, radius: f32, direction: Vec3, distance: f32, layer_mask: i32) -> bool {
        let m = self.handle_ignore_collision(b, self.handle_ignore_collision(a, layer_mask));
        self.world.capsule_cast_any(a, b, radius, direction, distance, &QueryFilter::mask(m))
    }

    /// port: GamePhysics.TraceAllUnordered (GamePhysics.cs:829): every hit plus, with the water
    /// bit, `WaterSystem.Trace`'s (`water`), Verify-filtered.
    #[allow(clippy::too_many_arguments)]
    pub fn trace_all_unordered(
        &self,
        origin: Vec3,
        direction: Vec3,
        radius: f32,
        max_distance: f32,
        layer_mask: i32,
        ignore: Option<Owner>,
        out: &mut Vec<Hit>,
    ) {
        let mut raw = Vec::new();
        let filter = QueryFilter::mask(layer_mask);
        if radius != 0.0 {
            self.world
                .spherecast_all(origin, direction, radius, max_distance, &filter, &mut raw);
        } else {
            self.world
                .raycast_all(origin, direction, max_distance, &filter, &mut raw);
        }
        if layer_mask & (1 << layer::WATER) != 0
            && let Some(point) = self.world.water_trace(origin, direction, max_distance)
        {
            raw.push(Hit {
                distance: managed_magnitude(point - origin),
                point,
                normal: Vec3::UP,
                collider: ColliderRef::Water,
                layer: layer::WATER,
                owner: 0,
                triangle: None,
            });
        }
        out.extend(raw.into_iter().filter(|h| self.verify(h, origin, ignore)));
    }

    /// port: GamePhysics.Trace (GamePhysics.cs:795): the nearest verified hit, first on ties.
    pub fn trace(
        &self,
        origin: Vec3,
        direction: Vec3,
        radius: f32,
        max_distance: f32,
        layer_mask: i32,
        ignore: Option<Owner>,
    ) -> Option<Hit> {
        let mut hits = Vec::new();
        self.trace_all_unordered(
            origin,
            direction,
            radius,
            max_distance,
            layer_mask,
            ignore,
            &mut hits,
        );
        let mut best: Option<Hit> = None;
        for h in hits {
            if best.is_none_or(|b| h.distance < b.distance) {
                best = Some(h);
            }
        }
        best
    }

    /// port: ValidBounds.TestOuterBounds → IsInsideOuterBounds (ValidBounds.cs:42,79), outside
    /// the deep sea: finite, inside the outer box, not below a procedural terrain's box.
    pub fn test_outer_bounds(&self, p: Vec3) -> bool {
        if !p.is_finite() {
            return false;
        }
        if self.outer_bounds.is_some_and(|b| !b.contains(p)) {
            return false;
        }
        !(self.world.terrain().is_some() && p.y < POSITION_Y)
    }

    /// port: GamePhysics.LineOfSightInternal (GamePhysics.cs:1315). `true` when nothing on
    /// `layer_mask` lies between the padded ends. With the terrain layer in the mask (or an
    /// ignored entity) it runs `Trace`, so terrain ignore volumes apply; otherwise a plain raycast.
    #[allow(clippy::too_many_arguments)]
    pub fn line_of_sight_radius(
        &self,
        p0: Vec3,
        p1: Vec3,
        layer_mask: i32,
        radius: f32,
        padding0: f32,
        padding1: f32,
        ignore: Option<Owner>,
    ) -> bool {
        if !self.test_outer_bounds(p0) || !self.test_outer_bounds(p1) {
            return false;
        }
        let vector = p1 - p0;
        let magnitude = managed_magnitude(vector);
        if magnitude <= padding0 + padding1 {
            return true;
        }
        let m = magnitude as f64;
        let dir = v3(
            (vector.x as f64 / m) as f32,
            (vector.y as f64 / m) as f32,
            (vector.z as f64 / m) as f32,
        );
        let origin = p0 + v3(dir.x * padding0, dir.y * padding0, dir.z * padding0);
        // `new Ray(origin, dir)` normalises again; the cast uses the ray's direction.
        let dir = normalized_managed(dir);
        let max_distance = (magnitude as f64 - padding0 as f64 - padding1 as f64) as f32;
        let blocked = if ignore.is_some() || layer_mask & mask::TERRAIN != 0 {
            self.trace(origin, dir, 0.0, max_distance, layer_mask, ignore)
                .is_some()
                || (radius > 0.0
                    && self
                        .trace(origin, dir, radius, max_distance, layer_mask, ignore)
                        .is_some())
        } else {
            let filter = QueryFilter::mask(layer_mask);
            self.world
                .raycast(origin, dir, max_distance, &filter)
                .is_some()
                || (radius > 0.0
                    && self
                        .world
                        .spherecast(origin, dir, radius, max_distance, &filter)
                        .is_some())
        };
        !blocked
    }

    /// port: GamePhysics.LineOfSight(Vector3,Vector3,Int32,Single,Single,BaseEntity) (GamePhysics.cs:1300).
    pub fn line_of_sight(
        &self,
        p0: Vec3,
        p1: Vec3,
        layer_mask: i32,
        padding0: f32,
        padding1: f32,
        ignore: Option<Owner>,
    ) -> bool {
        self.line_of_sight_radius(p0, p1, layer_mask, 0.0, padding0, padding1, ignore)
    }
}

/// `Vector3.magnitude` under Mono: summed and rooted wide, narrowed once.
fn managed_magnitude(v: Vec3) -> f32 {
    let (x, y, z) = (v.x as f64, v.y as f64, v.z as f64);
    (x * x + y * y + z * z).sqrt() as f32
}
