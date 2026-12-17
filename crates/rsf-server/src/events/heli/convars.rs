//! `ConVar.PatrolHelicopter` (`[Factory("heli")]`: `heli.guns`, …).

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3 as PVec3, v3};

use super::PatrolHeli;
use crate::console::Arg;

#[derive(Resource, Debug, Clone, Copy)]
pub struct Convars {
    pub lifetime_minutes: f32,
    pub guns: i32,
    pub bullet_damage_scale: f32,
    pub bullet_accuracy: f32,
}

impl Default for Convars {
    fn default() -> Self {
        Self { lifetime_minutes: 30.0, guns: 1, bullet_damage_scale: 1.0, bullet_accuracy: 2.0 }
    }
}

impl Convars {
    /// `heli.*`: whether `name` is one (then set from `value`).
    pub fn set(world: &mut World, name: &str, value: &str) -> bool {
        let Some(field) = name.strip_prefix("heli.") else { return false };
        let mut c = world.get_resource_or_insert_with(Convars::default);
        let (fl, int) = (value.parse::<f32>().ok(), value.parse::<f32>().ok().map(|v| v as i32)); // as-ok: convar parse
        match field {
            "lifetimeminutes" => c.lifetime_minutes = fl.unwrap_or(c.lifetime_minutes),
            "guns" => c.guns = int.unwrap_or(c.guns),
            "bulletdamagescale" => c.bullet_damage_scale = fl.unwrap_or(c.bullet_damage_scale),
            "bulletaccuracy" => c.bullet_accuracy = fl.unwrap_or(c.bullet_accuracy),
            _ => return false,
        }
        true
    }
}

const PATH: &str = "assets/prefabs/npc/patrol helicopter/patrolhelicopter.prefab";

/// port: ConVar.PatrolHelicopter.calltome — a heli whose interest zone is 10 m over the caller
/// (its "heli called to" log is not ported).
#[crate::probe::hit]
pub fn calltome(world: &mut World, arg: &Arg) -> String {
    call_with_destination(world, arg, 0.25);
    String::new()
}

/// port: ConVar.PatrolHelicopter.drop — as `calltome`, but it starts there (`mapScaleDistance` 0).
#[crate::probe::hit]
pub fn drop(world: &mut World, arg: &Arg) -> String {
    call_with_destination(world, arg, 0.0);
    String::new()
}

/// `heli.call` (`admin::COMMANDS`): `convars_port::heli_call`.
pub fn call(world: &mut World, arg: &Arg) -> String {
    crate::events::convars_port::heli_call(world, arg);
    String::new()
}

/// `CreateEntity`, `SetInitialDestination(caller + 10 m up, scale)`, `Spawn`.
fn call_with_destination(world: &mut World, arg: &Arg, map_scale_distance: f32) {
    let Some(at) = caller_position(world, arg) else { return };
    let dest = v3(at.x, at.y + 10.0, at.z);
    crate::events::spawn_with(world, PATH, crate::math::Vec3::ZERO, |world, e| {
        super::awake(world, e);
        super::with_heli(world, e, |world, h| super::states::set_initial_destination(world, h, dest, map_scale_distance));
    });
}

fn caller_position(world: &World, arg: &Arg) -> Option<PVec3> {
    let player = crate::events::convars_port::arg_player(world, arg)?;
    crate::entity::bounds::position(world, player)
}

/// `PatrolHelicopterAI.heliInstance`: the last heli whose `Update` ran: the highest net id
/// not spawned this frame (`frame::update`'s order).
/// TODO(exact): vanilla keeps a destroyed one (then "no heli instance") and the static outlives frames.
fn heli_instance(world: &mut World) -> Option<Entity> {
    let frame = world.resource::<crate::sim::SimTime>().frame;
    world
        .query::<(Entity, &crate::entity::Networkable, &PatrolHeli)>()
        .iter(world)
        .filter(|(_, n, _)| n.creation_frame != frame)
        .max_by_key(|(_, n, _)| n.id.0)
        .map(|(e, _, _)| e)
}

/// The admin heli orders: a player only; no heli logs "no heli instance" (not ported). Sets the
/// interest zone to the caller (a strafe's target first), `ExitCurrentState`, then `enter`.
fn order(world: &mut World, arg: &Arg, strafe: bool, enter: impl FnOnce(&mut World, Entity, &mut PatrolHeli, Entity)) -> String {
    let Some(player) = crate::events::convars_port::arg_player(world, arg) else { return String::new() };
    let Some(e) = heli_instance(world) else { return String::new() };
    let at = crate::entity::bounds::position(world, player).unwrap_or_default();
    super::with_heli(world, e, |world, h| {
        if strafe {
            h.strafe_target = Some(player);
        }
        h.interest_zone_origin = at;
        super::states::exit_current_state(world, h);
        enter(world, e, h, player);
    });
    String::new()
}

/// port: ConVar.PatrolHelicopter.strafe
#[crate::probe::hit]
pub fn strafe(world: &mut World, arg: &Arg) -> String {
    order(world, arg, true, |world, e, h, player| super::strafe::strafe_enter(world, e, h, player, false))
}

/// port: ConVar.PatrolHelicopter.orbit
#[crate::probe::hit]
pub fn orbit(world: &mut World, arg: &Arg) -> String {
    order(world, arg, false, |world, _, h, _| super::states::orbit_enter(world, h, 70.0))
}

/// port: ConVar.PatrolHelicopter.orbitstrafe
#[crate::probe::hit]
pub fn orbitstrafe(world: &mut World, arg: &Arg) -> String {
    order(world, arg, true, |world, _, h, _| super::strafe::orbit_strafe_enter(world, h))
}

/// port: ConVar.PatrolHelicopter.move
#[crate::probe::hit]
pub fn move_to(world: &mut World, arg: &Arg) -> String {
    order(world, arg, false, |world, _, h, _| {
        let at = h.interest_zone_origin;
        super::states::move_enter(world, h, at);
    })
}

/// port: ConVar.PatrolHelicopter.flee
#[crate::probe::hit]
pub fn flee(world: &mut World, arg: &Arg) -> String {
    order(world, arg, false, |world, e, h, _| super::flee::flee_enter(world, e, h))
}

/// port: ConVar.PatrolHelicopter.patrol
#[crate::probe::hit]
pub fn patrol(world: &mut World, arg: &Arg) -> String {
    order(world, arg, false, |world, _, h, _| super::states::patrol_enter(world, h))
}

/// port: ConVar.PatrolHelicopter.death
#[crate::probe::hit]
pub fn death(world: &mut World, arg: &Arg) -> String {
    order(world, arg, false, |world, _, h, _| super::death::death_enter(world, h))
}
