//! One worker process: batches of seeds `start, start + stride, …` until its time is up, each
//! new signature minimized and saved. A separate process so an abort (stack overflow, OOM)
//! loses one worker, not the run.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::campaign::{Stats, batch, replay, time_left};
use crate::failure::Failure;
use crate::generate::Gen;
use crate::minimize::minimize;
use crate::report::{Finding, merge, save};
use crate::world::World0;

/// Time one new signature may spend shrinking.
const MINIMIZE_BUDGET: Duration = Duration::from_secs(60);

pub struct Opts {
    pub seconds: f64,
    pub start: u64,
    pub stride: u64,
    pub slow_ms: u128,
    pub out: PathBuf,
    pub result: PathBuf,
    pub progress: PathBuf,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Result {
    pub stats: Stats,
    pub findings: BTreeMap<String, Finding>,
}

pub fn run(w: &World0, g: &Gen, o: &Opts) -> std::result::Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs_f64(o.seconds);
    let mut res = Result::default();
    let mut seed = o.start;
    let mut last = Duration::ZERO;
    while time_left(deadline, last) {
        let t0 = Instant::now();
        _ = std::fs::write(&o.progress, seed.to_string());
        if let Some(found) = batch(w, g, seed, o.slow_ms, &mut res.stats, None) {
            let sig = found.failure.signature();
            // A busy machine (page faults count as CPU time) makes one-off slow steps.
            if matches!(found.failure, Failure::Slow { .. })
                && !(0..2).all(|_| replay(w, &found.case, o.slow_ms).is_some_and(|f| f.signature() == sig))
            {
                res.stats.slow_noise += 1;
                last = t0.elapsed();
                seed += o.stride;
                continue;
            }
            eprintln!("fuzz: seed {seed}: {}", found.failure.detail());
            let mut f = Finding {
                sig: sig.clone(),
                detail: found.failure.detail(),
                count: 1,
                seeds: vec![seed],
                ops_full: found.case.ops.len(),
                ops_min: found.case.ops.len(),
                reproduced: false,
            };
            if !res.findings.contains_key(&sig) {
                let m = minimize(w, &found.case, &sig, o.slow_ms, MINIMIZE_BUDGET);
                eprintln!("fuzz: {sig}: {} → {} ops in {} tries", found.case.ops.len(), m.case.ops.len(), m.tries);
                f.ops_min = m.case.ops.len();
                f.reproduced = m.reproduced;
                save(&o.out, &f, &found.case, &m.case)?;
            }
            merge(&mut res.findings, f);
        }
        last = t0.elapsed();
        seed += o.stride;
    }
    let s = serde_json::to_string_pretty(&res).map_err(|e| e.to_string())?;
    std::fs::write(&o.result, s).map_err(|e| format!("{}: {e}", o.result.display()))
}
