//! The diver propulsion vehicle's mount refusal (`DiverPropulsionVehicle.AttemptMount`).

use bevy_ecs::prelude::*;

use crate::entity::Networkable;
use crate::entity::player::Player;
use crate::entity::rpc::client_rpc;
use crate::net::Outbox;
use crate::truth::StringPool;
use crate::world::WorldInfo;

/// `DiverPropulsionVehicle.minWaterDepth`.
const MIN_WATER_DEPTH: f32 = 0.75;

/// port: DiverPropulsionVehicle.AttemptMount's `WaterIsDeepEnough` — too shallow: the player gets
/// `CL_TooShallowToMount`, `true`. Depth is the ocean's over the terrain; rivers and lakes (the
/// water map) and waves are not modelled. The `CL_MountingBlocked` overlap is not ported.
pub fn refuses_mount(world: &mut World, player: Entity, target: Entity) -> bool {
    let Some(dpv) = super::vehicle_of(world, target).filter(|&v| super::prefab(world, v).is_some_and(|p| p.is("DiverPropulsionVehicle"))) else {
        return false;
    };
    let p = crate::entity::bounds::world_frame(world, dpv).0;
    let depth = -world.resource::<WorldInfo>().height.height(p.x, p.z);
    if depth >= MIN_WATER_DEPTH {
        return false;
    }
    let name = world.resource::<StringPool>().get("CL_TooShallowToMount");
    let conn = world.get::<Player>(player).and_then(|p| p.owner);
    let id = world.get::<Networkable>(dpv).map(|n| n.id);
    if let (Some(conn), Some(id)) = (conn, id) {
        client_rpc(&mut world.resource_mut::<Outbox>(), conn, id, name, Vec::new());
    }
    tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: DPV water too shallow ({depth} m)");
    true
}
