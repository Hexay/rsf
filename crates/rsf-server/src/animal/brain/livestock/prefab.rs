//! A livestock class's `LivestockAnimalFSM.InitShared` record (`rsf.livestock`, written by
//! `ai-prefab-states` from data/vector-probes/ai-livestock.toml): the FSM's serialized fields as
//! `<field>.<key>`, the owner's as `baseEntity.*` and its agent's as `baseEntity.RestingAgent.*`.

use std::collections::HashMap;
use std::sync::Arc;

use rsf_ai::life::record::{Rec, f32_hex};
use rsf_ai::livestock::Params;
use rsf_ai::livestock_fsm::graph::TransitionFields;
use rsf_ai::montage::Clip;
use rsf_ai::prefab::Prefab;
use serde_json::{Map, Value};

const INIT_SHARED: &str = "Rust.Ai.Gen2.LivestockAnimalFSM.InitShared";
const AGENT: &str = "baseEntity.RestingAgent.";

#[derive(Clone)]
pub struct LsPrefab {
    pub fields: Map<String, Value>,
    /// The shared animal host's prefab: the agent's params and favored terrain.
    pub gen2: Arc<Prefab>,
    pub params: Params,
}

/// A record with `fields`' keys under `prefix` (rsf-ai's record readers take a `Rec`).
fn sub_rec(fields: &Map<String, Value>, prefix: &str) -> Rec {
    let pre: Map<String, Value> = fields.iter().filter_map(|(k, v)| Some((k.strip_prefix(prefix)?.to_owned(), v.clone()))).collect();
    Rec {
        seq: 0,
        f: INIT_SHARED.into(),
        depth: 0,
        ent: None,
        v: Map::new(),
        pre_rng: None,
        post_rng: None,
        time: None,
        frame: None,
        local: true,
        pre,
        nodes: Vec::new(),
        post: Map::new(),
        this_type: None,
        statics: Map::new(),
    }
}

impl LsPrefab {
    fn of(fields: Map<String, Value>) -> Self {
        let agent = sub_rec(&fields, AGENT);
        let i = |k: &str| agent.pre.get(k).and_then(Value::as_i64).unwrap_or(0) as i32;
        let gen2 = Prefab {
            basic: Default::default(),
            agent: rsf_ai::life::loco::params(&agent),
            swim_speeds: Default::default(),
            states: HashMap::new(),
            topology: i("preferedTopology"),
            biome: i("preferedBiome"),
            // the team (`Senses.team.*`, ai-gen2-fill); the rest is per-animal state
            senses: rsf_ai::senses::Senses { team: rsf_ai::life::facts::at_tick(&sub_rec(&fields, ""), false).team, ..Default::default() },
            sight: Default::default(),
            // TODO(exact): the record has no SenseComponent ranges (gen2.json's prefabs do); detection off
            detect: rsf_ai::sense::detect::Detect { hearing_range: 0.0, food_range: 0.0, fire_range: 0.0, ..Default::default() },
            critter: None,
            wolf: None,
            croc: None,
            sea: None,
            curves: Arc::default(),
            // TODO(exact): livestock's RootMotionData plays are in place (no root motion yet)
            root_bone_local_z_offset: 0.0,
        };
        let mut p = Self { fields, gen2: Arc::new(gen2), params: Params::default() };
        p.params = p.owner_params();
        p
    }

    /// The class record with the prefab's own fields over it.
    pub fn with_own(&self, own: &Own) -> Self {
        let mut p = self.clone();
        p.fields.extend(own.fields.iter().map(|(k, v)| ((*k).to_owned(), v.clone())));
        p
    }

    pub fn transition_fields(&self) -> TransitionFields {
        let d = TransitionFields::default();
        TransitionFields {
            graze_search_radius: self.f("grazeTransition.searchRadius").unwrap_or(d.graze_search_radius),
            mother_stray_distance: self.f("strayedFromMotherTransition.strayDistance").unwrap_or(d.mother_stray_distance),
        }
    }

