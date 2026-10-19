//! placement.json (tools/placebake) → sockets with their mods, deploy volumes, proximities,
//! deployable, root entity facts. Fields are the type tree's names; bools arrive as 0/1.

use rsf_physics::{Quat, Vec3, quat, v3};
use serde_json::Value as Json;

use super::defs::{Bounds, DeployVolume, Deployable, VolumeShape};
use super::socket_def::{
    ConstructionSocketDef, FreeDef, ModKind, Socket, SocketKind, SocketModDef,
};

pub fn f32_of(j: &Json, key: &str) -> f32 {
    j.get(key).and_then(Json::as_f64).unwrap_or(0.0) as f32
}

pub fn i32_of(j: &Json, key: &str) -> i32 {
    j.get(key).and_then(Json::as_i64).unwrap_or(0) as i32
}

pub fn bool_of(j: &Json, key: &str) -> bool {
    match j.get(key) {
        Some(Json::Bool(b)) => *b,
        Some(v) => v.as_i64().is_some_and(|i| i != 0),
        None => false,
    }
}

pub fn str_of(j: &Json, key: &str) -> String {
    j.get(key)
        .and_then(Json::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// `{x,y,z}`.
pub fn vec3_of(j: &Json, key: &str) -> Vec3 {
    let o = j.get(key).unwrap_or(&Json::Null);
    v3(f32_of(o, "x"), f32_of(o, "y"), f32_of(o, "z"))
}

fn arr(j: &Json, key: &str) -> Vec<f32> {
    j.get(key)
        .and_then(Json::as_array)
        .map(|a| a.iter().map(|v| v.as_f64().unwrap_or(0.0) as f32).collect())
        .unwrap_or_default()
}

/// A placebake pose `{pos:[x,y,z], rot:[x,y,z,w]}` (or `local`).
fn pose(j: &Json) -> (Vec3, Quat) {
    let p = arr(j, "pos");
    let r = arr(j, "rot");
    let p = if p.len() == 3 { v3(p[0], p[1], p[2]) } else { Vec3::ZERO };
    let r = if r.len() == 4 {
        quat(r[0], r[1], r[2], r[3])
    } else {
        Quat::IDENTITY
    };
    (p, r)
}

/// `Bounds` serialized as `{m_Center, m_Extent}`.
pub fn bounds_of(j: &Json) -> Bounds {
    Bounds {
        center: vec3_of(j, "m_Center"),
        extents: vec3_of(j, "m_Extent"),
    }
}

fn mask(j: &Json, key: &str) -> i32 {
    j.get(key).map_or(0, |m| i32_of(m, "m_Bits"))
}

fn prefab_ids(j: &Json, key: &str) -> Vec<u32> {
    j.get(key)
        .and_then(Json::as_array)
        .map(|a| a.iter().filter_map(Json::as_u64).map(|v| v as u32).collect())
        .unwrap_or_default()
}

fn construction_socket(f: &Json) -> ConstructionSocketDef {
    ConstructionSocketDef {
        socket_type: i32_of(f, "socketType"),
        block_type: i32_of(f, "blockType"),
        rotation_degrees: i32_of(f, "rotationDegrees"),
        rotation_offset: i32_of(f, "rotationOffset"),
        restrict_placement_rotation: bool_of(f, "restrictPlacementRotation"),
        restrict_placement_angle: bool_of(f, "restrictPlacementAngle"),
        face_angle: f32_of(f, "faceAngle"),
        angle_allowed: f32_of(f, "angleAllowed"),
        wants_inside: bool_of(f, "wantsInside"),
        support: f32_of(f, "support"),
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
                .map(|a| a.iter().filter_map(Json::as_str).map(str::to_owned).collect())
                .unwrap_or_default(),
            parent_to_bone: bool_of(f, "parentToBone"),
            bone_name: str_of(f, "boneName"),
        },
        "StabilitySocket" => SocketKind::Stability {
            support: f32_of(f, "support"),
        },
        "NeighbourSocket" => SocketKind::Neighbour,
        "CornerSocket" => SocketKind::Corner,
        "Socket_BoatBuildingNetting" => SocketKind::BoatBuildingNetting,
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
        "SocketMod_BuildingBlock" | "SocketMod_BoatBuildingNetting" => ModKind::BuildingBlock {
            radius,
            layer_mask,
            wants_collide,
            boat: ty == "SocketMod_BoatBuildingNetting",
        },
        "SocketMod_EntityCheck" => ModKind::EntityCheck {
            radius,
            layer_mask,
            wants_collide,
            entity_types: prefab_ids(f, "entityTypesPrefabs"),
        },
        "SocketMod_Inside" => ModKind::Inside {
            wants_inside: bool_of(f, "wantsInside"),
        },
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
        failed_phrase: (!token.is_empty()).then(|| (token, str_of(phrase, "legacyEnglish"))),
    }
}

pub fn socket(j: &Json) -> Option<Socket> {
    let f = j.get("fields").unwrap_or(&Json::Null);
    let kind = socket_kind(j["type"].as_str()?, f)?;
    let (position, rotation) = pose(j);
    let (local_position, local_rotation) = pose(j.get("local").unwrap_or(&Json::Null));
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
        mods: j
            .get("mods")
            .and_then(Json::as_array)
            .map(|a| a.iter().map(socket_mod).collect())
            .unwrap_or_default(),
    })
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
                            .map(|l| l.iter().filter_map(Json::as_u64).map(|v| v as u32).collect())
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
