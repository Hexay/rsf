//! Game data dumped by the truth extractor (docs/truth/TRUTH-EXTRACTOR.md). It is Facepunch's, so
//! it is read from `out/truth/<build>/` at startup (`rsf.truth`) and never checked in; a missing
//! file is a startup error.

pub mod associated;
pub mod ballista_fields;
pub mod hab_equipment;
pub mod mlrs_fields;
pub mod ram_fields;
pub mod catapult;
pub mod ballista_nodes;
pub mod base_fields;
mod base_parts;
pub mod base_items;
pub mod blueprint_learn;
pub mod blueprint_recycle;
pub mod blueprints;
pub mod bones;
pub mod boomerang;
pub mod components;
pub mod car_lift;
pub mod consume;
pub mod conversations;
pub mod container_io;
pub mod debris;
pub mod destroy_outside;
pub mod door_boxes;
pub mod door_clips;
pub mod lift_clips;
pub mod instruments;
pub mod fields;
pub mod tree_fields;
pub mod repair_fields;
pub mod fireball;
pub mod fishable;
pub mod firework;
pub mod chainsaw;
pub mod shield;
pub mod flamethrower;
pub mod game_object_ref;
pub mod gather_items;
pub mod gestures;
pub mod modifier_defs;
pub mod item_container;
pub mod item_mods;
pub mod item_pickup;
pub mod horse;
pub mod items;
pub mod landmine;
pub mod layers;
pub mod turret;
pub mod liquid_weapon;
pub mod bow_string;
pub mod excavator;
pub mod mailbox;
pub mod livestock;
pub mod livestock_params;
pub mod livestock_species;
pub mod livestock_specials;
pub mod loot;
pub mod medical;
pub mod quarry;
pub mod mission_objectives;
pub mod mission_rewards;
pub mod missions;
pub mod monument_zones;
pub mod npc_zones;
pub mod npc_fields;
mod optional_tables;
pub mod position_generators;
pub mod modular_car;
pub mod parent_triggers;
pub mod train_ends;
pub mod train_hits;
pub mod per_world;
pub mod prefab_attributes;
pub mod prefab_comps;
pub mod prefabs;
pub mod projectile;
pub mod recoil;
pub mod projectile_mods;
pub mod protection;
pub mod radiation;
pub mod rarity;
pub mod spawn_checks;
pub mod spawns;
pub mod talking_fields;
pub mod terrain;
pub mod trains;
pub mod triggers;
pub mod usernames;
pub mod vines;
pub mod vis_grid;
pub mod world_splines;
pub mod vehicle;
pub mod attack_heli;
pub mod vehicle_engine;
pub mod boat_fields;
pub mod car_fields;
pub mod vehicle_spawners;
pub mod vehicle_parts;
pub mod wagon_loot;
pub mod weapon;
pub mod wear;
pub mod workbench_upgrade;
pub mod world_bounds;
pub mod color_swap;
pub mod corpse_prefabs;
pub mod convex_hulls;
pub mod env_volumes;
pub mod spawn_points;
pub mod field_poses;
pub mod rigidbody;
pub mod recipes;
pub mod scriptables;
pub mod clothing_movement;
pub mod item_loot;
pub mod prefab_base;

use std::collections::HashMap;
use std::path::Path;

pub use items::{ItemDefinition, ItemDefinitions};
pub use prefabs::{PrefabInfo, Prefabs};
pub use protection::Protections;

use crate::Error;

#[derive(Debug, Clone, Default)]
pub struct Truth {
    pub items: ItemDefinitions,
    pub prefabs: Prefabs,
    pub protection: Protections,
    pub effects: EffectDictionary,
    pub pool: StringPool,
    pub loot: loot::LootTables,
    /// blueprints.json; read by [`load`] after the [`FILES`] (empty from [`parse`]).
    pub blueprints: blueprints::Blueprints,
    /// decay.json; read by [`load`] (empty from [`parse`]: nothing decays).
    pub decay: crate::privilege::DecayDefs,
    /// children.json, optional (older dumps lack it: no spawn makes children).
    pub children: crate::children::ChildTemplates,
    /// convars.json; read by [`load`] (empty from [`parse`]: no variable answers).
    pub convars: crate::conn::convars::ConsoleVars,
    /// missions.json, optional (older dumps lack it: mission states come from the pins).
    pub missions: missions::MissionData,
    /// RandomUsernames.json, optional (without it a corpse's `streamerName` is "").
    pub usernames: usernames::RandomUsernames,
    /// terrain.json, optional (without it every terrain hit reads as the default surface).
    pub terrain: terrain::TerrainMaterials,
    /// conversations.json, optional (without it no NPC talks).
    pub conversations: conversations::Conversations,
    /// vehiclespawners.json, optional (without it a vendor's purchase spawns nothing).
    pub vehicle_spawners: vehicle_spawners::VehicleSpawners,
    /// visgrid.json, optional (default: build 26139947's values).
    pub vis_grid: vis_grid::VisGridSettings,
    /// manifest.json's `BuildInfo.Scm` as `<Branch>#<ChangeId>`, optional (older dumps lack it).
    pub build_version: Option<String>,
}

