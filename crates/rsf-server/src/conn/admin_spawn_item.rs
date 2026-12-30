//! `entity.spawnitem` and `debug.deleteentitybyid`.

use bevy_ecs::prelude::*;

use super::admin_entity::to_string;
use crate::console::Arg;
use crate::entity::{NetId, NetIndex};
use crate::item::OWNERSHIP_SPAWNED;
use crate::truth::ItemDefinitions;

/// The one item whose shortname contains `name`, or the one it names exactly.
fn item_by_name(defs: &ItemDefinitions, name: &str) -> Result<(i32, String), String> {
    if name.is_empty() {
        return Err("No entity name provided".into());
    }
    let lower = name.to_lowercase();
    let found: Vec<_> = defs.iter().filter(|d| d.shortname.to_lowercase().contains(&lower)).collect();
    let one = match found.as_slice() {
        [] => return Err("Entity type not found".into()),
        [one] => Some(one),
        _ => found.iter().find(|d| d.shortname.eq_ignore_ascii_case(name)),
    };
    one.map(|d| (d.itemid, d.shortname.clone())).ok_or_else(|| {
        let names: Vec<&str> = found.iter().map(|d| d.shortname.as_str()).collect();
        format!("Unknown entity - could be:\n\n{}", names.join("\n"))
    })
}

/// port: ConVar.Entity.svspawnitem — `name pos`: one of it, dropped there without a push.
#[crate::probe::hit]
pub fn spawn_item(world: &mut World, arg: &Arg) -> String {
    let name = arg.args.get(0);
    let pos = crate::console_args::to_vector3(arg.args.get(1));
    let (itemid, short) = match item_by_name(world.resource::<ItemDefinitions>(), name) {
        Ok(found) => found,
        Err(reply) => return reply,
    };
    let Some(mut item) = crate::item_create::create(world, itemid, 1) else { return format!("Couldn't spawn {name}") };
    if let Some(player) = crate::admin::caller(world, arg) {
        crate::item_create::set_ownership_by(world, &mut item, player, OWNERSHIP_SPAWNED);
    }
    let shown = format!("Item.{short}x{}.{}", item.amount, item.uid);
    let at = rsf_physics::v3(pos[0], pos[1], pos[2]);
    if let Some(e) = crate::weapons::world_object::create_world_object(world, item, at, rsf_physics::Vec3::ZERO, None) {
        crate::item_physics::launch(world, e, rsf_physics::Vec3::ZERO);
    }
    format!("spawned {shown} at {}", rsf_vectors::cs_format::vector3(pos))
}

/// port: ConVar.Debugging.deleteEntityById — `Kill()` of each id that names an entity.
#[crate::probe::hit]
pub fn delete_entity_by_id(world: &mut World, arg: &Arg) -> String {
    let mut reply = String::new();
    for id in arg.args.0.iter().map(|a| a.parse().unwrap_or(0)) {
        let Some(&e) = world.resource::<NetIndex>().0.get(&NetId(id)) else { continue };
        reply.push_str(&format!("Deleting {}\n", to_string(world, e)));
        crate::entity::kill::kill(world, e);
    }
    reply
}
