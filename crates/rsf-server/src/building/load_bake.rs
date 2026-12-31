//! Sockets (from either source's fields), and placement.json (tools/placebake) → socket mods,
//! deploy volumes, proximities, deployable, root entity facts. Fields are the type tree's names;
//! bools arrive as 0/1 (bake) or true/false (truth), enums as values or names.

use rsf_physics::{Quat, Vec3};
use serde_json::Value as Json;

use super::boat_socket::BoatMod;
use super::defs::{DeployVolume, Deployable, VolumeShape};
use super::json::{
    vec3_list,
    bool_of, bounds_of, enum_of, f32_of, f32_or, i32_of, mask, pose, prefab_ids, str_of, vec3_of,
};
use super::socket_def::{
    BLOCK_TYPE_NAMES, ConstructionSocketDef, FreeDef, ModKind, Socket, SocketKind, SocketModDef,
    socket_type,
};

fn construction_socket(f: &Json) -> ConstructionSocketDef {
    ConstructionSocketDef {
        socket_type: enum_of(f, "socketType", socket_type::NAMES),
        block_type: enum_of(f, "blockType", BLOCK_TYPE_NAMES),
        rotation_degrees: i32_of(f, "rotationDegrees"),
        rotation_offset: i32_of(f, "rotationOffset"),
        restrict_placement_rotation: bool_of(f, "restrictPlacementRotation"),
        restrict_placement_angle: bool_of(f, "restrictPlacementAngle"),
        face_angle: f32_of(f, "faceAngle"),
        angle_allowed: f32_of(f, "angleAllowed"),
        wants_inside: bool_of(f, "wantsInside"),
        support: f32_or(f, "support", 1.0),
        max_floor: i32_of(f, "MaxFloor"),
    }
}

fn free(f: &Json) -> FreeDef {
    FreeDef {
        ideal_placement_normal: vec3_of(f, "idealPlacementNormal"),
        use_target_normal: bool_of(f, "useTargetNormal"),
        snap_to_target_provided_rotations: bool_of(f, "snapToTargetProvidedRotations"),
        blend_aim_angle: bool_of(f, "blendAimAngle"),
    }
}

