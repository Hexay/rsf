//! `PlayerMetabolism`: the player's attributes (`attribute`), `ServerUpdate` with RunMetabolism
//! and DoMetabolismDamage (`update`), `SendChanges` / `Save` (`send`), the environment it reads
//! — temperature, comfort, radiation (`environment`, zones in `radiation`) —, consumable effects (`consume`) and the
//! medical tools (`medical`). Design and deviations: docs/server/METABOLISM.md.

pub mod attribute;
pub mod attribute_port;
pub mod env_convars_port;
pub mod climate;
pub mod consume;
pub mod env_sync;
pub mod environment;
pub mod medical;
pub mod offline;
pub mod pins;
pub mod player_core;
pub mod radiation;
pub mod rain_grace;
mod recovery;
pub mod send;
pub mod sun;
pub mod tod;
mod tod_curve;
pub mod tod_frame;
pub mod tod_phase;
mod tod_watch;
pub mod update;
pub mod weather;

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;
use rsf_proto::generated::protobuf::PlayerMetabolism as ProtoMetabolism;

pub use attribute::{Attribute, Kind};

#[derive(Component, Debug, Clone, PartialEq)]
pub struct Metabolism {
    pub calories: Attribute,
    pub hydration: Attribute,
    pub heartrate: Attribute,
    pub temperature: Attribute,
    pub poison: Attribute,
    pub radiation_level: Attribute,
    pub radiation_poison: Attribute,
    pub wetness: Attribute,
    pub dirtyness: Attribute,
    pub oxygen: Attribute,
    pub bleeding: Attribute,
    pub comfort: Attribute,
    pub pending_health: Attribute,
    /// `isDirty` (`OnHealthChanged`, `ApplyChange`).
    pub dirty: bool,
    pub needs_full_snapshot: bool,
    /// `_lastSentHealth`.
    pub sent_health: f32,
    /// `timeSinceLastMetabolism`.
    pub since_tick: f32,
    /// Replays: the last pinned tick taken (pins' clock, `pins::pinned_tick`).
    pub pinned_upto: f64,
    /// Replays: a pinned tick taken before its stamp, `(t, delta)` (`pins::run_deferred`).
    pub deferred: Option<(f64, f32)>,
    /// Its admission frame's late TOD hour, read while it runs (`environment::late_temperature`).
    pub frame_hour: Option<f32>,
    /// The OfflineMetabolism invoke's next run (sim seconds), while asleep (`offline`). A field,
    /// not a component: adding one moves the player's archetype and reorders player queries.
    pub offline_next: Option<f32>,
}

impl Default for Metabolism {
    /// The player prefab's `PlayerMetabolism` (build 26139947), reset (`ServerInit`).
    fn default() -> Self {
        let a = Attribute::new;
        let mut m = Self {
            calories: a(0.0, 500.0, 100.0, 125.0),
            hydration: a(0.0, 250.0, 75.0, 100.0),
            heartrate: a(0.0, 1.0, 0.5, 0.5),
            temperature: a(-100.0, 100.0, 20.0, 20.0),
            poison: a(0.0, 100.0, 0.0, 0.0),
            radiation_level: a(0.0, 10.0, 0.0, 0.0),
            radiation_poison: a(0.0, 500.0, 0.0, 0.0),
            wetness: a(0.0, 1.0, 0.0, 0.0),
            dirtyness: a(0.0, 100.0, 0.0, 0.0),
            oxygen: a(0.0, 1.0, 1.0, 1.0),
            bleeding: a(0.0, 100.0, 0.0, 0.0),
            comfort: a(0.0, 1.0, 0.0, 0.0),
            pending_health: a(0.0, 100.0, 0.0, 0.0),
            dirty: false,
            needs_full_snapshot: true,
            sent_health: 0.0,
            since_tick: 0.0,
            pinned_upto: f64::NEG_INFINITY,
            deferred: None,
            frame_hour: None,
            offline_next: None,
        };
        m.reset();
        m
    }
}

impl Metabolism {
    /// Every attribute, in `Reset`'s order (also the plugin host's, `rsf_plugins::METABOLISM`).
    pub(crate) fn all_mut(&mut self) -> [&mut Attribute; 13] {
        [
            &mut self.calories,
            &mut self.hydration,
            &mut self.heartrate,
            &mut self.poison,
            &mut self.radiation_level,
            &mut self.radiation_poison,
            &mut self.temperature,
            &mut self.oxygen,
            &mut self.bleeding,
            &mut self.wetness,
            &mut self.dirtyness,
            &mut self.comfort,
            &mut self.pending_health,
        ]
    }

    /// port: PlayerMetabolism.Reset — every attribute to its start, `isDirty`.
    #[crate::probe::hit]
    pub fn reset(&mut self) {
        for a in self.all_mut() {
            a.reset();
        }
        self.dirty = true;
    }

