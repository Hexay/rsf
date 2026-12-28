//! Construction data per prefab: vanilla's `Construction` PrefabAttribute with its grades, sockets
//! (+ SocketMods), DeployVolumes, BuildingProximity points, DeployShell and Deployable. Loaded once
//! (`load`) from the truth dump's building.json and placebake's placement.json; read-only after.
//! Poses are root-space (`PrefabAttribute.worldPosition/worldRotation`). Layout: docs/server/BUILDING.md.

use std::collections::HashMap;
use std::sync::Arc;

use bevy_ecs::prelude::Resource;
use rsf_physics::{Quat, Vec3};

use super::socket_def::Socket;

/// `BuildingGrade.Enum`.
pub mod grade {
    pub const NONE: i32 = -1;
    pub const TWIGS: i32 = 0;
    pub const WOOD: i32 = 1;
    pub const STONE: i32 = 2;
    pub const METAL: i32 = 3;
    pub const TOP_TIER: i32 = 4;
    pub const COUNT: i32 = 5;

    /// building.json's `type` / `grade` names.
    pub fn from_name(name: &str) -> i32 {
        match name {
            "Twigs" => TWIGS,
            "Wood" => WOOD,
            "Stone" => STONE,
            "Metal" => METAL,
            "TopTier" => TOP_TIER,
            _ => NONE,
        }
    }
}

/// `UnityEngine.Bounds` (center, extents).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Bounds {
    pub center: Vec3,
    pub extents: Vec3,
}

/// `ItemAmount` with its item resolved.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cost {
    pub itemid: i32,
    pub amount: f32,
}

/// A `BuildingGrade` asset (shared by every construction of that grade and skin).
#[derive(Debug, Clone, PartialEq)]
pub struct GradeAsset {
    pub name: String,
    pub grade: i32,
    pub skin: u64,
    pub base_health: f32,
    pub base_cost: Vec<Cost>,
    pub always_unlock: bool,
    /// `damageProtecton`: the ProtectionProperties a block of this grade takes damage through.
    pub damage_protection: Option<String>,
}

/// A `ConstructionGrade` component of one construction.
#[derive(Debug, Clone, PartialEq)]
pub struct ConstructionGrade {
    pub grade: i32,
    pub skin: u64,
    /// The `BuildingGrade` asset name (`twigs`, `wood`, …), a key into `BuildingDefs::grades`.
    pub asset: String,
    /// `maxHealth`: `baseHealth × healthMultiplier`.
    pub max_health: f32,
    /// `CostToBuild()` (from grade None): what placing or upgrading into this grade takes.
    pub cost: Vec<Cost>,
    /// `skinObject` prefab path: the block's colliders at this grade.
    pub skin_prefab: Option<String>,
}

/// One `DeployVolume` subclass with its pose.
#[derive(Debug, Clone, PartialEq)]
pub enum VolumeShape {
    Obb {
        center: Vec3,
        size: Vec3,
    },
    Sphere {
        center: Vec3,
        radius: f32,
    },
    Capsule {
        center: Vec3,
        radius: f32,
        height: f32,
    },
    /// `DeployVolumeEntityBounds`: the root entity's bounds.
    EntityBounds,
    /// `DeployVolumeEntityBoundsReverse`: other entities' volumes against our bounds.
    EntityBoundsReverse,
    /// `DeployVolumeRequireBoatBuildingVolume` with its points' root-space positions (`None`: a bake without
    /// them, which blocks everywhere).
    BoatBuildArea { points: Option<Vec<Vec3>> },
}

#[derive(Debug, Clone, PartialEq)]
pub struct DeployVolume {
    pub shape: VolumeShape,
    pub position: Vec3,
    pub rotation: Quat,
    /// `layers` (LayerMask).
    pub layers: i32,
    /// `ignore` (ColliderInfo.Flags).
    pub ignore: i32,
    /// `entityMode == IncludeList`.
    pub include_list: bool,
    /// `entityList` and every `entityGroups` list, as prefab ids.
    pub entity_list: Vec<u32>,
    pub entity_groups: Vec<Vec<u32>>,
}

/// The `Deployable` PrefabAttribute of a deployable construction.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Deployable {
    pub place_effect: Option<String>,
    pub set_socket_parent: bool,
    pub wants_instance_data: bool,
    pub copy_inventory_from_item: bool,
    pub upgrades_to: Option<String>,
}

