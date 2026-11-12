//! The rsf-vectors `Port` for Gen1 brains: `HumanNPC.ServerThink` (think gate, `DoThink`,
//! senses leaf, state body, `AIEvents.Tick`, state switches) on ScientistBrain designs.

mod build;
mod host_impl;
mod observe;
mod oracle;
mod value;

use std::collections::HashSet;

use rsf_vectors::check::{Observed, Port};
use rsf_vectors::Vector;
use serde_json::Value;

pub use oracle::UNRECORDED;
use oracle::Oracle;

use crate::host::Host;

pub struct NpcPort;

/// Owner fields a callee (not the port) writes: `Senses.Update` stamps threats, `SetPlayerFlag`.
const UNMODELLED: &[&str] = &["Brain.Senses.LastThreatTimestamp", "playerFlags"];

impl Port for NpcPort {
    fn run(&self, v: &Vector, probed: &HashSet<String>) -> Option<Result<Observed, String>> {
        (v.f == "HumanNPC.ServerThink").then(|| server_think(v, probed))
    }

    fn ignored(&self, _ty: &str, field: &str) -> bool {
        UNMODELLED.contains(&field)
    }
}

/// port: HumanNPC.ServerThink
fn server_think(v: &Vector, probed: &HashSet<String>) -> Result<Observed, String> {
    let owner = v.ent.ok_or("no this id")?;
    let mut o = Oracle::new(v, probed, owner);
    let name = build::design_name(&o)?;
    if name.starts_with("scarecrow") {
        return Err("ScarecrowBrain not ported".into());
    }
    let mut brain = build::brain(&mut o, &name)?;
    let pre_state = brain.core.current;
    let delta = v.args.get("delta").cloned().unwrap_or(Value::Null);
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        o.trace.enter("HumanNPC.ServerThink", Some(owner), &[("delta", delta)]);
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
