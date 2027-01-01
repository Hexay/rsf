//! An animal type's serialized fields as vanilla's probe recorded them (the truth dump has no FSM
//! data): `data/ai/prefabs.jsonl` (`ai-lives`) holds, per owner class, its first FSM tick, its
//! first agent tick and the first `OnStateEnter` of each state, as probe records.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::Value;

use crate::agent::Params;
use crate::animal::basic::BasicParams;
use crate::animal::critter::{self, CritterParams};
use crate::animal::critter_fsm;
use crate::life::record::{Rec, f32_hex};
use crate::life::{self, basic_params, facts, loco};
use crate::montage::Clip;
use crate::motion_curves::MotionCurves;
use crate::predator::croc::{self, CrocParams};
use crate::predator::wolf::{self, WolfParams};
use crate::sense::detect::Detect;
use crate::senses::Senses;
use crate::vision;

#[derive(Debug, Clone)]
pub struct Prefab {
    pub basic: BasicParams,
    pub agent: Option<Params>,
    /// The agent's `swimSpeed` and `swimSprintSpeed`.
    pub swim_speeds: (f32, f32),
    /// By state name: the record the state bodies read their fields from.
    pub states: HashMap<String, Rec>,
    /// `RustNavMeshAgent.preferedTopology` / `preferedBiome` (favored terrain masks).
    pub topology: i32,
    pub biome: i32,
    /// The `SenseComponent`'s team and forget time (first FSM tick), nothing targeted.
    pub senses: Senses,
    /// Sight fields (the class's first `SenseComponent.Tick`, ai-vision's senses.jsonl), else
    /// the decompile's defaults.
    pub sight: vision::Params,
    /// Hearing / food / fire ranges (the same record), nothing detected.
    pub detect: Detect,
    /// A `CritterAnimalFSM` owner's own fields (its `InitShared` record).
    pub critter: Option<CritterParams>,
    /// A `Wolf2FSM` owner's (its `InitShared` record).
    pub wolf: Option<WolfParams>,
    /// A `CrocodileFSM` owner's (its `InitShared` record).
    pub croc: Option<CrocParams>,
    /// A `SwimmingNPCFSM` owner's graph (its `InitShared` record; no fields of its own read yet).
    pub sea: Option<Sea>,
    /// Every `RootMotionData`'s curve keys (truth, shared by all prefabs; empty from [`Prefab::of`]).
    pub curves: Arc<MotionCurves>,
    /// `RootMotionPlayer.rootBoneLocalZOffset` (a gen2.json `InitShared` record's
    /// `AnimPlayer.rootBoneLocalZOffset`, else 0).
    pub root_bone_local_z_offset: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sea {
    Jellyfish,
    SeaTurtle,
}

impl Sea {
    const INIT_SHARED: [(&str, Sea); 2] = [("Rust.Ai.Gen2.JellyfishFSM.InitShared", Sea::Jellyfish), ("Rust.Ai.Gen2.SeaTurtleFSM.InitShared", Sea::SeaTurtle)];

    fn states(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Sea::Jellyfish => &crate::predator::sea::JELLYFISH_STATES,
            Sea::SeaTurtle => &crate::predator::sea::SEA_TURTLE_STATES,
        }
    }
}

/// The key a prefabs.jsonl line carries: the owner entity's class (`Boar`, `Chicken` …).
pub const CLASS: &str = "class";

/// The server-hosted FSMs' `InitShared` (data/vector-probes/ai-livestock.toml): one record per class
/// with every serialized state field, in data/ai/livestock-<build>.jsonl. Gotcha: never in
/// prefabs-<build>.jsonl, whose classes get a BasicAnimalFsm brain.
pub const HOSTED_INIT: [&str; 3] = ["Rust.Ai.Gen2.LivestockAnimalFSM.InitShared", "Rust.Ai.Gen2.JellyfishFSM.InitShared", "Rust.Ai.Gen2.SeaTurtleFSM.InitShared"];

const INIT_SHARED: &str = "Rust.Ai.Gen2.CritterAnimalFSM.InitShared";

/// Written from truth gen2.json by `ai-gen2-init`, which names a record by its FSM class.
pub const FROG_INIT_SHARED: &str = "Rust.Ai.Gen2.FrogFSM.InitShared";

/// Written from truth gen2.json by `ai-gen2-init` (no capture probes a Wolf2's InitShared).
pub const WOLF_INIT_SHARED: &str = "Rust.Ai.Gen2.Wolf2FSM.InitShared";

/// Written from truth gen2.json by `ai-gen2-init` (no capture probes a crocodile's InitShared).
pub const CROC_INIT_SHARED: &str = "Rust.Ai.Gen2.CrocodileFSM.InitShared";

/// The split-out record of each public state field (`<field>.` keys) of `fields` (field, class),
/// filed by the state's name; returns the fields' `_Name`s.
fn state_fields(init: &Rec, fields: &[(&str, &str)], states: &mut HashMap<String, Rec>) -> HashMap<String, String> {
    let mut names = HashMap::new();
    for (field, _) in fields {
        let prefix = format!("{field}.");
        let mut r = init.clone();
        r.pre = init.pre.iter().filter_map(|(k, v)| Some((k.strip_prefix(&prefix)?.to_owned(), v.clone()))).collect();
        if let Some(n) = r.pre.get("_Name").and_then(Value::as_str) {
            names.insert((*field).to_owned(), n.to_owned());
        }
        states.entry(crate::predator::field_state_name(&names, fields, field)).or_insert(r);
    }
    names
}

