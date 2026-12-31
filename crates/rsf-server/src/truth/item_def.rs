//! One `ItemDefinition` as the item code reads it (parsed by `items::ItemDefinitions::from_json`).

use crate::truth::{associated, base_items, consume, item_container, projectile};

#[derive(Debug, Clone, Default)]
pub struct ItemDefinition {
    pub itemid: i32,
    pub shortname: String,
    pub stackable: i32,
    pub flags: u32,
    pub item_type: i32,
    /// `amountType` is `Genetics`: `instanceData.dataInt` holds the genes.
    pub genetics: bool,
    /// `condition.max` when `condition.enabled`.
    pub max_condition: Option<f32>,
    /// `condition.max` even when disabled (a car's chassis: `ModularCar.MaxHealth`).
    pub condition_max: f32,
    /// `condition.repairable`.
    pub repairable: bool,
    /// `condition.maintainMaxCondition`: a repair costs no maximum.
    pub maintain_max_condition: bool,
    /// `condition.breakEffect` (silencers).
    pub break_effect: Option<String>,
    /// `condition.foundCondition` (`fractionMin`, `fractionMax`).
    pub found_condition: (f32, f32),
    /// `ItemModEntity.entityPrefab`: the held entity spawned with the item.
    pub held_entity: Option<u32>,
    /// `ItemModEntity.playerOnlyEntity`: the held entity exists only while a player holds the
    /// item in their inventory (created and killed by `OnParentChanged`).
    pub player_only_entity: bool,
    /// `AutoTurret.IsValidWeapon(ItemDefinition)`: the held entity is usable by turrets.
    pub turret_weapon: bool,
    /// Has an `ItemModWearable`.
    pub wearable: bool,
    /// Has an `ItemModShield`.
    pub shield: bool,
    /// `ItemModWearable.protectionProperties` / `armorProperties` asset names.
    pub wear_protection: Option<String>,
    pub wear_armor: Option<String>,
    /// `truth::wear`: what `UpdateMoveSpeedFromClothing` reads.
    pub wear: Option<crate::truth::wear::Wear>,
    /// `ItemModArmorInsert.SpeedReduction`.
    pub insert_speed: Option<f32>,
    /// `ItemModFoodSpoiling.TotalSpoilTimeHours`.
    pub spoil_hours: Option<f32>,
    /// `ItemModFoodSpoiling.SpoilItem` (shortname).
    pub spoil_item: Option<String>,
    /// `ItemModSetFrequency.defaultFrequency`.
    pub default_frequency: Option<i32>,
    /// `ItemDefinition.category` (`ItemCategory` name).
    pub category: String,
    /// Category `Component` or `treatAsComponentForRepairs` (RepairBench.StripComponentRepairCost).
    pub repair_as_component: bool,
    /// `isHoldable`: has an `ItemModEntity`.
    pub holdable: bool,
    /// `isUsable`: has an `ItemModEntity` or an `ItemModConsume`.
    pub usable: bool,
    /// `isRedirectOf`'s itemid.
    pub redirect_of: Option<i32>,
    pub hidden: bool,
    pub supports_accessories: bool,
    /// ResearchTable.ScrapForResearch's scrap by `rarity`.
    pub research_cost: i32,
    /// `steamDlc` is set (`ItemBlueprint.NeedsSteamDLC`).
    pub steam_dlc: bool,
    /// `displayName.english`.
    pub display_name: String,
    /// The eat action (`truth::consume`).
    pub consume: Option<Box<consume::ConsumeDef>>,
    /// `ItemModConsumable.effects` (medical tools apply them).
    pub consumable: Option<Vec<consume::ConsumableEffect>>,
    /// `ItemModConsumable.modifiers`, a medical tool's too (`consume` has only what is eaten).
    pub consumable_modifiers: Vec<crate::truth::modifier_defs::ModifierDef>,
    /// `ItemModConsumable.chickenCoopFood`: livestock eats it out of a trough too.
    pub chicken_coop_food: bool,
    /// What a BiofuelGenerator reads of it (calories, category, compostable).
    pub biofuel: rsf_io::biofuel::Food,
    /// `ItemModProjectile` + its projectile prefab (`truth::projectile`).
    pub ammo: Option<Box<projectile::AmmoDef>>,
    /// `ItemModCookable` / `ItemModBurnable` (`truth::base_items`).
    pub base: Option<Box<base_items::BaseItemDef>>,
    /// `cookTimeLeft` of a new item (`base_items::created_cook_time`).
    pub created_cook_time: f32,
    /// `ItemModContainer` (`truth::item_container`).
    pub container: Option<Box<item_container::ContainerDef>>,
    /// Has an `ItemModConsumeContents` (the "consumecontents" command drinks from `contents`).
    pub consume_contents: bool,
    /// `quickDespawn`.
    pub quick_despawn: bool,
    /// `Item.despawnMultiplier`: from `despawnRarity`, else `rarity` (the redirect target's).
    pub despawn_multiplier: i32,
    /// `ItemModSound.effect` (`OnAttachToWeapon`, its only type).
    pub attach_effect: Option<String>,
    /// `ItemModParachute.ParachuteVehiclePrefab`.
    pub parachute: Option<String>,
    /// `ItemModEntity.defaultBone`.
    pub default_bone: Option<String>,
    /// An `ItemModAssociatedEntity` (`entity::associated`).
    pub associated: Option<associated::AssociatedDef>,
    /// `ItemModVehicleModule.entityPrefab` (`BaseVehicleModule.AssociatedItemDef`).
    pub vehicle_module: Option<u32>,
    /// `ItemModVehicleModule.name`: how a `ModularCarPresetConfig` names it.
    pub vehicle_module_name: Option<String>,
    /// `ItemModEngineItem` (`engineItemType`, `tier`).
    pub engine_item: Option<(String, i32)>,
    /// `ItemModVehicleChassis.socketsTaken`.
    pub chassis_sockets: Option<i32>,
    /// `ItemModKeycard.accessLevel` (0: none, as `Keycard.accessLevel`).
    pub keycard_level: i32,
    pub hab_equipment: Option<crate::truth::hab_equipment::HabEquipment>,
    pub catapult_boulder: Option<Box<crate::truth::catapult::CatapultBoulder>>,
    pub animal_equipment: Option<crate::truth::horse::AnimalEquipment>,
    /// `ItemModCompostable.BaitValue > 0`: in `FishLookup.BaitItems`.
    pub bait: bool,
    pub compostable: Option<crate::truth::fishable::Bait>,
    pub fishable: Option<std::sync::Arc<crate::truth::fishable::Fishable>>,
    /// `ItemModFishable.FishMountIndex`.
    pub fish_mount_index: Option<i32>,
    /// `AlignWorldModelOnDrop`: its `WorldModelDropOffset` (Euler degrees).
    pub drop_align: Option<[f32; 3]>,
    /// `worldModelOverrides[].minStackSize`, in order.
    pub world_model_sizes: Vec<i32>,
    /// `worldModelPrefab`'s pooled id (0: invalid).
    pub world_model: u32,
    /// `worldModelOverrides[].worldModel` pooled ids, as `world_model_sizes`.
    pub world_model_overrides: Vec<u32>,
    /// `Traits` has `TraitFlag.Meat` (`NpcFoodManager.IsFood`).
    pub meat: bool,
    pub volume: i32,
    /// `occupySlots` (`ItemSlot` bits).
    pub occupy_slots: i32,
    /// `ItemModWorkbenchUpgrade` (`truth::workbench_upgrade`).
    pub workbench_upgrade: Option<Box<crate::truth::workbench_upgrade::UpgradeDef>>,
    /// `itemMods`, in order (`truth::item_mods`).
    pub mods: Vec<crate::truth::item_mods::ModDef>,
}

impl ItemDefinition {
    /// The fields of its first mod of type `kind` (`GetComponent<ItemMod…>`).
    pub fn mod_fields(&self, kind: &str) -> Option<&crate::truth::item_mods::Component> {
        self.mods.iter().find(|m| m.kind == kind)?.component.as_ref()
    }

    pub fn has_flag(&self, f: u32) -> bool {
        self.flags & f != 0
    }

    /// port: ItemDefinition.GetWorldModelIndex — the last override whose `minStackSize` the
    /// amount reaches; -1: `worldModelPrefab`.
    #[crate::probe::hit]
    pub fn world_model_index(&self, amount: i32) -> i32 {
        self.world_model_sizes.iter().rposition(|&m| amount >= m).map_or(-1, |i| i as i32)
    }

    /// port: ItemDefinition.GetWorldModel — the pooled id of the model `amount` reaches (0: invalid).
    #[crate::probe::hit]
    pub fn world_model_at(&self, amount: i32) -> u32 {
        usize::try_from(self.world_model_index(amount)).map_or(self.world_model, |i| self.world_model_overrides[i])
    }
}
