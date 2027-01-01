//! `BaseVehicle` / `BaseMountable` prefab fields the vehicle runtime reads (`crate::vehicle`).

use serde_json::Value;

pub mod crane_fields;

/// `BaseVehicle.MountPointInfo`.
#[derive(Debug, Clone, PartialEq)]
pub struct MountPoint {
    pub is_driver: bool,
    /// The seat prefab (path, lowercase as dumped).
    pub prefab: String,
    pub pos: [f32; 3],
    pub rot: [f32; 3],
    /// `bone`: empty for a seat on the root.
    pub bone: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct VehicleFields {
    /// `mountPoints` (a vehicle) — empty for a plain mountable.
    pub mount_points: Vec<MountPoint>,
    /// `BaseMountable.maxMountDistance`.
    pub max_mount_distance: f32,
    /// `BaseMountable.mountLOSVertOffset`, with `checkPlayerLosOnMount` only.
    pub mount_los: Option<f32>,
    /// `Bike.poweredBy == Human` (`CanSprint`).
    pub can_sprint: bool,
    /// `Bike.sidecarPhysicsHinge != null` (`hasSidecar`).
    pub has_sidecar: bool,
    /// The `*StoragePrefab` fields (`fuelStoragePrefab`, `rocketStoragePrefab`, …): field name →
    /// child prefab, lowercase (a path, or `Type:name` for a prefab-nested one).
    pub storages: Vec<(String, String)>,
    /// `BaseHelicopter.explosionEffect` / `fireBall` (paths).
    pub explosion_effect: Option<String>,
    pub fireball: Option<String>,
    /// `GetCollisionFX()` (path): `BaseHelicopter.crashEffect`, a submarine's `aboveWatercollisionEffect`, the others' `collisionEffect`.
    pub crash_effect: Option<String>,
    /// `BaseSubmarine.underWatercollisionEffect` (path).
    pub underwater_crash_effect: Option<String>,
    /// `GroundVehicle.minCollisionDamageForce`, `maxCollisionDamageForce`, `collisionDamageMultiplier`.
    pub collision_force: Option<[f32; 3]>,
    /// `BaseMountable.allowSleeperMounting`.
    pub allow_sleeper_mounting: bool,
    /// `BaseSubmarine.internalAccessStorage`.
    pub internal_access_storage: bool,
    /// `BaseMountable.AllowForceMountWhenRestrained`.
    pub allow_force_mount_when_restrained: bool,
    /// `BaseMountable.mountSyncType`: riders parented to the seat — `Some(false)` Parent (all),
    /// `Some(true)` ParentAIOnly (HumanNPCs); `None` RepositionPerFrame.
    pub mount_parent: Option<bool>,
    /// `BaseMountable.rigidBody != null` (a sofa's, a car module's and an arcade's is null).
    pub has_rigid_body: bool,
    /// `BaseMountable.canDrinkWhileMounted`.
    pub can_drink_while_mounted: bool,
    /// `BaseMountable.protectsFromAnimals`.
    pub protects_from_animals: bool,
    /// `BaseMountable.canWieldItems`.
    pub can_wield_items: bool,
    /// `BaseMountable.allowedGestures == UpperBody`.
    pub upper_body_gestures: bool,
    /// `ModularCarSeat.providesComfort`.
    pub provides_comfort: f32,
    /// `PlayerHelicopter.fuelGaugeMax` (0: not a PlayerHelicopter).
    pub fuel_gauge_max: f32,
    /// `BaseMountable.mountPose` (`PlayerModel.MountPoses`).
    pub mount_pose: i32,
    /// `BaseMountable.mountTimeStatType` as its `currentTimeCategory` bit (Flying 8, Boating 16,
    /// Driving 64; None 0).
    pub mount_time_category: i32,
    /// `Catapult.reloadTime`.
    pub reload_time: f32,
    /// `BatteringRam.timeBetweenFire`.
    pub time_between_fire: f32,
    /// The `*Effect` path fields (`openEffect`, `closeEffect`, …): field name → path.
    pub effects: Vec<(String, String)>,
    /// `MagnetCrane.OnTriggers`: the GameObjects active only while the engine is on.
    pub on_triggers: Vec<String>,
    /// `riderProtection` of a `Bike` or `Snowmobile`, a `TrainEngine`'s `driverProtection`, a `VehicleModuleSeating`'s
    /// `passengerProtection`.
    pub rider_protection: Option<String>,
    /// `BallistaGun` and its subtypes.
    pub gun: Option<super::ballista_fields::GunFields>,
    pub mlrs: Option<super::mlrs_fields::MlrsFields>,
    pub ram: Option<super::ram_fields::RamFields>,
    pub catapult: Option<super::catapult::CatapultFields>,
    pub crane: Option<crane_fields::CraneFields>,
    /// `BaseBoat.preventDecayIndoors` (false off a boat; the Tugboat's is false).
    pub prevent_decay_indoors: bool,
    /// `BaseVehicle.HasBuildingPrivilege`
    pub has_building_privilege: bool,
    /// `TrainCar.decayTimeMultiplier` (1 off a train).
    pub decay_time_multiplier: f32,
    /// `TrainCarUnloadable.wagonType` is Ore or Fuel.
    pub ore_or_fuel_wagon: bool,
    /// `TrainCarUnloadable.wagonType`
    pub wagon_type: Option<String>,
    /// `TrainCarUnloadableLoot.lootLayouts`: the crates' paths.
    pub loot_layouts: Vec<Vec<String>>,
    /// `RidableHorse.pullingPlayerModifiers`.
    pub pulling_player_modifiers: Vec<super::modifier_defs::ModifierDef>,
    /// `HotAirBalloonArmor.AdditionalHealth` (an equipment entity's only vehicle field).
    pub hab_armor_health: Option<f32>,
    pub clip: SeatClip,
    pub dismount: Dismount,
    /// Engine and fuel fields (`truth::vehicle_engine`).
    pub engine: Option<super::vehicle_engine::EngineFields>,
    pub train_hit: Option<super::train_hits::CarHit>,
    /// A helicopter's `wheels[].groundedFlag` (`Reserved1`..`3`) as flag bits; the attack heli
    /// has none (never `IsGrounded`).
    pub wheel_flags: Vec<i32>,
    /// `BaseVehicle.explosionForceMultiplier` / `explosionForceMax`.
    pub explosion_force: rsf_vehicle::mountable::ExplosionForce,
    /// A modular car's or bike's `CarPhysics` settings and wheels (`truth::car_fields`).
    pub car: Option<super::car_fields::CarFields>,
    /// `MotorRowboat.UpdateDrag`'s fields (`item_physics::physx::buoyancy_defs`).
    pub rowboat_drag: Option<RowboatDrag>,
    pub boat: Option<super::boat_fields::BoatFields>,
    pub sub: Option<rsf_vehicle::sub_drive::SubFields>,
    pub balloon: Option<rsf_vehicle::balloon_lift::BalloonFields>,
    pub dpv: Option<rsf_vehicle::dpv_drive::DpvFields>,
}

/// `MotorRowboat`'s drag fields, C# initializers as defaults.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RowboatDrag {
    pub angular_base: f32,
    pub angular_velocity: f32,
    pub engine_off_angular: f32,
    pub engine_off_water: f32,
    pub land: f32,
    pub off_axis: f32,
    pub water: f32,
}