/// The wolf's state records and the fields `InitShared` reads into guards.
fn wolf_fields(init: &Rec, states: &mut HashMap<String, Rec>) -> WolfParams {
    let mut p = WolfParams { names: state_fields(init, &wolf::STATES, states), ..WolfParams::default() };
    p.reac_circle_radius = init.pre_f32("reacCircle.radius").unwrap_or(p.reac_circle_radius);
    p.flee_desired_distance = init.pre_f32("flee.desiredDistance").unwrap_or(p.flee_desired_distance);
    p
}

/// `InitShared`'s state fields (`<field>.<key>`) → the state they belong to (critter::names).
const CRITTER_STATES: [(&str, &str); 7] = [
    ("stopIdle.", critter::names::STOP_IDLE),
    ("randomIdle.", critter::names::IDLE),
    ("roam.", critter::names::ROAM),
    ("flee.", critter::names::FLEE),
    ("startle.", critter::names::STARTLE),
    ("_interested.", critter::names::INTERESTED),
    ("dead.", critter::names::DEAD),
];

/// The critter states' fields from the `InitShared` record (states vanilla's capture never
/// entered have no `OnStateEnter` record), and the FSM's own.
fn critter_fields(init: &Rec, states: &mut HashMap<String, Rec>) -> CritterParams {
    for (prefix, name) in CRITTER_STATES {
        let mut r = init.clone();
        r.pre = init.pre.iter().filter_map(|(k, v)| Some((k.strip_prefix(prefix)?.to_owned(), v.clone()))).collect();
        states.entry(name.to_owned()).or_insert(r);
    }
    let d = CritterParams::default();
    let t = |k: &str| init.pre.get(&format!("_interestedTransition.{k}"));
    CritterParams {
        search_radius: init.pre_f32("_interestedTransition.searchRadius").unwrap_or(d.search_radius),
        interest_topology: t("interestTopology").and_then(Value::as_i64).map_or(d.interest_topology, |v| v as i32),
        timeout_after_interest: init.pre_f32("_interestedTransition.timeoutAfterInterest").unwrap_or(d.timeout_after_interest),
        idle: if init.f == FROG_INIT_SHARED { critter_fsm::frog_idle() } else { critter_fsm::critter_idle() },
    }
}

/// `prefabs.jsonl`'s prefabs by class.
pub fn load(text: &str) -> HashMap<String, Prefab> {
    let mut by: HashMap<String, Vec<Rec>> = HashMap::new();
    for line in text.lines() {
        let Some(class) = serde_json::from_str::<Value>(line).ok().and_then(|j| j.get(CLASS)?.as_str().map(str::to_owned)) else { continue };
        if let Some(r) = Rec::parse(line) {
            by.entry(class).or_default().push(r);
        }
    }
    by.into_iter().map(|(c, recs)| (c, Prefab::of(&recs))).collect()
}

/// The `fn` of a team line: `{"fn": TEAM, "class", "prefabID", "path", "team"}`, one per Gen2
/// prefab in truth gen2.json (ai-gen2-init `--teams`). No `seq`, so [`load`] skips it.
pub const TEAM: &str = "Rust.Ai.Gen2.SenseComponent.team";

/// `prefabs.jsonl`'s team lines: each Gen2 prefab's `SenseComponent.team` name by prefab id (a
/// class's prefabs may differ: `Chicken.tutorial` is `NPCTeam_ChickenTutorial`).
pub fn teams(text: &str) -> HashMap<u32, String> {
    keyed(text, TEAM, "team")
}

/// The `fn` of a corpse line: `{"fn": CORPSE_SOURCE, "prefabID", "path", "source", "sourceTeam"}`,
/// one per prefab with a `HeadDispenser` in truth gen2.json `headDispensers` (ai-gen2-init `--teams`).
pub const CORPSE_SOURCE: &str = "HeadDispenser.SourceEntity";

/// `prefabs.jsonl`'s corpse lines: the `SenseComponent` team of each corpse prefab's
/// `HeadDispenser.SourceEntity` prefab, by the corpse's prefab id (none: no source, or one without a team).
pub fn corpse_source_teams(text: &str) -> HashMap<u32, String> {
    keyed(text, CORPSE_SOURCE, "sourceTeam")
}

fn keyed(text: &str, f: &str, field: &str) -> HashMap<u32, String> {
    text.lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|j| j.get("fn").and_then(Value::as_str) == Some(f))
        .filter_map(|j| Some((u32::try_from(j.get("prefabID")?.as_u64()?).ok()?, j.get(field)?.as_str()?.to_owned())))
        .collect()
}

