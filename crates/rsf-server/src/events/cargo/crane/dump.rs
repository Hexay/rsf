//! A crane's and a container's `rsf.dumpev` tokens (tools/tap ScenarioCargo.Crane / Container,
//! same names and order).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::Crane;

fn f(v: f32) -> String {
    format!("0x{:08x}", v.to_bits())
}

fn v(p: PVec3) -> String {
    format!("{},{},{}", f(p.x), f(p.y), f(p.z))
}

pub fn crane(c: &Crane) -> String {
    format!(
        "currentPickupState={} moveDelay={} lockOnTime={} maxTargetHeight={} startForward={} towerGrab={} moves={} inProcess={} toParent={}",
        c.state as i32,
        f(c.move_delay),
        f(c.lock_on_time),
        f(c.max_target_height),
        v(c.start_forward),
        v(c.grab_local),
        c.moves.len(),
        if c.in_process.is_some() { "True" } else { "False" },
        c.to_parent,
    )
}

pub fn container(world: &World, e: Entity) -> String {
    let parent = crate::children::parent_of(world, e).and_then(|p| world.get::<crate::entity::Networkable>(p)).map_or(0, |n| n.id.0);
    format!("parent={parent}")
}
