//! Entity prefabs (`entities.json`): each networkable prefab's C# type, its base-class chain and
//! the serialized fields the server needs.

use std::collections::HashMap;

use bevy_ecs::prelude::Resource;
use rustc_hash::{FxHashMap, FxHashSet};
use serde::Deserialize;

use crate::Error;

#[derive(Debug, Clone, Default)]
pub struct PrefabInfo {
    pub id: u32,
    pub path: String,
    /// `GetType().Name` of the prefab's entity component.
    pub type_name: String,
    /// The type and its bases down to `BaseEntity`.
    pub chain: Vec<String>,
    /// `BaseCombatEntity.startHealth` / `ResourceEntity.startHealth`.
    pub start_health: Option<f32>,
    /// `BaseOven.smeltSpeed`.
    pub smelt_speed: Option<f32>,
    /// `HeldEntity.handBone`, as `StringPool.Get(bone)`.
    pub hand_bone: Option<u32>,
    /// `BaseMelee.canThrowAsProjectile` / `onlyThrowAsProjectile`.
    pub can_throw_as_projectile: bool,
    pub only_throw_as_projectile: bool,
    /// `BushEntity.globalBillboard` (field default true).
    pub global_billboard: bool,
    /// `HeldEntity.holsterInfo`, its bone as `StringPool.Get(bone)`.
    pub holster: Option<HolsterInfo>,
    /// `HeldEntity.hostileScore`.
    pub hostile_score: f32,
    /// `HeldEntity.canBeUsedWithShield`.
    pub can_be_used_with_shield: bool,
    /// `BaseEntity.bounds` (components.json).
    pub bounds: Option<rsf_physics::vanilla::Bounds>,
    /// `BaseNetworkable.networkRange` ("Small"/"Medium"/"Large"; components.json).
    pub network_range: Option<String>,
    /// `syncPosition` prefabs: `(PositionTickRate, PositionTickFixedTime)` (components.json).
    pub position_tick: Option<(f32, bool)>,
    /// The prefab's `globalBroadcast`: `GetGlobalNetworkGroup(globalNetworkBehavior)`'s group (components.json).
    pub global_broadcast: Option<u32>,
    /// `BaseNetworkable.globalNetworkBehavior` as its enum value (components.json; None before the field).
    pub global_network_behavior: Option<i32>,
    /// `BaseNetworkable.globalBuildingBlock` (components.json; None before the field).
    pub global_building_block: Option<bool>,
    /// `BaseEntity.HasBrain`'s serialized value (false on every 26139947 prefab: BaseNPC2.InitShared
    /// and BaseAIBrain.InitializeAI set it at runtime).
    pub has_brain: Option<bool>,
    /// `BaseEntity.impactEffect` (components.json): the entity's own impact particle.
    pub impact_effect: Option<String>,
    /// The serialized fields gameplay code reads (`truth::fields`).
    pub fields: super::fields::Fields,
    /// The prefab's baked `BaseEntity.flags` (0 in dumps before the field).
    pub flags: i32,
    /// All serialized fields of a class rsf-io ports (`rsf_io::prefab`), `events` or the farm benches read.
    pub io: Option<std::sync::Arc<serde_json::Map<String, serde_json::Value>>>,
    /// Its serialized fields vanilla never writes past a ctor (`emit::fields::constants`).
    pub consts: std::sync::Arc<serde_json::Map<String, serde_json::Value>>,
    /// Components besides the entity (components.json).
    pub components: super::components::Components,
    /// Its trigger reference fields, resolved against `components` (`PrefabInfo::trigger_ref`).
    pub trigger_refs: super::triggers::TriggerRefs,
    /// Its own component's corpse references; what an animal drops is [`Prefabs::corpses`].
    pub corpse: super::corpse_prefabs::CorpseFields,
}

