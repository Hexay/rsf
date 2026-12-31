//! The horse's side of `physx_one_step`: who rides or leads it in the step.

use bevy_ecs::prelude::*;

use super::physx_one_step_record::{Rec, floats};
use crate::base::flags::RESERVED16;
use crate::entity::Transform;
use crate::math::Vec3;
use crate::vehicle::mount::mounted_on;

/// `BaseVehicle`'s flag of a rider in the saddle.
const RIDDEN: i32 = 0x2000_0000;

/// The rider on or off, as the step had it.
pub fn seat(w: &mut World, e: Entity, player: Entity, next: &Rec) {
    let seat = crate::vehicle::seats_of(w, e)[0];
    let (sits, wanted) = (mounted_on(w, seat) == Some(player), next.flags & RIDDEN != 0);
    if sits == wanted {
        return;
    }
    let at: Vec3 = crate::entity::bounds::world_frame(w, seat).0.into();
    if wanted {
        crate::vehicle::mount::mount_player(w, player, seat, at);
    } else {
        crate::vehicle::dismount::dismount_player_lite(w, player, seat);
        w.get_mut::<Transform>(player).unwrap().position = Vec3::new(at.x, at.y + 20.0, at.z);
    }
}

/// The leader where the step met it, and the lead's memory.
pub fn lead(w: &mut World, e: Entity, player: Entity, r: &Rec, next: &Rec) {
    let at = &next.v["this.leadingPlayer.transform.position"];
    let led = next.flags & RESERVED16 != 0 && !at.is_null();
    if let Some(mut v) = w.get_mut::<crate::vehicle::Vehicle>(e) {
        v.lead.player = led.then_some(player);
        v.lead.last_puller = rsf_unity::arr::vec3(floats(&r.v["this.lastPullerPosition"]));
        // the cooldown isn't recorded, only whether the turn changed
        v.lead.steer = r.f("steerInput");
        v.lead.turn_timer = if r.f("steerInput") == next.f("steerInput") { 1.0 } else { 0.0 };
    }
    if led {
        let [x, y, z] = floats(at);
        w.get_mut::<Transform>(player).unwrap().position = Vec3::new(x, y, z);
    }
}
