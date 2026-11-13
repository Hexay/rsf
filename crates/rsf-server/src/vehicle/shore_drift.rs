//! `BaseBoat.CheckDriftToShore`: an unattended boat far from shore jumps up to
//! `drift_speed × 120` m towards it every 120 s once its timer is past 7200 s. The direction and
//! distance come from truth's coarse shore map (`rsf_vehicle::shore`, [`ShoreMap`]); the blocking
//! sweep is ours' physics. See docs/server/VEHICLES.md § Shore drift.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3 as PVec3, v3};
use rsf_vehicle::shore::Shore;

use crate::base::flags;
use crate::entity::bounds::position;
use crate::entity::invoke_handler::invoke_randomized;
use crate::entity::saved::Restored;
use crate::entity::{NetId, NetIndex, Networkable, Transform};
use crate::physics::Physics;
use crate::truth::Prefabs;

pub const CHECK: &str = "BaseBoat.CheckDriftToShore";
/// `boat.seconds_until_shore_drift`, `boat.seconds_between_shore_drift`, `boat.drift_speed`.
const SECONDS_UNTIL: f32 = 7200.0;
const SECONDS_BETWEEN: f32 = 120.0;
const DRIFT_SPEED: f32 = 1.0;
const TRACE_MASK: i32 = 1_235_583_233;

/// Truth's `shore.<size>.<seed>.bin` of the loaded world.
#[derive(Resource, Debug)]
pub struct ShoreMap(pub Shore);

/// `shoreDriftTimer` as the invoke clock's time it last read 0.
#[derive(Component, Debug, Clone, Copy)]
pub struct ShoreDrift {
    zero: f32,
}

/// Loads the world's shore map from the truth dir; without one boats never drift.
pub fn load(world: &mut World) {
    let Some(w) = world.get_resource::<crate::world::WorldInfo>() else { return };
    let (size, seed) = (w.size, w.seed);
    let dir = world.resource::<crate::config::ServerConfig>().truth.clone();
    match Shore::load_world(&dir, size, seed) {
        Ok(s) => {
            world.insert_resource(ShoreMap(s));
        }
        Err(e) => tracing::info!("shore map: {e} (boats do not drift to shore)"),
    }
}

/// port: BaseBoat.ServerInit's fresh-boat drift invoke: `shoreDriftTimer = 0`,
/// `InvokeRandomized(CheckDriftToShore, 7200, 120, 12)` (a loaded boat's: lockstep's start table).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let zero = crate::determinism::start::time(world);
    world.entity_mut(e).insert(ShoreDrift { zero });
    invoke_randomized(world, e, CHECK, SECONDS_UNTIL, SECONDS_BETWEEN, SECONDS_BETWEEN * 0.1);
}

fn timer(world: &World, e: Entity, now: f32) -> f32 {
    match world.get::<ShoreDrift>(e) {
        Some(d) => now - d.zero,
        // BaseBoat.Load: the saved `shoreDriftTimerValue` at time 0
        None => now + world.get::<Restored>(e).and_then(|r| r.0.base_boat.as_ref()).map_or(0.0, |b| b.shore_drift_timer_value),
    }
}

fn reset_timer(world: &mut World, e: Entity, now: f32) {
    world.entity_mut(e).insert(ShoreDrift { zero: now });
}

fn has_entity_in_parents(world: &World, mut e: Entity, ancestor: Entity) -> bool {
    loop {
        if e == ancestor {
            return true;
        }
        let Some(p) = super::parent_of(world, e) else { return false };
        e = p;
    }
}

/// port: BaseEntity.WaterFactor — `WaterLevel.Factor(WorldSpaceBounds().ToBounds())` over the
/// ocean at rest (no waves, no water volumes).
#[crate::probe::hit]
fn water_factor(world: &World, e: Entity) -> f32 {
    let Some(obb) = crate::entity::bounds::world_bounds(world, e) else { return 0.0 };
    let half_y = (obb.right.y * obb.extents.x).abs() + (obb.up.y * obb.extents.y).abs() + (obb.forward.y * obb.extents.z).abs();
    let (min, max) = (obb.position.y - half_y, obb.position.y + half_y);
    let terrain = world.get_resource::<crate::world::WorldInfo>().map_or(0.0, |w| w.height.height(obb.position.x, obb.position.z));
    let ocean = rsf_physics::water::OCEAN_LEVEL;
    if min > ocean || max < terrain - 1.0 { 0.0 } else { crate::math::mathf::inverse_lerp(min, max, ocean) }
}

