//! `PlayerModifiers` (`BaseModifiers<BasePlayer>`): timed buffs from teas, darts and
//! interactions — their totals per type, the per-type carried variables (gather yields' fractions),
//! the 1 s tick that expires them (`tick`), and `Save`/`Load` (`save`). Vanilla's bookkeeping
//! quirks are kept: `AdjustSourceCount` only ever adds, and `Remove` leaves a type's total as it
//! was while another modifier of that type is left. Consumers: `gather` (yields),
//! `item_mod` (teas), `metabolism`. TODO clotting, radiation (exposure) resistance, darts, snake hazards,
//! siege/horse interactions.

pub mod save;
pub mod tick;

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;

pub use crate::truth::modifier_defs::{ModifierDef, Source, Type};
pub use save::{load, save};
pub use tick::{reset_ticking, update_modifiers};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Modifier {
    pub kind: i32,
    pub source: i32,
    pub value: f32,
    pub duration: f32,
    pub time_remaining: f64,
}

#[derive(Component, Debug, Clone, Default)]
pub struct PlayerModifiers {
    pub all: Vec<Modifier>,
    total: BTreeMap<i32, f32>,
    variables: BTreeMap<i32, f32>,
    source_counts: BTreeMap<i32, i32>,
    dirty: bool,
    time_since_last_tick: f64,
    last_tick_time: f64,
}

/// `PlayerModifiers.Limits` per type: the value clamp and per-source `MaxApplications`.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeLimits {
    pub kind: i32,
    pub min: f32,
    pub max: f32,
    /// `(source, MaxApplications)`.
    pub max_applications: &'static [(i32, i32)],
}

/// The player prefab's `Limits`, from build 26139947's bundles (`rsf-assets-scan --prefab
/// assets/prefabs/player/player.prefab --fields 4000`; not in the truth dump).
pub const LIMITS: &[TypeLimits] = &[
    TypeLimits { kind: Type::RADIATION, min: 0.0, max: 30.0, max_applications: &[(Source::DART, 3)] },
    TypeLimits { kind: Type::MOVE_SPEED, min: -0.7, max: 1.0, max_applications: &[] },
    TypeLimits { kind: Type::OBSCURE_VISION, min: 0.0, max: 1.0, max_applications: &[(Source::DART, 1)] },
];

fn limits_of(kind: i32) -> Option<&'static TypeLimits> {
    LIMITS.iter().find(|l| l.kind == kind)
}

/// port: BaseModifiers.IsModifierCompatibleWithDigestionBoost — the yields.
#[crate::probe::hit]
pub fn digestion_compatible(kind: i32) -> bool {
    matches!(kind, Type::WOOD_YIELD | Type::ORE_YIELD | Type::SCRAP_YIELD | Type::HARVESTING)
}

fn horse_type(kind: i32) -> bool {
    matches!(kind, Type::HORSE_GALLOP_SPEED | Type::HORSE_DUNG_PRODUCTION_BOOST)
}

impl PlayerModifiers {
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    /// port: BaseModifiers.GetValue — the type's total (else `default`), times the digestion
    /// boost for the yields.
    #[crate::probe::hit]
    pub fn get_value(&self, kind: i32, default: f32) -> f32 {
        let boost = if digestion_compatible(kind) { self.get_value(Type::DIGESTION_BOOST, 1.0) } else { 1.0 };
        self.total.get(&kind).copied().unwrap_or(default) * boost
    }

    pub fn get_variable_value(&self, kind: i32, default: f32) -> f32 {
        self.variables.get(&kind).copied().unwrap_or(default)
    }

    pub fn set_variable_value(&mut self, kind: i32, v: f32) {
        self.variables.insert(kind, v);
    }

    pub fn source_count(&self, source: i32) -> i32 {
        self.source_counts.get(&source).copied().unwrap_or(0)
    }

    /// port: BaseModifiers.Add(List<ModifierDefintion>,float,float) — `PlayerModifiers.IsCompatible` skips
    /// the horse-only types.
    #[crate::probe::hit]
    pub fn add_defs(&mut self, defs: &[ModifierDef], effect_scale: f32, duration_scale: f32, god: bool) {
        self.add_compatible(defs, (effect_scale, duration_scale), god, |kind| !horse_type(kind));
    }

    /// [`Self::add_defs`] of `HorseModifiers`: only the horse's types.
    pub fn add_horse_defs(&mut self, defs: &[ModifierDef]) {
        self.add_compatible(defs, (1.0, 1.0), false, horse_type);
    }

    fn add_compatible(&mut self, defs: &[ModifierDef], (effect_scale, duration_scale): (f32, f32), god: bool, compatible: fn(i32) -> bool) {
        for d in defs.iter().filter(|d| compatible(d.kind)) {
            let duration = d.duration * duration_scale;
            let m = Modifier {
                kind: d.kind,
                source: d.source,
                value: d.value * effect_scale,
                duration,
                time_remaining: f64::from(duration),
            };
            self.add(m, god);
        }
    }

