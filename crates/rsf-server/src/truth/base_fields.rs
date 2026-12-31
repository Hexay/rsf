//! The serialized prefab fields base life reads (doors, locks, sleeping bags, ovens, storage
//! extras, `BaseCombatEntity.pickup`), typed out of entities.json `fields`. Absent fields take
//! the C# field initializer's value.

use serde_json::Value;

pub use super::base_parts::{BagFields, DoorFields, GestureDoorFields, LockFields};
use super::fields::ref_name;

/// `BaseOven`.
#[derive(Debug, Clone, Default)]
pub struct OvenFields {
    /// `TemperatureType` name.
    pub temperature: String,
    /// `fuelType` (shortname); `None` burns any burnable.
    pub fuel_type: Option<String>,
    pub smelt_speed: i32,
    pub fuel_slots: i32,
    pub input_slots: i32,
    pub output_slots: i32,
    pub allow_byproduct_creation: bool,
    /// `startupContents`: (shortname, amount).
    pub startup_contents: Vec<(String, f32)>,
    pub has_open_flame: bool,
    pub visual_food: bool,
}

/// `BaseCombatEntity.Pickup`.
#[derive(Debug, Clone, Default)]
pub struct PickupFields {
    pub enabled: bool,
    pub item_count: i32,
    /// `itemTarget` (shortname).
    pub item_target: Option<String>,
    pub require_building_privilege: bool,
    pub require_empty_inv: bool,
    pub require_hammer: bool,
    pub set_condition_from_health: bool,
    pub subtract_condition: f32,
}

#[derive(Debug, Clone, Default)]
pub struct BaseFields {
    pub door: Option<DoorFields>,
    /// `Lift`, with its clips (`lift_clips::apply`).
    pub lift: Option<std::sync::Arc<super::lift_clips::LiftFields>>,
    /// `Door` / `SimpleBuildingBlock.UpgradeItems` by shortname.
    pub upgrade_items: Vec<String>,
    pub lock: Option<LockFields>,
    pub bag: Option<BagFields>,
    pub oven: Option<OvenFields>,
    pub pickup: Option<PickupFields>,
    /// `StorageContainer.isLockable`, `onlyOneUser`, `needsBuildingPrivilegeToUse`.
    pub storage_lockable: bool,
    /// `StorageContainer.isMonitorable`.
    pub storage_monitorable: bool,
    pub only_one_user: bool,
    pub needs_building_privilege_to_use: bool,
    pub must_be_mounted_to_use: bool,
    /// `ShopFront.maxUseAngle`, `ModularVehicleShopFront.maxUseDistance`.
    pub max_use_angle: f32,
    pub max_use_distance: f32,
    /// `requireAuthIfNotLocked` of a `StorageContainer` or `ContainerIOEntity`.
    pub require_auth_if_not_locked: Option<bool>,
    /// `ContainerIOEntity.lootPanelName`.
    pub container_io_panel: Option<String>,
    /// `StorageContainer.allowedItems` + `allowedItem` + `allowedItem2` (shortnames, nulls
    /// dropped): `CreateInventory`'s `SetOnlyAllowedItems`.
    pub storage_allowed_items: Vec<String>,
    /// `StorageContainer.allowedItem` / `allowedItem2` alone (Beehive.ItemFilter's per-slot items).
    pub storage_allowed_item: [Option<String>; 2],
    /// `BuildingPrivlidge.allowedConstructionItems` (shortnames).
    pub allowed_construction_items: Vec<String>,
    /// `Door.useCastNoClipChecks` / `BuildingBlock.useCastNoClipChecks`.
    pub use_cast_noclip_checks: bool,
    pub firework: Option<super::firework::FireworkFields>,
    pub confetti: Option<super::firework::ConfettiFields>,
    pub landmine: Option<super::landmine::LandmineFields>,
    pub gun_trap: Option<super::turret::GunTrapFields>,
    pub flame_turret: Option<super::turret::FlameTurretFields>,
    pub mailbox: Option<super::mailbox::MailboxFields>,
    pub excavator_arm: Option<super::excavator::ExcavatorArmFields>,
    /// `DieselEngine.runningTimePerFuelUnit`.
    pub diesel_engine: Option<f32>,
    pub container_io: Option<super::container_io::ContainerIoFields>,
    /// `MountedWeapon._weapon` / `_weapon2` (shortnames, nulls dropped), each with its
    /// `_attachPoint` / `_attachPoint2` transform name.
    pub mounted_weapons: Vec<(String, String)>,
    pub modular: Option<super::modular_car::ModularFields>,
    /// `PlanterBox.soilSaturationMax`: present on planters only.
    pub soil_saturation_max: Option<i32>,
    /// `PlanterBoxStatic`: `staticPlantsSpawnlist` (paths), `randomPerSlot`, `respawnCheckTimer`.
    pub static_planter: Option<(Vec<String>, bool, f32)>,
    /// `Signage` / `CarvablePumpkin.paintableSources.Length` (no prefab sets `RequiredHeldEntity`).
    pub paintable_sources: Option<usize>,
    /// `RidableHorse.PurchaseOptions`' `tokenItem`s (shortnames): the single saddle, the double one.
    pub purchase_tokens: Vec<String>,
    /// `WeaponRack`: `Type` (Board 0 / Stand 1), `Capacity`, `GridCellCountX/Y`, `CustomRackType`.
    pub weapon_rack: Option<[i32; 5]>,
    /// `Mannequin.AvailablePoses.Length`.
    pub mannequin_poses: Option<i32>,
    pub quarry: Option<super::quarry::QuarryFields>,
    /// `Recycler.recyclerType` (Green 0, Yellow 1, Red 2).
    pub recycler_type: Option<i32>,
    pub dropped: Option<DroppedFields>,
    /// `BaseMountable.blockLooting`.
    pub block_looting: bool,
    /// `BoatBuildingStation`'s own fields.
    pub boat_station: Option<super::boat_fields::StationFields>,
    pub boat_block: Option<super::boat_fields::BoatBlockFields>,
    pub wheel: Option<super::boat_fields::WheelFields>,
    /// `BoxStorage.HopperMountType == Barrel`.
    pub hopper_barrel_mount: bool,
    /// `HackableLockedCrate.shouldDecay` false (the oil rigs' and ghost ship's crates).
    pub hackable_no_decay: bool,
    /// `HeldEntity.canBeUsedWithShield`.
    pub held_shield: Option<bool>,
    /// `DeepSeaManager.EndWipeProgressToWeatherLerp` (AnimationCurve keys).
    pub deep_sea_weather_lerp: Option<Vec<[f32; 4]>>,
}

