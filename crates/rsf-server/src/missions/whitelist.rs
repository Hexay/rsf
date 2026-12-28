//! `WhitelistLootContainer`: a mission's box opens for the player it was spawned for. Its list has one writer,
//! `MissionEntity.Setup`, and the box goes with the mission, so the missions tell who is on it.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf as proto;

use crate::deployable::ctx;
use crate::entity::player::Player;
use crate::entity::save::SaveInfo;
use crate::entity::save_chain::SaveLink;

const CLASS: &str = "WhitelistLootContainer";
const CANT_LOOT: (&str, &str) = ("whitelistcontainer.noloot", "You are not authorized to access this box");

/// `whitelist`
fn users(world: &World, e: Entity) -> Vec<u64> {
    let id = ctx::net_id(world, e);
    let spawned = |p: &Player| p.missions.accepted.iter().any(|m| m.spawned_mission_entities.iter().any(|s| s.1 == id));
    let Some(mut q) = world.try_query::<&Player>() else { return Vec::new() };
    q.iter(world).filter(|p| spawned(p)).map(|p| p.userid).collect()
}

/// port: WhitelistLootContainer.Save
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut proto::Entity) {
    crate::entity::save_chain::base(world, e, info, msg, CLASS);
    if info.for_disk {
        msg.whitelist = Some(Box::new(proto::Whitelist { users: users(world, e) }));
    }
}

crate::probe::inventory::submit! { SaveLink { class: CLASS, run: save } }

/// port: WhitelistLootContainer.PlayerOpenLoot — the check before the base's.
#[crate::probe::hit]
pub fn may_open(world: &mut World, e: Entity, player: Entity) -> bool {
    if !ctx::is(world, e, CLASS) {
        return true;
    }
    let on_it = world.get::<Player>(player).is_some_and(|p| users(world, e).contains(&p.userid));
    if !on_it {
        crate::base::toast(world, player, 1, CANT_LOOT);
    }
    on_it
}