fn socket_kind(ty: &str, f: &Json) -> Option<SocketKind> {
    Some(match ty {
        "ConstructionSocket" => SocketKind::Construction(construction_socket(f)),
        "ConstructionSocket_Elevator" => SocketKind::Elevator(construction_socket(f)),
        "Socket_Terrain" => SocketKind::Terrain {
            placement_height: f32_of(f, "placementHeight"),
            align_to_normal: bool_of(f, "alignToNormal"),
        },
        "Socket_Free" => SocketKind::Free(free(f)),
        "Socket_Free_Snappable" => SocketKind::FreeSnappable(free(f)),
        "Socket_Specific" => SocketKind::Specific {
            target_socket_name: str_of(f, "targetSocketName"),
            use_female_rotation: bool_of(f, "useFemaleRotation"),
            block_placement_on_child_entities: bool_of(f, "blockPlacementOnChildEntities"),
            can_rotate: bool_of(f, "canRotate"),
        },
        "Socket_Specific_Female" => SocketKind::SpecificFemale {
            rotation_degrees: i32_of(f, "rotationDegrees"),
            rotation_offset: i32_of(f, "rotationOffset"),
            allowed_male_sockets: f
                .get("allowedMaleSockets")
                .and_then(Json::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Json::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default(),
            parent_to_bone: bool_of(f, "parentToBone"),
            bone_name: str_of(f, "boneName"),
        },
        "StabilitySocket" => SocketKind::Stability {
            support: f32_or(f, "support", 1.0),
        },
        "NeighbourSocket" => SocketKind::Neighbour,
        "CornerSocket" => SocketKind::Corner,
        "Socket_BoatBuildingNetting" => SocketKind::BoatBuildingNetting {
            align_to_normal: bool_of(f, "alignToNormal"),
        },
        _ => return None,
    })
}

fn mod_kind(ty: &str, f: &Json) -> ModKind {
    let radius = f32_of(f, "sphereRadius");
    let layer_mask = mask(f, "layerMask");
    let wants_collide = bool_of(f, "wantsCollide");
    match ty {
        "SocketMod_TerrainCheck" => ModKind::TerrainCheck {
            wants_in_terrain: bool_of(f, "wantsInTerrain"),
            prevent_world_layer_in_monuments: bool_of(f, "preventWorldLayerInMonuments"),
        },
        "SocketMod_Grouping" => ModKind::Grouping,
        "SocketMod_AngleCheck" => ModKind::AngleCheck {
            world_normal: vec3_of(f, "worldNormal"),
            within_degrees: f32_of(f, "withinDegrees"),
            use_placement_normal: bool_of(f, "usePlacementNormal"),
        },
        "SocketMod_SphereCheck" => ModKind::SphereCheck {
            radius,
            layer_mask,
            wants_collide,
            require_monument: bool_of(f, "requireMonument"),
            ignore_anti_large_vehicle_check: bool_of(f, "ignoreAntiLargeVehicleCheck"),
            entity_whitelist: prefab_ids(f, "entityWhitelistPrefabs"),
        },
        "SocketMod_AreaCheck" => {
            let b = bounds_of(f.get("bounds").unwrap_or(&Json::Null));
            ModKind::AreaCheck {
                center: b.center,
                extents: b.extents,
                layer_mask,
                wants_inside: bool_of(f, "wantsInside"),
                ignore_anti_large_vehicle_check: bool_of(f, "ignoreAntiLargeVehicleCheck"),
            }
        }
        "SocketMod_InWater" => ModKind::InWater {
            wants_in_water: bool_of(f, "wantsInWater"),
            exclude_artificial_water: bool_of(f, "excludeArtificialWater"),
        },
        "SocketMod_PlantCheck" => ModKind::PlantCheck {
            can_be_potted: bool_of(f, "CanBePotted"),
            radius,
            layer_mask,
            wants_collide,
        },
        "SocketMod_BuildingBlock" => ModKind::BuildingBlock {
            radius,
            layer_mask,
            wants_collide,
        },
        "SocketMod_BoatBuildingBlock" => ModKind::Boat(BoatMod::Block {
            radius,
            layer_mask,
            wants_collide,
            require_hull: bool_of(f, "RequireHull"),
            require_no_parent_boat: bool_of(f, "RequireNoParentBoat"),
        }),
        "SocketMod_BoatBuildingBlockHeight" => ModKind::Boat(BoatMod::BlockHeight {
            radius,
            layer_mask,
            // TODO(exact): QueryTriggerInteraction.UseGlobal (0) reads Physics.queriesHitTriggers, taken as off.
            triggers: i32_of(f, "queryTriggers") == 2,
            wants_collide,
            max_height: f32_of(f, "MaxHeight"),
        }),
        "SocketMod_BoatBuildingEntityLimit" => ModKind::Boat(BoatMod::EntityLimit {
            limited: f.get("LimitedEntityTypePrefab").and_then(Json::as_u64).and_then(|v| u32::try_from(v).ok()),
            limit: i32_of(f, "Limit"),
        }),
        "SocketMod_BoatBuildingNetting" => ModKind::Boat(BoatMod::Netting { radius, layer_mask, wants_collide }),
        "SocketMod_BoatBuildingNettingPoint" => ModKind::Boat(BoatMod::NettingPoint),
        "SocketMod_EntityCheck" => ModKind::EntityCheck {
            radius,
            layer_mask,
            wants_collide,
            entity_types: prefab_ids(f, "entityTypesPrefabs"),
        },
        "SocketMod_Inside" => ModKind::Inside {
            wants_inside: bool_of(f, "wantsInside"),
        },
        "SocketMod_Attraction" => ModKind::Attraction(super::socket_mod_attraction::Attraction::from_fields(f)),
        other => ModKind::Other(other.to_owned()),
    }
}

fn socket_mod(j: &Json) -> SocketModDef {
    let f = j.get("fields").unwrap_or(&Json::Null);
    let (position, rotation) = pose(j);
    let (local_position, local_rotation) = pose(j.get("local").unwrap_or(&Json::Null));
    let phrase = f.get("FailedPhrase").unwrap_or(&Json::Null);
    let token = str_of(phrase, "token");
    SocketModDef {
        kind: mod_kind(j["type"].as_str().unwrap_or_default(), f),
        position,
        rotation,
        local_position,
        local_rotation,
        grouping: j.get("grouping").and_then(Json::as_u64).map(|g| g as usize),
        failed_phrase: (!token.is_empty()).then(|| {
            let english = if phrase.get("english").is_some() { "english" } else { "legacyEnglish" };
            (token, str_of(phrase, english))
        }),
    }
}

/// One `Socket_Base` (without its mods) from its class name, serialized fields and its root- and
/// parent-space poses; the truth dump and placebake name the fields alike.
pub fn socket(
    ty: &str,
    f: &Json,
    (position, rotation): (Vec3, Quat),
    (local_position, local_rotation): (Vec3, Quat),
) -> Option<Socket> {
    let kind = socket_kind(ty, f)?;
    Some(Socket {
        name: str_of(f, "socketName"),
        kind,
        male: bool_of(f, "male"),
        male_dummy: bool_of(f, "maleDummy"),
        female: bool_of(f, "female"),
        female_dummy: bool_of(f, "femaleDummy"),
        female_no_stability: bool_of(f, "femaleNoStability"),
        monogamous: bool_of(f, "monogamous"),
        position,
        rotation,
        local_position,
        local_rotation,
        select_center: vec3_of(f, "selectCenter"),
        select_size: vec3_of(f, "selectSize"),
        mods: Vec::new(),
    })
}

/// A placebake socket's `socketName` and `SocketMod`s.
pub fn baked_mods(j: &Json) -> (String, Vec<SocketModDef>) {
    let f = j.get("fields").unwrap_or(&Json::Null);
    let mods = j
        .get("mods")
        .and_then(Json::as_array)
        .map(|a| a.iter().map(socket_mod).collect())
        .unwrap_or_default();
    (str_of(f, "socketName"), mods)
}

pub fn volume(j: &Json) -> Option<DeployVolume> {
    let f = j.get("fields").unwrap_or(&Json::Null);
    let b = bounds_of(f.get("bounds").unwrap_or(&Json::Null));
    let shape = match j["type"].as_str()? {
        "DeployVolumeOBB" => VolumeShape::Obb {
            center: b.center,
            size: b.extents * 2.0,
        },
        "DeployVolumeSphere" => VolumeShape::Sphere {
            center: vec3_of(f, "center"),
            radius: f32_of(f, "radius"),
        },
        "DeployVolumeCapsule" => VolumeShape::Capsule {
            center: vec3_of(f, "center"),
            radius: f32_of(f, "radius"),
            height: f32_of(f, "height"),
        },
        "DeployVolumeEntityBounds" => VolumeShape::EntityBounds,
        "DeployVolumeEntityBoundsReverse" => VolumeShape::EntityBoundsReverse,
        "DeployVolumeRequireBoatBuildingVolume" => VolumeShape::BoatBuildArea {
            points: f.get("PointPositions").and_then(Json::as_array).map(|a| a.iter().map(vec3_list).collect()),
        },
        _ => return None,
    };
    let (position, rotation) = pose(j);
    Some(DeployVolume {
        shape,
        position,
        rotation,
        layers: mask(f, "layers"),
        ignore: i32_of(f, "ignore"),
        include_list: i32_of(f, "entityMode") == 1,
        entity_list: prefab_ids(f, "entityListPrefabs"),
        entity_groups: f
            .get("entityGroupPrefabs")
            .and_then(Json::as_array)
            .map(|a| {
                a.iter()
                    .map(|g| {
                        g.as_array()
                            .map(|l| {
                                l.iter()
                                    .filter_map(Json::as_u64)
                                    .map(|v| v as u32)
                                    .collect()
                            })
                            .unwrap_or_default()
                    })
                    .collect()
            })
            .unwrap_or_default(),
    })
}

pub fn deployable(f: &Json) -> Option<Deployable> {
    if f.is_null() {
        return None;
    }
    let path = |k: &str| Some(str_of(f, k)).filter(|s| !s.is_empty());
    Some(Deployable {
        place_effect: path("placeEffect"),
        set_socket_parent: bool_of(f, "setSocketParent"),
        wants_instance_data: bool_of(f, "wantsInstanceData"),
        copy_inventory_from_item: bool_of(f, "copyInventoryFromItem"),
        upgrades_to: path("upgradesTo"),
    })
}

/// A placebake pose's position.
pub fn position(j: &Json) -> Vec3 {
    pose(j).0
}
