//! `Beehive` (Beehive.cs) and `NucleusGrading.XpToGrade`: nucleus check, hive start/stop, the
//! temperature/rain/outside qualifiers behind `TimeCachedValue`s, growth and honeycomb. Breadth
//! pass: unwired; the hive's inventory slot 0 is a [`NucleusSlot`] view, engine calls are [`BeeEffect`]s.

// Negated float compares keep vanilla's NaN branches.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use rsf_farm::cache::TimeCached;
use rsf_farm::rng::UnityRandom;
use rsf_physics::{Vec3, v3};
use rsf_proto::generated::protobuf::Beehive as ProtoBeehive;

use crate::base::flags::{ON, RESERVED12, RESERVED13, RESERVED14};

/// `Beehive.HasNucleus` / `HasBees` / `AngryBees`.
pub const HAS_NUCLEUS: i32 = RESERVED12;
pub const HAS_BEES: i32 = RESERVED13;
pub const ANGRY_BEES: i32 = RESERVED14;
/// `Beehive.updateHiveInterval` / `updateHiveStatsInterval` (server vars).
pub const UPDATE_HIVE_INTERVAL: f32 = 120.0;
pub const UPDATE_HIVE_STATS_INTERVAL: f32 = 120.0;
/// `Beehive.xpIncreasePerHoneycomb`.
pub const XP_INCREASE_PER_HONEYCOMB: i32 = 2;

/// `NucleusGrading.NucleusGrade`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NucleusGrade {
    Grade3,
    Grade2,
    Grade1,
}

/// port: NucleusGrading.XpToGrade — thresholds 600 (Grade1), 200 (Grade2).
#[crate::probe::hit]
pub fn xp_to_grade(xp: f32) -> NucleusGrade {
    if xp >= 600.0 {
        NucleusGrade::Grade1
    } else if xp >= 200.0 {
        NucleusGrade::Grade2
    } else {
        NucleusGrade::Grade3
    }
}

/// The hive's methods it invokes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BeeInvoke {
    HiveUpdateTick,
    UpdateGrowthRate,
    GenerateHoneyComb,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BeeEffect {
    InvokeRepeating { what: BeeInvoke, delay: f32, repeat: f32 },
    CancelInvoke(BeeInvoke),
    SendNetworkUpdate,
    /// `SetNucleusData(slot 0, xp)`: a fresh `InstanceData { dataInt = xp }`.
    SetNucleusData(i32),
}

/// Inventory slot 0 as the hive reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NucleusSlot {
    /// `info.GetComponent<ItemModBeehiveNucleus>() != null`.
    pub is_nucleus: bool,
    /// `instanceData`: (dataInt, dataFloat).
    pub instance_data: Option<(i32, f32)>,
}

/// `Beehive`'s server fields.
#[derive(Debug, Clone, PartialEq)]
pub struct BeehiveState {
    pub flags: i32,
    pub growth_rate: f32,
    pub bee_sting_time: f32,
    pub has_nucleus: bool,
    pub create_new_comb_accumulator: f32,
    pub honey_comb_production_multiplier: f32,
    /// `TimeSince timeSinceAngryBees`'s stored `Time.time`.
    pub time_since_angry_bees: f32,
    pub temperature_exposure: Option<TimeCached>,
    pub humidity_exposure: Option<TimeCached>,
    /// `TimeCachedValue<bool>`: the bool lives in `cached` (0 / 1).
    pub outside_check: Option<TimeCached>,
    pub server_humidity: f32,
    pub server_temperature: f32,
    pub server_outside: bool,
    pub invoking_growth: bool,
    pub invoking_honeycomb: bool,
}

impl Default for BeehiveState {
    fn default() -> Self {
        Self {
            flags: 0,
            growth_rate: 0.05,
            bee_sting_time: 2.0,
            has_nucleus: false,
            create_new_comb_accumulator: 0.0,
            honey_comb_production_multiplier: 2.0,
            time_since_angry_bees: 0.0,
            temperature_exposure: None,
            humidity_exposure: None,
            outside_check: None,
            server_humidity: 0.0,
            server_temperature: 0.0,
            server_outside: false,
            invoking_growth: false,
            invoking_honeycomb: false,
        }
    }
}