/// port: BaseNetworkable.HasConnections(position) — a subscriber on the small-range group there.
#[crate::probe::hit]
fn has_connections(world: &World, p: PVec3) -> bool {
    let terrain = world.get_resource::<crate::world::WorldInfo>().map_or(0.0, |w| w.height.height(p.x, p.z));
    let grid = world.resource::<crate::entity::visibility::VisibilityGrid>();
    let g = grid.group_id(p.into(), terrain, crate::entity::visibility::NetworkRange::Small);
    !world.resource::<crate::entity::groups::Groups>().subscribers(g).is_empty()
}

/// Why the check stopped, as vanilla's `lastDriftCheckStatus`; `None` = it drifted.
fn blocked(world: &mut World, e: Entity, now: f32) -> Option<&'static str> {
    if timer(world, e, now) < SECONDS_UNTIL - 1.0 {
        return Some("Was too soon");
    }
    let reset = if flags::has(world, e, flags::ON) {
        Some("Was on")
    } else if super::seats_of(world, e).into_iter().any(|s| super::mount::mounted_on(world, s).is_some()) {
        Some("Players were on boat")
    } else if super::parent_of(world, e).is_some() {
        Some("Was parented")
    } else if crate::combat::state::is_dead(world, e) {
        Some("Is dead")
    } else if water_factor(world, e) < 0.1 {
        Some("Not in water")
    } else if world.get_resource::<ShoreMap>().is_none() {
        Some("No terrain tex")
    } else {
        None
    };
    if reset.is_some() {
        reset_timer(world, e, now);
    }
    reset
}

/// port: BaseBoat.CheckDriftToShore (`do_shore_drift` on; `DriftDelayed` and the kinematic
/// check are PlayerBoat's and Tugboat's, neither run here).
#[crate::probe::hit]
pub fn check_drift_to_shore(world: &mut World, e: Entity) {
    let now = crate::determinism::start::time(world);
    let status = blocked(world, e, now).or_else(|| {
        let p = position(world, e)?;
        if has_connections(world, p) {
            return Some("Players were nearby");
        }
        drift(world, e, p, now)
    });
    if let Some(s) = status {
        tracing::trace!(target: "rsf_server::validate", "boat {:?} shore drift: {s}", world.get::<Networkable>(e).map(|n| n.id.0));
    }
}

fn drift(world: &mut World, e: Entity, pos: PVec3, now: f32) -> Option<&'static str> {
    let map = &world.resource::<ShoreMap>().0;
    let p = [pos.x, pos.y, pos.z];
    if map.in_deep_sea(p) {
        return Some("Inside deep sea");
    }
    let (dir, dist) = map.coarse_vector(p);
    let net = world.get::<Networkable>(e)?;
    let id = net.id.0;
    let b = world.resource::<Prefabs>().get(net.prefab_id)?.bounds?;
    let radius = b.extents.x.max(b.extents.y.max(b.extents.z)) + 2.0;
    let travel = DRIFT_SPEED * SECONDS_BETWEEN;
    let near = 2.0 * radius;
    if dist < near {
        reset_timer(world, e, now);
        return Some("Was near shore already");
    }
    let dir = v3(dir[0], dir[1], dir[2]);
    let base = pos + b.center;
    let mut target = base + dir * travel;
    let mut hits = Vec::new();
    world.resource::<Physics>().game().trace_all_unordered(base + dir * (radius + 1.0), dir, radius, travel - radius, TRACE_MASK, Some(id), &mut hits);
    hits.sort_by(|a, b| a.distance.total_cmp(&b.distance));
    for h in hits {
        let owner = (h.owner != 0).then(|| world.resource::<NetIndex>().0.get(&NetId(h.owner)).copied()).flatten();
        if owner.is_some_and(|o| has_entity_in_parents(world, o, e)) {
            continue;
        }
        if h.distance <= near {
            return Some("Was blocked");
        }
        target = h.point - dir * near;
        target.y = pos.y + b.center.y;
        break;
    }
    let to = target - b.center;
    if let Some(mut tf) = world.get_mut::<Transform>(e) {
        tf.position = to.into();
    }
    crate::entity::colliders::move_colliders(world, e);
    crate::entity::network::try_schedule_group_update(&mut world.entity_mut(e), now);
    crate::entity::network::send_network_update_position(world, e);
    tracing::debug!(target: "rsf_server::validate", "boat {id} drifted to shore: {pos:?} -> {to:?}");
    None
}
