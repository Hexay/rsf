//! What a managed call may read of the world (`rsf_plugins::WorldView`): entity snapshots for
//! proxies and hook arguments, and the sky clock.

use bevy_ecs::prelude::*;
use rsf_plugins::{EntityInfo, SkyTime, WorldView};

use crate::entity::player::Player;
use crate::entity::saved::Restored;
use crate::entity::{NetId, NetIndex, Networkable, Transform};

pub(super) struct View<'w>(pub &'w mut World);

impl WorldView for View<'_> {
    fn entities(&mut self, out: &mut Vec<EntityInfo>) {
        let Some(index) = self.0.get_resource::<NetIndex>() else { return };
        let mut ids: Vec<(NetId, Entity)> = index.0.iter().map(|(&id, &e)| (id, e)).collect();
        ids.sort_unstable_by_key(|&(id, _)| id.0);
        out.extend(ids.into_iter().filter_map(|(_, e)| info(self.0, e)));
    }

    fn entity(&mut self, net_id: u64) -> Option<EntityInfo> {
        let e = *self.0.get_resource::<NetIndex>()?.0.get(&NetId(net_id))?;
        info(self.0, e)
    }

    fn sky(&mut self) -> Option<SkyTime> {
        sky(self.0)
    }
}

/// `TOD_Sky.Cycle`; None without a sky clock.
pub(super) fn sky(world: &World) -> Option<SkyTime> {
    let c = world.get_resource::<crate::metabolism::tod::TodClock>()?.cycle;
    let (year, month, day) = c.date();
    // Without truth's tod.json: the previous fixed 7/19.
    let (sunrise, sunset) = world
        .get_resource::<crate::metabolism::sun::Sky>()
        .map_or((7.0, 19.0), |s| crate::metabolism::sun::sun_times(s, (year, month, day), c.hour));
    Some(SkyTime { hour: c.hour, day, month, year, sunrise, sunset })
}

/// `e` as a proxy sees it; None for a non-networked entity.
pub(super) fn info(world: &World, e: Entity) -> Option<EntityInfo> {
    let net = world.get::<Networkable>(e)?;
    let tf = world.get::<Transform>(e).copied().unwrap_or_default();
    let player = world.get::<Player>(e);
    let flags = player.map_or_else(|| crate::base::flags::get(world, e), |p| p.flags);
    let parent = match player {
        Some(p) => p.parent.as_ref().map_or(0, |p| p.uid),
        None => crate::children::parent_of(world, e)
            .and_then(|p| world.get::<Networkable>(p))
            .map_or(0, |n| n.id.0),
    };
    Some(EntityInfo {
        net_id: net.id.0,
        prefab_id: net.prefab_id,
        flags,
        owner_id: owner_id(world, e),
        user_id: player.map_or(0, |p| p.userid),
        position: [tf.position.x, tf.position.y, tf.position.z],
        rotation: [tf.rotation.x, tf.rotation.y, tf.rotation.z],
        health: crate::combat::state::health(world, e),
        parent,
    })
}

/// `OwnerID`: a placed block's or deployable's, else a restored record's `ownerInfo`.
fn owner_id(world: &World, e: Entity) -> u64 {
    if let Some(p) = world.get::<crate::building::Placed>(e) {
        return p.owner;
    }
    world
        .get::<Restored>(e)
        .and_then(|r| r.0.owner_info.as_deref())
        .map_or(0, |o| o.steamid)
}
