//! The readable report and the verdict: clean when every difference is allow-listed.

use std::collections::BTreeMap;

use crate::allow::AllowList;
use crate::session::Session;
use crate::{Diff, cadence, fields, seq};

pub fn diff(vanilla: &Session, ours: &Session, allow: &AllowList) -> bool {
    for (name, s) in [("vanilla", vanilla), ("ours", ours)] {
        println!(
            "{name:<8} conn {} userid {} own entity {:?}: {} packets, {} through spawn",
            s.conn,
            s.userid,
            s.own_id,
            s.packets.len(),
            s.through_spawn().len()
        );
        for n in &s.notes {
            println!("         note: {n}");
        }
    }
    println!("\n== join sequence through spawn (runs) ==");
    print_runs("vanilla", vanilla);
    print_runs("ours", ours);
    let (cad, table) = cadence::cadence(vanilla, ours);
    println!("\n== cadence after spawn ==\n{table}");
    let sections: [(&str, Vec<Diff>); 4] = [
        (
            "seq",
            seq::sequence(vanilla.through_spawn(), ours.through_spawn()),
        ),
        (
            "count",
            seq::counts(vanilla.through_spawn(), ours.through_spawn()),
        ),
        ("cadence", cad),
        ("field", fields::compare(vanilla, ours, allow)),
    ];
    let mut summary: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for (name, diffs) in &sections {
        println!("== {name} differences ==");
        let s = summary.entry(name).or_default();
        for d in diffs {
            s.0 += 1;
            match allow.allowed(&d.key) {
                Some(reason) => {
                    s.1 += 1;
                    println!("  allowed {}: {}  ({reason})", d.key, d.detail);
                }
                None => println!("  DIFF    {}: {}", d.key, d.detail),
            }
        }
        if diffs.is_empty() {
            println!("  none");
        }
    }
    println!("\n== summary ==");
    println!(
        "{:<8} {:>6} {:>8} {:>10}",
        "", "total", "allowed", "unallowed"
    );
    let mut clean = true;
    for (name, (total, allowed)) in &summary {
        println!("{name:<8} {total:>6} {allowed:>8} {:>10}", total - allowed);
        clean &= total == allowed;
    }
    for e in allow.unused() {
        println!("unused allow-list entry: {}", e.key);
    }
    println!("{}", if clean { "CLEAN" } else { "DIFFERENT" });
    clean
}

fn print_runs(name: &str, s: &Session) {
    let runs = seq::runs(s.through_spawn());
    let line: Vec<String> = runs
        .iter()
        .map(|r| {
            if r.n > 1 {
                format!("{} x{}", r.label, r.n)
            } else {
                r.label.to_owned()
            }
        })
        .collect();
    println!("{name}:\n  {}", line.join("\n  "));
}
