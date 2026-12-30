//! `global.entid <verb> <id> …`: an admin's command on one entity.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::admin_entity::{admin_kill, to_string};
use crate::base::{flags, lock};
use crate::combat::{health_port, max_health::max_health, repair_enabled};
use crate::console::{Arg, text::TextTable};
use crate::deployable::ctx::is;
use crate::entity::bounds::{EntityScale, NetworkEntityScale, local_scale};
use crate::entity::player::Player;
use crate::entity::state_port::owner_id;
use crate::entity::{NetId, NetIndex, NetworkDirty};

const CONSTRUCTION: i32 = 2_097_152;
const NOBODY: &str = "Nobody is authed to this entity";

/// port: ConVar.Admin.entid. TODO(exact): `upgrade`, `downgrade`, `setgrade` (ChangeGrade), `dronetax`, `image` and
/// `settime`, which reply nothing here.
#[crate::probe::hit]
pub fn entid(world: &mut World, arg: &Arg) -> String {
    let args = &arg.args;
    let Some(&e) = args.get(1).parse().ok().and_then(|id| world.resource::<NetIndex>().0.get(&NetId(id))) else { return String::new() };
    if world.get::<Player>(e).is_some() || is(world, e, "BasePlayer") || is(world, e, "PointEntity") {
        return String::new();
    }
    match args.get(0) {
        "kill" => admin_kill(world, e),
        "lock" => flags::set(world, e, flags::LOCKED, true),
        "unlock" => flags::set(world, e, flags::LOCKED, false),
        "open" => flags::set(world, e, flags::OPEN, true),
        "close" => flags::set(world, e, flags::OPEN, false),
        "debug" => flags::set(world, e, flags::DEBUGGING, true),
        "undebug" => flags::set(world, e, flags::DEBUGGING, false),
        "who" => return admin_who(world, e),
        "auth" => return auth_list(world, e),
        "repair" => repair(world, e, args.float(2, 0.0)),
        "maxhp" => return max_hp(world, e, args.float(2, 0.0)),
        "scale" => return scale(world, e, args.get(2)),
        verb @ ("upgrade" | "downgrade" | "setgrade" | "dronetax" | "image" | "settime") => tracing::debug!("entid {verb}: not ported"),
        _ => return "Unknown command".into(),
    }
    String::new()
}

/// port: ConVar.Admin.RunInRadius — over `BaseCombatEntity`: `initial` itself for no radius.
#[crate::probe::hit]
pub fn in_radius(world: &World, initial: Entity, radius: f32, mask: i32) -> Vec<Entity> {
    let radius = rsf_unity::mathf::clamp(radius, 0.0, 200.0);
    let combat = |&e: &Entity| is(world, e, "BaseCombatEntity");
    if radius > 0.0 {
        let at: PVec3 = world.get::<crate::entity::Transform>(initial).map_or(PVec3::ZERO, |t| t.position.into());
        crate::weapons::explosive::radius::vis_entities(world, at, radius, mask).into_iter().filter(combat).collect()
    } else {
        Some(initial).filter(combat).into_iter().collect()
    }
}

fn repair(world: &mut World, e: Entity, radius: f32) {
    for e in in_radius(world, e, radius, CONSTRUCTION) {
        if repair_enabled::enabled(world, e) {
            let max = max_health(world, e);
            health_port::set_health(world, e, max);
        }
    }
}

fn max_hp(world: &mut World, e: Entity, value: f32) -> String {
    if !is(world, e, "BaseCombatEntity") {
        return "Entity doesn't support max health!".into();
    }
    health_port::override_max_health(world, e, value, true, true);
    if value <= 0.0 {
        format!("Removed max health override from {}", to_string(world, e))
    } else {
        format!("Set max health to {}", rsf_vectors::cs_format::single(value))
    }
}