    pub fn f(&self, k: &str) -> Option<f32> {
        self.fields.get(k).and_then(f32_hex)
    }

    pub fn int(&self, k: &str) -> Option<i32> {
        self.fields.get(k).and_then(Value::as_i64).map(|v| v as i32)
    }

    pub fn flag(&self, k: &str) -> Option<bool> {
        self.fields.get(k).and_then(Value::as_bool)
    }

    pub fn range(&self, k: &str) -> Option<[f32; 2]> {
        let a = self.fields.get(k)?.as_array()?;
        Some([f32_hex(a.first()?)?, f32_hex(a.get(1)?)?])
    }

    /// State field `field`'s serialized `_Name`.
    pub fn name(&self, field: &str) -> Option<String> {
        self.fields.get(&format!("{field}._Name")).and_then(Value::as_str).map(str::to_owned)
    }

    /// The clips of field `k` (an `AnimationClip` or a list): lengths, names when recorded.
    pub fn clips(&self, k: &str) -> Vec<Clip> {
        let list = |v: Option<&Value>| match v {
            Some(Value::Array(a)) => a.clone(),
            Some(Value::Null) | None => Vec::new(),
            Some(v) => vec![v.clone()],
        };
        let names = list(self.fields.get(&format!("{k}.name")));
        let lengths = list(self.fields.get(&format!("{k}.length")));
        let name = |i: usize| names.get(i).and_then(Value::as_str).unwrap_or_default().to_owned();
        lengths.iter().enumerate().filter_map(|(i, l)| Some(Clip { name: name(i), length: f32_hex(l)? })).collect()
    }

    pub fn clip(&self, k: &str) -> Option<Clip> {
        self.clips(k).into_iter().next()
    }

    /// A `RootMotionData` field (None = null): its in-place clip's name and length (GetAnimHash /
    /// GetAnimLength; `ai-gen2-fill`'s keys), else its own name with `length` 0 (unknown).
    pub fn root_motion(&self, k: &str) -> Option<Clip> {
        let name = self.fields.get(&format!("{k}.name"))?.as_str()?;
        Some(self.clip(&format!("{k}.inPlaceAnimation")).unwrap_or(Clip { name: name.to_owned(), length: 0.0 }))
    }

    /// `LivestockAnimal`'s fields the ported members read, over the class defaults.
    pub fn owner_params(&self) -> Params {
        let mut p = Params::default();
        let f = |k: &str| self.f(&format!("baseEntity.{k}"));
        for (k, slot) in [
            ("StarvingThreshold", &mut p.starving_threshold),
            ("DayBudgetWindow", &mut p.day_budget_window),
            ("OldAgeRestDurationScale", &mut p.old_age_rest_duration_scale),
            ("LieDownDuration", &mut p.lie_down_duration),
            ("BedDownDuration", &mut p.bed_down_duration),
            ("RaiseHeadDuration", &mut p.raise_head_duration),
            ("CalvingLieDownSeconds", &mut p.calving_lie_down_seconds),
            ("TimeToGrow", &mut p.time_to_grow),
            ("SleepTimeVariance", &mut p.sleep_time_variance),
            ("HerdGatherDistance", &mut p.herd_gather_distance),
            ("ConsumeThreshold", &mut p.consume_threshold),
            ("SocialSearchRadius", &mut p.social_search_radius),
            ("RegroupSearchRadius", &mut p.regroup_search_radius),
            ("CalfThreatDistance", &mut p.calf_threat_distance),
            ("MotherShelterDistance", &mut p.mother_shelter_distance),
            ("DistressRadius", &mut p.distress_radius),
            ("TroughFullnessCeiling", &mut p.trough_fullness_ceiling),
            ("StandUpDuration", &mut p.stand_up_duration),
            ("WakeUpDuration", &mut p.wake_up_duration),
            ("ConsumeSearchRadius", &mut p.consume_search_radius),
            ("TroughFullnessPerCalorie", &mut p.trough_fullness_per_calorie),
            ("MinStandingWaterDepth", &mut p.min_standing_water_depth),
            ("MaxStandingWaterDepth", &mut p.max_standing_water_depth),
        ] {
            if let Some(v) = f(k) {
                *slot = v;
            }
        }
        if let Some(v) = self.int("baseEntity.BarrelWaterPerDrink") {
            p.barrel_water_per_drink = v;
        }
        p
    }
}