impl Prefab {
    /// A clip's `length` by its name, from any state record's `<field>.name` / `<field>.length`
    /// pair (an `AnimationClip`, or a `RootMotionData`'s `inPlaceAnimation`), or an array
    /// field's `<field>.*.name` / `<field>.*.length` at the same index (`animations`).
    pub fn clip_length(&self, name: &str) -> Option<f32> {
        self.states.values().find_map(|r| {
            r.pre.iter().find_map(|(k, v)| {
                let field = k.strip_suffix(".name")?;
                let length = r.pre.get(&format!("{field}.length"))?;
                match (v, length) {
                    (Value::Array(names), Value::Array(lengths)) => {
                        let i = names.iter().position(|n| n.as_str() == Some(name))?;
                        lengths.get(i).and_then(f32_hex)
                    }
                    _ => (v.as_str()? == name).then(|| f32_hex(length))?,
                }
            })
        })
    }

    /// `RootMotionData` asset `rm`'s `inPlaceAnimation`, from the state record whose `<field>.name`
    /// is `rm` (ai-gen2-init writes `<field>.inPlaceAnimation.name` / `.length` beside it).
    pub fn root_motion_clip(&self, rm: &str) -> Option<Clip> {
        self.states.values().find_map(|r| {
            r.pre.iter().find_map(|(k, v)| {
                let field = k.strip_suffix(".name").filter(|_| v.as_str() == Some(rm))?;
                let name = r.pre.get(&format!("{field}.inPlaceAnimation.name"))?.as_str()?;
                Some(Clip { name: name.to_owned(), length: r.pre_f32(&format!("{field}.inPlaceAnimation.length"))? })
            })
        })
    }

    pub fn of(recs: &[Rec]) -> Prefab {
        let agent_rec = recs.iter().find(|r| r.f == "Rust.Ai.Gen2.RustNavMeshAgent.Tick");
        let i = |k: &str| agent_rec.and_then(|r| r.pre.get(k)?.as_i64()).unwrap_or(0) as i32;
        let mut states: HashMap<String, Rec> = recs
            .iter()
            .filter(|r| r.method() == "OnStateEnter")
            .filter_map(|r| {
                let mut r = r.clone();
                // instance state, not a class field: the probed animal's home (State_Roam.spawnPosition)
                r.pre.remove("spawnPosition");
                Some((r.name("this.Name")?.to_owned(), r))
            })
            .collect();
        let wolf_init = recs.iter().find(|r| r.f == WOLF_INIT_SHARED);
        let croc_init = recs.iter().find(|r| r.f == CROC_INIT_SHARED);
        let sea_init = recs.iter().find_map(|r| Sea::INIT_SHARED.iter().find(|(f, _)| r.f == *f).map(|(_, s)| (r, *s)));
        let frog_init = recs.iter().find(|r| r.f == FROG_INIT_SHARED);
        // the team keys sit on the first FSM tick, or on a gen2.json InitShared record
        let gen2_init = wolf_init.or(croc_init).or(frog_init).or(sea_init.map(|(r, _)| r));
        let fsm = recs.iter().find(|r| r.f == "Rust.Ai.Gen2.FSMComponent.Tick").or(gen2_init).map(|t| facts::at_tick(t, false)).unwrap_or_default();
        let senses = Senses { team: fsm.team, forget_after: fsm.forget_after, ..Senses::default() };
        let sight = recs.iter().find(|r| r.f == life::vision::TICK).map(life::vision::params).unwrap_or_default();
        let detect = recs.iter().find(|r| r.f == life::vision::TICK).map(life::vision::detect).unwrap_or_default();
        let mut basic = basic_params(recs);
        // BasicAnimalFsm.attackOffset goes to both the bite state and Trans_TargetInRange
        if let Some(o) = recs.iter().filter(|r| r.method() == "OnStateEnter").find_map(|r| r.pre_v3("AttackOffset")) {
            basic.attack_offset = o;
        }
        let critter = recs.iter().find(|r| r.f == INIT_SHARED).or(frog_init).map(|r| critter_fields(r, &mut states));
        let wolf = wolf_init.map(|r| wolf_fields(r, &mut states));
        let croc = croc_init.map(|r| CrocParams {
            names: state_fields(r, &croc::STATES, &mut states),
            weak_hit_additive: r.pre.get("hurt.WeakHitAdditive.name").and_then(Value::as_str).map(str::to_owned),
        });
        if let Some((r, s)) = sea_init {
            state_fields(r, s.states(), &mut states);
        }
        // a record without them: the C# initializers
        let swim = |k: &str, d: f32| agent_rec.and_then(|r| r.pre_f32(k)).unwrap_or(d);
        Prefab {
            critter,
            wolf,
            croc,
            sea: sea_init.map(|(_, s)| s),
            basic,
            agent: agent_rec.and_then(loco::params),
            swim_speeds: (swim("swimSpeed", 0.6), swim("swimSprintSpeed", 0.89)),
            states,
            topology: i("preferedTopology"),
            biome: i("preferedBiome"),
            senses,
            sight,
            detect,
            curves: Arc::default(),
            root_bone_local_z_offset: gen2_init.and_then(|r| r.pre_f32("AnimPlayer.rootBoneLocalZOffset")).unwrap_or(0.0),
        }
    }
}