    /// port: BaseModifiers.Add(Modifier) — at the type/source's `MaxApplications` the shortest
    /// lived one makes room; `god` refuses negative ones (`CanAdd`).
    #[crate::probe::hit]
    pub fn add(&mut self, m: Modifier, god: bool) {
        if god && Source::negative(m.source) {
            return;
        }
        let max = max_count(&m);
        let active = self.all.iter().filter(|x| x.kind == m.kind && x.source == m.source).count();
        if active as i64 >= i64::from(max) {
            let shortest = self
                .all
                .iter()
                .enumerate()
                .filter(|(_, x)| x.kind == m.kind && x.source == m.source)
                .fold(None::<(usize, f64)>, |best, (i, x)| match best {
                    Some((_, t)) if x.time_remaining >= t => best,
                    _ => Some((i, x.time_remaining)),
                });
            let Some((i, _)) = shortest else { return };
            self.remove(i);
        }
        self.all.push(m);
        if m.kind != Type::DIGESTION_BOOST_TIME_MOD {
            *self.source_counts.entry(m.source).or_default() += 1;
        }
        let total = self.total.get(&m.kind).map_or(m.value, |t| t + m.value);
        let total = match limits_of(m.kind) {
            Some(l) => crate::math::mathf::clamp(total, l.min, l.max),
            None => total,
        };
        self.total.insert(m.kind, total);
        self.dirty = true;
    }

    /// port: BaseModifiers.Remove — the type's total goes only with its last modifier.
    #[crate::probe::hit]
    fn remove(&mut self, i: usize) {
        let m = self.all.remove(i);
        *self.source_counts.entry(m.source).or_default() += 1;
        if !self.all.iter().any(|x| x.kind == m.kind) {
            self.total.remove(&m.kind);
        }
        self.dirty = true;
    }

    /// What `SendChangesToClient` leaves: not dirty.
    pub fn mark_sent(&mut self) {
        self.dirty = false;
    }

    /// port: BaseModifiers.RemoveAll
    #[crate::probe::hit]
    pub fn remove_all(&mut self) {
        self.all.clear();
        self.total.clear();
        self.source_counts.clear();
        self.dirty = true;
    }

    /// port: BaseModifiers.RemoveFromSource
    #[crate::probe::hit]
    pub fn remove_from_source(&mut self, source: i32) {
        for i in (0..self.all.len()).rev() {
            if self.all[i].source == source {
                self.remove(i);
            }
        }
    }

    /// port: BaseModifiers.SetValue — a source's modifier added again with another value; nothing without one.
    #[crate::probe::hit]
    pub fn set_value(&mut self, source: i32, kind: i32, value: f32, god: bool) {
        if let Some(m) = self.all.iter().find(|m| m.source == source && m.kind == kind).copied() {
            self.add(Modifier { value, ..m }, god);
        }
    }

    /// port: BaseModifiers.RemoveAllExceptFromSource
    #[crate::probe::hit]
    pub fn remove_all_except_from_source(&mut self, source: i32) {
        for i in (0..self.all.len()).rev() {
            if self.all[i].source != source {
                self.remove(i);
            }
        }
    }
}

/// port: PlayerModifiers.GetMaxModifierCount — the limit's `MaxApplications`, else one per
/// tea, interaction or syringe.
#[crate::probe::hit]
fn max_count(m: &Modifier) -> i32 {
    let limit = limits_of(m.kind)
        .and_then(|l| l.max_applications.iter().find(|(s, _)| *s == m.source))
        .map(|&(_, n)| n);
    limit.unwrap_or(match m.source {
        Source::TEA | Source::INTERACTION | Source::MEDICAL_SYRINGE => 1,
        _ => i32::MAX,
    })
}

pub fn get(world: &World, player: Entity) -> Option<&PlayerModifiers> {
    world.get::<PlayerModifiers>(player)
}

/// `player.modifiers`, created on first use as `modifiers.ServerInit` leaves them: ticking from
/// now, empty and dirty (the first `ServerUpdate` sends the empty list).
pub fn get_mut(world: &mut World, player: Entity) -> Mut<'_, PlayerModifiers> {
    let now = f64::from(world.resource::<crate::sim::SimTime>().seconds());
    let mut ent = world.entity_mut(player);
    ent.insert_if_new(PlayerModifiers { last_tick_time: now, dirty: true, ..Default::default() });
    ent.into_mut::<PlayerModifiers>().unwrap_or_else(|| unreachable!("inserted if new"))
}

/// port: ItemModConsume.DoAction's `player.modifiers.Add(consumable.modifiers)`.
#[crate::probe::hit]
pub fn add_to_player(world: &mut World, player: Entity, defs: &[ModifierDef]) {
    if defs.is_empty() {
        return;
    }
    let god = crate::entity::player::is_god(world, player);
    get_mut(world, player).add_defs(defs, 1.0, 1.0, god);
}

/// port: BasePlayer.RespawnAt's modifiers reset — all gone, or all but teas under
/// `player.keepteaondeath`.
#[crate::probe::hit]
pub fn on_respawn(world: &mut World, player: Entity) {
    let keep_tea = world
        .get_resource::<crate::conn::convars::ConsoleVars>()
        .and_then(|v| v.get("player.keepteaondeath"))
        .is_some_and(|v| v == "True" || v == "true" || v == "1");
    let mut m = get_mut(world, player);
    if keep_tea {
        m.remove_all_except_from_source(Source::TEA);
    } else {
        m.remove_all();
    }
}
