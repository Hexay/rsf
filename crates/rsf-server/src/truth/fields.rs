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
    pub ai_strike_delay: f32,
    pub attack_radius: f32,
    pub can_untie_crates: bool,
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
    pub tree_addition: Option<super::tree_fields::TreeAdditionDef>,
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
    pub max_stack_size: i32,
    pub allowed_contents: i32,
    pub panel_name: String,
    pub loot_definition: Option<String>,
    pub max_definitions_to_spawn: i32,
    pub scrap_amount: i32,
    pub destroy_on_empty: bool,
    pub drops_loot: bool,
    pub drop_floats: bool,
    pub block_player_item_input: bool,
    pub base_protection: Option<String>,
    pub sends_hit_notification: bool,
    pub sends_melee_hit_notification: bool,
    /// `BaseEntity.dropPosition` (local).
    pub drop_position: [f32; 3],
    pub allow_sorting: bool,
    pub bee_swarm_prefab: Option<String>,
    /// `clanScoreEventForFirstLooter` = LootedEliteCrate (every other prefab has Invalid).
    pub scores_elite_crate: bool,
}

impl StorageFields {
    /// `CreateInventory`'s `allowedContents`: 0 is Generic.
    pub fn contents_type(&self) -> i32 {
        if self.allowed_contents == 0 { super::items::contents::GENERIC } else { self.allowed_contents }
    }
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
    /// `InstrumentKeyController.Bindings.NotePlayedStatName` of the entity's `KeyController`
    /// (`instruments`).
    pub note_played_stat: Option<String>,
    /// `DestroyOutsideMonument.checkEvery` of a carrier (`destroy_outside`).
    pub destroy_outside_every: Option<f32>,
    /// ModularCarGarage's platform (`car_lift`).
    pub car_lift: Option<Box<super::car_lift::CarLiftDef>>,
    /// Set for every `BaseCombatEntity` and `BaseMelee`.
    pub combat: Option<CombatFields>,
    pub melee: Option<MeleeFields>,
    pub resource: Option<ResourceFields>,
    pub collectible: Option<CollectibleFields>,
    pub storage: Option<StorageFields>,
    /// `OreHotSpot.finishEffect` (and the resources' own, see `ResourceFields`).
    pub finish_effect: Option<String>,
    /// `DroppedItem.itemModel`: the world model an item without a valid one drops as.
    pub item_model: Option<String>,
    /// `Workbench.Workbenchlevel`.
    pub workbench_level: Option<i32>,
    /// `Workbench.techTrees`: keys of scriptables.json.
    pub tech_trees: Vec<String>,
    pub repair: super::repair_fields::Repair,
    /// `BaseProjectile` fields (`truth::projectile`).
    pub projectile: Option<super::projectile::WeaponFields>,
    /// Thrown / explosive weapon fields (`truth::weapon`).
    pub weapon: super::weapon::WeaponPrefab,
    pub boomerang: Option<super::boomerang::BoomerangFields>,
    /// Doors, locks, bags, ovens, pickup (`truth::base_fields`).
    pub base: super::base_fields::BaseFields,
    pub medical: Option<super::medical::MedicalFields>,
    pub fireball: Option<super::fireball::FireBallFields>,
    pub flamethrower: Option<super::flamethrower::FlameThrowerFields>,
    pub chainsaw: Option<super::chainsaw::ChainsawFields>,
    pub shield: Option<super::shield::ShieldFields>,
    pub item_pickup: Option<super::item_pickup::ItemPickupFields>,
    /// Vehicles and mountables (`truth::vehicle`); the attack heli and its pod (`truth::attack_heli`).
    pub vehicle: Option<super::vehicle::VehicleFields>,
    pub attack: Option<super::attack_heli::AttackFields>,
    pub livestock: Option<super::livestock::LivestockFields>,
    pub npc: super::npc_fields::NpcFields,
}

fn f(v: &Value, key: &str, default: f32) -> f32 {
    match v.get(key) {
        Some(Value::Number(n)) => n.as_f64().map_or(default, |x| x as f32),
        Some(Value::String(s)) => s.parse().unwrap_or(default),
        _ => default,
    }
}

