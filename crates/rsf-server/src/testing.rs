//! Test support shared by unit and integration tests: a synthetic `.map`, written in vanilla's
//! container layout (WorldSerialization.Save) with one uncompressed LZ4Stream chunk, and a
//! synthetic truth dump.

pub mod synthetic;

use std::path::{Path, PathBuf};

use rsf_proto::Message;
use rsf_proto::generated::protobuf::{MapData, PathData, PrefabData, VectorData, WorldData};

/// Heightmap resolution of the synthetic map (vanilla is `2^n + 1`).
pub const SYNTHETIC_RES: usize = 65;

/// A `size` m map whose terrain rises linearly west → east from `low` to `high` metres, with two
/// prefabs and one path. Heights encode as vanilla's shorts around `TerrainMeta.Position.y`.
pub fn synthetic_map(size: u32, low: f32, high: f32) -> Vec<u8> {
    let short = |y: f32| (((y + 500.0) / 1000.0) * 32766.0).round() as i16; // as-ok: a test map
    let mut height = Vec::with_capacity(SYNTHETIC_RES * SYNTHETIC_RES * 2);
    for _z in 0..SYNTHETIC_RES {
        for x in 0..SYNTHETIC_RES {
            let t = x as f32 / (SYNTHETIC_RES - 1) as f32;
            height.extend_from_slice(&short(low + (high - low) * t).to_le_bytes());
        }
    }
    let v = |x, y, z| VectorData { x, y, z };
    let prefab = |id, x| PrefabData {
        category: Some("Decor".into()),
        id,
        position: v(x, 1.0, 2.0),
        rotation: v(0.0, 90.0, 0.0),
        scale: v(1.0, 1.0, 1.0),
    };
    let world = WorldData {
        size,
        maps: vec![MapData {
            name: Some("height".into()),
            data: Some(height),
        }],
        prefabs: vec![prefab(111, 10.0), prefab(222, -10.0)],
        paths: vec![PathData {
            name: Some("Road 0".into()),
            width: 10.0,
            nodes: vec![v(0.0, 0.0, 0.0), v(50.0, 0.0, 0.0)],
            ..Default::default()
        }],
    };
    let payload = world.to_bytes().unwrap_or_default();
    let mut out = Vec::new();
    out.extend_from_slice(&10u32.to_le_bytes());
    out.extend_from_slice(&0i64.to_le_bytes());
    out.push(0); // chunk flags: stored, not compressed
    varint(&mut out, payload.len() as u64);
    out.extend_from_slice(&payload);
    out
}

/// Writes [`synthetic_map`] as `proceduralmap.<size>.<seed>.289.map` under `dir`.
pub fn write_synthetic_map(dir: &Path, size: u32, seed: u32) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(format!("proceduralmap.{size}.{seed}.289.map"));
    std::fs::write(&path, synthetic_map(size, -20.0, 30.0))?;
    Ok(path)
}

