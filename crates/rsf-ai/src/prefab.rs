//! An animal type's serialized fields as vanilla's probe recorded them (the truth dump has no FSM
//! data): `data/ai/prefabs.jsonl` (`ai-lives`) holds, per owner class, its first FSM tick, its
//! first agent tick and the first `OnStateEnter` of each state, as probe records.

use std::collections::HashMap;

use serde_json::Value;

use crate::agent::Params;
use crate::animal::basic::BasicParams;
use crate::life::record::Rec;
use crate::life::{self, basic_params, facts, loco};
use crate::senses::Senses;
use crate::vision;

#[derive(Debug, Clone)]
pub struct Prefab {
    pub basic: BasicParams,
    pub agent: Option<Params>,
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
}

/// The key a prefabs.jsonl line carries: the owner entity's class (`Boar`, `Chicken` …).
pub const CLASS: &str = "class";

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

impl Prefab {
    pub fn of(recs: &[Rec]) -> Prefab {
        let agent_rec = recs.iter().find(|r| r.f == "Rust.Ai.Gen2.RustNavMeshAgent.Tick");
        let i = |k: &str| agent_rec.and_then(|r| r.pre.get(k)?.as_i64()).unwrap_or(0) as i32;
        let states = recs
            .iter()
            .filter(|r| r.method() == "OnStateEnter")
            .filter_map(|r| {
                let mut r = r.clone();
                // instance state, not a class field: the probed animal's home (State_Roam.spawnPosition)
                r.pre.remove("spawnPosition");
                Some((r.name("this.Name")?.to_owned(), r))
            })
            .collect();
        let fsm = recs.iter().find(|r| r.f == "Rust.Ai.Gen2.FSMComponent.Tick").map(|t| facts::at_tick(t, false)).unwrap_or_default();
        let senses = Senses { team: fsm.team, forget_after: fsm.forget_after, ..Senses::default() };
        let sight = recs.iter().find(|r| r.f == life::vision::TICK).map(life::vision::params).unwrap_or_default();
        let mut basic = basic_params(recs);
        // BasicAnimalFsm.attackOffset goes to both the bite state and Trans_TargetInRange
        if let Some(o) = recs.iter().filter(|r| r.method() == "OnStateEnter").find_map(|r| r.pre_v3("AttackOffset")) {
            basic.attack_offset = o;
        }
        Prefab {
            basic,
            agent: agent_rec.and_then(loco::params),
            states,
            topology: i("preferedTopology"),
            biome: i("preferedBiome"),
            senses,
            sight,
        }
    }
}
