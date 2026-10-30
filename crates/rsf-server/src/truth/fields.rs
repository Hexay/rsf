//! The serialized prefab fields the gather loop reads, typed out of entities.json `fields`
//! (melee weapons, resources, collectibles, storage/loot containers). Absent fields take the C#
//! field initializer's value.

use serde_json::Value;

/// `Rust.DamageType` count (`LAST`, damagetypes.json).
pub const DAMAGE_TYPES: usize = 28;

/// `Rust.DamageType` by name.
pub fn damage_type(name: &str) -> Option<usize> {
    NAMES.iter().position(|n| *n == name)
}

/// `DamageType.ToString()`.
pub fn damage_type_name(t: usize) -> &'static str {
    NAMES.get(t).copied().unwrap_or("LAST")
}

const NAMES: [&str; DAMAGE_TYPES] = [
    "Generic",
    "Hunger",
    "Thirst",
    "Cold",
    "Drowned",
    "Heat",
    "Bleeding",
    "Poison",
    "Suicide",
    "Bullet",
    "Slash",
    "Blunt",
    "Fall",
    "Radiation",
    "Bite",
    "Stab",
    "Explosion",
    "RadiationExposure",
    "ColdExposure",
    "Decay",
    "ElectricShock",
    "Arrow",
    "AntiVehicle",
    "Collision",
    "Fun_Water",
    "BeeSting",
    "Paintball",
    "Cannon",
];

/// `ResourceDispenser.GatherPropertyEntry`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct GatherEntry {
    pub gather_damage: f32,
    pub destroy_fraction: f32,
    pub condition_lost: f32,
}

/// `BaseMelee` + `AttackEntity` fields.
#[derive(Debug, Clone, Default)]
pub struct MeleeFields {
    pub max_distance: f32,
    pub repeat_delay: f32,
    pub deploy_delay: f32,
    pub heart_stress: f32,
    /// `damageTypes`: (DamageType, amount).
    pub damage_types: Vec<(usize, f32)>,
    /// `gathering`: Tree, Ore, Flesh (`ResourceDispenser.GatherType` order).
    pub gathering: [GatherEntry; 3],
    pub strike_fx: Option<String>,
    /// `TorchWeapon.litStrikeFX`.
    pub lit_strike_fx: Option<String>,
}

/// `ResourceEntity` / `TreeEntity` / `OreResourceEntity` fields.
#[derive(Debug, Clone, Default)]
pub struct ResourceFields {
    pub base_protection: Option<String>,
    pub has_bonus_game: bool,
    pub fall_on_died: bool,
    pub fall_duration: f32,
    pub use_hotspot_minigame: bool,
    pub height_offset: f32,
    pub bonus_prefab: Option<String>,
    pub finish_effect: Option<String>,
    pub bonus_fail_effect: Option<String>,
}

/// `CollectibleEntity` fields: `itemList` as (shortname, amount, ignoreInTutorial).
#[derive(Debug, Clone, Default)]
pub struct CollectibleFields {
    pub items: Vec<(String, f32, bool)>,
    pub pickup_effect: Option<String>,
}

/// `StorageContainer` / `LootContainer` / `BaseCombatEntity` fields.
#[derive(Debug, Clone, Default)]
pub struct StorageFields {
    pub is_lootable: bool,
    pub inventory_slots: i32,
    pub panel_name: String,
    pub loot_definition: Option<String>,
    pub max_definitions_to_spawn: i32,
    pub scrap_amount: i32,
    pub destroy_on_empty: bool,
    pub drops_loot: bool,
    pub block_player_item_input: bool,
    pub base_protection: Option<String>,
    pub sends_hit_notification: bool,
    pub sends_melee_hit_notification: bool,
    /// `BaseEntity.dropPosition` (local).
    pub drop_position: [f32; 3],
}

/// `BaseCombatEntity` (+ `BaseMelee.damageProperties`, `DecayEntity` debris) fields.
#[derive(Debug, Clone, Default)]
pub struct CombatFields {
    pub base_protection: Option<String>,
    /// `skeletonProperties` asset name.
    pub skeleton: Option<String>,
    pub sends_hit_notification: bool,
    pub sends_melee_hit_notification: bool,
    pub mark_attacker_hostile: bool,
    /// `BaseMelee.damageProperties` asset name.
    pub damage_properties: Option<String>,
    /// `DecayEntity.debrisPrefab`, `debrisRotationOffset`, `DebrisPositions`.
    pub debris_prefab: Option<String>,
    pub debris_rotation_offset: [f32; 3],
    pub debris_positions: Vec<super::debris::DebrisPosition>,
}

