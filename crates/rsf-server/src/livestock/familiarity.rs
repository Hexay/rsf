//! `LivestockAnimal`'s familiarity: whom it knows and for how long (`acquaintances`, saved),
//! credited while a player stands near and forgotten on the needs queue. The credit is the
//! senses' (`OnPlayerSensed`): a livestock FSM's sense tick credits it (`brain::livestock`
//! senses.rs; `rsf.livestock.live`), else replays pin each one (`rsf.pins` `clock_ticks`
//! `herd_familiar`, tools/tap HerdTap). `TimeSince`s are `Time.time` stamps (ticks' `tt`).

use bevy_ecs::prelude::*;
use rsf_ai::livestock::Convars;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, LivestockAcquaintance};

use super::husbandry::trust;
use crate::clocks::pins::Tick;
use crate::entity::saved::Restored;
use crate::gather::pins::SpawnPins;
use crate::math::mathf;

const MAX_ACQUAINTANCES: usize = 8;
const PROBATION_TIMEOUT: f32 = 60.0;
/// `TrustedNearbyTimeout`: `SenseComponent.maxRefreshIntervalSeconds` × 2.
const TRUSTED_NEARBY_TIMEOUT: f32 = 2.0;
/// `IsLeadable`'s flag (Reserved16).
const LEADABLE: i32 = 0x1000_0000;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Acquaintance {
    user: u64,
    seconds: f32,
    /// `sinceCredited`'s stamp.
    credited: f32,
}

#[derive(Component, Debug, Clone)]
pub struct Familiarity {
    slots: Option<[Acquaintance; MAX_ACQUAINTANCES]>,
    probation: Acquaintance,
    probation_credited: f32,
    /// What the save cache holds, when a pinned `herd_pose` build made one.
    cached: Option<Vec<LivestockAcquaintance>>,
}

/// `TimeSince = v` at `now`, as a stamp; read back with `now - stamp`.
fn since(now: f32, v: f32) -> f32 {
    now - v
}

