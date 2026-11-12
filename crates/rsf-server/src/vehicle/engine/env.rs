//! The engine side of `rsf_vehicle::env::Env` for one vehicle: flags, the fuel tank's slot 0, the
//! clock, per-site draws, invokes, RPCs, the pinned body's speed, seats.

use bevy_ecs::prelude::*;
use rsf_vehicle::Vehicle;
use rsf_vehicle::env::Env;

use crate::base::flags;
use crate::entity::invoke::{self, Invoke};
use crate::entity::net_cached::with_query;
use crate::entity::player::Player;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::loot::LootInventory;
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

    /// `player`'s seat when it belongs to vehicle `ent` (a car: on one of its modules), with its
    /// `isDriver`.
    fn seat(&self, ent: u64, player: u64) -> Option<(Entity, bool)> {
        let (v, p) = (self.ent(ent)?, self.ent(player)?);
        let seat = self.world.get::<Mounted>(p)?.seat;
        (super::car::car_of(self.world, seat) == Some(v)).then(|| (seat, super::car::is_driver_seat(self.world, seat)))
    }

    /// `FlagsUpdateScope.Dispose`: on a change `OnFlagsChanged`, then a snapshot (`full`) or an
    /// `EntityFlags` message.
    fn scope(&mut self, v: &mut Vehicle, old: i32, on: i32, off: i32, full: bool) {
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

impl Env for WorldEnv<'_> {
    fn time(&self) -> f32 {
        crate::determinism::start::time(self.world)
    }

    fn fixed_dt(&self) -> f32 {
        crate::item_physics::FIXED_DT
    }

    fn random_range(&mut self, min: f32, max: f32) -> f32 {
        crate::rand::range(self.world, "EntityFuelSystem.HasFuel", min, max)
    }

    fn random_range_at(&mut self, site: &'static str, min: f32, max: f32) -> f32 {
        crate::rand::range(self.world, site, min, max)
    }

    fn ground_material(&mut self, _ent: u64) -> Option<(String, bool)> {
        super::ground::ground_material(self.world, self.e)
    }

    fn fuel_item(&mut self, tank: u64) -> Option<(i32, i32)> {
        let t = self.ent(tank)?;
        let c = &self.world.get::<LootInventory>(t)?.0;
        let item = &c.items[c.slot(0)?];
        // Item.MaxStackable: the container's maxStackSize caps it (a DPV's tank: 100)
        let def = self.world.resource::<ItemDefinitions>().get(item.itemid).map_or(1, |d| d.stackable);
        let stack = if c.max_stack_size > 0 { c.max_stack_size.min(def) } else { def };
        Some((item.amount, stack))
    }

    fn driver_food(&mut self, _ent: u64) -> Option<[(f32, f32); 2]> {
        super::human::food(self.world, self.e)
    }

    fn eat_driver_food(&mut self, _ent: u64, calories: f32, hydration: f32) -> Option<[(f32, f32); 2]> {
        super::human::eat(self.world, self.e, calories, hydration)
    }

    fn pitch(&mut self, _ent: u64) -> f32 {
        super::human::pitch(self.world, self.e)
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
            super::defer_fuel_removal(self.world, self.e, uid);
        }
        used_up
    }

    fn set_flags(&mut self, v: &mut Vehicle, on: i32, off: i32) {
        let old = flags::get(self.world, self.e);
        self.scope(v, old, on, off, true);
    }

    fn set_flags_only(&mut self, v: &mut Vehicle, on: i32, off: i32) {
        let old = flags::get(self.world, self.e);
        self.scope(v, old, on, off, false);
    }

    fn flags_scope(&mut self, v: &mut Vehicle, old: i32, on: i32, off: i32) {
        self.scope(v, old, on, off, true);
    }

    fn invoke(&mut self, _ent: u64, method: &'static str, delay: f32) {
        if method == rsf_vehicle::train::CHECK_FOR_HAZARDS {
            return super::train::schedule_hazards(self.world, self.e, true);
        }
        if let Some(k) = Self::invoke_of(method) {
            invoke::schedule(self.world, self.e, k, delay);
        }
    }

    fn cancel_invoke(&mut self, _ent: u64, method: &'static str) {
        if method == rsf_vehicle::train::CHECK_FOR_HAZARDS {
            return super::train::schedule_hazards(self.world, self.e, false);
        }
        if let Some(k) = Self::invoke_of(method) {
            invoke::cancel(self.world, self.e, k);
        }
    }

    fn client_rpc_sbyte(&mut self, _ent: u64, name: &'static str, arg: i8) {
        let id = self.world.resource::<StringPool>().get(name);
        crate::entity::rpc::rpc_to_group(self.world, self.e, id, vec![arg as u8]);
    }

    /// The world check's pinned speed, else the body's (a replay's track): the truth dump has no
    /// rigid body mass to integrate with.
    fn pinned_track_speed(&mut self, _ent: u64) -> Option<f32> {
        Some(super::dump::pinned_depth(self.world, self.e).unwrap_or_else(|| crate::vehicle::hurt::speed(self.world, self.e)))
    }

    /// `AnyMounted`, or a player parented to the car (its platform `TriggerParent`).
    fn any_players_on_train(&mut self, ent: u64) -> bool {
        let e = self.e;
        self.any_mounted(ent) || with_query::<&Player, (), _>(self.world, |q, w| q.iter(w).any(|p| p.parent.is_some_and(|x| x.entity == e)))
    }

    /// The world check's pinned `Reserved6`; else none (the spline walk is not ported).
    fn train_hazard(&mut self, _ent: u64, _max_dist: f32, _track_speed: f32) -> bool {
        super::dump::pinned_flags(self.world, self.e).is_some_and(|f| f & flags::RESERVED6 != 0)
    }

    fn client_rpc(&mut self, _ent: u64, name: &'static str, arg: Option<bool>) {
        super::net::group_rpc(self.world, self.e, name, arg.map(|b| vec![u8::from(b)]).unwrap_or_default());
    }

    /// `waterloggedPoint.position`: truth components.json's `Waterlogged` point (older dumps lack it:
    /// the vehicle's origin).
    fn water_test(&mut self, _ent: u64) -> bool {
        let (p, q) = crate::entity::bounds::world_frame(self.world, self.e);
        let local = crate::vehicle::prefab(self.world, self.e).and_then(|i| i.components.waterlogged);
        crate::liquid::water::test(self.world, local.map_or(p, |l| p + q.rotate(l)))
    }

    fn speed(&mut self, _ent: u64) -> f32 {
        super::dump::pinned_speed(self.world, self.e).unwrap_or_else(|| crate::vehicle::hurt::speed(self.world, self.e))
    }

    fn has_driver(&mut self, _ent: u64) -> bool {
        super::car::has_driver(self.world, self.e)
    }

    fn is_driver(&mut self, ent: u64, player: u64) -> bool {
        self.seat(ent, player).is_some_and(|(_, d)| d)
    }

    fn seat_of(&mut self, ent: u64, player: u64) -> Option<(u64, bool)> {
        let (seat, d) = self.seat(ent, player)?;
        Some((self.world.get::<Networkable>(seat)?.id.0, d))
    }

    /// The body is not simulated: a helicopter stays where it was put, on the ground.
    fn is_grounded(&mut self, _ent: u64) -> bool {
        true
    }

    fn up_dots(&mut self, _ent: u64) -> (f32, f32) {
        let (_, q) = crate::entity::bounds::world_frame(self.world, self.e);
        (q.rotate(rsf_physics::v3(1.0, 0.0, 0.0)).y, q.rotate(rsf_physics::v3(0.0, 0.0, 1.0)).y)
    }

    fn up_y(&mut self, _ent: u64) -> f32 {
        let (_, q) = crate::entity::bounds::world_frame(self.world, self.e);
        q.rotate(rsf_physics::v3(0.0, 1.0, 0.0)).y
    }

    /// The world check's pinned `Reserved7` (velocity is physics); else as it is.
    fn stationary(&mut self, _ent: u64) -> Option<bool> {
        super::dump::pinned_flags(self.world, self.e).map(|f| f & flags::RESERVED7 != 0)
    }

    fn any_mounted(&mut self, _ent: u64) -> bool {
        crate::vehicle::mount::mounted_on(self.world, self.e).is_some()
            || super::car::seats(self.world, self.e).into_iter().any(|s| crate::vehicle::mount::mounted_on(self.world, s).is_some())
    }

    /// The world check's pinned `Reserved6` (a DPV's `IsSleeping() && !AnyMounted()`); else the flag
    /// as it is: no body, and vanilla's stays awake from spawn and after a dismount for a while
    /// (hunt-7 s26: 50 s, vehicles2: ~170 dumps).
    fn body_asleep(&mut self, _ent: u64) -> bool {
        super::dump::pinned_flags(self.world, self.e)
            .map_or_else(|| flags::has(self.world, self.e, flags::RESERVED6), |f| f & flags::RESERVED6 != 0)
    }

    fn client_rpc_fuel(&mut self, _ent: u64, amount: u16, ticks: u8) {
        super::net::set_fuel(self.world, self.e, amount, ticks);
    }

    fn client_rpc_i32(&mut self, _ent: u64, name: &'static str, arg: i32) {
        super::net::group_rpc(self.world, self.e, name, arg.to_le_bytes().to_vec());
    }

    /// The world check's pinned depth; else the flat ocean (level 0, no waves) over the body.
    fn sub_depth(&mut self, _ent: u64) -> f32 {
        super::dump::pinned_depth(self.world, self.e).unwrap_or_else(|| -crate::entity::bounds::world_frame(self.world, self.e).0.y)
    }

    /// The torpedo storage only takes torpedoes: any listed item is ammo (`HasAmmo` ignores the
    /// amount: a used-up one counts until DoRemoves).
    fn torpedo_ammo(&mut self, _ent: u64) -> Option<bool> {
        let info = crate::vehicle::prefab(self.world, self.e)?.clone();
        let s = crate::vehicle::loot::child_storage(self.world, &info, self.e, "torpedoStoragePrefab")?;
        Some(self.world.get::<LootInventory>(s).is_some_and(|c| !c.0.items.is_empty()))
    }

    /// The world check's pinned `Reserved9` (buoyancy is physics); else as it is.
    fn boat_submerged(&mut self, _ent: u64) -> Option<bool> {
        super::dump::pinned_flags(self.world, self.e).map(|f| f & flags::RESERVED9 != 0)
    }

    fn recently_pushed(&mut self, _ent: u64) -> bool {
        crate::vehicle::push::recently_pushed(self.world, self.e)
    }

    fn is_night(&mut self) -> bool {
        crate::metabolism::sun::is_night(self.world)
    }

    /// The flare storage's launch is not ported: an empty storage fails, as vanilla's does.
    fn try_fire_flare(&mut self, _ent: u64) -> bool {
        let storage = super::car::children(self.world, self.e, "StorageContainer").into_iter().find(|&s| crate::vehicle::prefab(self.world, s).is_some_and(|i| i.path.contains("flare")));
        storage.and_then(|s| self.world.get::<LootInventory>(s)).is_some_and(|c| !c.0.items.is_empty())
    }

    fn driver(&mut self, _ent: u64) -> Option<u64> {
        let seats = super::car::seats(self.world, self.e);
        let seat = seats.into_iter().find(|&s| super::car::is_driver_seat(self.world, s))?;
        let p = crate::vehicle::mount::mounted_on(self.world, seat)?;
        Some(self.world.get::<Networkable>(p)?.id.0)
    }

    fn fire_torpedo(&mut self, _ent: u64, driver: u64, min_speed: f32) -> bool {
        let d = self.ent(driver);
        super::torpedo::try_fire(self.world, self.e, d, min_speed)
    }

    fn mark_hostile(&mut self, player: u64) {
        if let Some(p) = self.ent(player) {
            crate::combat::state::mark_hostile_for(self.world, p, 60.0);
        }
    }

    fn client_rpc_player(&mut self, _ent: u64, name: &'static str, player: u64) {
        if let Some(p) = self.ent(player) {
            crate::deployable::ctx::rpc_player(self.world, self.e, p, name, crate::deployable::ctx::Args::default());
        }
    }
}