/// `HeldEntity.HolsterInfo.HolsterSlot`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[allow(non_camel_case_types, clippy::upper_case_acronyms)]
pub enum HolsterSlot {
    BACK,
    RIGHT_THIGH,
    LEFT_THIGH,
    BACK_SHIELD,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HolsterInfo {
    pub slot: HolsterSlot,
    pub display_when_holstered: bool,
    pub bone: u32,
}

#[derive(Deserialize)]
struct RawHolster {
    slot: HolsterSlot,
    #[serde(rename = "displayWhenHolstered", default)]
    display_when_holstered: bool,
    #[serde(rename = "holsterBone", default)]
    holster_bone: String,
}

impl PrefabInfo {
    pub fn is(&self, type_name: &str) -> bool {
        self.chain.iter().any(|t| t == type_name)
    }
}

#[derive(Resource, Debug, Clone, Default)]
pub struct Prefabs {
    by_id: FxHashMap<u32, PrefabInfo>,
    /// Lowercase path → id (`StringPool.Get(path)`: paths are pooled lowercase).
    by_path: HashMap<String, u32>,
    /// Prefabs whose `BaseEntity.enableSaving` is off (unsaved.json).
    unsaved: std::collections::HashSet<u32>,
    /// Path id → the loaded object's baked `prefabID`, where they differ ([`Self::runtime_id`]).
    loaded: FxHashMap<u32, u32>,
    /// Prefabs whose chain holds [`ANIMAL_TYPE`] (`animal::is_animal`, per frame per networkable).
    animals: FxHashSet<u32>,
    /// Animal → its corpse (`corpse_prefabs::apply`, required by `truth::load`); `None`: it has none.
    pub corpses: FxHashMap<u32, Option<u32>>,
    /// Animal → its `State_Dead` clips and thresholds (`corpse_prefabs::apply`).
    pub deaths: FxHashMap<u32, rsf_ai::animal::dead::Dead>,
    /// livestockspecials.json (`LivestockSpecialTable.Instance`); None = no file, or the asset didn't load.
    pub livestock_specials: Option<rsf_ai::livestock::specials::SpecialTable>,
    /// livestockspecies.json; empty = no file (an infant then never grows).
    pub livestock_species: HashMap<rsf_ai::livestock::Species, super::livestock_species::LivestockSpecies>,
    /// prefabcomps.json; empty = no file (no entity components, no `IOnParentSpawning` but children.json's).
    pub comps: std::sync::Arc<super::prefab_comps::PrefabCompTable>,
    /// colorswap.json (`EntityColorSwapLookup.instance`); empty = no file.
    pub color_swap: std::sync::Arc<super::color_swap::ColorSwapLookup>,
    /// prefabattributes.json (`PrefabAttribute.server`); empty = no file.
    pub attributes: std::sync::Arc<super::prefab_attributes::PrefabAttributes>,
    /// fieldposes.json; empty = no file.
    pub field_poses: std::sync::Arc<super::field_poses::FieldPoses>,
    /// vines.json (`VineSwingingTree.LaunchPoints`); empty = no file.
    pub vines: std::sync::Arc<super::vines::LaunchPoints>,
    /// monumenttriggers.json (required by `truth::load`).
    pub monument_triggers: std::sync::Arc<super::triggers::MonumentTriggers>,
    /// monumentzones.json (required by `truth::load`).
    pub monument_zones: std::sync::Arc<super::monument_zones::MonumentZones>,
    /// npczones.json (required by `truth::load`).
    pub npc_zones: std::sync::Arc<super::npc_zones::NpcZones>,
    /// scriptables.json (required by `truth::load`).
    pub scriptables: std::sync::Arc<super::scriptables::Scriptables>,
}

/// The base class of every animal (`Rust.Ai.Gen2.BaseNPC2`).
pub const ANIMAL_TYPE: &str = "BaseNPC2";

#[derive(Deserialize)]
struct Raw {
    #[serde(rename = "prefabID")]
    prefab_id: u32,
    path: String,
    #[serde(rename = "type")]
    type_name: String,
    #[serde(rename = "typeChain", default)]
    chain: Vec<String>,
    #[serde(default)]
    fields: serde_json::Value,
    #[serde(default)]
    flags: i32,
    #[serde(rename = "loadedPrefabID")]
    loaded: Option<u32>,
}

#[derive(Deserialize, Default)]
struct RawFields {
    /// A number, or a string for non-finite values ("Infinity").
    #[serde(rename = "startHealth")]
    start_health: Option<serde_json::Value>,
    #[serde(rename = "smeltSpeed")]
    smelt_speed: Option<serde_json::Value>,
    #[serde(rename = "handBone")]
    hand_bone: Option<String>,
    #[serde(rename = "canThrowAsProjectile", default)]
    can_throw_as_projectile: bool,
    #[serde(rename = "onlyThrowAsProjectile", default)]
    only_throw_as_projectile: bool,
    #[serde(rename = "globalBillboard")]
    global_billboard: Option<bool>,
    #[serde(rename = "holsterInfo")]
    holster_info: Option<serde_json::Value>,
    #[serde(rename = "hostileScore", default)]
    hostile_score: f32,
    #[serde(rename = "canBeUsedWithShield", default)]
    can_be_used_with_shield: bool,
}

fn float(v: &serde_json::Value) -> Option<f32> {
    match v {
        serde_json::Value::Number(n) => n.as_f64().map(|f| f as f32),
        serde_json::Value::String(s) => s.parse().ok(),
        _ => None,
    }
}

impl Prefabs {
    /// `pool` is `StringPool.Get` (stringpool.json `byName`, lowercase) for bone names.
    pub fn from_json(json: &str, pool: &HashMap<String, u32>) -> Result<Self, Error> {
        let raw: Vec<Raw> =
            serde_json::from_str(json).map_err(|e| format!("entities.json: {e}"))?;
        let corpses = raw.iter().map(|r| super::corpse_prefabs::CorpseFields::parse(&r.fields, &r.path)).collect::<Result<Vec<_>, _>>()?;
        let loaded = raw.iter().filter_map(|r| r.loaded.filter(|&l| l != r.prefab_id).map(|l| (r.prefab_id, l))).collect();
        let mut p = Self::new(raw.into_iter().zip(corpses).map(|(r, corpse)| {
            let fields: RawFields = serde_json::from_value(r.fields.clone()).unwrap_or_default();
            let bone = |b: &str| pool.get(&b.to_ascii_lowercase()).copied();
            PrefabInfo {
                holster: fields
                    .holster_info
                    .clone()
                    .and_then(|v| serde_json::from_value::<RawHolster>(v).ok())
                    .map(|h| HolsterInfo {
                    slot: h.slot,
                    display_when_holstered: h.display_when_holstered,
                    bone: bone(&h.holster_bone).unwrap_or(0),
                }),
                hostile_score: fields.hostile_score,
                can_be_used_with_shield: fields.can_be_used_with_shield,
                hand_bone: fields.hand_bone.as_deref().and_then(bone),
                can_throw_as_projectile: fields.can_throw_as_projectile,
                only_throw_as_projectile: fields.only_throw_as_projectile,
                global_billboard: fields.global_billboard.unwrap_or(true),
                corpse,
                id: r.prefab_id,
                path: r.path,
                bounds: None,
                network_range: None,
                position_tick: None,
                global_broadcast: None,
                global_network_behavior: None,
                global_building_block: None,
                has_brain: None,
                impact_effect: None,
                fields: super::fields::Fields::parse(&r.fields, &r.chain),
                io: (rsf_io::kind::of_chain(&r.chain).is_some() || crate::events::RAW_FIELD_TYPES.contains(&r.type_name.as_str())
                    || crate::deployable::farm::RAW_FIELD_TYPES.contains(&r.type_name.as_str())
                    || crate::deployable::games::RAW_FIELD_TYPES.contains(&r.type_name.as_str())
                    || r.type_name == "Cassette"
                    || crate::vehicle::zipline::RAW_FIELD_TYPES.contains(&r.type_name.as_str())
                    || crate::vehicle::player_boat_damage::RAW_FIELD_TYPES.contains(&r.type_name.as_str())
                    || crate::deployable::market::RAW_FIELD_TYPES.contains(&r.type_name.as_str())
                    || [crate::deployable::sail::CLASS, crate::deployable::steering_wheel::CLASS, crate::deployable::rentable::CLASS, crate::deployable::display::shopfront::CLASS].contains(&r.type_name.as_str()))
                    .then(|| r.fields.as_object())
                    .flatten()
                    .map(|m| std::sync::Arc::new(m.clone())),
                consts: crate::emit::fields::constants::of(&r.chain, &r.fields),
                flags: r.flags,
                components: Default::default(),
                trigger_refs: super::triggers::TriggerRefs::parse(&r.fields),
                type_name: r.type_name,
                chain: r.chain,
                start_health: fields.start_health.as_ref().and_then(float),
                smelt_speed: fields.smelt_speed.as_ref().and_then(float),
            }
        }));
        p.loaded = loaded;
        Ok(p)
    }