#[derive(Debug, Clone, Default)]
pub struct Fields {
    /// Set for every `BaseCombatEntity` and `BaseMelee`.
    pub combat: Option<CombatFields>,
    pub melee: Option<MeleeFields>,
    pub resource: Option<ResourceFields>,
    pub collectible: Option<CollectibleFields>,
    pub storage: Option<StorageFields>,
    /// `OreHotSpot.finishEffect` (and the resources' own, see `ResourceFields`).
    pub finish_effect: Option<String>,
    /// `Workbench.Workbenchlevel`.
    pub workbench_level: Option<i32>,
    /// `BaseCombatEntity.repair.enabled`.
    pub repair_enabled: bool,
    /// `BaseCombatEntity.repair.itemTarget` (shortname): `BuildCost`'s blueprint.
    pub repair_item: Option<String>,
    /// `BaseProjectile` fields (`truth::projectile`).
    pub projectile: Option<super::projectile::WeaponFields>,
    /// Thrown / explosive weapon fields (`truth::weapon`).
    pub weapon: super::weapon::WeaponPrefab,
    /// Doors, locks, bags, ovens, pickup (`truth::base_fields`).
    pub base: super::base_fields::BaseFields,
    /// `MedicalTool` fields (`truth::medical`).
    pub medical: Option<super::medical::MedicalFields>,
    pub fireball: Option<super::fireball::FireBallFields>,
    pub item_pickup: Option<super::item_pickup::ItemPickupFields>,
    /// Vehicles and mountables (`truth::vehicle`).
    pub vehicle: Option<super::vehicle::VehicleFields>,
    pub shield: Option<ShieldFields>,
    /// `BaseFishingRod.ConditionLossOnFail` / `ConditionLossOnSuccess`.
    pub fishing_condition_loss: Option<(f32, f32)>,
}

/// `Shield.MaxBlockTime`, `MinBlockTime`, `chargeDelay`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShieldFields {
    pub max_block_time: f32,
    pub min_block_time: f32,
    pub charge_delay: f32,
}

fn f(v: &Value, key: &str, default: f32) -> f32 {
    match v.get(key) {
        Some(Value::Number(n)) => n.as_f64().map_or(default, |x| x as f32),
        Some(Value::String(s)) => s.parse().unwrap_or(default),
        _ => default,
    }
}

fn b(v: &Value, key: &str, default: bool) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(default)
}

