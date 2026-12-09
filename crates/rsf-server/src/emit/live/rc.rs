//! PoweredRemoteControlEntity / CCTV_RC members: a camera's fields are its `Camera` component's,
//! through the `cctv_field!` paths (deployable/electric/cctv_aim.rs); callers pass cameras only.

use bevy_ecs::prelude::{Entity, World};

use crate::emit::bind::{EcsCx, H};
use crate::emit::emitted as e;

/// port: PoweredRemoteControlEntity.IsStatic — emitted
#[crate::probe::hit]
pub fn is_static(world: &World, camera: Entity) -> bool {
    e::emit_PoweredRemoteControlEntity__IsStatic(&mut EcsCx::shared(world), H::Ent(camera))
}

/// port: PoweredRemoteControlEntity.get_ViewerCount — emitted
#[crate::probe::hit]
pub fn viewer_count(world: &World, camera: Entity) -> i32 {
    e::emit_PoweredRemoteControlEntity__get_ViewerCount(&mut EcsCx::shared(world), H::Ent(camera))
}

/// port: CCTV_RC.get_skipMoveUpdate — emitted
#[crate::probe::hit]
pub fn skip_move_update(world: &World, camera: Entity) -> bool {
    e::emit_CCTV_RC__get_skipMoveUpdate(&mut EcsCx::shared(world), H::Ent(camera))
}
