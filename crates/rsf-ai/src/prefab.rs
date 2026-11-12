//! An animal type's serialized fields as vanilla's probe recorded them (the truth dump has no FSM
//! data): `data/ai/prefabs.jsonl` (`ai-lives`) holds, per owner class, its first FSM tick, its
//! first agent tick and the first `OnStateEnter` of each state, as probe records.

use std::collections::HashMap;

use serde_json::Value;

use crate::agent::Params;
use crate::animal::basic::BasicParams;
use crate::life::record::Rec;
use crate::life::{basic_params, loco};

#[derive(Debug, Clone)]
pub struct Prefab {
    pub basic: BasicParams,
    pub agent: Option<Params>,
    /// By state name: the record the state bodies read their fields from.
    pub states: HashMap<String, Rec>,
    /// `RustNavMeshAgent.preferedTopology` / `preferedBiome` (favored terrain masks).
    pub topology: i32,
    pub biome: i32,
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
            .filter_map(|r| Some((r.name("this.Name")?.to_owned(), r.clone())))
            .collect();
        Prefab { basic: basic_params(recs), agent: agent_rec.and_then(loco::params), states, topology: i("preferedTopology"), biome: i("preferedBiome") }
    }
}