/// `Vector3Ex.Parse`: three numbers with spaces between, else zero.
fn parse_scale(text: &str) -> PVec3 {
    let n: Option<Vec<f32>> = text.split(' ').map(rsf_vectors::cs_parse::single).collect();
    if let Some([x, y, z]) = n.as_deref() { rsf_physics::v3(*x, *y, *z) } else { PVec3::ZERO }
}

fn scale(world: &mut World, e: Entity, text: &str) -> String {
    let shown = |world: &World| {
        let s = local_scale(world, e);
        rsf_vectors::cs_format::vector3([s.x, s.y, s.z])
    };
    if text.is_empty() {
        return format!("Scale: {}", shown(world));
    }
    let one = rsf_physics::v3(1.0, 1.0, 1.0);
    if text == "default" {
        world.entity_mut(e).remove::<NetworkEntityScale>();
        set_scale(world, e, one);
        return "Reset scale".into();
    }
    let to = rsf_vectors::cs_parse::single(text).map_or_else(|| parse_scale(text), |v| rsf_physics::v3(v, v, v));
    if to == PVec3::ZERO && rsf_vectors::cs_parse::single(text).is_none() {
        return format!("{text} is not a valid scale");
    }
    world.entity_mut(e).insert(NetworkEntityScale);
    set_scale(world, e, to);
    format!("Set scale to {}", shown(world))
}

fn set_scale(world: &mut World, e: Entity, to: PVec3) {
    world.entity_mut(e).insert((EntityScale(to), NetworkDirty));
    crate::entity::colliders::move_colliders(world, e);
}

/// port: BaseEntity.Admin_Who — and SleepingBag's. TODO(exact): Signage's edits, VehicleModuleCamper's bags.
#[crate::probe::hit]
fn admin_who(world: &mut World, e: Entity) -> String {
    let owner = format!("Owner ID: {}", owner_id(world, e));
    let Some((deployer, name)) = world.get::<crate::base::bag::Bag>(e).map(|b| (b.deployer, b.nice_name.clone())) else { return owner };
    format!("{owner}\nAssigned bag ID: {deployer}\nAssigned player name: {}\nBag Name:{name}\n", player_name(world, deployer))
}

/// port: ConVar.Admin.GetPlayerName — TODO(exact): one who is neither here nor asleep, by the persistence file.
#[crate::probe::hit]
fn player_name(world: &mut World, id: u64) -> String {
    let found = world.query::<&Player>().iter(world).find(|p| p.userid == id);
    found.map_or_else(|| "[unknown]".into(), |p| p.name.clone())
}

/// port: ConVar.Admin.AuthList — TODO(exact): an auto turret's, a legacy shelter's, a vehicle's and a boat's list.
#[crate::probe::hit]
fn auth_list(world: &mut World, e: Entity) -> String {
    use lock::Kind;
    let code = world.get::<lock::LockState>(e).map(|l| l.kind.clone());
    let cupboard = world.get::<crate::privilege::cupboard::Privilege>(e).map(|p| p.authorized.iter().collect::<Vec<u64>>());
    let (ids, guests, titles): (_, _, &[&str]) = match (code, cupboard) {
        (Some(Kind::Code(c)), _) => (c.whitelist, c.guests, &["steamID", "username", "isGuest"]),
        (Some(Kind::Key(_)), _) => (vec![owner_id(world, e)], Vec::new(), &["steamID", "username"]),
        (None, Some(ids)) => (ids, Vec::new(), &["steamID", "username"]),
        (None, None) => return "Entity has no auth list".into(),
    };
    if ids.is_empty() && guests.is_empty() {
        return NOBODY.into();
    }
    let mut table = TextTable::new(titles);
    let guest = ids.iter().map(|&id| (id, "")).chain(guests.iter().map(|&id| (id, "x")));
    for (id, mark) in guest {
        let name = player_name(world, id);
        table.add_row(vec![id.to_string(), name, mark.into()]);
    }
    table.to_string()
}
