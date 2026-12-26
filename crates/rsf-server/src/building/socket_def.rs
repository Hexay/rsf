//! `Socket_Base` and its subclasses, and the `SocketMod`s under each socket, as data: the one
//! socket model placement, links and stability share. Behaviour lives in `socket` (TestTarget,
//! DoPlacement), `socket_mod` (DoCheck) and `crate::stability::socket` (IsCompatible, CanConnect).

use rsf_physics::{Quat, Vec3};

/// `ConstructionSocket.Type`.
pub mod socket_type {
    pub const NONE: i32 = 0;
    pub const FOUNDATION: i32 = 1;
    pub const FLOOR: i32 = 2;
    pub const DOORWAY: i32 = 4;
    pub const WALL: i32 = 5;
    pub const FLOOR_FRAME_TRIANGLE: i32 = 10;
    pub const WINDOW: i32 = 11;
    pub const SHUTTERS: i32 = 12;
    pub const WALL_FRAME: i32 = 13;
    pub const FLOOR_FRAME: i32 = 14;
    pub const ELEVATOR: i32 = 17;

    /// The enum's names in value order (building.json writes them as names).
    pub const NAMES: &[&str] = &[
        "None",
        "Foundation",
        "Floor",
        "Misc",
        "Doorway",
        "Wall",
        "Block",
        "Ramp",
        "StairsTriangle",
        "Stairs",
        "FloorFrameTriangle",
        "Window",
        "Shutters",
        "WallFrame",
        "FloorFrame",
        "WindowDressing",
        "DoorDressing",
        "Elevator",
        "DoubleDoorDressing",
    ];
}

/// `ConstructionSocket.BlockType` names in value order.
pub const BLOCK_TYPE_NAMES: &[&str] = &["Building", "Boat"];

/// `ConstructionSocket`'s fields (also `ConstructionSocket_Elevator`'s).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ConstructionSocketDef {
    pub socket_type: i32,
    pub block_type: i32,
    pub rotation_degrees: i32,
    pub rotation_offset: i32,
    pub restrict_placement_rotation: bool,
    pub restrict_placement_angle: bool,
    pub face_angle: f32,
    pub angle_allowed: f32,
    pub wants_inside: bool,
    pub support: f32,
    /// `ConstructionSocket_Elevator.MaxFloor` (0 on other sockets).
    pub max_floor: i32,
}

/// `Socket_Free`'s fields (also `Socket_Free_Snappable`'s).
#[derive(Debug, Clone, PartialEq)]
pub struct FreeDef {
    pub ideal_placement_normal: Vec3,
    pub use_target_normal: bool,
    pub snap_to_target_provided_rotations: bool,
    pub blend_aim_angle: bool,
}

/// The concrete `Socket_Base` type; `Socket_Base.IsCompatible` compares these exactly
/// (`cachedType`), so `Elevator` and `Construction` never match each other there.
#[derive(Debug, Clone, PartialEq)]
pub enum SocketKind {
    Construction(ConstructionSocketDef),
    Elevator(ConstructionSocketDef),
    Terrain {
        placement_height: f32,
        align_to_normal: bool,
    },
    Free(FreeDef),
    FreeSnappable(FreeDef),
    Specific {
        target_socket_name: String,
        use_female_rotation: bool,
        block_placement_on_child_entities: bool,
        can_rotate: bool,
    },
    SpecificFemale {
        rotation_degrees: i32,
        rotation_offset: i32,
        allowed_male_sockets: Vec<String>,
        parent_to_bone: bool,
        bone_name: String,
    },
    Stability {
        support: f32,
    },
    Neighbour,
    Corner,
    BoatBuildingNetting,
}

impl SocketKind {
    /// `GetType()` identity, for `cachedType == cachedType`.
    pub fn type_tag(&self) -> u8 {
        match self {
            SocketKind::Construction(_) => 0,
            SocketKind::Elevator(_) => 1,
            SocketKind::Terrain { .. } => 2,
            SocketKind::Free(_) => 3,
            SocketKind::FreeSnappable(_) => 4,
            SocketKind::Specific { .. } => 5,
            SocketKind::SpecificFemale { .. } => 6,
            SocketKind::Stability { .. } => 7,
            SocketKind::Neighbour => 8,
            SocketKind::Corner => 9,
            SocketKind::BoatBuildingNetting => 10,
        }
    }

