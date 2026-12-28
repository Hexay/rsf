//! What a delivery drone tells its viewers.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Drone, Entity as ProtoEntity, OwnerInfo};

use crate::deployable::ctx;
use crate::deployable::signs::access::owner;
use crate::entity::save::SaveInfo;
use crate::entity::saved::LimitNetworking;

pub const MARKER: &str = "MapMarkerDeliveryDrone";

/// port: MapMarkerDeliveryDrone.ServerInit
#[crate::probe::hit]
pub fn marker_server_init(world: &mut World, e: Entity) {
    world.entity_mut(e).insert(LimitNetworking);
}

/// None: `e` is no [`MARKER`].
/// port: MapMarkerDeliveryDrone.ShouldNetworkTo
#[crate::probe::hit]
pub fn marker_reaches(world: &World, e: Entity, viewer: Entity) -> Option<bool> {
    ctx::is(world, e, MARKER).then(|| ctx::userid(world, viewer) == owner(world, e))
}

/// `DeliveryDrone.Save` writes the errand on disk only, `BaseEntity.Save` the owner to every viewer (`ShouldNetworkOwnerInfo`).
/// port: Drone.Save — `pitch` is a pilot's, who a delivery drone never has.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    if info.for_disk {
        return;
    }
    msg.delivery_drone = None;
    msg.drone = Some(Box::new(Drone { pitch: 0.0 }));
    let viewer = crate::base::viewer_userid(world, info.for_connection);
    msg.owner_info = Some(Box::new(OwnerInfo { steamid: if owner(world, e) == viewer { viewer } else { 0 } }));
}