fn rowboat_drag(v: &Value, chain: &[String]) -> Option<RowboatDrag> {
    if !chain.iter().any(|c| c == "MotorRowboat") {
        return None;
    }
    let f = |k: &str, d: f64| v.get(k).and_then(Value::as_f64).unwrap_or(d) as f32;
    Some(RowboatDrag {
        angular_base: f("angularDragBase", 0.5),
        angular_velocity: f("angularDragVelocity", 0.5),
        engine_off_angular: f("engineOffAngularDragMultiplier", 1.0),
        engine_off_water: f("engineOffWaterDragMultiplier", 1.0),
        land: f("landDrag", 0.2),
        off_axis: f("offAxisDrag", 1.0),
        water: f("waterDrag", 0.8),
    })
}

/// `BaseMountable` / `BaseVehicle` dismount fields (`vehicle::dismount_pos`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Dismount {
    /// `GetDismountCheckStart`'s offset back along and up the anchor, by `mountPose` (Chair,
    /// SitGeneric; others none).
    pub back: f32,
    pub up: f32,
    /// `BaseVehicle.dismountStyle == Closest`
    pub closest: bool,
    /// `legacyDismount`
    pub legacy: bool,
    /// `BaseVehicle.childMountableHandleDismountPoints`
    pub child_handles: bool,
    /// `BaseMountable.ignoreVehicleParent`
    pub ignore_vehicle_parent: bool,
}