/// `StringPool.Get`, both ways: lowercase name ↔ pooled id (effects and materials travel by it).
#[derive(bevy_ecs::prelude::Resource, Debug, Clone, Default)]
pub struct StringPool {
    by_name: HashMap<String, u32>,
    by_id: HashMap<u32, String>,
}

impl StringPool {
    pub fn new(by_name: HashMap<String, u32>) -> Self {
        let by_id = by_name.iter().map(|(k, &v)| (v, k.clone())).collect();
        Self { by_name, by_id }
    }

    /// port: StringPool.Get(string) — 0 for an unpooled name.
    #[crate::probe::hit]
    pub fn get(&self, name: &str) -> u32 {
        self.by_name
            .get(&name.to_ascii_lowercase())
            .copied()
            .unwrap_or(0)
    }

    /// The ids whose lowercase name passes `f`.
    pub fn ids_where(&self, f: impl Fn(&str) -> bool) -> impl Iterator<Item = u32> {
        self.by_name.iter().filter(move |(n, _)| f(n)).map(|(_, &id)| id)
    }

    pub fn insert(&mut self, name: &str, id: u32) {
        self.by_name.insert(name.to_ascii_lowercase(), id);
        self.by_id.insert(id, name.to_ascii_lowercase());
    }

    /// port: StringPool.Get(uint) — "" for an unknown id.
    #[crate::probe::hit]
    pub fn name(&self, id: u32) -> &str {
        self.by_id.get(&id).map_or("", String::as_str)
    }
}

/// The dump files the server reads, by name, as text.
pub const FILES: [&str; 7] = [
    "stringpool.json",
    "entities.json",
    "components.json",
    "items.json",
    "protection.json",
    "prefabs.json",
    "loot.json",
];

/// Reads [`FILES`] and blueprints.json from `dir`.
pub fn load(dir: &Path) -> Result<Truth, Error> {
    let read = |name: &str| {
        let p = dir.join(name);
        std::fs::read_to_string(&p).map_err(|e| {
            format!(
                "{}: {e} (run `task truth`, or pass +rsf.truth <dir>)",
                p.display()
            )
        })
    };
    let mut texts = Vec::new();
    for name in FILES {
        texts.push(read(name)?);
    }
    let mut truth = parse(&texts)?;
    truth.blueprints = blueprints::Blueprints::from_json(&read("blueprints.json")?, &truth.items)?;
    truth.decay = crate::privilege::DecayDefs::from_json(&read("decay.json")?, &truth.pool)?;
    truth.convars = crate::conn::convars::ConsoleVars::from_json(&read("convars.json")?)?;
    truth.prefabs.monument_triggers = triggers::MonumentTriggers::from_json(&read(triggers::MONUMENT_FILE)?)?.into();
    truth.prefabs.monument_zones = monument_zones::MonumentZones::from_json(&read(monument_zones::FILE)?)?.into();
    truth.prefabs.scriptables = scriptables::Scriptables::from_json(&read(scriptables::FILE)?)?.into();
    corpse_prefabs::apply(&mut truth.prefabs, &read(corpse_prefabs::FILE)?)?;
    if let Ok(text) = read("unsaved.json") {
        truth.prefabs.set_unsaved(&text)?;
    }
    if let Ok(text) = read(door_clips::FILE) {
        door_clips::apply(&mut truth.prefabs, &text)?;
    }
    if let Ok(text) = read(lift_clips::FILE) {
        lift_clips::apply(&mut truth.prefabs, &text)?;
    }
    if let Ok(text) = read(car_lift::FILE) {
        car_lift::apply(&mut truth.prefabs, &text)?;
    }
    truth.prefabs.npc_zones = npc_zones::NpcZones::from_json(&read(npc_zones::FILE)?)?.into();
    if let Ok(text) = read(door_boxes::FILE) {
        door_boxes::apply(&mut truth.prefabs, &text)?;
    }
    if let Ok(text) = read(instruments::FILE) {
        instruments::apply(&mut truth.prefabs, &text)?;
    }
    if let Ok(text) = read(destroy_outside::FILE) {
        destroy_outside::apply(&mut truth.prefabs, &text)?;
    }
    if let Ok(text) = read("missions.json") {
        truth.missions = missions::MissionData::from_json(&text, &truth.prefabs)?;
    }
    if let Ok(text) = read(position_generators::FILE) {
        truth.missions.world_generators = position_generators::assets(&text)?;
    }
    optional_tables::load(&mut truth, |name| read(name).ok())?;
    if let Ok(text) = read("children.json") {
        truth.children = crate::children::ChildTemplates::from_json(&text, &truth.prefabs)?;
    }
    if let Ok(text) = read(usernames::FILE) {
        truth.usernames = usernames::RandomUsernames::from_json(&text)?;
    }
    if let Ok(text) = read(terrain::FILE) {
        truth.terrain = terrain::TerrainMaterials::from_json(&text)?;
    }
    if let Ok(text) = read(conversations::FILE) {
        truth.conversations = conversations::Conversations::from_json(&text)?;
    }
    if let Ok(text) = read(vehicle_spawners::FILE) {
        truth.vehicle_spawners = vehicle_spawners::VehicleSpawners::from_json(&text, &truth.prefabs)?;
    }
    if let Ok(text) = read(world_splines::FILE) {
        world_splines::apply(&text, &mut truth.prefabs)?;
    }
    if let Ok(text) = read("manifest.json") {
        truth.build_version = build_version(&text)?;
    }
    Ok(truth)
}