    /// The `prefabID` an entity created from `prefab` carries: its loaded object's baked id
    /// (2module_car_spawned's is car_chassis_2module's), else `prefab`. See `entity::PrefabTemplate`.
    pub fn runtime_id(&self, prefab: u32) -> u32 {
        self.loaded.get(&prefab).copied().unwrap_or(prefab)
    }

    pub fn new(infos: impl IntoIterator<Item = PrefabInfo>) -> Self {
        let mut p = Self::default();
        for info in infos {
            p.by_path.insert(info.path.to_ascii_lowercase(), info.id);
            if info.is(ANIMAL_TYPE) {
                p.animals.insert(info.id);
            } else {
                p.animals.remove(&info.id);
            }
            p.by_id.insert(info.id, info);
        }
        p
    }

    pub fn get(&self, id: u32) -> Option<&PrefabInfo> {
        self.by_id.get(&id)
    }

    /// The prefab's `BaseEntity.syncPosition`.
    pub fn sync_position(&self, id: u32) -> bool {
        self.get(id).is_some_and(|p| p.position_tick.is_some())
    }

    /// Whether the prefab is an animal (its chain holds [`ANIMAL_TYPE`]).
    pub fn is_animal(&self, id: u32) -> bool {
        self.animals.contains(&id)
    }

    pub fn get_mut(&mut self, id: u32) -> Option<&mut PrefabInfo> {
        self.by_id.get_mut(&id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &PrefabInfo> {
        self.by_id.values()
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut PrefabInfo> {
        self.by_id.values_mut()
    }

    pub fn id_of(&self, path: &str) -> Option<u32> {
        self.by_path.get(&path.to_ascii_lowercase()).copied()
    }

    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    /// unsaved.json (`rsf-assets-scan --unsaved`): lowercase paths of prefabs with `enableSaving`
    /// off; paths this dump lacks are ignored.
    pub fn set_unsaved(&mut self, json: &str) -> Result<(), Error> {
        let paths: Vec<String> = serde_json::from_str(json).map_err(|e| format!("unsaved.json: {e}"))?;
        self.unsaved = paths.iter().filter_map(|p| self.id_of(p)).collect();
        Ok(())
    }

    /// The prefab's `enableSaving` is off.
    pub fn saving_off(&self, id: u32) -> bool {
        self.unsaved.contains(&id)
    }

    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }
}