/// The engine reads behind the qualifiers.
pub struct BeeSenses<'a> {
    /// `Climate.GetTemperature(position)`.
    pub climate_temperature: f32,
    /// `GrowableEntity.CalculateArtificialTemperature(transform)`.
    pub artificial_temperature: f32,
    /// `NpcFireManager.GetFiresAround(position, 2)` count.
    pub fires_around: usize,
    /// `BaseEntity.IsOutside()`.
    pub is_outside: bool,
    /// `Climate.GetRain(position)`.
    pub rain: f32,
    /// `SocketMod_Inside.IsOutside(pos, identity, dirs)`.
    pub inside_mod_is_outside: &'a dyn Fn(Vec3, &[Vec3]) -> bool,
    pub position: Vec3,
}

/// `Beehive.outsideLookupDirs` (unit axes: `normalized` is exact on them).
pub const OUTSIDE_LOOKUP_DIRS: [Vec3; 5] =
    [v3(0.0, 1.0, 0.0), v3(1.0, 0.0, 0.0), v3(0.0, 0.0, 1.0), v3(-1.0, 0.0, 0.0), v3(0.0, 0.0, -1.0)];

/// One `FlagsUpdateScope.Set` with `SendNetworkUpdate` mode: an update when the flags changed.
/// TODO(exact): the scope's dispose also runs `OnFlagsChanged` (caller's).
fn scope_set(s: &mut BeehiveState, flag: i32, on: bool, out: &mut Vec<BeeEffect>) {
    let old = s.flags;
    s.flags = if on { s.flags | flag } else { s.flags & !flag };
    if s.flags != old {
        out.push(BeeEffect::SendNetworkUpdate);
    }
}

/// port: Beehive.IsOutsideAccurate — from `position + up * 0.2`.
#[crate::probe::hit]
pub fn is_outside_accurate(senses: &BeeSenses) -> bool {
    let p = senses.position + v3(0.0, 1.0, 0.0) * 0.2;
    (senses.inside_mod_is_outside)(p, &OUTSIDE_LOOKUP_DIRS)
}

/// port: Beehive.CalculateRain
#[crate::probe::hit]
pub fn calculate_rain(senses: &BeeSenses) -> f32 {
    if senses.fires_around > 0 || !senses.is_outside {
        return 0.0;
    }
    senses.rain
}

/// port: Beehive.CalculateTemperature
#[crate::probe::hit]
pub fn calculate_temperature(senses: &BeeSenses) -> f32 {
    let temperature = senses.climate_temperature;
    let num = senses.artificial_temperature;
    let heated = num >= 10.0;
    let cold = temperature < 10.0;
    let cool = temperature < 16.0 && !cold;
    if heated {
        if cool {
            return 20.0;
        }
        if cold {
            return 16.0;
        }
    }
    temperature + num
}

/// `TimeCachedValue.Get`: refresh (one draw, then the update) when due.
fn cached_get(c: &mut TimeCached, force: bool, now: f32, rng: &mut UnityRandom, update: impl FnOnce() -> f32) -> f32 {
    if c.due(now, force) {
        c.begin_refresh(now, rng);
        c.cached = update();
    }
    c.cached
}

/// port: Beehive.CalculateQualifiers — humidity, temperature, then outside (each a cooldown draw when due).
#[crate::probe::hit]
pub fn calculate_qualifiers(s: &mut BeehiveState, force: bool, now: f32, rng: &mut UnityRandom, senses: &BeeSenses) {
    let new = || TimeCached::new(UPDATE_HIVE_STATS_INTERVAL, 5.0);
    let t = s.temperature_exposure.get_or_insert_with(new);
    let mut t = *t;
    let mut o = *s.outside_check.get_or_insert_with(new);
    let mut h = *s.humidity_exposure.get_or_insert_with(new);
    s.server_humidity = cached_get(&mut h, force, now, rng, || calculate_rain(senses));
    s.server_temperature = cached_get(&mut t, force, now, rng, || calculate_temperature(senses));
    s.server_outside = cached_get(&mut o, force, now, rng, || f32::from(u8::from(is_outside_accurate(senses)))) != 0.0;
    s.temperature_exposure = Some(t);
    s.outside_check = Some(o);
    s.humidity_exposure = Some(h);
}