fn s(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// `"LootSpawn:LootSpawn.Barrel"` → `LootSpawn.Barrel`; `"item:wood"` → `wood`.
pub fn ref_name(r: &str) -> &str {
    r.split_once(':').map_or(r, |(_, n)| n)
}

fn gather(v: &Value, key: &str) -> GatherEntry {
    v.get("gathering")
        .and_then(|g| g.get(key))
        .map(|e| GatherEntry {
            gather_damage: f(e, "gatherDamage", 0.0),
            destroy_fraction: f(e, "destroyFraction", 0.0),
            condition_lost: f(e, "conditionLost", 0.0),
        })
        .unwrap_or_default()
}

impl Fields {
    /// `chain` is the prefab's type chain; each block parses only for types that declare it.
    pub fn parse(v: &Value, chain: &[String]) -> Self {
        let is = |t: &str| chain.iter().any(|c| c == t);
        let melee = is("BaseMelee").then(|| MeleeFields {
            max_distance: f(v, "maxDistance", 1.5),
            repeat_delay: f(v, "repeatDelay", 0.5),
            deploy_delay: f(v, "deployDelay", 1.0),
            heart_stress: f(v, "heartStress", 0.5),
            damage_types: v
                .get("damageTypes")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|d| {
                            let t = damage_type(d.get("type")?.as_str()?)?;
                            Some((t, f(d, "amount", 0.0)))
                        })
                        .collect()
                })
                .unwrap_or_default(),
            gathering: [gather(v, "Tree"), gather(v, "Ore"), gather(v, "Flesh")],
            strike_fx: s(v, "strikeFX"),
            lit_strike_fx: s(v, "litStrikeFX"),
        });
        let resource = is("ResourceEntity").then(|| ResourceFields {
            base_protection: s(v, "baseProtection").map(|p| ref_name(&p).to_owned()),
            has_bonus_game: b(v, "hasBonusGame", true),
            fall_on_died: b(v, "fallOnDied", true),
            fall_duration: f(v, "fallDuration", 1.5),
            use_hotspot_minigame: b(v, "useHotspotMinigame", true),
            height_offset: f(v, "heightOffset", 0.0),
            bonus_prefab: s(v, "bonusPrefab"),
            finish_effect: s(v, "finishEffect"),
            bonus_fail_effect: s(v, "bonusFailEffect"),
        });
        let collectible = is("CollectibleEntity").then(|| CollectibleFields {
            items: v
                .get("itemList")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|i| {
                            let def = ref_name(i.get("itemDef")?.as_str()?).to_owned();
                            Some((def, f(i, "amount", 0.0), b(i, "ignoreInTutorial", false)))
                        })
                        .collect()
                })
                .unwrap_or_default(),
            pickup_effect: s(v, "pickupEffect"),
        });
        let storage = is("StorageContainer").then(|| StorageFields {
            is_lootable: b(v, "isLootable", true),
            inventory_slots: f(v, "inventorySlots", 6.0) as i32,
            panel_name: s(v, "panelName").unwrap_or_else(|| "generic".into()),
            loot_definition: s(v, "lootDefinition").map(|p| ref_name(&p).to_owned()),
            max_definitions_to_spawn: f(v, "maxDefinitionsToSpawn", 0.0) as i32,
            scrap_amount: f(v, "scrapAmount", 0.0) as i32,
            destroy_on_empty: b(v, "destroyOnEmpty", true),
            drops_loot: b(v, "dropsLoot", true),
            block_player_item_input: b(v, "BlockPlayerItemInput", false),
            base_protection: s(v, "baseProtection").map(|p| ref_name(&p).to_owned()),
            sends_hit_notification: b(v, "sendsHitNotification", false),
            sends_melee_hit_notification: b(v, "sendsMeleeHitNotification", false),
            drop_position: ["x", "y", "z"].map(|k| v.get("dropPosition").map_or(0.0, |d| f(d, k, 0.0))),
        });
        let combat = (is("BaseCombatEntity") || is("BaseMelee")).then(|| {
            let rot = |k: &str| v.get("debrisRotationOffset").map_or(0.0, |o| f(o, k, 0.0));
            CombatFields {
                base_protection: s(v, "baseProtection").map(|p| ref_name(&p).to_owned()),
                skeleton: s(v, "skeletonProperties").map(|p| ref_name(&p).to_owned()),
                sends_hit_notification: b(v, "sendsHitNotification", false),
                sends_melee_hit_notification: b(v, "sendsMeleeHitNotification", true),
                mark_attacker_hostile: b(v, "markAttackerHostile", true),
                damage_properties: s(v, "damageProperties").map(|p| ref_name(&p).to_owned()),
                debris_prefab: s(v, "debrisPrefab"),
                debris_rotation_offset: [rot("x"), rot("y"), rot("z")],
                debris_positions: super::debris::positions(v),
            }
        });
        Self {
            combat,
            melee,
            resource,
            collectible,
            storage,
            finish_effect: s(v, "finishEffect"),
            workbench_level: is("Workbench").then(|| f(v, "Workbenchlevel", 0.0) as i32),
            repair_enabled: v.get("repair").is_some_and(|r| b(r, "enabled", false)),
            repair_item: v
                .get("repair")
                .and_then(|r| s(r, "itemTarget"))
                .map(|p| ref_name(&p).to_owned()),
            projectile: super::projectile::weapon(v, chain),
            weapon: super::weapon::WeaponPrefab::parse(v, chain),
            base: super::base_fields::BaseFields::parse(v, chain),
            medical: super::medical::parse(v, chain),
            fireball: super::fireball::parse(v, chain),
            item_pickup: super::item_pickup::parse(v, chain),
            vehicle: super::vehicle::parse(v, chain),
            shield: is("Shield").then(|| ShieldFields {
                max_block_time: f(v, "MaxBlockTime", 0.0),
                min_block_time: f(v, "MinBlockTime", 0.0),
                charge_delay: f(v, "chargeDelay", 0.0),
            }),
            fishing_condition_loss: is("BaseFishingRod")
                .then(|| (f(v, "ConditionLossOnFail", 0.0), f(v, "ConditionLossOnSuccess", 0.0))),
        }
    }
}
