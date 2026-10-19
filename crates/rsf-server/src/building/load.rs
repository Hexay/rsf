//! `BuildingDefs` from the truth dump's building.json (Construction fields, grades, costs) joined by
//! prefab id with placebake's placement.json (sockets, mods, volumes, proximities, deployable).

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use rsf_physics::{Vec3, v3};
use serde_json::Value as Json;

use super::defs::{BuildingDefs, Construction, ConstructionGrade, Cost, GradeAsset, grade};
use super::json::{bool_of, bounds_of, f32_of, str_of, vec3_of};
use super::load_bake::{deployable, position, socket, volume};
use crate::Error;
use crate::truth::ItemDefinitions;

/// Reads `<truth>/building.json`, `<truth>/items.json` and `placement`.
pub fn load(
    truth: &Path,
    placement: &Path,
    items: &ItemDefinitions,
    prefabs: &crate::truth::Prefabs,
) -> Result<BuildingDefs, Error> {
    let read = |p: &Path| {
        std::fs::read_to_string(p).map_err(|e| {
            format!(
                "{}: {e} (building.json: `task truth`; placement.json: `task building:bake`)",
                p.display()
            )
        })
    };
    let mut defs = parse(
        &read(&truth.join("building.json"))?,
        &read(placement)?,
        items,
    )?;
    defs.item_deployables = item_deployables(&read(&truth.join("items.json"))?, prefabs)?;
    Ok(defs)
}

/// `rsf.building`: the defs, or none (with a warning) when the default file was never baked.
pub fn from_config(
    cfg: &crate::config::ServerConfig,
    truth: &crate::truth::Truth,
) -> Result<BuildingDefs, Error> {
    let Some(path) = cfg.building.as_deref() else {
        return Ok(BuildingDefs::default());
    };
    if !path.exists() && path == Path::new(crate::config::DEFAULT_BUILDING) {
        tracing::warn!(
            "building: {} missing (task building:bake) — no construction can be placed",
            path.display()
        );
        return Ok(BuildingDefs::default());
    }
    let defs = load(&cfg.truth, path, &truth.items, &truth.prefabs)?;
    tracing::info!(
        "building {}: {} constructions",
        path.display(),
        defs.constructions.len()
    );
    Ok(defs)
}

/// `item:wood` / `wood` → itemid.
fn cost(list: Option<&Json>, key: &str, items: &ItemDefinitions) -> Vec<Cost> {
    list.and_then(Json::as_array)
        .into_iter()
        .flatten()
        .filter_map(|c| {
            let name = c.get(key)?.as_str()?;
            let def = items.by_name(name.strip_prefix("item:").unwrap_or(name))?;
            Some(Cost {
                itemid: def.itemid,
                amount: f32_of(c, "amount"),
            })
        })
        .collect()
}

fn construction_grade(g: &Json, items: &ItemDefinitions) -> ConstructionGrade {
    ConstructionGrade {
        grade: grade::from_name(g["grade"].as_str().unwrap_or_default()),
        skin: g["skin"].as_u64().unwrap_or(0),
        asset: str_of(g, "gradeAsset"),
        max_health: f32_of(g, "maxHealth"),
        cost: cost(g.get("costToBuild"), "item", items),
        skin_prefab: g["skinObject"].as_str().map(str::to_ascii_lowercase),
    }
}

fn vec3_list(j: Option<&Json>) -> Vec<Vec3> {
    j.and_then(Json::as_array)
        .into_iter()
        .flatten()
        .map(|p| v3(f32_of(p, "x"), f32_of(p, "y"), f32_of(p, "z")))
        .collect()
}