/// port: Beehive.ServerInit — after `StorageContainer.ServerInit`.
#[crate::probe::hit]
pub fn server_init(s: &mut BeehiveState, slot: Option<NucleusSlot>, now: f32, rng: &mut UnityRandom, senses: &BeeSenses) -> Vec<BeeEffect> {
    calculate_qualifiers(s, true, now, rng, senses);
    let mut out = check_nucleus(s, Some(slot), now, rng, senses);
    out.push(BeeEffect::InvokeRepeating { what: BeeInvoke::HiveUpdateTick, delay: 0.0, repeat: 1.0 });
    out
}

/// port: Beehive.HiveUpdateTick — calm the bees `beeStingTime` after the last theft.
#[crate::probe::hit]
pub fn hive_update_tick(s: &mut BeehiveState, now: f32) -> Vec<BeeEffect> {
    let mut out = Vec::new();
    if now - s.time_since_angry_bees > s.bee_sting_time {
        scope_set(s, ANGRY_BEES, false, &mut out);
    }
    out
}

/// port: Beehive.CheckNucleus — `slot` None = no inventory (nothing happens), `Some(None)` = empty slot 0.
#[crate::probe::hit]
pub fn check_nucleus(
    s: &mut BeehiveState,
    slot: Option<Option<NucleusSlot>>,
    now: f32,
    rng: &mut UnityRandom,
    senses: &BeeSenses,
) -> Vec<BeeEffect> {
    let mut out = Vec::new();
    let Some(slot) = slot else { return out };
    match slot {
        Some(item) => {
            s.has_nucleus = item.is_nucleus;
            if item.instance_data.is_none_or(|(i, f)| i == 0 && f == 0.0) {
                out.push(BeeEffect::SetNucleusData(0));
            }
            s.create_new_comb_accumulator = 0.0;
        }
        None => s.has_nucleus = false,
    }
    let has = s.has_nucleus;
    scope_set(s, HAS_NUCLEUS, has, &mut out);
    if has {
        out.extend(start_hive(s, now, rng, senses));
    } else {
        out.extend(stop_hive(s));
    }
    out
}

/// port: Beehive.StartHive
#[crate::probe::hit]
pub fn start_hive(s: &mut BeehiveState, now: f32, rng: &mut UnityRandom, senses: &BeeSenses) -> Vec<BeeEffect> {
    let mut out = Vec::new();
    if !s.invoking_growth {
        s.invoking_growth = true;
        out.push(BeeEffect::InvokeRepeating { what: BeeInvoke::UpdateGrowthRate, delay: 0.0, repeat: UPDATE_HIVE_INTERVAL });
    }
    if !s.invoking_honeycomb {
        s.invoking_honeycomb = true;
        out.push(BeeEffect::InvokeRepeating {
            what: BeeInvoke::GenerateHoneyComb,
            delay: UPDATE_HIVE_INTERVAL,
            repeat: UPDATE_HIVE_INTERVAL,
        });
    }
    scope_set(s, ON, true, &mut out);
    calculate_qualifiers(s, true, now, rng, senses);
    out.push(BeeEffect::SendNetworkUpdate);
    out
}

/// port: Beehive.StopHive
#[crate::probe::hit]
pub fn stop_hive(s: &mut BeehiveState) -> Vec<BeeEffect> {
    let mut out = Vec::new();
    if s.invoking_growth {
        s.invoking_growth = false;
        out.push(BeeEffect::CancelInvoke(BeeInvoke::UpdateGrowthRate));
    }
    if s.invoking_honeycomb {
        s.invoking_honeycomb = false;
        out.push(BeeEffect::CancelInvoke(BeeInvoke::GenerateHoneyComb));
    }
    s.flags &= !ON;
    out.push(BeeEffect::SendNetworkUpdate);
    out
}

