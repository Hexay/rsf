//! `rsf.spawn` of `player.prefab`: a connectionless bot.

use bevy_ecs::prelude::*;

/// A connectionless `player.prefab` (a bot): an empty sleeper record, woken with `StartHealth`.
pub fn player(world: &mut World, prefab: u32, pos: crate::math::Vec3, euler: crate::math::Vec3) -> Option<Entity> {
    use rsf_proto::generated::protobuf::{BaseEntity, BaseNetworkable, BasePlayer};
    let info = world.resource::<crate::truth::Prefabs>().get(prefab)?.clone();
    let id = world.resource_mut::<crate::entity::NetIds>().take();
    let terrain = world.resource::<crate::world::WorldInfo>().height.height(pos.x, pos.z);
    let range = crate::entity::spawn::network_range(&info);
    let group = world.resource::<crate::entity::visibility::VisibilityGrid>().group_id(pos, terrain, range);
    let mut rec = crate::entity::spawn::network_template(world, prefab, &info, crate::math::Vec3::new(1.0, 1.0, 1.0));
    rec.base_networkable = Some(Box::new(BaseNetworkable { uid: rsf_proto::generated::global::NetworkableId(id.0), group, prefab_id: prefab }));
    rec.base_entity = Some(Box::new(BaseEntity { pos: pos.proto(), rot: euler.proto(), ..Default::default() }));
    let userid = bot_id(world);
    rec.base_player = Some(Box::new(BasePlayer { userid, name: Some(userid.to_string()), ..Default::default() }));
    let e = crate::persist::sleeper::spawn(world, &rec);
    crate::persist::sleeper::load(world, e, &rec);
    let health = crate::rand::range(world, "BasePlayer.StartHealth", 50.0, 60.0);
    // BasePlayer.ServerInit → metabolism.ServerInit → Reset
    crate::metabolism::reset(world, e);
    let mut p = world.get_mut::<crate::entity::player::Player>(e)?;
    p.set(crate::entity::player::flags::SLEEPING, false);
    p.health = health;
    // the sleeper load's StartSleeping isn't vanilla's: a bot never slept (sleepStartTime −1)
    crate::entity::sleep_time::on_end_sleeping(world, e);
    let shape = crate::entity::colliders::PlayerShape::of(world, e);
    crate::entity::colliders::set_player_shape(world, e, shape);
    crate::entity::bot_colliders::add(world, e);
    Some(e)
}

/// port: BasePlayer.ServerInit's bot `userID` — the highest free id below the used ones
/// (`ReserveBotIds`' `freeBotIds`), else the next past them. Killed bots' ids are not returned.
#[crate::probe::hit]
fn bot_id(world: &mut World) -> u64 {
    // NPC players keep theirs in the restored record
    let npcs: Vec<u64> = world.query::<&crate::entity::saved::Restored>().iter(world).filter_map(|r| Some(r.0.base_player.as_ref()?.userid)).collect();
    let players = world.query::<&crate::entity::player::Player>().iter(world).map(|p| p.userid).collect::<Vec<_>>();
    let mut used: Vec<u64> = npcs.into_iter().chain(players).filter(|&u| u != 0 && u < 10_000_000).collect();
    used.sort_unstable();
    let mut next = 1;
    let mut free = None;
    for u in used {
        if u > next {
            free = Some(u - 1);
        }
        next = next.max(u + 1);
    }
    free.unwrap_or(next)
}
