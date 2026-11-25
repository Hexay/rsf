//! `SwimmingNPC` (jellyfish, sea turtles): ocean critters off the navmesh.

use bevy_ecs::prelude::*;

use crate::entity::{Networkable, Transform, colliders};
use crate::math::Vec3;
use crate::probe::{V, inventory};
use crate::truth::Prefabs;

/// `minFloorDist` and `minSurfaceDist`: private, unserialized.
const MIN_FLOOR_DIST: f32 = 0.2;
const MIN_SURFACE_DIST: f32 = 0.2;

/// `SwimmingNPC`'s unsaved swim state; `ServerSwim` is [`super::swim_tick`].
#[derive(Component, Clone, Copy, Default)]
pub struct Swim {
    pub destination: Vec3,
    pub current_speed: f32,
    /// `lastSwimTick` (a TimeSince): the `Time.time` it was zeroed.
    pub last_swim_tick: f32,
    pub cached_obstacle_normal: Vec3,
    pub obstacle_avoidance_scale: f32,
    pub time_since_last_obstacle_check: f32,
    /// The vanilla instant `ServerSwim` last ran at (ours may split a frame).
    pub last_pass: Option<f64>,
}

fn is_swimming(world: &World, e: Entity) -> bool {
    world.get::<Networkable>(e).is_some_and(|n| world.resource::<Prefabs>().get(n.prefab_id).is_some_and(|p| p.is("SwimmingNPC")))
}

/// port: SwimmingNPC.ServerInit — `transform.position = WaterClamp(position)`, `destination` there.
#[crate::probe::hit(vector = server_init_vector)]
pub fn server_init(world: &mut World, e: Entity) {
    if !is_swimming(world, e) {
        return;
    }
    let Some(p) = world.get::<Transform>(e).map(|t| t.position) else { return };
    let clamped = water_clamp(world, e, p);
    if clamped != p {
        if let Some(mut t) = world.get_mut::<Transform>(e) {
            t.position = clamped;
        }
        colliders::move_colliders(world, e);
    }
    let now = crate::clocks::vanilla::time(world) as f32;
    world.entity_mut(e).insert(Swim { destination: clamped, last_swim_tick: now, ..Swim::default() });
}

/// `WaterLevel.GetOverallWaterDepth(point, waves: false, volumes: false)` — what `CanSwimAt` tests.
/// TODO: `WaterSystem.Collision` ignore volumes, as [`water_clamp`].
pub(super) fn water_depth(world: &World, point: Vec3) -> f32 {
    let surface = world.get_resource::<crate::world::layers::TerrainLayers>().map_or(0.0, |l| l.water_level(point.x, point.z));
    let terrain = world.get_resource::<crate::world::WorldInfo>().map_or(0.0, |w| w.height.height(point.x, point.z));
    crate::math::mathf::max(0.0, surface - terrain)
}

/// port: SwimmingNPC.WaterClamp — `WaterLevel.GetWaterAndTerrainSurface(waves: false, volumes:
/// false)`; TODO: `WaterSystem.Collision` ignore volumes, SeaTurtle's `forceSurfaceAmount` convar (0).
#[crate::probe::hit]
pub(super) fn water_clamp(world: &World, _this: Entity, point: Vec3) -> Vec3 {
    let surface = world.get_resource::<crate::world::layers::TerrainLayers>().map_or(0.0, |l| l.water_level(point.x, point.z));
    let terrain = world.get_resource::<crate::world::WorldInfo>().map_or(0.0, |w| w.height.height(point.x, point.z));
    let top = surface - MIN_SURFACE_DIST;
    let floor = (terrain + MIN_FLOOR_DIST).min(top);
    // Mathf.Clamp: min first, then max
    let y = if point.y < floor {
        floor
    } else if point.y > top {
        top
    } else {
        point.y
    };
    Vec3::new(point.x, y, point.z)
}

/// [`server_init`] after its `base.ServerInit`, on `this`: the captures are fresh spawns, so
/// BaseCombatEntity's `InitializeHealth(StartHealth())` over the bench's mid-ServerInit save (health 0).
fn server_init_vector(world: &mut World, v: &crate::vector::Vector) -> Result<Option<crate::vector::Json>, String> {
    use crate::vector::{Cx, FromProbe};
    let e = Entity::from_probe(&mut Cx::new(world, v), "this")?;
    let start = world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)?.start_health).ok_or("no startHealth")?;
    crate::combat::hurt::server_init(world, e);
    crate::combat::hurt::set_health(world, e, start);
    server_init(world, e);
    Ok(None)
}

fn read_destination(w: &World, e: Entity) -> Option<V> {
    let d = swim(w, e)?.destination;
    Some(V::Floats(vec![d.x, d.y, d.z]))
}

fn swim(w: &World, e: Entity) -> Option<Swim> {
    is_swimming(w, e).then(|| w.get::<Swim>(e).copied().unwrap_or_default())
}

fn update_swim(w: &mut World, e: Entity, f: impl FnOnce(&mut Swim)) {
    let mut s = w.get::<Swim>(e).copied().unwrap_or_default();
    f(&mut s);
    w.entity_mut(e).insert(s);
}

fn set_destination(w: &mut World, e: Entity, v: &crate::vector::Json) -> Result<(), String> {
    let p = <rsf_physics::Vec3 as crate::vector::FromValue>::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
    update_swim(w, e, |s| s.destination = p.into());
    Ok(())
}

fn read_current_speed(w: &World, e: Entity) -> Option<V> {
    Some(V::from(swim(w, e)?.current_speed))
}

fn set_current_speed(w: &mut World, e: Entity, v: &crate::vector::Json) -> Result<(), String> {
    let x = rsf_vectors::format::f32_of(v).ok_or_else(|| format!("can't decode {v}"))?;
    update_swim(w, e, |s| s.current_speed = x);
    Ok(())
}

inventory::submit! {
    crate::watch::Field { path: "currentSpeed", read: read_current_speed, set: Some(set_current_speed) }
}

fn read_position(w: &World, e: Entity) -> Option<V> {
    let p = w.get::<Transform>(e).filter(|_| is_swimming(w, e))?.position;
    Some(V::Floats(vec![p.x, p.y, p.z]))
}

fn set_position(w: &mut World, e: Entity, v: &crate::vector::Json) -> Result<(), String> {
    let p = <rsf_physics::Vec3 as crate::vector::FromValue>::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
    w.get_mut::<Transform>(e).ok_or("no Transform")?.position = p.into();
    colliders::move_colliders(w, e);
    Ok(())
}

inventory::submit! {
    crate::watch::Field { path: "destination", read: read_destination, set: Some(set_destination) }
}

// a pose key with a setter: the bench sets a mid-ServerInit pre's unclamped point after its restore
inventory::submit! {
    crate::watch::Field { path: "transform.position", read: read_position, set: Some(set_position) }
}
