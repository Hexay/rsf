//! `replay groups <run dir> --steps <vanilla conn>,<ours conn>`: one connection's subscription
//! steps on each side (GroupEnter/GroupLeave sends, with the entities newly sent until the next step per group),
//! paired in order; prints the first steps whose groups or sends part: each side's enter order with
//! its per-group sent counts, and the entities only one side sent (ours' ids through `idmap.json`).
//! A budgeted step spends each group's member count, so a gap names the entity to look at.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

use capdiff::names::Names;
use capdiff::session;
use rsf_net::{Direction, Packet};

/// Sends this far apart start a new step.
const GAP: f64 = 0.05;

#[derive(Default)]
struct Step {
    t: f64,
    enter: Vec<u32>,
    leave: Vec<u32>,
    /// (uid, prefab) per group, newly sent until the next step.
    sent: BTreeMap<u32, Vec<(u64, u32)>>,
}

impl Step {
    fn count(&self, g: u32) -> usize {
        self.sent.get(&g).map_or(0, Vec::len)
    }
}

pub fn print(tap: &Path, ours: &Path, conns: &str, limit: usize, to_vanilla: &HashMap<u64, u64>, names: &Names) -> Result<(), String> {
    let (v, o) = conns.split_once(',').ok_or("--steps <vanilla conn>,<ours conn>")?;
    let parse = |s: &str| s.parse::<u64>().map_err(|e| format!("--steps {s}: {e}"));
    let van = steps(tap, parse(v)?, &HashMap::new())?;
    let ours = steps(ours, parse(o)?, to_vanilla)?;
    println!("steps: vanilla {}, ours {}", van.len(), ours.len());
    let mut shown = 0;
    for (i, (a, b)) in van.iter().zip(&ours).enumerate() {
        if a.enter == b.enter && a.leave == b.leave && a.sent == b.sent {
            continue;
        }
        println!("step {i}: vanilla t={:.3} +{} -{}, ours t={:.3} +{} -{}", a.t, a.enter.len(), a.leave.len(), b.t, b.enter.len(), b.leave.len());
        let only = |x: &[u32], y: &[u32]| x.iter().filter(|g| !y.contains(g)).copied().collect::<Vec<_>>();
        println!("  enter vanilla-only {:?} ours-only {:?}", only(&a.enter, &b.enter), only(&b.enter, &a.enter));
        println!("  leave vanilla-only {:?} ours-only {:?}", only(&a.leave, &b.leave), only(&b.leave, &a.leave));
        for (side, s) in [("vanilla", a), ("ours", b)] {
            let order: Vec<String> = s.enter.iter().map(|&g| format!("{g}:{}", s.count(g))).collect();
            println!("  {side} enter order (group:sent) {}", order.join(" "));
        }
        let groups: BTreeSet<u32> = a.sent.keys().chain(b.sent.keys()).copied().collect();
        for g in groups.into_iter().filter(|&g| a.sent.get(&g) != b.sent.get(&g)) {
            println!("  g{g} sent {}/{}", a.count(g), b.count(g));
            for (side, x, y) in [("vanilla-only", a, b), ("ours-only", b, a)] {
                let theirs: HashSet<u64> = y.sent.get(&g).into_iter().flatten().map(|&(id, _)| id).collect();
                let mine = x.sent.get(&g).into_iter().flatten().filter(|(id, _)| !theirs.contains(id));
                let rows: Vec<String> = mine.take(6).map(|&(id, p)| format!("{id} {}", short(&names.get(p)))).collect();
                if !rows.is_empty() {
                    println!("    {side}: {}", rows.join(", "));
                }
            }
        }
        shown += 1;
        if shown >= limit {
            break;
        }
    }
    Ok(())
}

fn short(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn steps(path: &Path, conn: u64, to_vanilla: &HashMap<u64, u64>) -> Result<Vec<Step>, String> {
    let recs = session::load(&path.display().to_string())?;
    let mut out: Vec<Step> = Vec::new();
    let mut last = f64::NEG_INFINITY;
    // what the client holds (uid → group): a send counts toward the step only when it is new, so
    // snapshot batches spilling past the step's frame still count, updates never
    let mut known: HashMap<u64, u32> = HashMap::new();
    for r in recs.iter().filter(|r| r.dir == "out" && (r.conn == conn || r.conns.contains(&conn))) {
        match r.ty.as_str() {
            ty @ ("GroupEnter" | "GroupLeave") => {
                if out.is_empty() || r.t - last > GAP {
                    out.push(Step { t: r.t, ..Step::default() });
                }
                last = r.t;
                let g = r.raw.get(1..5).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or("short group packet")?;
                if ty == "GroupLeave" {
                    known.retain(|_, k| *k != g);
                }
                if let Some(s) = out.last_mut() {
                    if ty == "GroupEnter" { s.enter.push(g) } else { s.leave.push(g) }
                }
            }
            "EntityDestroy" => {
                if let Some(b) = r.raw.get(1..9) {
                    known.remove(&u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]));
                }
            }
            "Entities" => {
                if let (Some(s), Ok(Packet::Entities(e))) = (out.last_mut(), Packet::decode(Direction::ServerToClient, &r.raw))
                    && let Some(n) = &e.entity.base_networkable
                    && known.insert(n.uid.0, n.group).is_none()
                {
                    let id = to_vanilla.get(&n.uid.0).copied().unwrap_or(n.uid.0);
                    s.sent.entry(n.group).or_default().push((id, n.prefab_id));
                }
            }
            _ => {}
        }
    }
    let t0 = out.first().map_or(0.0, |s| s.t);
    for s in &mut out {
        s.t -= t0;
        s.sent.values_mut().for_each(|v| v.sort_unstable());
    }
    Ok(out)
}