/// `Construction`: everything placement reads about one prefab.
#[derive(Debug, Clone, Default)]
pub struct Construction {
    pub prefab_id: u32,
    pub path: String,
    /// `info.name` (English), for "Too close to {0}".
    pub name: String,
    pub is_building_block: bool,
    pub can_bypass_building_permission: bool,
    pub can_place_on_roads: bool,
    pub can_rotate_after_placement: bool,
    pub check_volume_on_rotate: bool,
    pub max_place_distance: f32,
    pub hold_to_place_duration: f32,
    pub force_y: Option<f32>,
    pub enforce_los_against_parent: bool,
    /// `alternativeLOSChecks && alternativeLOSPositions.Length > 0` (with the replicated
    /// `alternativeLOSChecks_enabled`, true): the positions; empty when off.
    pub alternative_los: Vec<Vec3>,
    pub deploy_offset: Option<Vec3>,
    pub rotation_amount: Vec3,
    pub place_effect: Option<String>,
    pub cost_multiplier: f32,
    pub check_volume_on_upgrade: bool,
    /// `grades`; `defaultGrade` is the first.
    pub grades: Vec<ConstructionGrade>,
    /// `allSockets`, in prefab order; the same list as W3's `BlockDef.sockets`.
    pub sockets: Arc<Vec<Socket>>,
    pub volumes: Vec<DeployVolume>,
    /// `allProximities`' root-space positions.
    pub proximities: Vec<Vec3>,
    /// A `DeployShell` exists (`Planner.HasLineOfSight` pads by its 0.025).
    pub has_shell: bool,
    pub deployable: Option<Deployable>,
    /// The root `BaseEntity.bounds`.
    pub bounds: Bounds,
    /// The root GameObject's layer.
    pub layer: u8,
    /// `StabilityEntity.grounded`.
    pub grounded: bool,
    pub is_sleeping_bag: bool,
    /// The root entity's script (`BuildingBlock`, `Door`, `Workbench`, `GrowableEntity`, …).
    pub entity_type: String,
    /// `DecayEntity.canBeDemolished` (`IsDemolishSupported`; BuildingBlock always is).
    pub can_be_demolished: bool,
    /// A `Door` exactly (its `Save` part is `base::door_model`'s, for every door class).
    pub door: bool,
}

impl Construction {
    pub fn default_grade(&self) -> Option<&ConstructionGrade> {
        self.grades.first()
    }

    /// port: Construction.GetGrade — the grade of that type and skin, else the default.
    #[crate::probe::hit]
    pub fn grade(&self, grade: i32, skin: u64) -> Option<&ConstructionGrade> {
        self.grades
            .iter()
            .find(|g| g.grade == grade && g.skin == skin)
            .or_else(|| self.default_grade())
    }

    pub fn socket(&self, name: &str) -> Option<usize> {
        self.sockets.iter().position(|s| s.name == name)
    }
}

/// Every construction by prefab id, plus the grade assets.
#[derive(Resource, Debug, Clone, Default)]
pub struct BuildingDefs {
    pub constructions: HashMap<u32, Arc<Construction>>,
    pub grades: Vec<GradeAsset>,
    /// `ItemModDeployable.entityPrefab` per itemid (items.json): what a planner item deploys.
    pub item_deployables: HashMap<i32, u32>,
    /// placebake `--extra` (extra.json beside placement.json): lock deployables, key blueprint.
    pub extra: crate::base::defs::BaseDefs,
    /// The grade skins' conditional models (conditional.json).
    pub conditional: super::skin::ConditionalDefs,
    /// `GroundWatch` / `DestroyOnGroundMissing` per prefab id (placement.json).
    pub ground: HashMap<u32, Arc<super::ground_watch::GroundWatchSet>>,
    pub wallpaper: super::wallpaper::settings::WallpaperSettings,
}

impl BuildingDefs {
    /// port: PrefabAttribute.Library.Find(uint) — `PrefabAttribute.server.Find<Construction>(prefabID)`
    #[crate::probe::hit]
    pub fn get(&self, prefab: u32) -> Option<Arc<Construction>> {
        self.constructions.get(&prefab).cloned()
    }

    pub fn grade_asset(&self, name: &str) -> Option<&GradeAsset> {
        self.grades.iter().find(|g| g.name == name)
    }

    /// port: ConstructionGrade.CostToBuild(BuildingGrade.Enum) — `fromGrade`; `UpdateCosts`: each base cost
    /// `Mathf.Ceil(amount × construction.costMultiplier × (0.2 from its own grade, else 1) ×
    /// Decay.GetCostMultiplier(grade))`; `None` → the dump's `costToBuild`.
    #[crate::probe::hit]
    pub fn cost_to_build(
        &self,
        c: &Construction,
        g: &ConstructionGrade,
        from: i32,
        convar_multiplier: f32,
    ) -> Vec<Cost> {
        let Some(asset) = self.grade_asset(&g.asset) else {
            return g.cost.clone();
        };
        let num: f32 = if from == asset.grade { 0.2 } else { 1.0 };
        asset
            .base_cost
            .iter()
            .map(|b| {
                // Mono evaluates the float product wide and narrows at the call.
                let v = b.amount as f64
                    * c.cost_multiplier as f64
                    * num as f64
                    * convar_multiplier as f64;
                Cost {
                    itemid: b.itemid,
                    amount: (v as f32).ceil(),
                }
            })
            .collect()
    }
}
