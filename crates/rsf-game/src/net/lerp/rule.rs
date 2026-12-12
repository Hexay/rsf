//! Which network entities vanilla's client interpolates, and with which delay and extrapolation
//! limit: `BaseEntity`'s lerp predicate, `GetInterpolationDelay` and `GetExtrapolationTime` with
//! their per-class overrides. Evidence, VAs and class families: docs/archive/il2cpp/interpolation.md.

use super::position::LerpParams;
use crate::assets::AssetDb;
use rsf_assets::Value;
use rsf_assets::behaviour::{fields, on_game_object};
use rsf_client::CachedEntity;

/// `BasePlayer.PlayerFlags` bits the player predicate reads.
const SLEEPING: i32 = 0x10;
const SERVER_FALL: i32 = 0x40000;
const INCAPACITATED: i32 = 0x80000;
/// `BaseCombatEntity.LifeState.Dead`.
const DEAD: i32 = 1;

/// Overrides of the predicate (each class with its subclasses); every other entity lerps iff its
/// prefab's `syncPosition` is set and it is not parented to a bone.
const NEVER: &[&str] = &[
    "TreeEntity",
    "VineSwingingTree",
    "BushEntity",
    "CollectibleEntity",
    "BuildingBlock",
    "BoatBuildingBlock",
];
const ALWAYS: &[&str] = &[
    "VineMountable",
    "DiveSiteBuoy",
    "FreeableLootContainer",
    "JunkPileWater",
    "GhostShip",
];

/// `GetInterpolationDelay(Position)` overrides (base 0.1).
const DELAY: &[(&str, f32)] = &[("ModularCar", 0.05), ("Bike", 0.05), ("F15", 1.0)];
/// `GetExtrapolationTime` overrides (base 1.0).
const EXTRAPOLATION: &[(&str, f32)] = &[
    ("BaseNpc", 0.1),
    ("BaseAnimalNPC", 0.1),
    ("BaseFishNPC", 0.1),
    ("Zombie", 0.1),
    ("HackableLockedCrate", 0.1),
    ("ExcavatorArm", 0.0),
    ("MountedWeapon", 0.0),
    ("AttackHelicopterTurret", 0.0),
    ("TimedExplosive", 0.0),
    ("BeeGrenade", 0.0),
    ("DudTimedExplosive", 0.0),
    ("FlameExplosive", 0.0),
    ("Flashbang", 0.0),
    ("MLRSRocket", 0.0),
    ("RFTimedExplosive", 0.0),
    ("RoadFlare", 0.0),
    ("SeasonalTimedExplosive", 0.0),
    ("SmokeBomb", 0.0),
    ("SmokeGrenade", 0.0),
    ("StringFirecracker", 0.0),
    ("SupplySignal", 0.0),
    ("SurveyCharge", 0.0),
    ("F15", 2.0),
];
/// BasePlayer's: the base delay, extrapolation clamped to 0.1.
pub const PLAYER: LerpParams = LerpParams {
    delay: super::position::DELAY,
    extrapolation: 0.1,
};

/// A prefab's lerp behaviour, from the BaseEntity script on its root.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LerpClass {
    pub rule: Rule,
    pub params: LerpParams,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    Never,
    Always,
    /// The prefab's `syncPosition`.
    Synced(bool),
}

fn lookup(table: &[(&str, f32)], class: &str) -> Option<f32> {
    table.iter().find(|(c, _)| *c == class).map(|(_, v)| *v)
}

impl LerpClass {
    /// No BaseEntity script found: the base predicate with `syncPosition` false.
    pub const NONE: LerpClass = LerpClass {
        rule: Rule::Synced(false),
        params: LerpParams {
            delay: super::position::DELAY,
            extrapolation: super::position::EXTRAPOLATION,
        },
    };

    /// From the entity script's class (namespace stripped) and its `syncPosition`.
    pub fn of(script: &str, sync_position: bool) -> Self {
        let class = script.rsplit('.').next().unwrap_or(script);
        let rule = if NEVER.contains(&class) {
            Rule::Never
        } else if ALWAYS.contains(&class) {
            Rule::Always
        } else {
            Rule::Synced(sync_position)
        };
        let base = LerpParams::default();
        let params = LerpParams {
            delay: lookup(DELAY, class).unwrap_or(base.delay),
            extrapolation: lookup(EXTRAPOLATION, class).unwrap_or(base.extrapolation),
        };
        Self { rule, params }
    }

    /// The prefab root's first MonoBehaviour with a `syncPosition` field (a BaseEntity).
    pub fn read(db: &AssetDb, path: &str) -> Self {
        let Some(root) = db.catalog.find(path) else { return Self::NONE };
        let behaviours = on_game_object(db.res, root).unwrap_or_default();
        behaviours
            .iter()
            .find_map(|b| {
                let v = fields(db.res, b.at).ok()?;
                let sync = v.get("syncPosition").and_then(Value::as_i64)?;
                Some(Self::of(&b.script, sync != 0))
            })
            .unwrap_or(Self::NONE)
    }

    /// The base predicate: lerp unless parented to a bone (or the override says otherwise).
    pub fn lerps(&self, parent_bone: u32) -> bool {
        match self.rule {
            Rule::Never => false,
            Rule::Always => true,
            Rule::Synced(sync) => sync && parent_bone == 0,
        }
    }
}

/// `BasePlayer`'s predicate: never the local player, the dead, sleepers or the incapacitated,
/// unless the server has it falling.
pub fn player_lerps(ce: &CachedEntity, own: bool) -> bool {
    let Some(p) = &ce.player else { return false };
    if p.lifestate == DEAD {
        return false;
    }
    p.flags & SERVER_FALL != 0 || !(own || p.flags & (SLEEPING | INCAPACITATED) != 0)
}

#[cfg(test)]
#[path = "tests_rule.rs"]
mod tests;
