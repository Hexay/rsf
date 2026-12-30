//! Admin entity commands the botfarm's bots set up with: `entity.spawn` (any prefab, by file
//! name) and `entid kill`.

use bevy_ecs::prelude::*;
use rsf_net::DestroyMode;

use crate::entity::bounds::StoredRotation;
use crate::entity::player::Player;
use crate::entity::saved::Restored;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::math::Vec3;
use crate::truth::Prefabs;

fn stem(path: &str) -> &str {
    let file = path.rsplit('/').next().unwrap_or(path);
    file.strip_suffix(".prefab").unwrap_or(file)
}

/// port: ConVar.Entity.GetSpawnEntityFromName — the prefab whose file name contains `name`
/// (ignoring case); of several, the first in `GameManifest.entities` (path order: `stone-ore`
/// = `ores/`, not `ores_sand/`) it names exactly.
#[crate::probe::hit]
fn prefab_by_name(prefabs: &Prefabs, name: &str) -> Result<u32, String> {
    if name.is_empty() {
        return Err("No entity name provided".into());
    }
    let lower = name.to_lowercase();
    let mut found: Vec<(&str, u32)> = prefabs
        .iter()
        .filter(|p| stem(&p.path).to_lowercase().contains(&lower))
        .map(|p| (p.path.as_str(), p.id))
        .collect();
    found.sort_unstable();
    let found: Vec<(&str, u32)> = found.into_iter().map(|(p, id)| (stem(p), id)).collect();
    match found.as_slice() {
        [] => Err("Entity type not found".into()),
        [(_, id)] => Ok(*id),
        _ => found.iter().find(|(s, _)| s.eq_ignore_ascii_case(name)).map(|(_, id)| *id).ok_or_else(|| {
            let names: Vec<&str> = found.iter().map(|(s, _)| *s).collect();
            format!("Unknown entity - could be:\n\n{}", names.join("\n"))
        }),
    }
}

/// `Quaternion.LookRotation(dir, up)` as the spawned transform keeps it.
fn look_rotation(d: [f32; 3]) -> StoredRotation {
    StoredRotation::new(crate::math::unity::look_rotation(rsf_physics::v3(d[0], d[1], d[2]), rsf_physics::Vec3::UP))
}

/// port: ConVar.Entity.svspawn — `name pos dir [forceUp=1]`; the reply names the entity and its
/// position (`BaseEntity.ToString`, Unity's `Vector3.ToString`).
#[crate::probe::hit]
pub fn spawn(world: &mut World, args: &str) -> String {
    let mut a = args.split_whitespace().map(|s| s.trim_matches('"'));
    let name = a.next().unwrap_or("");
    let pos = crate::console_args::to_vector3(a.next().unwrap_or(""));
    let dir = crate::console_args::to_vector3(a.next().unwrap_or(""));
    let force_up = a.next().is_none_or(|s| s.parse::<i32>().ok() == Some(1));
    let prefab = match prefab_by_name(world.resource::<Prefabs>(), name) {
        Ok(p) => p,
        Err(e) => return e,
    };
    let stored = force_up.then(|| look_rotation(dir));
    let rotation = stored.map_or(Vec3::new(dir[0], dir[1], dir[2]), |s| s.euler);
    let position = Vec3::new(pos[0], pos[1], pos[2]);
    let one = Vec3::new(1.0, 1.0, 1.0);
    crate::entity::id_pins::before_spawn(world, args);
    let Some(e) = crate::entity::spawn::create_prefab(world, prefab, position, rotation, one) else {
        return format!("Couldn't spawn {name}");
    };
    if let Some(s) = stored {
        world.entity_mut(e).insert(s);
        crate::entity::colliders::move_colliders(world, e);
    }
    crate::entity::spawn::finish_entity(world, e);
    format!("spawned {} at {}", to_string(world, e), rsf_vectors::cs_format::vector3(pos))
}

/// `entity.ToString()`, by its override: a player and an NPC are `displayName[userID]`.
fn to_string(world: &mut World, e: Entity) -> String {
    if world.get::<Player>(e).is_some() {
        return crate::entity::antihack_log::to_string(world, e);
    }
    let npc = world.get::<Restored>(e).and_then(|r| r.0.base_player.as_ref());
    if let Some(p) = npc {
        return format!("{}[{}]", p.name.as_deref().unwrap_or_default(), p.userid);
    }
    let Some(n) = world.get::<Networkable>(e) else { return String::new() };
    let prefab = world.resource::<Prefabs>().get(n.prefab_id);
    prefab.map_or_else(String::new, |p| base_to_string(&p.path, n.id.0, p.is("WorldItem")))
}

/// port: BaseEntity.ToString — `short[id]`; a `WorldItem` adds its GameObject name (the
/// pool's lowercase path).
#[crate::probe::hit]
fn base_to_string(path: &str, id: u64, world_item: bool) -> String {
    let short = stem(path).to_lowercase();
    if world_item { format!("{short}[{id}] {}", path.to_lowercase()) } else { format!("{short}[{id}]") }
}

/// port: ConVar.Admin.entid — `kill <id>`: `AdminKill` (gibs) of any entity but a player; the
/// other verbs (lock, open, debug …) are not run here.
#[crate::probe::hit]
pub fn entid(world: &mut World, args: &str) {
    let mut a = args.split_whitespace().map(|s| s.trim_matches('"'));
    let (Some("kill"), Some(id)) = (a.next(), a.next().and_then(|s| s.parse::<u64>().ok())) else {
        return;
    };
    let Some(&e) = world.resource::<NetIndex>().0.get(&NetId(id)) else {
        return;
    };
    if world.get::<Player>(e).is_none() {
        admin_kill(world, e);
    }
}

/// port: BaseNetworkable.AdminKill (`Kill(Gib)`) with the overrides that redirect it: a vehicle
/// module kills its vehicle (nothing off one), a car's or boat's part and an elevator lift their
/// parent, monument islands and apartment rooms refuse.
#[crate::probe::hit]
fn admin_kill(world: &mut World, e: Entity) {
    let Some(info) = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .cloned()
    else {
        return;
    };
    // ElevatorLift.AdminKill: its `owner` floor, not a parent (the lift is a root entity)
    let parent = if info.is("ElevatorLift") {
        crate::deployable::elevator::owner_of(world, e)
    } else {
        crate::children::parent_of(world, e)
    };
    if ["ApartmentRoom", "DeepSeaFloatingCity", "DeepSeaIsland", "NexusDockTerminal"].iter().any(|t| info.is(t)) {
        return;
    }
    if ["BaseVehicleModule", "CookingWorkbenchBbq", "BoatBuildingBlock", "ElevatorLift"].iter().any(|t| info.is(t)) {
        if let Some(p) = parent {
            admin_kill(world, p);
        } else if !info.is("BaseVehicleModule") && !info.is("CookingWorkbenchBbq") {
            crate::entity::kill::kill_mode(world, e, DestroyMode::GIB);
        }
        return;
    }
    if info.is("MountedWeapon")
        && let Some(p) = parent
    {
        admin_kill(world, p);
    }
    // RidableHorse.AdminKill. TODO(exact): its hitch, tow and traveled-distance parts.
    if info.is("RidableHorse") {
        crate::vehicle::ragdoll::ragdoll_all_riders(world, e);
    }
    crate::entity::kill::kill_mode(world, e, DestroyMode::GIB);
}
