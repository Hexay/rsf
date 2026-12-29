//! Damage to a finished `PlayerBoat`: its blocks and deployables pass their hits on to it (PlayerBoat.cs:1550-1657,
//! BoatBuildingBlock.cs:331-347), and what its death does before it sinks.
//! TODO(exact): `buoyancyScale *= 0.6` (the boat's body); `timeSinceLastCannonAttack` with BOAT_CANNON_HIT; `DisconnectAll` of the boat's IOEntities.

use bevy_ecs::prelude::*;
use rsf_net::DestroyMode;

use super::car_damage::base_vehicle_hurt_as;
use crate::base::flags::{BROKEN, RESERVED18};
use crate::combat::health_port::get_health;
use crate::combat::hit::HitInfo;
use crate::combat::hurt::Outcome;
use crate::combat::structure;
use crate::deployable::ctx;
use crate::entity::saved::Restored;

/// The boat classes read by their raw entities.json fields (`PrefabInfo::io`).
pub const RAW_FIELD_TYPES: [&str; 4] = ["PlayerBoat", "Sail", "SmallEngine", "Anchor"];
/// The parts besides a `BoatBuildingBlock` whose `Hurt` goes to their boat.
const DEPLOYABLES: [&str; 6] = ["Sail", "SmallEngine", "SteeringWheel", "Plank", "SmallRamp", "Anchor"];
const DESTRUCTIBLE_WRECK: i32 = RESERVED18;
/// `DestroyFlaggedItemsOnDeath`'s and `EnableDestructibleWreck`'s delay in OnDied, s.
const WRECK_DELAY: f32 = 20.0;
const DISMOUNT_DELAY: f32 = 10.0;
/// `PlayerBoat.corpseseconds` (server var, default).
const CORPSE_SECONDS: f32 = 1800.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    DestroyFlaggedItemsOnDeath,
    EnableDestructibleWreck,
    DismountAllPlayers,
    ActualDeath,
}

impl Timer {
    pub const ALL: [Self; 4] = [Self::DestroyFlaggedItemsOnDeath, Self::EnableDestructibleWreck, Self::DismountAllPlayers, Self::ActualDeath];

    pub fn method(self) -> &'static str {
        match self {
            Self::DestroyFlaggedItemsOnDeath => "PlayerBoat.DestroyFlaggedItemsOnDeath",
            Self::EnableDestructibleWreck => "PlayerBoat.EnableDestructibleWreck",
            Self::DismountAllPlayers => "PlayerBoat.DismountAllPlayers",
            Self::ActualDeath => "PlayerBoat.ActualDeath",
        }
    }
}

pub fn run_timer(world: &mut World, boat: Entity, t: Timer) {
    match t {
        Timer::DestroyFlaggedItemsOnDeath => destroy_flagged_items_on_death(world, boat),
        Timer::EnableDestructibleWreck => ctx::set(world, boat, DESTRUCTIBLE_WRECK, true),
        Timer::DismountAllPlayers => dismount_all_players(world, boat),
        Timer::ActualDeath => crate::entity::kill::kill_mode(world, boat, DestroyMode::GIB),
    }
}

/// `Hurt(HitInfo)` of a boat's block or deployable: the boat's instead, unless it is a destructible wreck. `None`: `e`
/// takes its own (`ForwardDamageToParentBoat`, server var, default true).
pub fn part_hurt(world: &mut World, e: Entity, info: &mut HitInfo) -> Option<Outcome> {
    let block = ctx::is(world, e, "BoatBuildingBlock");
    if !block && !DEPLOYABLES.iter().any(|c| ctx::is(world, e, c)) {
        return None;
    }
    let boat = crate::events::cargo::sub_entities_port::get_parent_player_boat(world, Some(e), false)?;
    if ctx::has(world, boat, DESTRUCTIBLE_WRECK) {
        return None;
    }
    let protection = if block { structure::base_protection(world, e) } else { deployable_protection(world, boat) };
    let died = take_damage(world, boat, block.then_some(e), protection, info);
    Some(if died { Outcome::PassedOnDied(boat) } else { Outcome::Alive })
}

fn deployable_protection(world: &World, boat: Entity) -> Option<String> {
    let field = ctx::prefab(world, boat)?.io.as_ref()?.get("ParentedBoatDeployableProtection")?.as_str()?;
    Some(field.strip_prefix("ProtectionProperties:").unwrap_or(field).to_owned())
}

/// port: PlayerBoat.TakeDamage — true when the boat died of it.
#[crate::probe::hit]
fn take_damage(world: &mut World, boat: Entity, block: Option<Entity>, protection: Option<String>, info: &mut HitInfo) -> bool {
    let at = crate::entity::bounds::position(world, boat);
    if at.is_some_and(crate::deep_sea::is_inside_deep_sea) && crate::world::safe_zone_trigger::in_safe_zone(world, boat) {
        return false;
    }
    let before = get_health(world, boat);
    let dead = base_vehicle_hurt_as(world, boat, info, |w, i| structure::scale_by(w, protection.as_deref(), i));
    let died = dead && crate::combat::hurt::die(world, boat);
    if let Some(b) = block {
        let change = get_health(world, boat) - before;
        record_damage_taken(world, b, change);
    }
    died
}

/// port: BoatBuildingBlock.RecordDamageTaken
#[crate::probe::hit]
fn record_damage_taken(world: &mut World, block: Entity, amount: f32) {
    if let Some(mut r) = world.get_mut::<Restored>(block) {
        r.0.boat_building_block.get_or_insert_default().damage_taken += amount.abs();
    }
}

/// `PlayerBoat.IsDying`
pub fn is_dying(world: &World, boat: Entity) -> bool {
    ctx::has(world, boat, BROKEN)
}

