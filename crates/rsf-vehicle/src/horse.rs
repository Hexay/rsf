//! `RidableHorse` (docs/server/VEHICLES.md § Horses): the rider's `PlayerServerInput` (gaits,
//! sprint hold, the DUCK double tap), stamina, the `CLIENT_HorseUpdate` payload and the fixed
//! step's state machine (`horse_move`). The body (forces, torque, wheel, buoyancy, ground rays,
//! obstacle casts) is the engine's: its answers come through [`Env`].

use crate::Vehicle;
use crate::env::{Env, traced};
use crate::math::{clamp, inverse_lerp};
use rsf_vectors::format::f32_val;

pub use crate::horse_input::player_server_input;
pub use crate::horse_move::{fixed_update, player_dismounted, player_mounted};

/// `GaitType`
pub const WALK: u8 = 0;
pub const CANTER: u8 = 2;
pub const GALLOP: u8 = 3;

/// One `gaits[]` entry (truth entities.json `RidableHorse.gaits`): `(minSpeed, maxSpeed,
/// staminaReplenishRatio)`.
pub const GAITS: [(f32, f32, f32); 4] = [(0.0, 2.0, 1.0), (1.5, 4.5, 0.6), (4.0, 7.0, 0.4), (6.5, 14.0, 0.0)];

/// port: RidableHorse.GetCurrentGait()
pub fn current_gait(h: &Horse) -> (f32, f32, f32) {
    GAITS[h.gait as usize]
}

/// `breeds[i].maxSpeed` (HorseBreed assets: tools/tap `rsf.breeds` in the horse capture). Their
/// `maxHealth` (1.1 for breed 1) does not show: `base.ServerInit` resets `health` to 400 after
/// `SetBreed`.
const BREED_SPEED: [u32; 10] =
    [0x3f80_0000, 0x3f80_0000, 0x3f80_0000, 0x3f8c_cccd, 0x3f66_6666, 0x3f8c_cccd, 0x3f80_0000, 0x3f66_6666, 0x3fa0_0000, 0x3fa0_0000];
pub const BREEDS: usize = BREED_SPEED.len();

/// `maxStamina`, `staminaCoreLossRatio`, `gaitProgressionInterval`, `doubleTapTime` (truth / field
/// initializers).
const MAX_STAMINA: f32 = 60.0;
const CORE_LOSS: f32 = 0.15;
pub(crate) const GAIT_INTERVAL: f32 = 1.0;
pub(crate) const DOUBLE_TAP: f32 = 0.25;

/// What the engine answers for one fixed step: the body before it, the step's rays and casts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Body {
    /// `rigidBody.IsSleeping()`; `None`: the model's own (`Horse::asleep`).
    pub asleep: Option<bool>,
    pub angular_speed: f32,
    /// `Dot(linearVelocity, forward)` (`IsReversing`).
    pub forward_speed: f32,
    /// `TopologyMap.GetTopology(transform.position)`
    pub topology: i32,
    /// `UpdateGroundNormal`: `isGrounded`, `normalVariation`, whether the last sample hit.
    pub grounded: bool,
    pub normal_variation: f32,
    pub last_sample_hit: bool,
    /// `AutoAvoidObstacles`: `DetectObstacleAhead`, `DetermineAvoidanceDirection`.
    pub obstacle: bool,
    pub avoid_dir: i32,
    /// `IsStandCollisionClear`
    pub stand_clear: bool,
    /// The PhysX scene's body, if it holds the horse.
    pub rig: Option<crate::horse_drive::Rig>,
}