    /// port: PlayerMetabolism.FindAttribute (`Health` has none).
    #[crate::probe::hit]
    pub fn find(&mut self, kind: Kind) -> Option<&mut Attribute> {
        Some(match kind {
            Kind::Calories => &mut self.calories,
            Kind::Hydration => &mut self.hydration,
            Kind::Heartrate => &mut self.heartrate,
            Kind::Poison => &mut self.poison,
            Kind::Bleeding => &mut self.bleeding,
            Kind::Radiation => &mut self.radiation_poison,
            Kind::HealthOverTime => &mut self.pending_health,
            Kind::Health => return None,
        })
    }

    /// port: PlayerMetabolism.RefreshCalorieCapacity — no `Hunger_Capacity` modifiers: the bonus
    /// is the overfill.
    #[crate::probe::hit]
    pub fn refresh_calorie_capacity(&mut self) {
        let c = &mut self.calories;
        c.bonus_max = (c.value - c.max).max(0.0);
    }

    /// port: PlayerMetabolism.ApplyChange
    #[crate::probe::hit]
    pub fn apply_change(&mut self, kind: Kind, amount: f32) {
        if kind == Kind::Calories {
            self.refresh_calorie_capacity();
        }
        if let Some(a) = self.find(kind) {
            a.add(amount);
            self.dirty = true;
        }
    }

    /// port: PlayerMetabolism.UseHeart
    #[crate::probe::hit]
    pub fn use_heart(&mut self, rate: f32) {
        if self.heartrate.value > rate {
            self.heartrate.add(rate);
        } else {
            self.heartrate.value = rate;
        }
    }

    /// port: PlayerMetabolism.SignificantBleeding
    #[crate::probe::hit]
    pub fn significant_bleeding(&self) -> bool {
        self.bleeding.value > 0.0
    }
}

/// The player's metabolism, created (reset) on first use.
pub fn get_mut(world: &mut World, e: Entity) -> Mut<'_, Metabolism> {
    let mut ent = world.entity_mut(e);
    ent.insert_if_new(Metabolism::default());
    ent.into_mut::<Metabolism>()
        .unwrap_or_else(|| unreachable!("inserted if new"))
}

/// port: PlayerMetabolism.Reset (ServerInit, RespawnAt) — each
/// attribute's `Random.Range(startMin, startMax)`, unpinned (a replay pins the rolls that differ:
/// `combat::pins`).
/// port: PlayerMetabolism.MarkNeedsFullSnapshot
#[crate::probe::hit]
pub fn reset(world: &mut World, e: Entity) {
    let ranges = get_mut(world, e).all_mut().map(|a| (a.start_min, a.start_max));
    let rolls = ranges.map(|(lo, hi)| crate::rand::unpinned_range(world, "MetabolismAttribute.Reset", lo, hi));
    let mut m = get_mut(world, e);
    m.reset();
    for (a, v) in m.all_mut().into_iter().zip(rolls) {
        a.value = v.mono_clamp(a.min, a.max);
    }
    m.needs_full_snapshot = true;
}

/// [`reset`]'s metabolism of an NPC, which has no component of its own (`npc::player_data`).
pub fn reset_rolls(world: &mut World) -> Metabolism {
    let mut m = Metabolism::default();
    m.reset();
    for a in m.all_mut() {
        let v = crate::rand::unpinned_range(world, "MetabolismAttribute.Reset", a.start_min, a.start_max);
        a.value = v.mono_clamp(a.min, a.max);
    }
    m
}

/// port: PlayerMetabolism.Load — a full message (`changed_mask` 0) sets every value, a delta
/// only its masked ones; `health` goes to the player. For the save path (`.sav` players).
#[crate::probe::hit]
pub fn load(world: &mut World, e: Entity, s: &ProtoMetabolism) {
    let mask = s.changed_mask;
    let on = |bit: u32| mask == 0 || mask & bit != 0;
    {
        let mut guard = get_mut(world, e);
        let m: &mut Metabolism = &mut guard;
        let fields: [(u32, &mut Attribute, f32); 13] = [
            (0x1, &mut m.calories, s.calories),
            (0x2, &mut m.hydration, s.hydration),
            (0x4, &mut m.heartrate, s.heartrate),
            (0x8, &mut m.temperature, s.temperature),
            (0x10, &mut m.radiation_level, s.radiation_level),
            (0x20, &mut m.radiation_poison, s.radiation_poisoning),
            (0x40, &mut m.wetness, s.wetness),
            (0x80, &mut m.oxygen, s.oxygen),
            (0x100, &mut m.bleeding, s.bleeding),
            (0x200, &mut m.comfort, s.comfort),
            (0x400, &mut m.poison, s.poison),
            (0x800, &mut m.pending_health, s.pending_health),
            (0, &mut m.dirtyness, s.dirtyness),
        ];
        for (bit, a, v) in fields {
            if (bit == 0 && mask == 0) || (bit != 0 && on(bit)) {
                a.value = v;
            }
        }
    }
    if on(0x1000)
        && let Some(mut p) = world.get_mut::<crate::entity::player::Player>(e)
    {
        p.health = s.health;
    }
}