/// port: Beehive.UpdateGrowthRate — `slot_xp` = slot 0's `instanceData.dataInt`.
#[crate::probe::hit]
pub fn update_growth_rate(
    s: &mut BeehiveState,
    slot_xp: Option<i32>,
    now: f32,
    rng: &mut UnityRandom,
    senses: &BeeSenses,
) -> Vec<BeeEffect> {
    calculate_qualifiers(s, false, now, rng, senses);
    let num = s.server_temperature;
    s.growth_rate = if num < 28.0 {
        if num < 10.0 {
            0.010_000_001
        } else if !(num < 16.0) {
            0.1
        } else {
            0.05
        }
    } else if !(num < 40.0) {
        0.010_000_001
    } else {
        0.05
    };
    if let Some(xp) = slot_xp {
        match xp_to_grade(xp as f32) {
            NucleusGrade::Grade2 => s.growth_rate = (f64::from(s.growth_rate) * 2.0) as f32,
            NucleusGrade::Grade1 => s.growth_rate = (f64::from(s.growth_rate) * 3.0) as f32,
            NucleusGrade::Grade3 => {}
        }
    }
    if s.server_humidity >= 0.5 {
        s.growth_rate = (f64::from(s.growth_rate) * 0.5) as f32;
    }
    if !s.server_outside {
        s.growth_rate = 0.0;
    }
    vec![BeeEffect::SendNetworkUpdate]
}

/// What `GenerateHoneyComb` asks of the inventory after the flag update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoneyComb {
    /// The accumulator hasn't reached 1.
    NotYet,
    /// Create one honeycomb and `MoveToContainer`; on failure `StopHive` then drop it.
    Create { nucleus_xp: Option<i32> },
}

/// port: Beehive.GenerateHoneyComb — `honeycombs` = the inventory's honeycomb amount, `slot_xp` as
/// [`update_growth_rate`]; the new xp (when not Grade1) is `Create`'s `nucleus_xp`.
#[crate::probe::hit]
pub fn generate_honey_comb(s: &mut BeehiveState, honeycombs: i32, slot_xp: Option<i32>, out: &mut Vec<BeeEffect>) -> HoneyComb {
    let num = honeycombs as f32;
    let bees = num > 0.0 && s.has_nucleus;
    scope_set(s, HAS_BEES, bees, out);
    s.create_new_comb_accumulator =
        (f64::from(s.create_new_comb_accumulator) + f64::from(s.growth_rate) * f64::from(s.honey_comb_production_multiplier)) as f32;
    if !(s.create_new_comb_accumulator >= 1.0) {
        return HoneyComb::NotYet;
    }
    s.create_new_comb_accumulator = 0.0;
    let mut nucleus_xp = None;
    if s.has_nucleus
        && let Some(xp) = slot_xp
        && xp_to_grade(xp as f32) != NucleusGrade::Grade1
    {
        let xp = xp + XP_INCREASE_PER_HONEYCOMB;
        out.push(BeeEffect::SetNucleusData(xp));
        nucleus_xp = Some(xp);
    }
    HoneyComb::Create { nucleus_xp }
}

/// port: Beehive.Save — progress always; the qualifiers only off disk.
#[crate::probe::hit]
pub fn save(s: &BeehiveState, for_disk: bool) -> ProtoBeehive {
    let mut m = ProtoBeehive { current_progress: s.create_new_comb_accumulator, ..Default::default() };
    if !for_disk {
        m.temperature = s.server_temperature;
        m.inside = s.server_outside;
        m.humidity = s.server_humidity;
    }
    m
}

/// port: Beehive.Load — server, from disk.
#[crate::probe::hit]
pub fn load(s: &mut BeehiveState, from_disk: bool, msg: Option<&ProtoBeehive>) {
    if let Some(m) = msg.filter(|_| from_disk) {
        s.create_new_comb_accumulator = m.current_progress;
    }
}

/// The angry-bees start of `Beehive.OnItemAddedOrRemoved`: a honeycomb taken by a live, non-NPC
/// `LastLootedBy` player.
pub fn anger(s: &mut BeehiveState, now: f32) {
    s.time_since_angry_bees = now;
    s.flags |= ANGRY_BEES;
}
