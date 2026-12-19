use bevy_ecs::prelude::{Entity, World};
use rsf_physics::Vec3;

use crate::emit::bind::{EcsCx, H};
use crate::emit::emitted as e;

/// `DeepSeaPortal.PortalModeEnum`.
pub const ENTRANCE: i32 = 1;
pub const EXIT: i32 = 2;

/// port: DeepSeaManager.IsInsidePortal(Vector3,PortalModeEnum) — emitted
#[crate::probe::hit]
pub fn is_inside_portal(world: &World, position: Vec3, portal_mode: i32) -> bool {
    e::emit_DeepSeaManager__IsInsidePortal__UnityEngine_Vector3_DeepSeaPortal_PortalModeEnum(&mut EcsCx::shared(world), position, portal_mode)
}

/// port: DeepSeaManager.GetDeepSeaExitPosition — emitted
#[crate::probe::hit]
pub fn exit_position(world: &mut World, manager: Entity, entity: Entity) -> Vec3 {
    e::emit_DeepSeaManager__GetDeepSeaExitPosition(&mut EcsCx::new(world), H::Ent(manager), H::Ent(entity))
}

/// port: DeepSeaPortal.InitBounds — emitted; the statics are `deep_sea_portals::PortalStatics`
#[crate::probe::hit]
pub fn init_bounds(world: &mut World, portal: Entity) {
    e::emit_DeepSeaPortal__InitBounds(&mut EcsCx::new(world), H::Ent(portal))
}
