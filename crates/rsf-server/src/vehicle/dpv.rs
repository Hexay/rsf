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
/// `CL_TooShallowToMount`, `true`. Depth is `WaterLevel.GetWaterInfo`'s `overallDepth`: the ocean
/// at rest over the terrain, 0 when the DPV is above the surface or > 1 m under the terrain
/// (`isValid`); rivers and lakes (the water map, volumes) and waves are not modelled. The
/// `CL_MountingBlocked` overlap is not ported.
#[crate::probe::hit]
pub fn refuses_mount(world: &mut World, player: Entity, target: Entity) -> bool {
    // Gotcha: a BaseMountable, not a BaseVehicle (truth typeChain), so `vehicle_of` misses it.
    if !super::prefab(world, target).is_some_and(|p| p.is("DiverPropulsionVehicle")) {
        return false;
    }
    let dpv = target;
    let p = crate::entity::bounds::world_frame(world, dpv).0;
    let valid = crate::liquid::water::test(world, p);
    let depth = if valid { (-world.resource::<WorldInfo>().height.height(p.x, p.z)).max(0.0) } else { 0.0 };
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
