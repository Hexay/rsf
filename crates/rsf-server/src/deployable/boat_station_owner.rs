//! Who placed a `BoatBuildingStation` and how many each player may have (BoatBuildingStation.cs:262-300, 356-405).
//! `bbsOwnerID` lives in the station's record, `bbsPerPlayer` in `net_cached::Caches`.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::BoatBuildingStation;

use super::ctx;
use crate::entity::NetIndex;
use crate::entity::saved::Restored;

/// `BoatBuildingStation.max_bbs` (server var, default).
const MAX_BBS: i32 = 1;

fn list(world: &mut World) -> &mut rustc_hash::FxHashMap<u64, Vec<Entity>> {
    &mut world.resource_mut::<NetIndex>().into_inner().1.boat_stations
}

fn owner(world: &World, station: Entity) -> Option<u64> {
    world.get::<Restored>(station)?.0.boat_building_station.as_ref().map(|m| m.owner_id)
}

/// port: BoatBuildingStation.AddToBBSList — adds every time: `IsBBSInList` tests its own null `out`, so it never finds one.
#[crate::probe::hit]
fn add_to_bbs_list(world: &mut World, station: Entity, id: u64) {
    list(world).entry(id).or_default().push(station);
}

/// port: BoatBuildingStation.OnPlaced
#[crate::probe::hit]
pub fn on_placed(world: &mut World, station: Entity, player: Entity) {
    if !ctx::is(world, station, "BoatBuildingStation") {
        return;
    }
    let user = ctx::userid(world, player);
    if let Some(mut p) = world.get_mut::<crate::building::Placed>(station) {
        p.owner = user;
    }
    let max = usize::try_from(crate::conn::convars::int(world, "boatbuildingstation.max_bbs", MAX_BBS)).unwrap_or(0);
    let oldest = list(world).get(&user).filter(|l| l.len() >= max).and_then(|l| l.first().copied());
    if let Some(old) = oldest {
        crate::entity::kill::kill_mode(world, old, rsf_net::DestroyMode::GIB);
    }
    if let Some(mut r) = world.get_mut::<Restored>(station) {
        r.0.boat_building_station = Some(Box::new(BoatBuildingStation { owner_id: user }));
    }
    add_to_bbs_list(world, station, user);
}

/// port: BoatBuildingStation.Load — a loaded station joins its owner's list.
#[crate::probe::hit]
pub fn load(world: &mut World, station: Entity) {
    if let Some(id) = owner(world, station) {
        add_to_bbs_list(world, station, id);
    }
}

/// port: BoatBuildingStation.DoServerDestroy — after the base's; the station grid is a world query here.
#[crate::probe::hit]
pub fn do_server_destroy(world: &mut World, station: Entity) {
    if !ctx::is(world, station, "BoatBuildingStation") {
        return;
    }
    let Some(id) = owner(world, station) else { return };
    if let Some(l) = list(world).get_mut(&id)
        && let Some(i) = l.iter().position(|&s| s == station)
    {
        l.remove(i);
    }
}