impl Familiarity {
    /// port: Rust.Ai.Gen2.LivestockAnimal.InitFamiliarity (the acquaintances).
    /// port: Rust.Ai.Gen2.LivestockAnimal.LoadFamiliarity
    #[crate::probe::hit]
    pub fn loaded(saved: &[LivestockAcquaintance]) -> Self {
        let slots = (!saved.is_empty()).then(|| {
            let mut s = [Acquaintance::default(); MAX_ACQUAINTANCES];
            for (slot, a) in s.iter_mut().zip(saved) {
                *slot = Acquaintance { user: a.user_id, seconds: a.seconds, credited: 0.0 };
            }
            s
        });
        Self { slots, probation: Acquaintance::default(), probation_credited: since(0.0, f32::MAX), cached: None }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.AnyAcquaintanceAt
    #[crate::probe::hit]
    pub fn any_at(&self, seconds: f32) -> bool {
        self.slots.iter().flatten().any(|a| a.user != 0 && a.seconds >= seconds)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.CreditFamiliarity
    #[crate::probe::hit]
    pub fn credit(&mut self, now: f32, user: u64, seconds: f32, max_trust: f32) {
        if user == 0 || mathf::approximately(seconds, 0.0) {
            return;
        }
        let slots = self.slots.get_or_insert([Acquaintance::default(); MAX_ACQUAINTANCES]);
        let mut free = None;
        let mut weakest = 0;
        for i in 0..slots.len() {
            if slots[i].user == user {
                slots[i].seconds = mathf::clamp(slots[i].seconds + seconds, 0.0, max_trust);
                if seconds > 0.0 {
                    slots[i].credited = now;
                }
                return;
            }
            if slots[i].user == 0 {
                free.get_or_insert(i);
            } else if slots[i].seconds < slots[weakest].seconds {
                weakest = i;
            }
        }
        if seconds < 0.0 {
            return;
        }
        if let Some(i) = free {
            slots[i] = Acquaintance { user, seconds: mathf::min(seconds, max_trust), credited: now };
            return;
        }
        if self.probation.user != user {
            if self.probation.user != 0 && now - self.probation_credited < PROBATION_TIMEOUT {
                return;
            }
            self.probation = Acquaintance { user, ..Default::default() };
        }
        self.probation_credited = now;
        self.probation.seconds = mathf::min(self.probation.seconds + seconds, max_trust);
        if self.probation.seconds > slots[weakest].seconds {
            slots[weakest] = Acquaintance { credited: now, ..self.probation };
            self.probation = Acquaintance::default();
            self.probation_credited = since(now, f32::MAX);
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.TickFamiliarity — `elapsed` is `lastFamiliarityTick`, reset with
    /// `lastNeedsTick` in the same job: the needs tick's dt. Whether any acquaintance decayed.
    #[crate::probe::hit]
    pub fn tick(&mut self, now: f32, elapsed: f32, cv: &Convars) -> bool {
        let (scale, max_trust) = (cv.familiarity_forget_scale, cv.max_trust);
        let Some(slots) = self.slots.as_mut().filter(|_| elapsed > 0.0 && scale > 0.0) else { return false };
        let forget = elapsed / scale;
        let mut decayed = false;
        for a in slots.iter_mut() {
            if a.user != 0 && a.seconds < max_trust && now - a.credited > TRUSTED_NEARBY_TIMEOUT {
                a.seconds -= forget;
                decayed = true;
                if a.seconds <= 0.0 {
                    *a = Acquaintance::default();
                }
            }
        }
        let p = &mut self.probation;
        if p.user != 0 && p.seconds < max_trust && now - self.probation_credited > TRUSTED_NEARBY_TIMEOUT {
            p.seconds -= forget;
            if p.seconds <= 0.0 {
                *p = Acquaintance::default();
                self.probation_credited = since(now, f32::MAX);
            }
        }
        decayed
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.SaveFamiliarity (the acquaintances).
    #[crate::probe::hit]
    pub fn saved(&self) -> Vec<LivestockAcquaintance> {
        let live = self.slots.iter().flatten().filter(|a| a.user != 0);
        live.map(|a| LivestockAcquaintance { user_id: a.user, seconds: a.seconds }).collect()
    }

    /// `probation.userId`, `.seconds`, `.sinceCredited` and `probationCredited` (stamps).
    pub(super) fn probation_mut(&mut self) -> (&mut u64, &mut f32, &mut f32, &mut f32) {
        let p = &mut self.probation;
        (&mut p.user, &mut p.seconds, &mut p.credited, &mut self.probation_credited)
    }

    /// The `acquaintances` array as rsf-ai's owner reads it (TrustOf and friends).
    pub fn mirror(&self) -> Option<Vec<rsf_ai::livestock::Acquaintance>> {
        let slots = self.slots.as_ref()?;
        Some(slots.iter().map(|a| rsf_ai::livestock::Acquaintance { user_id: a.user, seconds: a.seconds }).collect())
    }
}

/// `e`'s acquaintances now: as credited, else as loaded.
pub fn acquaintances(world: &World, e: Entity) -> Vec<LivestockAcquaintance> {
    if let Some(f) = world.get::<Familiarity>(e) {
        return f.saved();
    }
    world.get::<Restored>(e).and_then(|r| r.0.livestock_animal.as_deref()).map(|l| l.acquaintances.clone()).unwrap_or_default()
}

pub(super) fn state(world: &mut World, e: Entity) -> Option<Mut<'_, Familiarity>> {
    if world.get::<Familiarity>(e).is_none() {
        let saved = world.get::<Restored>(e).and_then(|r| r.0.livestock_animal.as_deref()).map(|l| l.acquaintances.clone());
        world.entity_mut(e).insert(Familiarity::loaded(&saved.unwrap_or_default()));
    }
    world.get_mut::<Familiarity>(e)
}

/// port: Rust.Ai.Gen2.LivestockAnimal.RefreshHusbandryClocks — the `IsLeadable` flag; leadable, `age::on_leadable`
/// (`now`: the caller's `Time.time`).
#[crate::probe::hit]
fn refresh_husbandry_clocks(world: &mut World, e: Entity, now: f32) {
    let leadable = world.get::<Familiarity>(e).is_some_and(|f| f.any_at(trust(world)[2]));
    if crate::base::flags::has(world, e, LEADABLE) != leadable {
        super::herd::set_networked_flag(world, e, LEADABLE, leadable);
    }
    if leadable {
        super::age::on_leadable(world, e, now);
    }
}

/// port: Rust.Ai.Gen2.LivestockAnimal.CopyAcquaintancesTo — `to`'s acquaintances become a copy of `from`'s 8
/// (none: nothing happens), then `to`'s RefreshHusbandryClocks at `now`.
#[crate::probe::hit]
pub(super) fn copy_acquaintances_to(world: &mut World, from: Entity, to: Entity, now: f32) {
    let slots = match world.get::<Familiarity>(from) {
        Some(f) => f.slots,
        None => Familiarity::loaded(&acquaintances(world, from)).slots,
    };
    let Some(slots) = slots else { return };
    if let Some(mut f) = state(world, to) {
        f.slots = Some(slots);
    }
    refresh_husbandry_clocks(world, to, now);
}

/// port: Rust.Ai.Gen2.LivestockAnimal.AddFamiliarity — CreditFamiliarity, then RefreshHusbandryClocks (the
/// Analytics call is not ported).
#[crate::probe::hit]
pub fn add_familiarity(world: &mut World, e: Entity, user_id: u64, seconds: f32) {
    let now = crate::clocks::vanilla::time(world) as f32;
    add_at(world, e, user_id, seconds, now);
}

/// [`add_familiarity`] at `Time.time` `now`.
pub fn add_at(world: &mut World, e: Entity, user: u64, seconds: f32, now: f32) {
    let max_trust = trust(world)[3];
    if let Some(mut f) = state(world, e) {
        f.credit(now, user, seconds, max_trust);
    }
    refresh_husbandry_clocks(world, e, now);
}

/// Pinned AddFamiliarity: the senses' credit (`other` = the player, `dt` = the seconds) at
/// vanilla's `Time.time` `at`.
pub fn add_pinned(world: &mut World, id: u64, at: f32, tick: &Tick) {
    let Some(e) = crate::entity::id_pins::pinned_entity(world, id) else { return };
    let (Some(user), Some(seconds)) = (tick.other, tick.dt()) else { return };
    add_at(world, e, user, seconds, at);
}

/// `e`'s familiarity as the world holds it (not yet credited: as loaded).
pub fn current(world: &World, e: Entity) -> Familiarity {
    world.get::<Familiarity>(e).cloned().unwrap_or_else(|| Familiarity::loaded(&acquaintances(world, e)))
}

/// The needs queue's `TickFamiliarity` (a live animal) at `at`, `dt` after its last.
pub fn tick(world: &mut World, e: Entity, at: f32, dt: f32) {
    if world.get::<Familiarity>(e).is_none() && world.get::<Restored>(e).and_then(|r| r.0.livestock_animal.as_deref()).is_none_or(|l| l.acquaintances.is_empty()) {
        return;
    }
    let cv = super::convars::of(world);
    if state(world, e).is_some_and(|mut f| f.tick(at, dt, &cv)) {
        refresh_husbandry_clocks(world, e, at);
    }
}

/// Pinned: vanilla built `id`'s save cache now (`save_pose`): its acquaintances as of now.
pub fn cache(world: &mut World, id: u64) {
    let Some(e) = crate::entity::id_pins::pinned_entity(world, id) else { return };
    if let Some(mut f) = world.get_mut::<Familiarity>(e) {
        f.cached = Some(f.saved());
    }
}

/// The disk record's acquaintances (`persist::disk::finish`): the save cache's when the capture
/// records cache builds (none built: the loaded record's), else the current ones.
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    let (Some(f), Some(l)) = (world.get::<Familiarity>(e), msg.livestock_animal.as_deref_mut()) else { return };
    let builds = world.get_resource::<SpawnPins>().is_some_and(|p| !p.clocks.cached_poses.is_empty());
    match (&f.cached, builds) {
        (Some(c), _) => l.acquaintances.clone_from(c),
        (None, false) => l.acquaintances = f.saved(),
        (None, true) => {}
    }
}
