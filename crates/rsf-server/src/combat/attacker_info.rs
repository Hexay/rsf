//! `AttackerInfo`: how a killer fills the victim's life-story `deathInfo`.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::PlayerLifeStoryDeathInfo;

use crate::entity::Networkable;
use crate::entity::player::Player;
use crate::entity::saved::Restored;
use crate::truth::{ItemDefinitions, Prefabs};

/// `ShortPrefabName`: the prefab file's lowercase name.
pub fn short_prefab_name(world: &World, prefab: u32) -> String {
    let path = world
        .resource::<Prefabs>()
        .get(prefab)
        .map(|p| p.path.to_ascii_lowercase())
        .unwrap_or_default();
    let file = path.rsplit('/').next().unwrap_or_default();
    file.strip_suffix(".prefab").unwrap_or(file).to_owned()
}

/// port: BaseEntity.AttackerInfo — any entity: its short prefab name, no SteamID, inflictor "".
/// Overrides: BasePlayer's (display name, userID); HumanNPC/ScarecrowNPC/GingerbreadNPC: the
/// player's then the short prefab name and belt slot 0's shortname.
#[crate::probe::hit]
pub fn attacker_info(world: &World, a: Entity, d: &mut PlayerLifeStoryDeathInfo) {
    if let Some(p) = world.get::<Player>(a) {
        d.attacker_name = Some(p.name.clone());
        d.attacker_steam_id = p.userid;
        return;
    }
    let prefab = world.get::<Networkable>(a).map_or(0, |n| n.prefab_id);
    let short = short_prefab_name(world, prefab);
    if !crate::npc::is(world, a) {
        d.attacker_name = Some(short);
        d.attacker_steam_id = 0;
        d.inflictor_name = Some(String::new());
        return;
    }
    let disk = world.get::<Restored>(a).and_then(|r| r.0.base_player.as_deref());
    d.attacker_name = disk.and_then(|b| b.name.clone());
    d.attacker_steam_id = disk.map_or(0, |b| b.userid);
    let info = world.resource::<Prefabs>().get(prefab);
    if !info.is_some_and(|p| p.is("HumanNPC") || p.is("ScarecrowNPC") || p.is("GingerbreadNPC")) {
        return;
    }
    // TODO: an empty belt's MountedWeaponSeat weapon.
    if let Some(item) = crate::npc::equip::belt_slot0(world, a) {
        d.inflictor_name = world.resource::<ItemDefinitions>().get(item.itemid).map(|i| i.shortname.clone());
    }
    let icon = world.get::<crate::npc::Npc>(a).and_then(|n| n.death_icon);
    d.attacker_name = Some(icon.map_or(short, |i| short_prefab_name(world, i)));
}
