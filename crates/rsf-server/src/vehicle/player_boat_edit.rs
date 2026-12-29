//! A finished `PlayerBoat` going back into a boat building station's edit mode (PlayerBoat.cs:706-716, 821-882,
//! 2199-2239, BoatBuildingStation.cs:593-627, 1021-1040): who may, and its blocks and deployables set free again.
//! `SwitchToConstruction`: the blocks' parent triggers go with the boat (`parent::boat_triggers`).

use bevy_ecs::prelude::*;

use crate::base::flags::ON;
use crate::combat::health_port::{get_health, set_health};
use crate::deployable::{boat_station, ctx, sail};
use crate::entity::bounds::{transform_rotation, world_bounds, world_frame};
use crate::entity::saved::Restored;

/// `PlayerBoat.MaxEditVelocity`, m/s (prefab).
const MAX_EDIT_VELOCITY: f32 = 2.0;
/// `BaseCombatEntity.GetDamageRepairCooldown`, s.
const DAMAGE_REPAIR_COOLDOWN: f32 = 30.0;
const TOO_FAST: (&str, &str) = ("playerboat_too_fast_to_edit", "The boat is moving too fast to edit.");
const RECENTLY_DAMAGED: (&str, &str) =
    ("playerboat_recently_damaged_cant_edit", "The boat has recently been damaged and can't be edited.");

/// `children` of `boat` with `class`, in the order they came aboard.
pub fn parts(world: &mut World, boat: Entity, class: &str) -> Vec<Entity> {
    let kids = crate::children::parented_children(world, boat);
    let mut kids = crate::children::links::in_add_order(world, boat, kids);
    kids.retain(|&c| ctx::is(world, c, class));
    kids
}

/// `GetEntitiesInBuildArea<BaseVehicle>(BuildArea, mask)`: a boat is found through its blocks (`AlsoVisCheckParent`).
pub fn vehicles_in_build_area(world: &World, station: Entity, mask: i32) -> Vec<Entity> {
    let is_vehicle = |v: Entity| ctx::is(world, v, "BaseVehicle");
    let mut out = Vec::new();
    for found in boat_station::entities_in_build_area(world, station, mask, 0.0) {
        let parent = || ctx::is(world, found, "BoatBuildingBlock").then(|| crate::children::parent_of(world, found)).flatten();
        let vehicle = Some(found).filter(|&v| is_vehicle(v)).or_else(|| parent().filter(|&v| is_vehicle(v)));
        if let Some(v) = vehicle.filter(|v| !out.contains(v)) {
            out.push(v);
        }
    }
    out
}

/// port: PlayerBoat.CanStartEditing
#[crate::probe::hit]
pub fn can_start_editing(world: &mut World, boat: Entity, player: Entity, send_error_toasts: bool) -> bool {
    if super::player_boat_damage::is_dying(world, boat) {
        return false;
    }
    let refusal = if super::base_vehicle::local_velocity_server(world, boat).length() >= MAX_EDIT_VELOCITY {
        TOO_FAST
    } else if is_on_damaged_cool_down(world, boat) {
        RECENTLY_DAMAGED
    } else {
        return crate::privilege::player_boat::is_player_authed(world, boat, player, true);
    };
    if send_error_toasts {
        crate::building::errors::show_toast(world, player, refusal, &[]);
    }
    false
}

/// port: PlayerBoat.IsOnDamagedCoolDown
#[crate::probe::hit]
fn is_on_damaged_cool_down(world: &World, boat: Entity) -> bool {
    let spawned = world.get::<super::Vehicle>(boat).and_then(|v| v.boat_spawn_time).unwrap_or(0.0);
    crate::combat::hurt::seconds_since_attacked(world, boat) <= DAMAGE_REPAIR_COOLDOWN
        && crate::determinism::start::time(world) - spawned > DAMAGE_REPAIR_COOLDOWN
}

/// port: BoatBuildingStation.IsBoatFullyContained — with BoatBuildingBlock.IsFullyInsideOBB for its floors.
#[crate::probe::hit]
pub fn is_boat_fully_contained(world: &mut World, station: Entity, boat: Entity) -> bool {
    const CORNERS: [(f32, f32); 4] = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let Some(area) = boat_station::build_area_obb(world, station, 0.0) else { return false };
    if crate::children::parented_children(world, boat).is_empty() {
        return false;
    }
    parts(world, boat, "BoatBuildingBlock").into_iter().all(|b| {
        let floor = ctx::prefab(world, b).and_then(|p| p.fields.base.boat_block).is_some_and(|f| f.floor);
        !floor || world_bounds(world, b).is_some_and(|o| CORNERS.iter().all(|&(x, z)| area.contains(o.get_point(x, 0.0, z))))
    })
}