/// `PlayerModel.MountPoses` in value order (0..=38); `Standing` is 128.
const MOUNT_POSES: [&str; 39] = [
    "Chair", "Driving", "Horseback", "HeliUnarmed", "HeliArmed", "HandMotorBoat", "MotorBoatPassenger", "SitGeneric",
    "SitRaft", "StandDrive", "SitShootingGeneric", "SitMinicopter_Pilot", "SitMinicopter_Passenger", "ArcadeLeft",
    "ArcadeRight", "SitSummer_Ring", "SitSummer_BoogieBoard", "SitCarPassenger", "SitSummer_Chair", "SitRaft_NoPaddle",
    "Sit_SecretLab", "Sit_Workcart", "Sit_Cardgame", "Sit_Crane", "Sit_Snowmobile_Shooting", "Sit_RetroSnowmobile_Shooting",
    "Driving_Snowmobile", "ZiplineHold", "Sit_Locomotive", "Sit_Throne", "Parachute", "Sit_DPV", "Standing_Ballista",
    "Sit_BatteringRam", "VineSwinging", "Sit_Ejectorseat", "Sit_Beanbag", "Steering_Boat", "Run_WaterWheel",
];

fn mount_pose(name: &str) -> i32 {
    if name == "Standing" {
        return 128;
    }
    MOUNT_POSES.iter().position(|&n| n == name).map_or(0, |i| i as i32)
}

fn dismount(v: &Value) -> Dismount {
    let b = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
    let (back, up) = match v.get("mountPose").and_then(Value::as_str) {
        Some("Chair") => (0.32, 0.25),
        Some("SitGeneric") => (0.26, 0.25),
        _ => (0.0, 0.0),
    };
    Dismount {
        back,
        up,
        closest: v.get("dismountStyle").and_then(Value::as_str) == Some("Closest"),
        legacy: b("legacyDismount"),
        child_handles: b("childMountableHandleDismountPoints"),
        ignore_vehicle_parent: b("ignoreVehicleParent"),
    }
}

/// `BaseMountable` / `BaseVehicle` seat clipping fields (`IsSeatClipping`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SeatClip {
    /// `clippingAndVisChecks`
    pub checks: bool,
    /// `clippingCheckRadius`
    pub radius: f32,
    /// `clippingChecksLocation == HeadOnly`
    pub head_only: bool,
    /// `customPlayerCollider.radius` when `modifiesPlayerCollider`.
    pub collider_radius: Option<f32>,
    /// `BaseVehicle.checkVehicleClipping`
    pub vehicle_clipping: bool,
    /// `BaseVehicle.clippingChecks == Always` (`VehicleFixedUpdate`'s seat checks)
    pub always: bool,
    /// `BaseVehicle.clippingAiChecks == PlayerOnly`
    pub players_only: bool,
}

impl SeatClip {
    /// The check radius of `this` for `mountable`'s seat (`IsSeatClipping(BaseMountable)`).
    pub fn radius_for(&self, mountable: &SeatClip) -> f32 {
        mountable.collider_radius.map_or(self.radius, |r| self.radius.min(r))
    }
}

pub fn seat_clip(v: &Value) -> SeatClip {
    let b = |k: &str, d: bool| v.get(k).and_then(Value::as_bool).unwrap_or(d);
    SeatClip {
        checks: b("clippingAndVisChecks", false),
        radius: v.get("clippingCheckRadius").and_then(Value::as_f64).unwrap_or(0.4) as f32,
        head_only: v.get("clippingChecksLocation").and_then(Value::as_str).is_none_or(|s| s == "HeadOnly"),
        collider_radius: b("modifiesPlayerCollider", false)
            .then(|| v.get("customPlayerCollider").and_then(|c| c.get("radius")).and_then(Value::as_f64).unwrap_or(0.0) as f32),
        vehicle_clipping: b("checkVehicleClipping", false),
        always: v.get("clippingChecks").and_then(Value::as_str) == Some("Always"),
        players_only: v.get("clippingAiChecks").and_then(Value::as_str) == Some("PlayerOnly"),
    }
}

