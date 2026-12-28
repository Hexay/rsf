//! `WhitelistLootContainer`: a mission's box opens for the player it was spawned for. Besides `Load` its list has one
//! writer, `MissionEntity.Setup`, and the box goes with the mission, so the missions tell who was added since.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf as proto;

use crate::deployable::ctx;
use crate::entity::player::Player;
use crate::entity::save::SaveInfo;
use crate::entity::save_chain::SaveLink;
use crate::entity::saved::Restored;

const CLASS: &str = "WhitelistLootContainer";
const CANT_LOOT: (&str, &str) = ("whitelistcontainer.noloot", "You are not authorized to access this box");

/// `whitelist`: the loaded record's users (`Load`), then the mission's player.
fn users(world: &World, e: Entity) -> Vec<u64> {
    let loaded = world.get::<Restored>(e).and_then(|r| r.0.whitelist.as_ref());
    let mut users = loaded.map_or_else(Vec::new, |w| w.users.clone());
    let id = ctx::net_id(world, e);
    let spawned = |p: &Player| p.missions.accepted.iter().any(|m| m.spawned_mission_entities.iter().any(|s| s.1 == id));
    let Some(mut q) = world.try_query::<&Player>() else { return users };
    for p in q.iter(world).filter(|p| spawned(p)) {
        if !users.contains(&p.userid) {
            users.push(p.userid);
        }
    }
    users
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
