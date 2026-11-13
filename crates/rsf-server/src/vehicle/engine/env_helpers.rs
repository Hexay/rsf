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

    /// `GetPlayerSeat`: `player`'s seat's index among the vehicle's seats (net id order =
    /// `allMountPoints`).
    pub(super) fn seat_index_of(&mut self, player: u64) -> Option<usize> {
        let seat = self.world.get::<Mounted>(self.ent(player)?)?.seat;
        super::car::seats(self.world, self.e).iter().position(|&s| s == seat)
    }

    /// `NumMounted`: the seats with a rider (no seats: the vehicle's own).
    pub(super) fn mounted_count(&mut self) -> i32 {
        let seats = super::car::seats(self.world, self.e);
        if seats.is_empty() {
            return i32::from(crate::vehicle::mount::mounted_on(self.world, self.e).is_some());
        }
        seats.into_iter().filter(|&s| crate::vehicle::mount::mounted_on(self.world, s).is_some()).count() as i32
    }

    /// `IsPlayerHoldingPaddle`: the active belt item has a held entity and is a paddle.
    pub(super) fn paddle_held(&self, player: u64) -> bool {
        let Some(inv) = self.ent(player).and_then(|p| self.world.get::<crate::entity::inventory::PlayerInventory>(p)) else { return false };
        let defs = self.world.resource::<crate::truth::ItemDefinitions>();
        inv.active().is_some_and(|i| i.held_entity != 0 && defs.get(i.itemid).is_some_and(|d| d.shortname == "paddle"))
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

    /// The torpedo storage only takes torpedoes: any listed item is ammo (`HasAmmo` ignores the
    /// amount: a used-up one counts until DoRemoves).
    pub(super) fn torpedo_listed(&mut self) -> Option<bool> {
        let info = crate::vehicle::prefab(self.world, self.e)?.clone();
        let s = crate::vehicle::loot::child_storage(self.world, &info, self.e, "torpedoStoragePrefab")?;
        Some(self.world.get::<crate::loot::LootInventory>(s).is_some_and(|c| !c.0.items.is_empty()))
    }

    /// The flare storage's launch is not ported: an empty storage fails, as vanilla's does.
    pub(super) fn flare_loaded(&mut self) -> bool {
        let storage = super::car::children(self.world, self.e, "StorageContainer").into_iter().find(|&s| crate::vehicle::prefab(self.world, s).is_some_and(|i| i.path.contains("flare")));
        storage.and_then(|s| self.world.get::<crate::loot::LootInventory>(s)).is_some_and(|c| !c.0.items.is_empty())
    }

    /// `GetDriver()`'s net id: the first driver seat's rider.
    pub(super) fn driver_id(&mut self) -> Option<u64> {
        let seats = super::car::seats(self.world, self.e);
        let seat = seats.into_iter().find(|&s| super::car::is_driver_seat(self.world, s))?;
        let p = crate::vehicle::mount::mounted_on(self.world, seat)?;
        Some(self.world.get::<crate::entity::Networkable>(p)?.id.0)
    }
}