fn b(v: &Value, key: &str, default: bool) -> bool { v.get(key).and_then(Value::as_bool).unwrap_or(default) }

fn s(v: &Value, key: &str) -> Option<String> { v.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned) }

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
            ai_strike_delay: f(v, "aiStrikeDelay", 0.2),
            attack_radius: f(v, "attackRadius", 0.3),
            can_untie_crates: b(v, "canUntieCrates", false),
        });
        let resource = is("ResourceEntity").then(|| ResourceFields {
            base_protection: s(v, "baseProtection").map(|p| ref_name(&p).to_owned()),
            has_bonus_game: b(v, "hasBonusGame", true),
            fall_on_died: b(v, "fallOnDied", true), fall_duration: f(v, "fallDuration", 1.5),
            use_hotspot_minigame: b(v, "useHotspotMinigame", true), height_offset: f(v, "heightOffset", 0.0),
            bonus_prefab: s(v, "bonusPrefab"),
            finish_effect: s(v, "finishEffect"),
            bonus_fail_effect: s(v, "bonusFailEffect"),
            tree_addition: super::tree_fields::parse(v),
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
            max_stack_size: f(v, "maxStackSize", 0.0) as i32,
            allowed_contents: s(v, "allowedContents").map_or(0, |t| super::item_container::contents_type(&t)),
            panel_name: s(v, "panelName").unwrap_or_else(|| "generic".into()),
            loot_definition: s(v, "lootDefinition").map(|p| ref_name(&p).to_owned()),
            max_definitions_to_spawn: f(v, "maxDefinitionsToSpawn", 0.0) as i32,
            scrap_amount: f(v, "scrapAmount", 0.0) as i32,
            destroy_on_empty: b(v, "destroyOnEmpty", true),
            drops_loot: b(v, "dropsLoot", true),
            drop_floats: b(v, "dropFloats", false),
            block_player_item_input: b(v, "BlockPlayerItemInput", false),
            base_protection: s(v, "baseProtection").map(|p| ref_name(&p).to_owned()),
            sends_hit_notification: b(v, "sendsHitNotification", false), sends_melee_hit_notification: b(v, "sendsMeleeHitNotification", false),
            drop_position: ["x", "y", "z"].map(|k| v.get("dropPosition").map_or(0.0, |d| f(d, k, 0.0))),
            allow_sorting: b(v, "allowSorting", false), bee_swarm_prefab: s(v, "beeSwarmPrefab"),
            scores_elite_crate: s(v, "clanScoreEventForFirstLooter").as_deref() == Some("LootedEliteCrate"),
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
            car_lift: None,
            combat,
            melee,
            resource,
            collectible,
            storage,
            finish_effect: s(v, "finishEffect"),
            item_model: is("DroppedItem").then(|| s(v, "itemModel")).flatten(),
            workbench_level: is("Workbench").then(|| f(v, "Workbenchlevel", 0.0) as i32),
            tech_trees: v.get("techTrees").and_then(|t| serde_json::from_value(t.clone()).ok()).unwrap_or_default(),
            repair: super::repair_fields::parse(v),
            projectile: super::projectile::weapon(v, chain),
            weapon: super::weapon::WeaponPrefab::parse(v, chain),
            boomerang: super::boomerang::parse(v, chain),
            base: super::base_fields::BaseFields::parse(v, chain),
            medical: super::medical::parse(v, chain),
            fireball: super::fireball::parse(v, chain),
            flamethrower: super::flamethrower::parse(v, chain),
            chainsaw: super::chainsaw::parse(v, chain),
            shield: super::shield::parse(v, chain),
            item_pickup: super::item_pickup::parse(v, chain),
            vehicle: super::vehicle::parse(v, chain),
            attack: super::attack_heli::parse(v, chain),
            livestock: super::livestock::parse(v, chain),
            npc: super::npc_fields::parse(v, chain),
            note_played_stat: None,
            destroy_outside_every: None,
        }
    }
}