/// port: PlayerBoat.OnDied — with EnterCorpseState; no `Kill`. False for other types.
#[crate::probe::hit]
pub fn on_died(world: &mut World, e: Entity) -> bool {
    if !ctx::is(world, e, "PlayerBoat") {
        return false;
    }
    if is_dying(world, e) {
        return true;
    }
    super::player_boat_edit::power_down(world, e);
    ctx::set(world, e, BROKEN, true);
    crate::parent::boat_triggers::set_parents_swimmers(world, e, false);
    invoke(world, e, Timer::DestroyFlaggedItemsOnDeath, WRECK_DELAY);
    invoke(world, e, Timer::EnableDestructibleWreck, WRECK_DELAY);
    crate::combat::repair_enabled::disable(world, e);
    invoke(world, e, Timer::DismountAllPlayers, DISMOUNT_DELAY);
    invoke(world, e, Timer::ActualDeath, CORPSE_SECONDS);
    let effect = ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get("sinkEffect")?.as_str().map(str::to_owned));
    if let Some(path) = effect {
        let zero = rsf_physics::Vec3::ZERO;
        crate::combat::effects::run_on(world, &path, e, 0, zero, zero, 0, 0);
    }
    true
}

/// port: PlayerBoat.Sink (`playerboat.sink <unused> [radius 5]`) — the boats whose blocks' skins are within the radius
/// of the caller, dead at once.
#[crate::probe::hit]
pub fn sink_command(world: &mut World, arg: &crate::console::Arg) -> String {
    let caller = super::catapult::reload::caller(world, arg).filter(|&p| crate::entity::player_flags::is_admin(world, p));
    let Some(center) = caller.and_then(|p| crate::entity::bounds::position(world, p)) else { return String::new() };
    let radius = arg.args.float(1, 5.0);
    let mut boats = Vec::new();
    for block in crate::entity::broadcast::vis_entities_collide(world, center, radius, crate::deployable::boat_station::BLOCK_MASK) {
        if !skin_root_overlaps(world, block, &rsf_physics::Volume::Sphere { center, radius }) {
            continue;
        }
        let boat = crate::events::cargo::sub_entities_port::get_parent_player_boat(world, Some(block), false);
        if let Some(boat) = boat.filter(|b| !boats.contains(b)) {
            boats.push(boat);
            crate::combat::health_port::set_health_and_send(world, boat, 0.0);
            if crate::combat::hurt::die(world, boat) {
                on_died(world, boat);
            }
        }
    }
    String::new()
}

/// Whether `Vis.Components<ConstructionSkin>` finds `block`'s skin: only by a collider on the skin's own GameObject. A
/// triangular hull, a stair, a doorway, a window and the low walls have theirs on children.
fn skin_root_overlaps(world: &World, block: Entity, volume: &rsf_physics::Volume) -> bool {
    let Some(&(skin, ..)) = crate::building::skin::models(world, block).as_ref().and_then(|m| m.first()) else { return false };
    let (at, rotation) = crate::entity::bounds::world_frame(world, block);
    let library = &world.resource::<crate::physics::Physics>().library;
    let parts = library.placed_parts(skin, at, rotation, rsf_physics::Vec3::ONE);
    parts.iter().any(|p| p.part.chain.is_empty() && crate::deployable::boat_station::BLOCK_MASK & (1 << p.part.layer) != 0 && p.geom.overlaps(volume))
}

fn invoke(world: &mut World, e: Entity, t: Timer, delay: f32) {
    ctx::invoke(world, e, crate::deployable::Timer::PlayerBoat(t), delay);
}

/// port: PlayerBoat.DismountAllPlayers
#[crate::probe::hit]
pub fn dismount_all_players(world: &mut World, boat: Entity) {
    super::boat_load::dismount_all_players(world, boat);
    let kept = world.get::<super::Vehicle>(boat).filter(|v| v.killed_for_edit_mode).map(|v| v.edit_wheels.clone());
    let wheels = kept.unwrap_or_else(|| super::player_boat_edit::parts(world, boat, "SteeringWheel"));
    for wheel in wheels {
        super::dismount::dismount_all_players(world, wheel);
    }
}

/// port: PlayerBoat.DestroyFlaggedItemsOnDeath — `entitiesToDestroyOnDeath`, the last first.
#[crate::probe::hit]
fn destroy_flagged_items_on_death(world: &mut World, boat: Entity) {
    let kids = super::player_boat_edit::parts(world, boat, "BaseEntity");
    let doomed: Vec<Entity> = kids.into_iter().filter(|&c| should_destroy_on_death(world, boat, c)).collect();
    for e in doomed.into_iter().rev() {
        crate::entity::kill::kill_mode(world, e, DestroyMode::GIB);
    }
}

/// port: PlayerBoat.ShouldDestroyOnDeath — `ChildrenToDestroyOnDeath` by prefab.
#[crate::probe::hit]
fn should_destroy_on_death(world: &World, boat: Entity, e: Entity) -> bool {
    if ctx::is(world, e, "BoatBuildingBlock") {
        return false;
    }
    if ctx::is(world, e, "Door") || ctx::is(world, e, "SimpleBuildingBlock") {
        return true;
    }
    let listed = ctx::prefab(world, boat).and_then(|p| p.io.as_ref()?.get("ChildrenToDestroyOnDeath")?.as_array());
    let Some(own) = ctx::prefab(world, e).and_then(|p| p.path.rsplit('/').next()?.strip_suffix(".prefab")) else { return false };
    listed.is_some_and(|l| l.iter().filter_map(|v| v.as_str()?.rsplit(':').next()).any(|name| name == own))
}