/// A truth dump in the extractor's JSON shapes with what the default loadout and gathering
/// touch: rock and torch with their held entities, wood, stones, cloth (vanilla ids), as
/// (items.json, entities.json, stringpool.json).
pub fn synthetic_truth_json() -> (String, String, String) {
    let entities = format!(
        r#"[
 {{"prefabID":3940068399,"path":"assets/prefabs/weapons/rock/rock.entity.prefab","type":"BaseMelee","typeChain":["BaseMelee","AttackEntity","HeldEntity","BaseEntity"],"fields":{rock}}},
 {{"prefabID":1543342082,"path":"assets/prefabs/weapons/torch/torch.entity.prefab","type":"TorchWeapon","typeChain":["TorchWeapon","ToggleableLightWeapon","BaseMelee","AttackEntity","HeldEntity","BaseEntity"],"fields":{{"handBone":"r_prop"}}}},
 {{"prefabID":3255145925,"path":"assets/prefabs/misc/burlap sack/generic_world.prefab","type":"DroppedItem","typeChain":["DroppedItem","WorldItem","BaseEntity"],"fields":{{"itemModel":"assets/prefabs/misc/burlap sack/burlapsack.prefab"}}}},
 {{"prefabID":1308421945,"path":"assets/bundled/prefabs/system/tree_manager.prefab","type":"TreeManager","typeChain":["TreeManager","BaseEntity"],"fields":{{}}}},
 {{"prefabID":3337594668,"path":"assets/bundled/prefabs/system/net_global.prefab","type":"GlobalNetworkHandler","typeChain":["GlobalNetworkHandler","BaseEntity"],"fields":{{}}}},
 {{"prefabID":1817273498,"path":"assets/bundled/prefabs/system/server/clan_manager.prefab","type":"ClanManager","typeChain":["ClanManager","BaseEntity"],"fields":{{}}}},
 {{"prefabID":4108440852,"path":"assets/prefabs/player/player.prefab","type":"BasePlayer","typeChain":["BasePlayer","BaseCombatEntity","BaseEntity"],"fields":{{}}}},
 {jug},{gather}
]"#,
        rock = synthetic::rock_fields(),
        jug = synthetic::water_jug_entity(),
        gather = synthetic::gather_entities()
    );
    let item = |id: i32, name: &str, stack: i32, cond: Option<f32>, held: &str| {
        let condition = cond.map_or(r#"{"enabled":false,"max":0.0}"#.to_owned(), |m| {
            format!(r#"{{"enabled":true,"max":{m:?}}}"#)
        });
        let comps = if held.is_empty() {
            String::new()
        } else {
            format!(r#"{{"$type":"ItemModEntity","entityPrefab":"{held}"}}"#)
        };
        format!(
            r#"{{"itemid":{id},"shortname":"{name}","stackable":{stack},"flags":"0","itemType":"Generic","condition":{condition},"components":[{comps}]}}"#
        )
    };
    let items = [
        item(
            963_906_841,
            "rock",
            1,
            Some(100.0),
            "assets/prefabs/weapons/rock/rock.entity.prefab",
        ),
        item(
            795_236_088,
            "torch",
            1,
            Some(50.0),
            "assets/prefabs/weapons/torch/torch.entity.prefab",
        ),
        item(-151_838_493, "wood", 1000, None, ""),
        item(-2_099_697_608, "stones", 1000, None, ""),
        item(-858_312_878, "cloth", 1000, None, ""),
        item(-237_809_779, "seed.hemp", 50, None, ""),
        item(-932_201_673, "scrap", 1000, None, ""),
        synthetic::mushroom_item().to_owned(),
        synthetic::water_items().to_owned(),
        synthetic::menu_items().to_owned(),
    ];
    let pool = format!(
        r#"{{"byName":{{"r_prop":3079023150,{}}}}}"#,
        synthetic::pool_entries()
    );
    (format!("[{}]", items.join(",")), entities, pool)
}

/// worldmodels.bin's burlap sack (`DroppedItem.itemModel`, every synthetic item's world model).
pub fn synthetic_world_models() -> rsf_physics::library::ColliderLibrary {
    use rsf_physics::library::{Part, PartShape};
    let shape = PartShape::Box { center: rsf_physics::v3(0.001_199_767, 0.170_368_94, 0.005_998_954), size: rsf_physics::v3(0.241_738_41, 0.330_522_24, 0.239_338_9) };
    let mut lib = rsf_physics::library::ColliderLibrary::default();
    lib.insert_prefab(764_921_758, vec![Part { layer: 9, exclude_layers: 0, chain: Vec::new(), shape }]);
    lib
}

/// The synthetic dump as `truth::FILES` texts.
pub fn synthetic_truth_files() -> Vec<String> {
    let (items, entities, pool) = synthetic_truth_json();
    let (components, protection) = synthetic::components_and_protection();
    vec![
        pool,
        entities,
        components,
        items,
        protection,
        synthetic::manifest(),
        "[]".to_owned(),
    ]
}

/// [`synthetic_truth_files`], parsed.
pub fn synthetic_truth() -> crate::truth::Truth {
    crate::truth::parse(&synthetic_truth_files()).unwrap_or_default()
}

/// Writes [`synthetic_truth_files`] under `dir` (`rsf.truth`).
pub fn write_synthetic_truth(dir: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    for (name, text) in crate::truth::FILES.iter().zip(synthetic_truth_files()) {
        std::fs::write(dir.join(name), text)?;
    }
    std::fs::write(dir.join("spawns.json"), synthetic::spawns())?;
    std::fs::write(dir.join("layers.json"), synthetic::layers())?;
    std::fs::write(dir.join("building.json"), r#"{"constructions":[]}"#)?;
    std::fs::write(
        dir.join("blueprints.json"),
        r#"{"blueprints":[],"defaultBlueprints":[]}"#,
    )?;
    std::fs::write(dir.join("decay.json"), "[]")?;
    std::fs::write(dir.join("convars.json"), "[]")?;
    std::fs::write(dir.join(crate::truth::triggers::MONUMENT_FILE), r#"{"prefabs":[],"failed":[]}"#)?;
    std::fs::write(dir.join(crate::truth::scriptables::FILE), "{}")?;
    std::fs::write(dir.join(crate::truth::corpse_prefabs::FILE), r#"{"prefabs":[]}"#)?;
    std::fs::write(dir.join(crate::truth::monument_zones::FILE), r#"{"prefabs":[],"failed":[]}"#)?;
    std::fs::write(dir.join(crate::truth::npc_zones::FILE), r#"{"prefabs":[]}"#)?;
    Ok(dir.to_path_buf())
}

fn varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push((v as u8) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}