/// [`FILES`]' contents, in that order.
pub fn parse(texts: &[String]) -> Result<Truth, Error> {
    let [pool, entities, comps, items, protection, manifest, loot] = texts else {
        return Err("truth: wrong number of files".into());
    };
    let pool = string_pool(pool)?;
    let mut prefabs = Prefabs::from_json(entities, &pool)?;
    let bypass = components::apply(comps, &mut prefabs)?;
    triggers::resolve_refs(&mut prefabs)?;
    let mut items = ItemDefinitions::from_json(items, &prefabs, &pool)?;
    items.hotspot_bypass = gather_items::HotspotBypass::parse(bypass.as_ref(), &items);
    let protection = Protections::from_json(protection)?;
    Ok(Truth {
        items,
        loot: loot::LootTables::from_json(loot, &prefabs)?,
        prefabs,
        protection,
        effects: EffectDictionary::from_manifest(manifest)?,
        pool: StringPool::new(pool),
        blueprints: Default::default(),
        decay: Default::default(),
        children: Default::default(),
        convars: Default::default(),
        missions: Default::default(),
        usernames: Default::default(),
        terrain: Default::default(),
        conversations: Default::default(),
        vehicle_spawners: Default::default(),
        vis_grid: Default::default(),
        build_version: None,
    })
}

/// ServerMgr.JoinGame's `approval.version`: `BuildInfo.Current.Scm.Branch + "#" + ChangeId`.
pub fn build_version(json: &str) -> Result<Option<String>, Error> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("manifest.json: {e}"))?;
    let scm = &v["buildInfo"]["Scm"];
    Ok(match (scm["Branch"].as_str(), scm["ChangeId"].as_str()) {
        (Some(b), Some(c)) => Some(format!("{b}#{c}")),
        _ => None,
    })
}

/// `GameManifest.LoadEffectDictionary`: effect folder → its prefabs (prefabs.json
/// `effectCategories`).
#[derive(bevy_ecs::prelude::Resource, Debug, Clone, Default)]
pub struct EffectDictionary(pub HashMap<String, Vec<String>>);

impl EffectDictionary {
    pub fn from_manifest(json: &str) -> Result<Self, Error> {
        #[derive(serde::Deserialize)]
        struct Category {
            folder: String,
            prefabs: Vec<String>,
        }
        #[derive(serde::Deserialize)]
        struct Raw {
            #[serde(rename = "effectCategories", default)]
            categories: Vec<Category>,
        }
        let raw: Raw = serde_json::from_str(json).map_err(|e| format!("prefabs.json: {e}"))?;
        Ok(Self(
            raw.categories
                .into_iter()
                .map(|c| (c.folder, c.prefabs))
                .collect(),
        ))
    }
}

/// stringpool.json's `byName`: lowercase name → `StringPool.Get` hash.
pub fn string_pool(json: &str) -> Result<HashMap<String, u32>, Error> {
    #[derive(serde::Deserialize)]
    struct Raw {
        #[serde(rename = "byName")]
        by_name: HashMap<String, u32>,
    }
    let raw: Raw = serde_json::from_str(json).map_err(|e| format!("stringpool.json: {e}"))?;
    Ok(raw.by_name)
}
