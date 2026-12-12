//! Vanilla's RigidSim IDs (BodyTap `rid`, replays only). A dynamic pair's body order follows them
//! (higher ID first: `rsf_physx::ids`), and vanilla's come from its whole actor history since
//! boot, so a recorded body takes its own ID; ours' other actors draw theirs from
//! `UNFORCED_BASE` up. docs/archive/physx/physx-stage11.md.

use bevy_ecs::prelude::*;
use rsf_physx::ids::UNFORCED_BASE;

use crate::gather::pins::SpawnPins;

/// The recorded ID of `e`'s body: its launch's, else (a saved body, by its own uid) the start save's.
/// Never under lockstep: det entries take order from the actor set (docs/physics/PHYSICS.md).
pub fn vanilla(world: &World, e: Entity) -> Option<u32> {
    if world.contains_resource::<crate::determinism::Lockstep>() {
        return None;
    }
    let pins = world.get_resource::<SpawnPins>()?;
    let launch = super::reference::vanilla_uid(world, e).and_then(|u| pins.clocks.launch.get(&u.to_string())?.front()?.rid);
    launch.or_else(|| {
        let uid = world.get::<crate::entity::Networkable>(e)?.id.0;
        crate::entity::id_pins::vanilla_rows(world, uid).then_some(())?;
        pins.clocks.save_body.get(&uid.to_string())?.back()?.rid
    })
}

/// Unforced IDs start at `UNFORCED_BASE`; IDs freed below it (a forced body's) are dropped from
/// the free list, so they never go to another of ours. Call at scene creation and after each step.
pub fn keep_apart(px: &mut rsf_physx::World) {
    px.rigid_base(UNFORCED_BASE);
}

/// The next body added takes `rid`, unless a live body of ours holds it.
// TODO(exact): legacy exception to docs/physics/PHYSICS.md's actor-order rule; replace with vanilla's actor set and creation order.
pub fn force(px: &mut rsf_physx::World, rid: Option<u32>) {
    if let Some(r) = rid
        && !px.force_rigid_id(r)
    {
        tracing::warn!("physx: vanilla's RigidSim ID {r} is held by another body of ours");
    }
}
