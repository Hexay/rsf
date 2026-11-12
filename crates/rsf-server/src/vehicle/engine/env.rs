//! The engine side of `rsf_vehicle::env::Env` for one vehicle: flags, the fuel tank's slot 0, the
//! clock, per-site draws, invokes, RPCs, the pinned body's speed, seats.

use bevy_ecs::prelude::*;
use rsf_vehicle::Vehicle;
use rsf_vehicle::env::Env;

use crate::base::flags;
use crate::entity::invoke::{self, Invoke};
use crate::entity::player::Player;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::loot::LootInventory;
use crate::sim::SimTime;
use crate::truth::{ItemDefinitions, StringPool};
use crate::vehicle::mount::Mounted;

pub struct WorldEnv<'w> {
    pub world: &'w mut World,
    pub e: Entity,
}

impl WorldEnv<'_> {
    fn ent(&self, id: u64) -> Option<Entity> {
        self.world.resource::<NetIndex>().0.get(&NetId(id)).copied()
    }

    fn invoke_of(method: &str) -> Option<Invoke> {
        (method == rsf_vehicle::engine::FINISH_STARTING).then_some(Invoke::FinishStartingEngine)
    }

    /// `player`'s seat when it belongs to vehicle `ent`, with its `isDriver`.
    fn seat(&self, ent: u64, player: u64) -> Option<(Entity, bool)> {
        let (v, p) = (self.ent(ent)?, self.ent(player)?);
        let seat = self.world.get::<Mounted>(p)?.seat;
        (crate::vehicle::vehicle_of(self.world, seat) == Some(v)).then(|| (seat, crate::vehicle::is_driver_seat(self.world, v, seat)))
    }
}

impl Env for WorldEnv<'_> {
    fn time(&self) -> f32 {
        self.world.resource::<SimTime>().seconds()
    }

    fn fixed_dt(&self) -> f32 {
        crate::item_physics::FIXED_DT
    }

    fn random_range(&mut self, min: f32, max: f32) -> f32 {
        crate::rand::range(self.world, "EntityFuelSystem.HasFuel", min, max)
    }

    fn fuel_item(&mut self, tank: u64) -> Option<(i32, i32)> {
        let t = self.ent(tank)?;
        let c = &self.world.get::<LootInventory>(t)?.0;
        let item = &c.items[c.slot(0)?];
        let stack = self.world.resource::<ItemDefinitions>().get(item.itemid).map_or(1, |d| d.stackable);
        Some((item.amount, stack))
    }

    fn use_item(&mut self, tank: u64, amount: i32) -> bool {
        let Some(t) = self.ent(tank) else { return false };
        let Some(mut c) = self.world.get_mut::<LootInventory>(t) else { return false };
        let Some(i) = c.0.slot(0) else { return false };
        let uid = c.0.items[i].uid;
        let used_up = crate::item::take::use_item(&mut c.0.items[i], amount);
        c.0.dirty = true;
        if used_up {
            c.0.remove(uid);
        }
        used_up
    }

    fn set_flags(&mut self, v: &mut Vehicle, on: i32, off: i32) {
        let old = flags::get(self.world, self.e);
        for bit in (0..32).map(|b| 1i32 << b) {
            if on & bit != 0 {
                flags::set(self.world, self.e, bit, true);
            } else if off & bit != 0 {
                flags::set(self.world, self.e, bit, false);
            }
        }
        v.flags = flags::get(self.world, self.e);
        if v.flags != old {
            rsf_vehicle::on_flags_changed(self, v, old, v.flags);
        }
    }

    fn invoke(&mut self, _ent: u64, method: &'static str, delay: f32) {
        if let Some(k) = Self::invoke_of(method) {
            invoke::schedule(self.world, self.e, k, delay);
        }
    }

    fn cancel_invoke(&mut self, _ent: u64, method: &'static str) {
        if let Some(k) = Self::invoke_of(method) {
            invoke::cancel(self.world, self.e, k);
        }
    }

    fn client_rpc(&mut self, _ent: u64, name: &'static str, arg: Option<bool>) {
        let id = self.world.resource::<StringPool>().get(name);
        crate::entity::rpc::rpc_to_group(self.world, self.e, id, arg.map(|b| vec![u8::from(b)]).unwrap_or_default());
    }

    /// TODO: truth has only the `WaterloggedPoint` transform's name; this tests the vehicle's origin.
    fn water_test(&mut self, _ent: u64) -> bool {
        let p = crate::entity::bounds::world_frame(self.world, self.e).0;
        crate::liquid::water::test(self.world, p)
    }

    fn speed(&mut self, _ent: u64) -> f32 {
        crate::vehicle::hurt::speed(self.world, self.e)
    }

    fn has_driver(&mut self, _ent: u64) -> bool {
        crate::vehicle::has_driver(self.world, self.e)
    }

    fn is_driver(&mut self, ent: u64, player: u64) -> bool {
        self.seat(ent, player).is_some_and(|(_, d)| d)
    }

    fn seat_of(&mut self, ent: u64, player: u64) -> Option<(u64, bool)> {
        let (seat, d) = self.seat(ent, player)?;
        Some((self.world.get::<Networkable>(seat)?.id.0, d))
    }
}

/// A player's `serverInput` as `PlayerServerInput` reads it.
pub fn input_of(world: &World, player: Entity) -> Option<rsf_vehicle::input::InputState> {
    let p = world.get::<Player>(player)?;
    Some(rsf_vehicle::input::InputState { buttons: p.buttons.0, previous: p.buttons.1, mouse_dx: p.mouse_delta.x })
}