impl Default for Body {
    fn default() -> Self {
        Self {
            asleep: None,
            angular_speed: 0.0,
            forward_speed: 0.0,
            topology: 0,
            grounded: true,
            normal_variation: 0.0,
            last_sample_hit: true,
            obstacle: false,
            avoid_dir: 0,
            stand_clear: true,
            rig: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Horse {
    pub gait: u8,
    pub stamina: f32,
    pub max_stamina: f32,
    pub throttle: f32,
    pub steer: f32,
    pub steer_down: f32,
    pub sprint_hold: f32,
    pub forward_down: bool,
    pub backward_down: bool,
    pub duck_down: bool,
    pub last_duck_tap: f32,
    pub duck_double_tapped: bool,
    pub next_terrain_check: f32,
    pub on_ideal: bool,
    pub next_ground_check: f32,
    pub next_avoid_check: f32,
    /// `currentAvoidanceState == AvoidingObstacle`, `avoidanceSteeringInput`.
    pub avoiding: bool,
    pub avoid_steer: i32,
    pub last_moving: f32,
    pub last_rough: f32,
    pub grounded: bool,
    pub normal_variation: f32,
    pub standing: bool,
    pub next_stand: f32,
    pub last_ridden: f32,
    pub was_sleeping: bool,
    pub next_collision_damage: f32,
    pub breed: i32,
    /// The body's sleep as the model last set it (`Sleep`/`WakeUp`; spawned awake).
    pub asleep: bool,
    /// `modifiers.dirty`: set on a spawned horse until its first fixed step sends it.
    pub modifiers_dirty: bool,
    /// `equipmentSpeedMod`: shoes add, armour takes.
    pub equipment_speed_mod: f32,
    /// The HorseGallopSpeed modifier's value.
    pub gallop_mod: f32,
    /// `IsTowing` as of its last awake step.
    pub towing: bool,
    pub run: crate::horse_drive::Run,
}

impl Default for Horse {
    fn default() -> Self {
        Self {
            gait: WALK,
            stamina: 10.0,
            max_stamina: 10.0,
            throttle: 0.0,
            steer: 0.0,
            steer_down: 0.0,
            sprint_hold: 0.0,
            forward_down: false,
            backward_down: false,
            duck_down: false,
            last_duck_tap: -1.0,
            duck_double_tapped: false,
            next_terrain_check: 0.0,
            on_ideal: false,
            next_ground_check: 0.0,
            next_avoid_check: 0.0,
            avoiding: false,
            avoid_steer: 0,
            last_moving: 0.0,
            last_rough: 0.0,
            grounded: false,
            normal_variation: 0.0,
            standing: false,
            next_stand: 0.0,
            last_ridden: 0.0,
            was_sleeping: false,
            next_collision_damage: 0.0,
            breed: -1,
            asleep: false,
            modifiers_dirty: false,
            equipment_speed_mod: 0.0,
            gallop_mod: 0.0,
            towing: false,
            run: crate::horse_drive::Run::default(),
        }
    }
}

impl Horse {
    /// A spawned horse: the prefab's stamina (30 / 30) and `SetBreed(breed)`.
    pub fn new(breed: i32) -> Self {
        Self { stamina: 30.0, max_stamina: 30.0, breed, ..Default::default() }
    }

    /// `GetTopSpeed`
    pub fn top_speed(&self) -> f32 {
        ((GAITS[3].1 as f64 + self.equipment_speed_mod as f64) * self.breed_speed() as f64) as f32 + self.gallop_mod
    }

    /// `currentBreed.maxSpeed`
    pub fn breed_speed(&self) -> f32 {
        BREED_SPEED.get(self.breed as usize).map_or(1.0, |&b| f32::from_bits(b))
    }

    pub fn stamina_fraction(&self) -> f32 {
        inverse_lerp(0.0, MAX_STAMINA, self.stamina)
    }

    pub fn can_canter(&self, now: f32) -> bool {
        now - self.last_rough > 1.5
    }

    pub fn can_gallop(&self, now: f32) -> bool {
        self.stamina_fraction() > 0.0 && now - self.last_rough > 2.5
    }

    /// port: RidableHorse.RetrogradeGait
    pub fn retrograde_gait(&mut self) {
        self.gait = self.gait.saturating_sub(1);
    }

    /// port: RidableHorse.IncrementGait — `maxTowingGait` is Trot.
    pub(crate) fn increment_gait(&mut self, sprint_held: bool, swimming: bool) {
        if self.towing && self.gait == 1 {
            return;
        }
        let next = self.gait + 1;
        let gallop_ok = next != GALLOP || (sprint_held && self.stamina_fraction() > 0.04);
        if gallop_ok && (next != 1 || !swimming) && self.gait < 3 {
            self.gait += 1;
        }
    }

    fn use_stamina(&mut self, mut amount: f32) {
        if self.on_ideal {
            amount *= 0.5;
        }
        self.stamina -= amount;
        if self.stamina <= 0.0 {
            self.stamina = 0.0;
        }
    }

    /// port: RidableHorse.ReplenishStamina — whether it filled up (`OnStaminaReplenished`).
    fn replenish_stamina(&mut self, mut amount: f32) -> bool {
        amount *= 1.0 + inverse_lerp(MAX_STAMINA * 0.5, MAX_STAMINA, self.max_stamina);
        amount = amount.min(self.max_stamina - self.stamina);
        let loss = ((self.max_stamina as f64 - CORE_LOSS as f64 * amount as f64) as f32).min(amount * CORE_LOSS);
        self.max_stamina = clamp(self.max_stamina - loss, 0.0, MAX_STAMINA);
        self.stamina = clamp((self.stamina as f64 + loss as f64 / CORE_LOSS as f64) as f32, 0.0, self.max_stamina);
        self.stamina == self.max_stamina
    }

    /// `CLIENT_HorseUpdate(currentStamina, currentMaxStamina, gait, inputs, normalVariation)`.
    pub fn update_payload(&self) -> (f32, f32, u8, u8, u8) {
        let t = rsf_unity::cast::f32_u8((if self.duck_down { -1.0 } else { self.throttle }) + 1.0);
        let s = rsf_unity::cast::f32_u8(self.steer + 1.0);
        let a = (self.avoid_steer + 1) as u8;
        let nv = rsf_unity::cast::f32_u8(clamp((self.normal_variation as f64 / 100.0 * 255.0) as f32, 0.0, 255.0));
        (self.stamina, self.max_stamina, self.gait, t | (s << 2) | (a << 4), nv)
    }
}

/// port: RidableHorse.UpdateClients(Boolean) — while ridden, led (`IsLeading`: `Reserved16`) or forced.
pub fn update_clients(env: &mut dyn Env, v: &Vehicle, force: bool) {
    if force || env.any_mounted(v.id) || v.flags & crate::flags::RESERVED16 != 0 {
        env.client_rpc_horse(v.id, v.horse.update_payload());
    }
}

/// port: RidableHorse.UpdateStamina
pub fn update_stamina(env: &mut dyn Env, v: &mut Vehicle, delta: f32, swimming: bool) {
    traced(env, "RidableHorse.UpdateStamina", Some(v.id), &[("delta", f32_val(delta))], |env| {
        let h = &mut v.horse;
        if h.gait == GALLOP {
            h.use_stamina(delta);
        } else if swimming {
            h.use_stamina(delta * 0.5);
        } else if h.stamina != h.max_stamina {
            let amount = GAITS[h.gait as usize].2 * delta;
            replenish_stamina(env, v, amount);
        }
    })
}

/// port: RidableHorse.ReplenishStamina with `OnStaminaReplenished`'s forced update.
pub fn replenish_stamina(env: &mut dyn Env, v: &mut Vehicle, amount: f32) {
    traced(env, "RidableHorse.ReplenishStamina", Some(v.id), &[("amount", f32_val(amount))], |env| {
        if v.horse.replenish_stamina(amount) {
            update_clients(env, v, true);
        }
    })
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gallop_needs_sprint_and_stamina() {
        let mut h = Horse::new(0);
        h.gait = CANTER;
        h.increment_gait(false, false);
        assert_eq!(h.gait, CANTER);
        h.increment_gait(true, false);
        assert_eq!(h.gait, GALLOP);
        h.increment_gait(true, false);
        assert_eq!(h.gait, GALLOP);
        let mut h = Horse::new(0);
        h.increment_gait(false, true);
        assert_eq!(h.gait, WALK);
    }

    #[test]
    fn replenish_moves_core_into_stamina() {
        let mut h = Horse::new(0);
        h.stamina = 20.0;
        h.replenish_stamina(1.0);
        assert!(h.stamina > 20.0 && h.max_stamina < 30.0);
    }
}
