//! Hopper's host side: the mount flags from its parent box, and `RunJob` off the industrial
//! queue. The item intake (`ScanForItemsTick`, `MovingItemsTick`, `IntakeItem`) is not ported:
//! it needs the ItemTrigger / RaycastOriginPoint / MoveTarget geometry from the client bundles.

use bevy_ecs::prelude::*;

use crate::deployable::ctx;

/// port: Hopper.OnParentChanging — from `SetParent` (a deployed hopper is parented after Spawn).
#[crate::probe::hit]
pub fn on_parent_changing(world: &mut World, e: Entity, parent: Option<Entity>) {
    let Some(id) = super::super::node_id(world, e).filter(|id| matches!(world.resource::<super::super::IoState>().io.n(*id).kind, rsf_io::kind::Kind::Hopper)) else {
        return;
    };
    let barrel = parent.and_then(|p| ctx::prefab(world, p)).is_some_and(|p| p.fields.base.hopper_barrel_mount);
    super::super::with_io(world, |io| rsf_io::hopper::on_parent_changing(io, id, barrel));
}

/// port: Hopper.RunJob — while powered (Reserved8), `ScanForItemsTick`.
#[crate::probe::hit]
pub fn run_job(world: &mut World, id: u64) {
    if !world.resource::<super::super::IoState>().io.n(id).has(rsf_io::graph::RESERVED8) {
        return;
    }
    // TODO: ScanForItemsTick (intake not ported); with nothing moving it only keeps MovingItems off
}
