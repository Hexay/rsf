//! `replay bootpins <vanilla dir> <out pins.json> [site,site…]`: a fresh boot's draws-only pins —
//! the outermost calls (`draws::outermost`) of the named sites in the capture's rand.jsonl, per
//! site in file order, untagged (ours opens them in order), marked `boot` (a loaded save's restored
//! records draw the first calls, `SpawnPins::boot`). `+rsf.pins` of ours' fresh run:
//! docs/server/NPCS.md § Fresh boot.

use std::collections::BTreeMap;
use std::process::ExitCode;

use crate::draws;

const DEFAULT_SITES: &str = "NPCPlayer.EquipLoadout,BasePlayer.StartHealth,DensitySpawnPopulation.SubFill";

pub fn main(args: &[String]) -> ExitCode {
    let (Some(dir), Some(out)) = (args.first(), args.get(1)) else {
        eprintln!("usage: replay bootpins <vanilla dir> <out pins.json> [site,site…]");
        return ExitCode::FAILURE;
    };
    let sites: Vec<&str> = args.get(2).map_or(DEFAULT_SITES, String::as_str).split(',').collect();
    let recs = match draws::load(&format!("{dir}/tap.jsonl")) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("bootpins: {e}");
            return ExitCode::FAILURE;
        }
    };
    let mut calls: BTreeMap<String, Vec<[u32; 8]>> = BTreeMap::new();
    for r in draws::outermost(&recs).into_iter().filter(|r| sites.contains(&r.site.as_str())) {
        let ([a, b, c, d], [e, f, g, h]) = (r.s0, r.s1);
        calls.entry(r.site.clone()).or_default().push([a, b, c, d, e, f, g, h]);
    }
    for (site, c) in &calls {
        println!("{site} {}", c.len());
    }
    let json = serde_json::json!({ "draws": calls, "boot": true });
    if let Err(e) = std::fs::write(out, json.to_string()) {
        eprintln!("bootpins: {out}: {e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