/// `DroppedItemContainer`: `ItemBasedDespawn`, `lootPanelName`, `onlyOwnerLoot`.
#[derive(Debug, Clone, Default)]
pub struct DroppedFields {
    pub item_based_despawn: bool,
    pub loot_panel_name: String,
    pub only_owner_loot: bool,
}

fn f(v: &Value, key: &str, default: f32) -> f32 {
    v.get(key).and_then(Value::as_f64).map_or(default, |x| x as f32)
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

fn item(v: &Value, key: &str) -> Option<String> {
    s(v, key).map(|r| ref_name(&r).to_owned())
}

/// A list of references by shortname, nulls dropped.
fn names(v: &Value, key: &str) -> Vec<String> {
    let list = v.get(key).and_then(Value::as_array).into_iter().flatten();
    list.filter_map(Value::as_str).filter(|r| !r.is_empty()).map(|r| ref_name(r).to_owned()).collect()
}

/// `RespawnInformation.SpawnOptions.RespawnType` by name.
fn respawn_type(name: &str) -> i32 {
    match name {
        "Bed" => 2,
        "BeachTowel" => 3,
        "Camper" => 4,
        "Static" => 5,
        _ => 1,
    }
}

impl BaseFields {
    pub fn parse(v: &Value, chain: &[String]) -> Self {
        let is = |t: &str| chain.iter().any(|c| c == t);
        let door = is("Door").then(|| DoorFields {
            can_take_lock: b(v, "canTakeLock", true),
            has_hatch: b(v, "hasHatch", false),
            can_hand_open: b(v, "canHandOpen", true),
            can_reverse_open: b(v, "canReverseOpen", false),
            knock_effect: s(v, "knockEffect"),
            open_anim_length: f(v, "openAnimLength", 4.0),
            close_anim_length: f(v, "closeAnimLength", 4.0),
            open_clip: f(v, "openAnimLength", 4.0),
            close_clip: f(v, "closeAnimLength", 4.0),
            can_take_closer: b(v, "canTakeCloser", false),
            can_take_knocker: b(v, "canTakeKnocker", false),
            can_npc_open: b(v, "canNpcOpen", true),
            is_security_door: b(v, "isSecurityDoor", false),
            check_phys_boxes_on_open: b(v, "checkPhysBoxesOnOpen", false),
            vehicle_push_boxes: v.get("vehiclePhysBoxes").and_then(Value::as_array).is_some_and(|a| !a.is_empty()),
            push_boxes: None,
            gesture: is("GestureDoor").then(|| GestureDoorFields {
                push: s(v, "OpenGesture"),
                kick: s(v, "KickGesture"),
                push_delay: f(v, "PushAnimationDelay", 0.25),
                kick_delay: f(v, "KickAnimationDelay", 1.0),
                weapon_delay: f(v, "WeaponAdditiveDelay", 0.1),
            }),
            auto_close: is("DoorOneWayHandOpen").then(|| f(v, "AutoCloseTime", 5.0)),
        });
        let lock = is("BaseLock").then(|| LockFields {
            item_type: item(v, "itemType"),
            can_remove: b(v, "CanRemove", true),
            effect_unlocked: s(v, "effectUnlocked"),
            effect_locked: s(v, "effectLocked"),
            effect_denied: s(v, "effectDenied"),
            effect_code_changed: s(v, "effectCodeChanged"),
            effect_shock: s(v, "effectShock"),
            key_item_type: item(v, "keyItemType"),
        });
        let bag = is("SleepingBag").then(|| {
            let off = |k: &str| v.get("spawnOffset").map_or(0.0, |o| f(o, k, 0.0));
            BagFields {
                seconds_between_reuses: f(v, "secondsBetweenReuses", 300.0),
                nice_name: s(v, "niceName").unwrap_or_else(|| "Unnamed Bag".into()),
                spawn_offset: [off("x"), off("y"), off("z")],
                respawn_type: respawn_type(&s(v, "RespawnType").unwrap_or_default()),
                can_be_public: b(v, "canBePublic", false),
                can_reassign_to_friends: b(v, "canReassignToFriends", true),
                per_player_respawn_cooldown: b(v, "perPlayerRespawnCooldown", false),
                is_static: b(v, "isStatic", false),
                clear_hostile: b(v, "clearHostile", false),
                counts_towards_bag_limit: b(v, "CountsTowardsBagLimit", true),
            }
        });
        let oven = is("BaseOven").then(|| OvenFields {
            temperature: s(v, "temperature").unwrap_or_else(|| "Normal".into()),
            fuel_type: item(v, "fuelType"),
            smelt_speed: f(v, "smeltSpeed", 1.0) as i32,
            fuel_slots: f(v, "fuelSlots", 1.0) as i32,
            input_slots: f(v, "inputSlots", 1.0) as i32,
            output_slots: f(v, "outputSlots", 1.0) as i32,
            allow_byproduct_creation: b(v, "allowByproductCreation", true),
            startup_contents: v
                .get("startupContents")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|a| Some((item(a, "itemDef")?, f(a, "amount", 0.0))))
                .collect(),
            has_open_flame: b(v, "hasOpenFlame", false),
            visual_food: b(v, "visualFood", false),
        });
        let pickup = v.get("pickup").filter(|p| p.is_object()).map(|p| PickupFields {
            enabled: b(p, "enabled", false),
            item_count: f(p, "itemCount", 1.0) as i32,
            item_target: item(p, "itemTarget"),
            require_building_privilege: b(p, "requireBuildingPrivilege", false),
            require_empty_inv: b(p, "requireEmptyInv", false),
            require_hammer: b(p, "requireHammer", false),
            set_condition_from_health: b(p, "setConditionFromHealth", false),
            subtract_condition: f(p, "subtractCondition", 0.0),
        });
        Self {
            door,
            lift: None,
            upgrade_items: names(v, "UpgradeItems"),
            lock,
            bag,
            oven,
            pickup,
            storage_lockable: is("StorageContainer") && b(v, "isLockable", true),
            storage_monitorable: is("StorageContainer") && b(v, "isMonitorable", false),
            only_one_user: b(v, "onlyOneUser", false),
            needs_building_privilege_to_use: b(v, "needsBuildingPrivilegeToUse", false),
            must_be_mounted_to_use: b(v, "mustBeMountedToUse", false),
            max_use_angle: f(v, "maxUseAngle", 27.0),
            max_use_distance: f(v, "maxUseDistance", 1.5),
            require_auth_if_not_locked: (is("StorageContainer") || is("ContainerIOEntity")).then(|| b(v, "requireAuthIfNotLocked", false)),
            container_io_panel: is("ContainerIOEntity").then(|| s(v, "lootPanelName").unwrap_or_else(|| "generic".into())),
            allowed_construction_items: names(v, "allowedConstructionItems"),
            storage_allowed_items: if is("StorageContainer") {
                names(v, "allowedItems").into_iter().chain(item(v, "allowedItem")).chain(item(v, "allowedItem2")).collect()
            } else {
                Vec::new()
            },
            storage_allowed_item: if is("StorageContainer") { [item(v, "allowedItem"), item(v, "allowedItem2")] } else { [None, None] },
            use_cast_noclip_checks: b(v, "useCastNoClipChecks", false),
            firework: super::firework::parse(v, chain),
            confetti: super::firework::parse_confetti(v, chain),
            landmine: super::landmine::parse(v, chain),
            gun_trap: super::turret::parse_gun_trap(v, chain),
            flame_turret: super::turret::parse_flame(v, chain),
            mailbox: super::mailbox::parse(v, chain),
            excavator_arm: super::excavator::parse_arm(v, chain),
            diesel_engine: super::excavator::parse_engine(v, chain),
            container_io: super::container_io::parse(v, chain),
            mounted_weapons: if is("MountedWeapon") {
                let gun = |w: &str, a: &str| Some((item(v, w)?, item(v, a).unwrap_or_default()));
                gun("_weapon", "_attachPoint").into_iter().chain(gun("_weapon2", "_attachPoint2")).collect()
            } else {
                Vec::new()
            },
            modular: super::modular_car::parse(v, chain),
            soil_saturation_max: is("PlanterBox").then(|| f(v, "soilSaturationMax", 1000.0) as i32),
            static_planter: is("PlanterBoxStatic").then(|| {
                let list = v.get("staticPlantsSpawnlist").and_then(Value::as_array).into_iter().flatten();
                (list.filter_map(Value::as_str).map(str::to_owned).collect(), b(v, "randomPerSlot", false), f(v, "respawnCheckTimer", 30.0))
            }),
            paintable_sources: (is("Signage") || is("CarvablePumpkin"))
                .then(|| v.get("paintableSources").and_then(Value::as_array).map_or(0, Vec::len)),
            purchase_tokens: v
                .get("PurchaseOptions")
                .and_then(Value::as_array)
                .map(|o| o.iter().filter_map(|p| item(p, "tokenItem")).collect())
                .unwrap_or_default(),
            weapon_rack: is("WeaponRack").then(|| {
                let n = |k: &str, d: f32| f(v, k, d) as i32;
                let stand = s(v, "Type").as_deref() == Some("Stand");
                let custom = s(v, "CustomRackType").is_some_and(|c| c != "None");
                [i32::from(stand), n("Capacity", 30.0), n("GridCellCountX", 10.0), n("GridCellCountY", 10.0), i32::from(custom)]
            }),
            mannequin_poses: is("Mannequin").then(|| v.get("AvailablePoses").and_then(Value::as_array).map_or(0, |a| a.len() as i32)),
            quarry: super::quarry::parse(v, chain),
            recycler_type: is("Recycler").then(|| ["Green", "Yellow", "Red"].iter().position(|t| s(v, "recyclerType").as_deref() == Some(t)).unwrap_or(0) as i32),
            dropped: is("DroppedItemContainer").then(|| DroppedFields {
                item_based_despawn: b(v, "ItemBasedDespawn", false),
                loot_panel_name: s(v, "lootPanelName").unwrap_or_else(|| "generic".into()),
                only_owner_loot: b(v, "onlyOwnerLoot", false),
            }),
            block_looting: b(v, "blockLooting", false),
            boat_station: is("BoatBuildingStation").then(|| super::boat_fields::StationFields::parse(v)),
            boat_block: is("BoatBuildingBlock").then(|| super::boat_fields::BoatBlockFields::parse(v)),
            wheel: is("SteeringWheel").then(|| super::boat_fields::WheelFields::parse(v)),
            hopper_barrel_mount: is("BoxStorage") && s(v, "HopperMountType").as_deref() == Some("Barrel"),
            hackable_no_decay: is("HackableLockedCrate") && !b(v, "shouldDecay", true),
            held_shield: is("HeldEntity").then(|| b(v, "canBeUsedWithShield", false)),
            deep_sea_weather_lerp: is("DeepSeaManager").then(|| super::weapon::curve(v, "EndWipeProgressToWeatherLerp")),
        }
    }
}
