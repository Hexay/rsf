//! `BaseMountable.IsSeatClipping` for a gun's own seat: the mount gate and `ServerTick`'s
//! dismount of an ownerless gun's rider.

use bevy_ecs::prelude::*;

use super::Gun;
use super::pose::position;
use crate::math::unity as u;
use crate::physics::Physics;

/// `BaseMountable.GetClipCheckMask`.
const CLIP_MASK: i32 = 1_210_122_497;

/// port: BaseMountable.IsSeatClipping(BaseMountable) — a sphere at the eye (HeadOnly) or a capsule
/// eye → seat, pulled back 0.2 short of its radius toward the seat. A dump without the eye node
/// (`BallistaNodes::eye`) cannot check: false.
#[crate::probe::hit]
pub fn is_seat_clipping(world: &World, e: Entity, gun: &Gun) -> bool {
    crate::vehicle::clipping::probed(world, e, e, gun.def.fields.clipping.checks, || clipping(world, e, gun))
}

fn clipping(world: &World, e: Entity, gun: &Gun) -> bool {
    let c = gun.def.fields.clipping;
    let (true, Some(eye_node), Some(phys)) = (c.checks, gun.def.nodes.eye, world.get_resource::<Physics>()) else {
        return false;
    };
    let eye = position(world, e, gun, eye_node);
    let seat = position(world, e, gun, 0);
    let dir = u::normalized_v(eye - seat);
    let start = eye - dir * (c.radius - 0.2);
    if c.head_only {
        return phys.game().check_sphere(start, c.radius, CLIP_MASK);
    }
    phys.game().check_capsule(start, seat + dir * (c.radius + 0.05), c.radius, CLIP_MASK, None)
}
