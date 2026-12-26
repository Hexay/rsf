//! `BuildingDefs` from the truth dump's building.json (Construction fields, grades, costs,
//! sockets) joined by prefab id with placebake's placement.json (mods, volumes, proximities,
//! deployable), both read once through `BuildingSource`.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use rsf_physics::{Vec3, v3};
use serde_json::Value as Json;

use super::defs::{BuildingDefs, Construction, ConstructionGrade, Cost, GradeAsset, grade};
use super::json::{bool_of, bounds_of, f32_of, f32_or, str_of, vec3_of};
use super::load_bake::{deployable, position, volume};
use super::source::BuildingSource;
use crate::Error;
use crate::stability::BlockDefs;
use crate::truth::ItemDefinitions;
use crate::truth::prefab_attributes::PrefabAttributes;

fn read_items(truth: &Path) -> Result<String, Error> {
    let p = truth.join("items.json");
    std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()).into())
}

/// `rsf.building`: the defs (none, with a warning, when the default file was never baked) and
/// W3's `BlockDefs`, from one read of building.json.
pub fn from_config(
    cfg: &crate::config::ServerConfig,
    truth: &crate::truth::Truth,
) -> Result<(BuildingDefs, BlockDefs), Error> {
    let loaded = load_quiet(cfg, truth)?;
    log_loaded(cfg, &loaded.0);
    Ok(loaded)
}

/// `cfg`'s placement file; `None` when the default one was never baked.
fn placement(cfg: &crate::config::ServerConfig) -> Option<&Path> {
    cfg.building.as_deref().filter(|p| p.exists() || *p != Path::new(crate::config::DEFAULT_BUILDING))
}

/// [`from_config`] without its log lines (`runtime::load_world` runs it beside the physics load
/// and logs with [`log_loaded`] in order).
pub fn load_quiet(cfg: &crate::config::ServerConfig, truth: &crate::truth::Truth) -> Result<(BuildingDefs, BlockDefs), Error> {
    load_both(&cfg.truth, placement(cfg), truth)
}

pub fn log_loaded(cfg: &crate::config::ServerConfig, building: &BuildingDefs) {
    match (cfg.building.as_deref(), placement(cfg)) {
        (Some(path), None) => tracing::warn!("building: {} missing (task building:bake) — no construction can be placed", path.display()),
        (_, Some(path)) => tracing::info!("building {}: {} constructions", path.display(), building.constructions.len()),
        (None, None) => {}
    }
}

/// Both definition sets from one read of `<truth_dir>/building.json`; no constructions without
/// a placement file.
pub fn load_both(
    truth_dir: &Path,
    placement: Option<&Path>,
    truth: &crate::truth::Truth,
) -> Result<(BuildingDefs, BlockDefs), Error> {
    let src = BuildingSource::read(truth_dir, placement)?;
    let blocks = BlockDefs::from_source(&src, &BlockDefs::read_entities(truth_dir)?)?;
    if placement.is_none() {
        return Ok((BuildingDefs::default(), blocks));
    }
    let mut building = defs(&src, &truth.items);
    for c in building.constructions.values_mut() {
        drop_nested_attributes(Arc::make_mut(c), &truth.prefabs.attributes);
    }
    building.item_deployables = item_deployables(&read_items(truth_dir)?, &truth.prefabs)?;
    building.conditional = super::skin::ConditionalDefs::load(truth_dir, &truth.pool)?;
    building.wallpaper = super::wallpaper::settings::WallpaperSettings::load(truth_dir)?;
    if let Some(bake) = &src.bake {
        building.ground = super::ground_watch::load(bake, &truth.prefabs);
    }
    if let Some(p) = placement {
        building.extra = crate::base::defs::BaseDefs::read_beside(p, &truth.items)?;
    }
    Ok((building, blocks))
}

/// The bake lists a nested entity prefab's attributes as the outer one's (a legacy shelter got its door's
/// `Deployable` and `DeployVolume`); vanilla's `PrefabAttribute.server` holds the outer prefab's alone.
fn drop_nested_attributes(c: &mut Construction, attributes: &PrefabAttributes) {
    if attributes.collection(c.prefab_id).is_none() {
        return;
    }
    c.deployable = attributes.find_first(c.prefab_id, "Deployable").and_then(|a| deployable(&a.fields));
    let volumes = attributes.find(c.prefab_id, "DeployVolume");
    if volumes.len() != c.volumes.len() {
        c.volumes.retain(|v| volumes.iter().any(|a| a.world_position == v.position && a.world_rotation == v.rotation));
    }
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
#[crate::probe::hit]
fn construction(
    c: &Json,
    bake: Option<&Json>,
    src: &BuildingSource,
    items: &ItemDefinitions,
) -> Construction {
    let prefab_id = c["$prefabID"].as_u64().unwrap_or(0) as u32;
    let mut out = Construction {
        prefab_id,
        sockets: src.sockets_of(prefab_id),
        cost_multiplier: f32_or(c, "costMultiplier", 1.0),
        check_volume_on_upgrade: bool_of(c, "checkVolumeOnUpgrade"),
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
    out.door = out.entity_type == "Door";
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

/// Every construction and grade asset of the source (no item deployables: `item_deployables`).
pub fn defs(src: &BuildingSource, items: &ItemDefinitions) -> BuildingDefs {
    let baked: HashMap<u64, &Json> = src
        .bake
        .as_ref()
        .and_then(|b| b["prefabs"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|p| Some((p["prefabID"].as_u64()?, p)))
        .collect();
    let constructions = src.truth["constructions"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| {
            let id = c["$prefabID"].as_u64().unwrap_or(0);
            let built = construction(c, baked.get(&id).copied(), src, items);
            (built.prefab_id, Arc::new(built))
        })
        .collect();
    let grades = src.truth["grades"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|g| GradeAsset {
            name: str_of(g, "$name"),
            grade: grade::from_name(g["type"].as_str().unwrap_or_default()),
            skin: g["skin"].as_u64().unwrap_or(0),
            base_health: f32_of(g, "baseHealth"),
            base_cost: cost(g.get("baseCost"), "itemDef", items),
            always_unlock: bool_of(g, "alwaysUnlock"),
            damage_protection: g["damageProtecton"]
                .as_str()
                .map(|p| crate::truth::fields::ref_name(p).to_owned()),
        })
        .collect();
    BuildingDefs {
        constructions,
        grades,
        item_deployables: HashMap::new(),
        extra: Default::default(),
        conditional: Default::default(),
        ground: HashMap::new(),
        wallpaper: Default::default(),
    }
}