/// port: Construction.AttributeSetup (the fields placement reads) over the two records.
fn construction(c: &Json, bake: Option<&Json>, items: &ItemDefinitions) -> Construction {
    let mut out = Construction {
        prefab_id: c["$prefabID"].as_u64().unwrap_or(0) as u32,
        path: c["$prefab"]
            .as_str()
            .unwrap_or_default()
            .to_ascii_lowercase(),
        name: c["info"]["name"].as_str().unwrap_or_default().to_owned(),
        is_building_block: bool_of(c, "isBuildingBlock"),
        can_bypass_building_permission: bool_of(c, "canBypassBuildingPermission"),
        can_place_on_roads: bool_of(c, "canPlaceOnRoads"),
        can_rotate_after_placement: bool_of(c, "canRotateAfterPlacement"),
        check_volume_on_rotate: bool_of(c, "checkVolumeOnRotate"),
        max_place_distance: f32_of(c, "maxplaceDistance"),
        hold_to_place_duration: f32_of(c, "holdToPlaceDuration"),
        force_y: bool_of(c, "forceY").then(|| f32_of(c, "forceYValue")),
        enforce_los_against_parent: bool_of(c, "enforceLineOfSightCheckAgainstParentEntity"),
        // `HasAlternativeLOSChecks` (the replicated `alternativeLOSChecks_enabled` is true).
        alternative_los: if bool_of(c, "alternativeLOSChecks") {
            vec3_list(c.get("alternativeLOSPositions"))
        } else {
            Vec::new()
        },
        // TODO: deployOffset is a Transform reference (IO entities, elevator); its local
        // position is not baked yet.
        deploy_offset: None,
        rotation_amount: vec3_of(c, "rotationAmount"),
        place_effect: c["placeEffect"].as_str().map(str::to_owned),
        grades: c["grades"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|g| construction_grade(g, items))
            .collect(),
        ..Default::default()
    };
    let Some(b) = bake else {
        return out;
    };
    let list = |k: &str| b[k].as_array().cloned().unwrap_or_default();
    out.sockets = list("sockets").iter().filter_map(socket).collect();
    out.volumes = list("volumes").iter().filter_map(volume).collect();
    out.proximities = list("proximities").iter().map(position).collect();
    out.has_shell = !b["shell"].is_null();
    out.deployable = deployable(&b["deployable"]);
    let e = &b["entity"];
    out.bounds = bounds_of(&e["bounds"]);
    out.layer = e["layer"].as_u64().unwrap_or(0) as u8;
    out.grounded = bool_of(e, "grounded");
    out.entity_type = str_of(e, "type");
    out.is_sleeping_bag = out.entity_type.contains("SleepingBag");
    out.can_be_demolished = bool_of(e, "canBeDemolished");
    out.door = (out.entity_type == "Door").then(|| {
        (
            bool_of(e, "canNpcOpen"),
            bool_of(e, "canHandOpen"),
            bool_of(e, "isSecurityDoor"),
        )
    });
    out
}

/// items.json `ItemModDeployable.entityPrefab` by itemid, resolved to prefab ids.
pub fn item_deployables(
    items_json: &str,
    prefabs: &crate::truth::Prefabs,
) -> Result<HashMap<i32, u32>, Error> {
    let items: Json = serde_json::from_str(items_json).map_err(|e| format!("items.json: {e}"))?;
    let mut out = HashMap::new();
    for it in items.as_array().into_iter().flatten() {
        let Some(itemid) = it["itemid"].as_i64() else {
            continue;
        };
        for c in it["components"].as_array().into_iter().flatten() {
            if c["$type"] == "ItemModDeployable"
                && let Some(id) = c["entityPrefab"].as_str().and_then(|p| prefabs.id_of(p))
            {
                out.insert(itemid as i32, id);
            }
        }
    }
    Ok(out)
}

pub fn parse(truth: &str, bake: &str, items: &ItemDefinitions) -> Result<BuildingDefs, Error> {
    let truth: Json = serde_json::from_str(truth).map_err(|e| format!("building.json: {e}"))?;
    let bake: Json = serde_json::from_str(bake).map_err(|e| format!("placement.json: {e}"))?;
    let baked: HashMap<u64, &Json> = bake["prefabs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| Some((p["prefabID"].as_u64()?, p)))
        .collect();
    let constructions = truth["constructions"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| {
            let id = c["$prefabID"].as_u64().unwrap_or(0);
            let built = construction(c, baked.get(&id).copied(), items);
            (built.prefab_id, Arc::new(built))
        })
        .collect();
    let grades = truth["grades"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|g| GradeAsset {
            name: str_of(g, "$name"),
            grade: grade::from_name(g["type"].as_str().unwrap_or_default()),
            skin: g["skin"].as_u64().unwrap_or(0),
            base_health: f32_of(g, "baseHealth"),
            base_cost: cost(g.get("baseCost"), "itemDef", items),
        })
        .collect();
    Ok(BuildingDefs {
        constructions,
        grades,
        item_deployables: HashMap::new(),
    })
}