/// port: BoatBuildingStation.ConvertPlayerBoatToConstruction
#[crate::probe::hit]
pub fn convert_player_boat_to_construction(world: &mut World, station: Entity) {
    let boats = vehicles_in_build_area(world, station, boat_station::BLOCK_MASK);
    let boats: Vec<Entity> = boats.into_iter().filter(|&b| ctx::is(world, b, "PlayerBoat")).collect();
    let [boat] = boats[..] else { return };
    let wheels = parts(world, boat, "SteeringWheel");
    boat_station::set_cached_wheel(world, station, wheels.first().copied());
    power_down(world, boat);
    level(world, boat);
    ctx::update(world, boat);
    distribute_health_across_blocks(world, boat);
    if let Some(mut v) = world.get_mut::<super::Vehicle>(boat) {
        v.killed_for_edit_mode = true;
        v.edit_wheels = wheels;
    }
    orphan_child_entities(world, boat);
    crate::entity::kill::kill(world, boat);
}

/// `position.WithY(Env.oceanlevel)`, `localEulerAngles` its yaw alone.
fn level(world: &mut World, boat: Entity) {
    let Some(at) = crate::entity::bounds::position(world, boat) else { return };
    let yaw = crate::math::unity::euler_angles(transform_rotation(world, boat)).y;
    let to = rsf_physics::v3(at.x, rsf_physics::water::OCEAN_LEVEL, at.z);
    crate::children::parenting::set_pose(world, boat, to, crate::math::unity::builtins::euler3(0.0, yaw, 0.0));
}

/// port: PlayerBoat.PowerDown — `force`; `PowerdownOnNoPlayers` is the caller's test.
#[crate::probe::hit]
pub fn power_down(world: &mut World, boat: Entity) {
    for s in parts(world, boat, "Sail") {
        sail::raise(world, s, None);
    }
    for e in parts(world, boat, "SmallEngine") {
        ctx::set(world, e, ON, false);
    }
    #[cfg(feature = "physx")]
    crate::item_physics::physx::player_boat_step::force_desired_drag(world, boat);
    for w in parts(world, boat, "SteeringWheel") {
        super::player_boat_steering::reset(world, w);
    }
}

fn damage_taken(world: &World, block: Entity) -> f32 {
    world.get::<Restored>(block).and_then(|r| r.0.boat_building_block.as_ref()).map_or(0.0, |b| b.damage_taken)
}

/// port: PlayerBoat.DistributeHealthAcrossBlocks — the blocks' new health goes out with their `SetParent(null)`.
#[crate::probe::hit]
pub fn distribute_health_across_blocks(world: &mut World, boat: Entity) {
    let blocks = parts(world, boat, "BoatBuildingBlock");
    let boat_health = get_health(world, boat);
    let (mut taken, mut spread) = (0.0f32, 0.0f32);
    for &b in &blocks {
        if let Some(mut d) = world.get_mut::<crate::privilege::decay::DecayState>(b) {
            d.decay_timer = 0.0;
        }
        let own = damage_taken(world, b);
        if own <= 0.0 {
            continue;
        }
        taken += own;
        let old = get_health(world, b);
        let new = (old - own).max(1.0);
        set_health(world, b, new);
        spread += (old - new).abs();
    }
    let mut left = 0.0f32;
    for &b in &blocks {
        let health = get_health(world, b);
        if spread >= taken {
            left += health;
            continue;
        }
        let more = (health - 1.0).min(taken - spread);
        set_health(world, b, health - more);
        left += get_health(world, b);
        spread += more;
    }
    let mut spare = (boat_health - left).min(boat_health).max(0.0);
    for &b in &blocks {
        let max = crate::building::block_port::boat_max_health(world, b).unwrap_or(0.0);
        let more = spare.min(max - get_health(world, b));
        if more > 0.0 {
            let health = get_health(world, b);
            set_health(world, b, health + more);
            spare -= more;
        }
    }
}

/// port: PlayerBoat.OrphanChildEntities — not `boatBlocksOnly`; `OrphanSendImmediate` (server var, default) true.
#[crate::probe::hit]
fn orphan_child_entities(world: &mut World, boat: Entity) {
    let mut kids = crate::children::parented_children(world, boat);
    kids.extend(crate::parent::riders_of(world, boat));
    for c in crate::children::links::in_add_order(world, boat, kids).into_iter().rev() {
        if world.get::<crate::entity::player::Player>(c).is_some() {
            crate::parent::set_parent(world, c, None);
            continue;
        }
        let (at, rot) = world_frame(world, c);
        crate::children::parenting::set_pose(world, c, at, rot);
        let immediate = !ctx::is(world, c, "BoatBuildingBlock");
        crate::children::parenting::set_parent(world, c, None, 0, true, immediate);
        crate::entity::colliders::move_colliders(world, c);
        super::mount::reroot_rider(world, c);
    }
}