/// `rsf.livestock`'s records by owner class (`Cow`, `Sheep`; the swimmers' have no livestock FSM).
pub fn load(text: &str) -> HashMap<String, Arc<LsPrefab>> {
    let mut out = HashMap::new();
    for line in text.lines() {
        let Ok(j) = serde_json::from_str::<Value>(line) else { continue };
        if j.get("fn").and_then(Value::as_str) != Some(INIT_SHARED) {
            continue;
        }
        let (Some(class), Some(v)) = (j.get("class").and_then(Value::as_str), j.pointer("/pre/nodes/0/v").and_then(Value::as_object)) else { continue };
        out.insert(class.to_owned(), Arc::new(LsPrefab::of(v.clone())));
    }
    out
}

/// `RustNavMeshAgent.Speeds` in order.
const GAITS: [&str; 6] = ["Sneak", "Walk", "Jog", "Run", "Sprint", "FullSprint"];

/// The FSM fields in which one class's prefabs differ (bull, calf; lamb), and those the class
/// record lacks.
const OWN_FIELDS: [&str; 7] = [
    "grazeTransition.searchRadius",
    "strayedFromMotherTransition.strayDistance",
    "follow.minSpeed",
    "graze.minSpeed",
    "graze.maxSpeed",
    "roam.minSpeed",
    "roam.maxSpeed",
];

/// What a prefab has of its own, from truth gen2.json: a bull or calf shares the record of its
/// class (`Cow`), a lamb `Sheep`'s.
#[derive(Debug, Clone, PartialEq)]
pub struct Own {
    /// Its RustNavMeshAgent's gait speeds, sneak … fullSprint.
    pub speeds: [f32; 6],
    /// [`OWN_FIELDS`], as the class record writes them.
    fields: Vec<(&'static str, Value)>,
}

/// A gen2.json value as the records have it: a float's bits in hex, a gait's number.
fn recorded(v: &Value) -> Option<Value> {
    if let Some(gait) = v.as_str() {
        return GAITS.iter().position(|g| *g == gait).map(Value::from);
    }
    v.as_f64().map(|v| Value::from(format!("0x{:08x}", (v as f32).to_bits())))
}

/// Each prefab's [`Own`] by prefab id.
pub fn own(gen2_json: &str) -> HashMap<u32, Own> {
    let Ok(j) = serde_json::from_str::<Value>(gen2_json) else { return HashMap::new() };
    let speeds = |a: &Value| {
        let f = |k: &str| a.get(k).and_then(Value::as_f64).map(|v| v as f32);
        Some([f("sneakSpeed")?, f("walkSpeed")?, f("jogSpeed")?, f("runSpeed")?, f("sprintSpeed")?, f("fullSprintSpeed")?])
    };
    let of = |p: &Value| {
        let field = |k: &'static str| {
            let (at, key) = k.split_once('.')?;
            Some((k, recorded(p.get("fsm")?.get(at)?.get(key)?)?))
        };
        let own = Own { speeds: speeds(p.get("agent")?)?, fields: OWN_FIELDS.into_iter().filter_map(field).collect() };
        Some((u32::try_from(p.get("prefabID")?.as_u64()?).ok()?, own))
    };
    j.get("prefabs").and_then(Value::as_array).map_or(&[][..], Vec::as_slice).iter().filter_map(of).collect()
}