    /// `as ConstructionSocket` (the elevator socket is one).
    pub fn construction(&self) -> Option<&ConstructionSocketDef> {
        match self {
            SocketKind::Construction(c) | SocketKind::Elevator(c) => Some(c),
            _ => None,
        }
    }
}

/// A `Socket_Base` PrefabAttribute.
#[derive(Debug, Clone, PartialEq)]
pub struct Socket {
    /// `socketName`: the prefab-relative hierarchy path; `CreateBuilding.socket` pools it.
    pub name: String,
    pub kind: SocketKind,
    pub male: bool,
    pub male_dummy: bool,
    pub female: bool,
    pub female_dummy: bool,
    pub female_no_stability: bool,
    pub monogamous: bool,
    /// `position` / `rotation` (= worldPosition/worldRotation, root space).
    pub position: Vec3,
    pub rotation: Quat,
    /// `localPosition` / `localRotation` (relative to the parent GameObject).
    pub local_position: Vec3,
    pub local_rotation: Quat,
    pub select_center: Vec3,
    pub select_size: Vec3,
    /// `socketMods`, `GetComponentsInChildren` order (grouped ones included; see `SocketModDef`).
    pub mods: Vec<SocketModDef>,
}

impl Socket {
    /// `Socket_Base.ConnectsBuildings` (false only for `CornerSocket`).
    pub fn connects_buildings(&self) -> bool {
        !matches!(self.kind, SocketKind::Corner)
    }

    /// `ConstructionSocket.support` / `StabilitySocket.support`; `None` for other classes.
    pub fn support(&self) -> Option<f32> {
        match &self.kind {
            SocketKind::Construction(c) | SocketKind::Elevator(c) => Some(c.support),
            SocketKind::Stability { support } => Some(*support),
            _ => None,
        }
    }

    /// `new Bounds(selectCenter, selectSize)`.
    pub fn select(&self) -> rsf_physics::vanilla::Bounds {
        rsf_physics::vanilla::Bounds::from_size(self.select_center, self.select_size)
    }
}

/// A `SocketMod` subclass with the fields its `DoCheck` reads.
#[derive(Debug, Clone, PartialEq)]
pub enum ModKind {
    TerrainCheck {
        wants_in_terrain: bool,
        prevent_world_layer_in_monuments: bool,
    },
    /// `SocketMod_Grouping`: passes when any child mod passes.
    Grouping,
    AngleCheck {
        world_normal: Vec3,
        within_degrees: f32,
        use_placement_normal: bool,
    },
    SphereCheck {
        radius: f32,
        layer_mask: i32,
        wants_collide: bool,
        require_monument: bool,
        ignore_anti_large_vehicle_check: bool,
        entity_whitelist: Vec<u32>,
    },
    AreaCheck {
        center: Vec3,
        extents: Vec3,
        layer_mask: i32,
        wants_inside: bool,
        ignore_anti_large_vehicle_check: bool,
    },
    InWater {
        wants_in_water: bool,
        exclude_artificial_water: bool,
    },
    PlantCheck {
        can_be_potted: bool,
        radius: f32,
        layer_mask: i32,
        wants_collide: bool,
    },
    /// `SocketMod_BuildingBlock` (`boat` = the `SocketMod_BoatBuildingNetting` override, which
    /// looks for netting instead of blocks).
    BuildingBlock {
        radius: f32,
        layer_mask: i32,
        wants_collide: bool,
        boat: bool,
    },
    EntityCheck {
        radius: f32,
        layer_mask: i32,
        wants_collide: bool,
        entity_types: Vec<u32>,
    },
    Inside {
        wants_inside: bool,
    },
    /// No `DoCheck` of its own: it moves the placement (`ModifyPlacement`).
    Attraction(super::socket_mod_attraction::Attraction),
    /// Types placement does not evaluate yet (roads, boats…) and hot spots (female sockets only: never checked), by name.
    Other(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct SocketModDef {
    pub kind: ModKind,
    pub position: Vec3,
    pub rotation: Quat,
    pub local_position: Vec3,
    pub local_rotation: Quat,
    /// `SocketGrouping`: the index (in the socket's `mods`) of the grouping on the parent
    /// GameObject. Grouped mods run only through their grouping.
    pub grouping: Option<usize>,
    /// `FailedPhrase` (token, English) when set.
    pub failed_phrase: Option<(String, String)>,
}
