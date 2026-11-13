//! The rsf-vectors `Port` for Gen1 brains: `HumanNPC.ServerThink` (think gate, `DoThink`,
//! senses leaf, state body, `AIEvents.Tick`, state switches) on ScientistBrain designs.

mod attack;
mod best_target;
mod bodies;
mod build;
mod flee_impl;
mod host_impl;
mod navigator;
mod nav_impl;
mod observe;
mod oracle;
mod senses;
mod value;

use std::collections::HashSet;

use rsf_vectors::check::{Observed, Port};
use rsf_vectors::Vector;
use serde_json::Value;

pub use oracle::UNRECORDED;
use oracle::Oracle;

use bodies::VecBodies;

use crate::host::Host;
use crate::scarecrow::Scarecrow;
use crate::scientist::Scientist;

pub struct NpcPort;

/// Owner fields a callee (not the port) writes: `Senses.Update` stamps threats, `SetPlayerFlag`,
/// `AttackTick`'s shot hits at once (shooter's and victim's damage fields).
const UNMODELLED: &[&str] = &[
    "Brain.Senses.LastThreatTimestamp", "playerFlags", "lastDealtDamageTime", "lastDealtDamageTo", "LastAttackedDir",
    "lastAttackedTime", "lastAttacker", "_health", "healthFraction", "lifestate", "GetHeldEntity().NextAttackTime",
    "GetHeldEntity().primaryMagazine.contents",
];

impl Port for NpcPort {
    fn run(&self, v: &Vector, probed: &HashSet<String>) -> Option<Result<Observed, String>> {
        match v.f.as_str() {
            "HumanNPC.ServerThink" => Some(server_think::<Scientist>(v, probed, "HumanNPC.ServerThink")),
            "ScarecrowNPC.ServerThink" => Some(server_think::<Scarecrow>(v, probed, "ScarecrowNPC.ServerThink")),
            "AIBrainSenses.Update" | "AIBrainSenses.AiCaresAbout" | "AIBrainSenses.GetNearestPlayer"
            | "AIBrainSenses.GetNearestThreat" | "AIBrainSenses.GetNearestTarget" | "HumanNPC.GetBestTarget" => {
                Some(senses::run(v, probed))
            }
            "BaseNavigator.SetDestination" | "BaseNavigator.Stop" => Some(navigator::run(v, probed)),
            "HumanNPC.AttackTick" | "NPCPlayer.TriggerDown" => Some(attack::run(v, probed)),
            _ => None,
        }
    }

    fn ignored(&self, _ty: &str, field: &str) -> bool {
        UNMODELLED.contains(&field)
    }

    fn normalize_field(&self, _ty: &str, field: &str, v: &Value) -> Value {
        if field.ends_with("Memory.LOS.*") { senses::sorted_ids(v) } else { v.clone() }
    }
}

/// port: HumanNPC.ServerThink
/// Also `ScarecrowNPC.ServerThink` (the same body over its own brain).
fn server_think<B: VecBodies>(v: &Vector, probed: &HashSet<String>, fname: &'static str) -> Result<Observed, String> {
    let owner = v.ent.ok_or("no this id")?;
    let mut o = Oracle::new(v, probed, owner);
    let name = build::design_name(&o)?;
    let mut brain = build::brain::<B>(&mut o, &name)?;
    let pre_state = brain.core.current;
    let delta = v.args.get("delta").cloned().unwrap_or(Value::Null);
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        o.trace.enter(fname, Some(owner), &[("delta", delta)]);
        if brain.should_server_think(o.time()) {
            brain.do_think(&mut o);
        }
        o.trace.exit(None);
    }));
    if let Err(e) = run {
        return match e.downcast_ref::<String>() {
            Some(m) if m.starts_with(UNRECORDED) => Err(m.clone()),
            _ => std::panic::resume_unwind(e),
        };
    }
    let mut obs = Observed { rng: Some(o.rng_state()), ..Default::default() };
    obs.nodes.insert(owner, observe::node(&o, &brain, pre_state));
    obs.calls = std::mem::take(&mut o.trace.calls);
    Ok(obs)
}
