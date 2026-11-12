//! The harness's [`Env`]: clock, `Random` state, tanks and invokes from `pre`; leaves (GetSpeed,
//! WaterLevel.Test, HasDriver, IsDriver) from the vector's recorded direct callees, else from the
//! nodes where they hold the answer. A leaf neither holds panics with [`UNRECORDED`]: skipped.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use rsf_vectors::{Trace, Vector};
use serde_json::Value;

use super::build::{i64_of, seat_of_vehicle};
use crate::Vehicle;
use crate::env::Env;
use crate::rng::UnityRandom;

pub const UNRECORDED: &str = "leaf not recorded: ";

pub struct VehOracle<'a> {
    pub(super) v: &'a Vector,
    pub trace: Trace,
    pub(super) rng: Option<UnityRandom>,
    pub(super) inv: BTreeMap<u64, BTreeSet<String>>,
    /// Tank id → slot amounts (and `MaxStackable` of slot 0), changed by `UseItem`.
    pub(super) tanks: BTreeMap<u64, (Vec<i64>, i32)>,
    pub(super) used: BTreeSet<u64>,
    /// The vehicles the port ran, reported after.
    pub out: BTreeMap<u64, Vehicle>,
}

fn unrecorded(f: &str) -> ! {
    std::panic::panic_any(format!("{UNRECORDED}{f}"))
}

impl<'a> VehOracle<'a> {
    pub fn new(v: &'a Vector, probed: &HashSet<String>) -> Self {
        let inv = v.pre.nodes.iter().filter_map(|n| Some((n.id?, n.inv.iter().flatten().cloned().collect()))).collect();
        let rng = v.pre.rng.map(|s| UnityRandom { s: s.map(|x| x as u32) });
        Self { v, trace: Trace::new(probed), rng, inv, tanks: BTreeMap::new(), used: BTreeSet::new(), out: BTreeMap::new() }
    }

    /// The return vanilla recorded for the depth-1 call just entered, when it is `f`: vanilla's
    /// n-th call of `f` for our n-th (other callees may differ in between).
    fn recorded(&self, f: &str) -> Option<Value> {
        let c = self.trace.calls.last()?;
        if c.f != f || c.ret.is_some() {
            return None;
        }
        let n = self.trace.calls.iter().filter(|c| c.f == f).count();
        self.v.calls.iter().filter(|w| w.f == f).nth(n - 1).and_then(|w| w.ret.clone())
    }

    fn tank(&mut self, id: u64) -> Option<&mut (Vec<i64>, i32)> {
        if !self.tanks.contains_key(&id) {
            let n = self.v.pre.node(id)?;
            let amounts: Vec<i64> = n.v.get("inventory.itemList.*.amount")?.as_array()?.iter().filter_map(Value::as_i64).collect();
            let pos: Vec<i64> = n.v.get("inventory.itemList.*.position").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_i64).collect()).unwrap_or_default();
            let stack = n.v.get("inventory.itemList.*.info.stackable").and_then(Value::as_array).and_then(|a| a.first()).and_then(Value::as_i64).unwrap_or(0);
            // slot 0 = the item at position 0
            let slot0 = pos.iter().position(|&p| p == 0);
            let ordered = match slot0 {
                Some(i) => std::iter::once(amounts[i]).chain(amounts.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, a)| *a)).collect(),
                None => Vec::new(),
            };
            self.tanks.insert(id, (ordered, stack as i32));
        }
        self.tanks.get_mut(&id)
    }

    /// The seat `player` sits on and whether it is a driver mount point (`mountPoints` of any node).
    fn seat(&self, player: u64) -> Option<(u64, bool)> {
        let seat = self.v.pre.node(player).and_then(|p| i64_of(p, "mounted.uid")).filter(|&s| s != 0)? as u64;
        for n in &self.v.pre.nodes {
            let ms = n.v.get("mountPoints.*.mountable").and_then(Value::as_array);
            let ds = n.v.get("mountPoints.*.isDriver").and_then(Value::as_array);
            if let (Some(ms), Some(ds)) = (ms, ds)
                && let Some(i) = ms.iter().position(|m| m.as_u64() == Some(seat))
            {
                return Some((seat, ds.get(i).and_then(Value::as_bool).unwrap_or(false)));
            }
        }
        None
    }

    /// A driver mount point of `ent` whose seat node has a `_mounted` player (the player itself
    /// need not be in the graph).
    fn driver_seat_taken(&self, ent: u64) -> bool {
        let Some(n) = self.v.pre.node(ent) else { return false };
        let ms = n.v.get("mountPoints.*.mountable").and_then(Value::as_array);
        let ds = n.v.get("mountPoints.*.isDriver").and_then(Value::as_array);
        let (Some(ms), Some(ds)) = (ms, ds) else { return false };
        let taken = |m: &Value| m.as_u64().and_then(|s| self.v.pre.node(s)).and_then(|s| i64_of(s, "_mounted")).is_some_and(|p| p != 0);
        ms.iter().zip(ds).any(|(m, d)| d.as_bool() == Some(true) && taken(m))
    }
}

