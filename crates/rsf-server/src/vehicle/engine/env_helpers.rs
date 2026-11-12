//! [`WorldEnv`]'s own helpers: entity lookup, invokes, seats, the flags scope.

use bevy_ecs::prelude::*;
use rsf_vehicle::Vehicle;

use super::env::WorldEnv;
use crate::base::flags;
use crate::entity::invoke::Invoke;
use crate::entity::{NetId, NetIndex};
use crate::vehicle::mount::Mounted;

impl WorldEnv<'_> {
    pub(super) fn ent(&self, id: u64) -> Option<Entity> {
        self.world.resource::<NetIndex>().0.get(&NetId(id)).copied()
    }

    pub(super) fn invoke_of(method: &str) -> Option<Invoke> {
        match method {
            m if m == rsf_vehicle::engine::FINISH_STARTING => Some(Invoke::FinishStartingEngine),
            rsf_vehicle::balloon::SCHEDULE_OFF => Some(Invoke::BalloonScheduleOff),
            _ => None,
        }
    }

    /// `player`'s seat when it belongs to vehicle `ent` (a car: on one of its modules), with its
    /// `isDriver`.
    pub(super) fn seat(&self, ent: u64, player: u64) -> Option<(Entity, bool)> {
        let (v, p) = (self.ent(ent)?, self.ent(player)?);
        let seat = self.world.get::<Mounted>(p)?.seat;
        (super::car::car_of(self.world, seat) == Some(v)).then(|| (seat, super::car::is_driver_seat(self.world, seat)))
    }

    /// `FlagsUpdateScope.Dispose`: on a change `OnFlagsChanged`, then a snapshot (`full`) or an
    /// `EntityFlags` message.
    pub(super) fn scope(&mut self, v: &mut Vehicle, old: i32, on: i32, off: i32, full: bool) {
        for bit in (0..32).map(|b| 1i32 << b) {
            if on & bit != 0 {
                flags::set_local(self.world, self.e, bit, true);
            } else if off & bit != 0 {
                flags::set_local(self.world, self.e, bit, false);
            }
        }
        v.flags = flags::get(self.world, self.e);
        if v.flags == old {
            return;
        }
        rsf_vehicle::on_flags_changed(self, v, old, v.flags);
        if full {
            self.world.entity_mut(self.e).insert(crate::entity::NetworkDirty);
        } else {
            crate::entity::net_cache::invalidate(self.world, self.e);
            let now = flags::get(self.world, self.e);
            crate::guns::broadcast::send_flags(self.world, self.e, now);
        }
    }
}