impl VehicleFields {
    pub fn effect(&self, field: &str) -> Option<&str> {
        self.effects.iter().find(|(k, _)| k == field).map(|(_, p)| p.as_str())
    }
}

fn v3(v: Option<&Value>) -> [f32; 3] {
    ["x", "y", "z"].map(|k| v.and_then(|o| o.get(k)).and_then(Value::as_f64).unwrap_or(0.0) as f32)
}

/// `None` unless the prefab is a `BaseMountable` or a `HotAirBalloon` (no mountable, but its
/// `fuelStoragePrefab` is opened by `vehicle::loot`).
pub fn parse(v: &Value, chain: &[String]) -> Option<VehicleFields> {
    if !chain.iter().any(|c| c == "BaseMountable" || c == "HotAirBalloon" || c == "HotAirBalloonEquipment") {
        return None;
    }
    let mount_points = v
        .get("mountPoints")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|m| {
                    Some(MountPoint {
                        is_driver: m.get("isDriver").and_then(Value::as_bool).unwrap_or(false),
                        prefab: m.get("prefab")?.as_str()?.to_owned(),
                        pos: v3(m.get("pos")),
                        rot: v3(m.get("rot")),
                        bone: m.get("bone").and_then(Value::as_str).unwrap_or_default().to_owned(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(VehicleFields {
        mount_points,
        max_mount_distance: v.get("maxMountDistance").and_then(Value::as_f64).unwrap_or(1.5) as f32,
        mount_los: (v.get("checkPlayerLosOnMount").and_then(Value::as_bool) == Some(true))
            .then(|| v.get("mountLOSVertOffset").and_then(Value::as_f64).unwrap_or(0.5) as f32),
        can_sprint: v.get("poweredBy").and_then(Value::as_str) == Some("Human"),
        has_sidecar: v.get("sidecarPhysicsHinge").is_some_and(|s| !s.is_null()),
        storages: v
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(k, _)| k.ends_with("StoragePrefab") || *k == "storagePrefab" || *k == "storageUnitPrefab" || *k == "headPrefab" || k.starts_with("drawBridge"))
            .filter_map(|(k, p)| Some((k.clone(), p.as_str()?.to_lowercase())))
            .collect(),
        explosion_effect: v.get("explosionEffect").and_then(Value::as_str).map(str::to_owned),
        fireball: v.get("fireBall").and_then(Value::as_str).map(str::to_owned),
        crash_effect: ["crashEffect", "collisionEffect", "aboveWatercollisionEffect"].iter().find_map(|k| v.get(*k)).and_then(Value::as_str).map(str::to_owned),
        underwater_crash_effect: v.get("underWatercollisionEffect").and_then(Value::as_str).map(str::to_owned),
        collision_force: (|| {
            let f = |k: &str| v.get(k).and_then(Value::as_f64).map(|x| x as f32);
            Some([f("minCollisionDamageForce")?, f("maxCollisionDamageForce")?, f("collisionDamageMultiplier")?])
        })(),
        allow_sleeper_mounting: v.get("allowSleeperMounting").and_then(Value::as_bool).unwrap_or(false),
        internal_access_storage: v.get("internalAccessStorage").and_then(Value::as_bool).unwrap_or(false),
        allow_force_mount_when_restrained: v.get("AllowForceMountWhenRestrained").and_then(Value::as_bool).unwrap_or(false),
        has_rigid_body: v.get("rigidBody").is_some_and(|r| !r.is_null()),
        can_drink_while_mounted: v.get("canDrinkWhileMounted").and_then(Value::as_bool).unwrap_or(true),
        protects_from_animals: v.get("protectsFromAnimals").and_then(Value::as_bool).unwrap_or(true),
        can_wield_items: v.get("canWieldItems").and_then(Value::as_bool).unwrap_or(true),
        upper_body_gestures: v.get("allowedGestures").and_then(Value::as_str) == Some("UpperBody"),
        provides_comfort: v.get("providesComfort").and_then(Value::as_f64).unwrap_or(0.0) as f32,
        fuel_gauge_max: v.get("fuelGaugeMax").and_then(Value::as_f64).unwrap_or(0.0) as f32,
        mount_parent: match v.get("mountSyncType").and_then(Value::as_str) {
            Some("Parent") => Some(false),
            Some("ParentAIOnly") => Some(true),
            _ => None,
        },
        mount_pose: v.get("mountPose").and_then(Value::as_str).map_or(0, mount_pose),
        mount_time_category: match v.get("mountTimeStatType").and_then(Value::as_str) {
            Some("Flying") => 8,
            Some("Boating") => 16,
            Some("Driving") => 64,
            _ => 0,
        },
        reload_time: v.get("reloadTime").and_then(Value::as_f64).unwrap_or(6.0) as f32,
        time_between_fire: v.get("timeBetweenFire").and_then(Value::as_f64).unwrap_or(4.5) as f32,
        effects: v
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(k, _)| k.ends_with("Effect"))
            .filter_map(|(k, p)| Some((k.clone(), p.as_str()?.to_owned())))
            .collect(),
        on_triggers: v
            .get("OnTriggers")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|g| Some(g.as_str()?.trim_start_matches("GameObject:").to_owned())).collect())
            .unwrap_or_default(),
        rider_protection: ["riderProtection", "driverProtection", "passengerProtection"]
            .iter()
            .find_map(|k| v.get(*k).and_then(Value::as_str))
            .map(|s| super::fields::ref_name(s).to_owned()),
        gun: super::ballista_fields::parse(v, chain),
        mlrs: super::mlrs_fields::parse(v, chain),
        ram: super::ram_fields::parse(v, chain),
        catapult: super::catapult::parse(v, chain),
        crane: crane_fields::parse(v, chain),
        prevent_decay_indoors: chain.iter().any(|c| c == "BaseBoat") && v.get("preventDecayIndoors").and_then(Value::as_bool).unwrap_or(true),
        has_building_privilege: v.get("HasBuildingPrivilege").and_then(Value::as_bool).unwrap_or(false),
        decay_time_multiplier: v.get("decayTimeMultiplier").and_then(Value::as_f64).unwrap_or(1.0) as f32,
        ore_or_fuel_wagon: matches!(v.get("wagonType").and_then(Value::as_str), Some("Ore" | "Fuel")),
        wagon_type: v.get("wagonType").and_then(Value::as_str).map(str::to_owned),
        loot_layouts: super::wagon_loot::layouts(v.get("lootLayouts")),
        hab_armor_health: chain.iter().any(|c| c == "HotAirBalloonArmor").then(|| v.get("AdditionalHealth").and_then(Value::as_f64).unwrap_or(100.0) as f32),
        pulling_player_modifiers: super::modifier_defs::parse_defs(v.get("pullingPlayerModifiers")),
        clip: seat_clip(v),
        dismount: dismount(v),
        engine: super::vehicle_engine::parse(v, chain),
        train_hit: super::train_hits::car(v),
        wheel_flags: v
            .get("wheels")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|w| Some(128 << (w.get("groundedFlag")?.as_str()?.strip_prefix("Reserved")?.parse::<i32>().ok()? - 1))).collect())
            .unwrap_or_default(),
        explosion_force: rsf_vehicle::mountable::ExplosionForce {
            multiplier: v.get("explosionForceMultiplier").and_then(Value::as_f64).unwrap_or(100.0) as f32,
            max: v.get("explosionForceMax").and_then(Value::as_f64).unwrap_or(10000.0) as f32,
        },
        car: super::car_fields::parse(v, chain),
        rowboat_drag: rowboat_drag(v, chain),
        boat: super::boat_fields::parse(v, chain),
        sub: super::boat_fields::parse_sub(v, chain),
        balloon: super::boat_fields::parse_balloon(v, chain),
        dpv: super::boat_fields::parse_dpv(v, chain),
    })
}