impl Env for VehOracle<'_> {
    fn trace(&mut self) -> Option<&mut Trace> {
        Some(&mut self.trace)
    }

    fn time(&self) -> f32 {
        self.v.pre.time().unwrap_or_else(|| unrecorded("Time.time"))
    }

    fn fixed_dt(&self) -> f32 {
        self.v.pre.s.get("UnityEngine.Time.fixedDeltaTime").and_then(rsf_vectors::format::f32_of).unwrap_or_else(|| unrecorded("fixedDeltaTime"))
    }

    fn random_range(&mut self, min: f32, max: f32) -> f32 {
        match self.rng.as_mut() {
            Some(r) => r.range(min, max),
            None => unrecorded("Random.state"),
        }
    }

    fn fuel_item(&mut self, tank: u64) -> Option<(i32, i32)> {
        let Some((amounts, stack)) = self.tank(tank) else { unrecorded("tank node") };
        amounts.first().map(|&a| (a as i32, *stack))
    }

    fn use_item(&mut self, tank: u64, amount: i32) -> bool {
        if amount <= 0 {
            return false;
        }
        self.used.insert(tank);
        let Some((amounts, _)) = self.tank(tank) else { return false };
        let Some(a) = amounts.first_mut() else { return false };
        *a = (*a - amount as i64).max(0);
        // `Item.Remove` is deferred to `DoRemoves`: the item stays listed at 0 this frame
        *a == 0
    }

    fn set_flags(&mut self, v: &mut Vehicle, on: i32, off: i32) {
        let old = v.flags;
        let next = (old | on) & !off;
        if next != old {
            v.flags = next;
            crate::on_flags_changed(self, v, old, next);
        }
    }

    fn invoke(&mut self, ent: u64, method: &'static str, _delay: f32) {
        self.inv.entry(ent).or_default().insert(method.to_string());
    }

    fn cancel_invoke(&mut self, ent: u64, method: &'static str) {
        self.inv.entry(ent).or_default().remove(method);
    }

    fn client_rpc(&mut self, _ent: u64, _name: &'static str, _arg: Option<bool>) {}

    fn water_test(&mut self, _ent: u64) -> bool {
        self.recorded("WaterLevel.Test").and_then(|x| x.as_bool()).unwrap_or_else(|| unrecorded("WaterLevel.Test"))
    }

    fn speed(&mut self, _ent: u64) -> f32 {
        let f = self.trace.calls.last().map(|c| c.f.clone()).unwrap_or_default();
        self.recorded(&f).and_then(|x| rsf_vectors::format::f32_of(&x)).unwrap_or_else(|| unrecorded("GetSpeed"))
    }

    fn has_driver(&mut self, ent: u64) -> bool {
        if let Some(b) = self.recorded("BaseVehicle.HasDriver").and_then(|x| x.as_bool()) {
            return b;
        }
        let drives = |p: &rsf_vectors::Node| p.id.is_some_and(|id| self.seat(id).is_some_and(|(_, d)| d) && seat_of_vehicle(self.v, id, ent));
        self.v.pre.nodes.iter().any(|p| p.ty == "BasePlayer" && drives(p)) || self.driver_seat_taken(ent)
    }

    fn is_driver(&mut self, ent: u64, player: u64) -> bool {
        if let Some(b) = self.recorded("BaseVehicle.IsDriver").and_then(|x| x.as_bool()) {
            return b;
        }
        self.seat(player).is_some_and(|(_, d)| d) && seat_of_vehicle(self.v, player, ent)
    }

    fn seat_of(&mut self, _ent: u64, player: u64) -> Option<(u64, bool)> {
        self.seat(player)
    }

    /// Unrecorded (nested in a probed callee): a stationary (`Reserved7`) helicopter's
    /// `cacheGrounded`, what `IsGrounded` returns then; a moving one's wheels are physics.
    fn is_grounded(&mut self, ent: u64) -> bool {
        if let Some(b) = self.recorded("PlayerHelicopter.IsGrounded").and_then(|x| x.as_bool()) {
            return b;
        }
        let n = self.v.pre.node(ent);
        let stationary = n.and_then(|n| i64_of(n, "flags")).is_some_and(|f| f & 0x8000 != 0);
        n.and_then(|n| super::build::bool_of(n, "cacheGrounded")).filter(|_| stationary).unwrap_or_else(|| unrecorded("PlayerHelicopter.IsGrounded"))
    }

    /// Upright: `IsFlipped` is not probed (its other calls hang on clipping physics) and no
    /// scenario boat flips.
    fn up_y(&mut self, _ent: u64) -> f32 {
        1.0
    }

    /// A submarine's: the probed leaf (the body asleep is physics); a boat's: its velocity.
    fn stationary(&mut self, ent: u64) -> Option<bool> {
        let rec = self.recorded("BaseVehicle.DetermineIfStationary").and_then(|x| x.as_bool());
        Some(rec.or_else(|| super::boat::stationary(self.v, ent)).unwrap_or_else(|| unrecorded("rigidBody.linearVelocity")))
    }
    fn any_mounted(&mut self, ent: u64) -> bool { super::boat::any_mounted(self.v, ent).unwrap_or_else(|| unrecorded("mountPoints.*.mountable")) }
    fn sub_depth(&mut self, ent: u64) -> f32 { super::sub::depth(self.v, ent).unwrap_or_else(|| unrecorded("curSubDepthY")) }
    fn torpedo_ammo(&mut self, ent: u64) -> Option<bool> { super::sub::torpedo_ammo(self.v, ent) }

    fn boat_submerged(&mut self, ent: u64) -> Option<bool> {
        Some(super::boat::submerged(self.v, ent).unwrap_or_else(|| unrecorded("buoyancy.submergedFraction")))
    }

    fn recently_pushed(&mut self, ent: u64) -> bool {
        super::boat::recently_pushed(self.v, ent, self.time()).unwrap_or_else(|| unrecorded("timeSinceLastPush"))
    }

    fn up_dots(&mut self, _ent: u64) -> (f32, f32) {
        unrecorded("helicopter tilt")
    }

    fn is_night(&mut self) -> bool {
        self.leaf_bool("TOD_Sky.get_IsNight")
    }

    fn flares_of(&mut self, ent: u64) -> Option<u64> {
        self.v.pre.nodes.iter().find(|n| n.ty == "HelicopterFlares" && i64_of(n, "parentEntity.uid") == Some(ent as i64))?.id
    }

    fn try_fire_flare(&mut self, _ent: u64) -> bool {
        self.leaf_bool("HelicopterFlares.TryFireFlare")
    }

    fn client_rpc_player(&mut self, _ent: u64, _name: &'static str, _player: u64) {}

    /// The driving player in the graph; a taken driver seat whose player is not: id 0.
    fn driver(&mut self, ent: u64) -> Option<u64> {
        let drives = |p: &rsf_vectors::Node| p.id.filter(|&id| self.seat(id).is_some_and(|(_, d)| d) && seat_of_vehicle(self.v, id, ent));
        self.v.pre.nodes.iter().filter(|p| p.ty == "BasePlayer").find_map(drives).or_else(|| self.driver_seat_taken(ent).then_some(0))
    }

    fn in_safe_zone(&mut self, _player: u64) -> bool {
        self.leaf_bool("BasePlayer.InSafeZone")
    }

    /// A launch draws the torpedo's aim (`GetWithInaccuracy`) and fuse (`GetRandomTimerTime`) and
    /// uses one of the storage's last loaded torpedo (`FindAmmo` order).
    fn fire_torpedo(&mut self, ent: u64, _driver: u64, _min_speed: f32) -> bool {
        let fired = self.leaf_bool("BaseMountable.TryFireProjectile");
        let storage = self.v.pre.node(ent).and_then(|n| n.v.get("torpedoStorageInstance.uid")).and_then(Value::as_u64);
        if let Some(s) = storage.filter(|_| fired) {
            (self.random_range(0.0, 1.0), self.random_range(0.0, 1.0));
            self.used.insert(s);
            if let Some(a) = self.tank(s).and_then(|(a, _)| a.iter_mut().rev().find(|a| **a > 0)) {
                *a -= 1;
            }
        }
        fired
    }

    fn flags_scope(&mut self, v: &mut Vehicle, old: i32, on: i32, off: i32) {
        v.flags = (v.flags | on) & !off;
        if v.flags != old {
            let next = v.flags;
            crate::on_flags_changed(self, v, old, next);
        }
    }

    fn pitch(&mut self, ent: u64) -> f32 {
        super::train::pitch(self.v, ent).unwrap_or_else(|| unrecorded("transform.localEulerAngles"))
    }

    fn train_asleep(&mut self, _ent: u64) -> Option<bool> {
        Some(self.leaf_bool("CompleteTrain.IsAllAsleep"))
    }

    fn train_colliding(&mut self, _ent: u64) -> bool {
        self.leaf_bool("CompleteTrain.HasAnyCollisions")
    }

    fn train_collisions(&mut self, _ent: u64, _track_speed: f32) -> f32 {
        let f = "CompleteTrain.ApplyCollisionsToTrackSpeed";
        self.recorded(f).and_then(|x| rsf_vectors::format::f32_of(&x)).unwrap_or_else(|| unrecorded(f))
    }

    fn train_lined_up(&mut self, _ent: u64) -> i32 {
        let f = "CompleteTrain.CheckLinedUpToUnload";
        self.recorded(f).and_then(|x| x.as_i64()).map_or_else(|| unrecorded(f), |x| x as i32)
    }

    /// Nested in a recorded `MeetsEngineRequirements` it is not recorded: the graph's riders.
    fn any_players_on_train(&mut self, ent: u64) -> bool {
        self.recorded("CompleteTrain.AnyPlayersOnTrain").and_then(|x| x.as_bool()).unwrap_or_else(|| self.any_mounted(ent))
    }

    fn train_hazard(&mut self, _ent: u64, _max_dist: f32, _track_speed: f32) -> bool {
        self.leaf_bool("TrainTrackSpline.HasValidHazardWithin")
    }
}

impl VehOracle<'_> {
    fn leaf_bool(&self, f: &str) -> bool {
        self.recorded(f).and_then(|x| x.as_bool()).unwrap_or_else(|| unrecorded(f))
    }
}
