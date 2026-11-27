//! Commands typed at vanilla's server console during the session (tools/vanilla-console.ps1):
//! no client packet carries them, so `--server-log <vanilla server.log>` recovers them. Each
//! admin give (`[ServerVar] giving <who> <n> x <Display Name>`) is timed by vanilla's matching
//! `note.inv` to the replayed client; one the client asked for itself (an `inventory.give*`
//! command just before) is already in the replay. A `decay.*` set (`decay.scale: "100"`) has no
//! packet of its own and rides just after the give logged before it (or before the next one).
//! All are re-sent as the replayed client's console commands, so it must be a moderator.

use std::collections::HashMap;

use rsf_net::{Direction, Packet};
use serde::Deserialize;

use crate::plan::{Life, Plan};

/// A client give command this close before vanilla's `note.inv` caused it.
const OWN_GIVE_WINDOW: f64 = 1.0;
/// Offset of a convar set from the give it is logged next to.
const CONVAR_NUDGE: f64 = 0.01;

#[derive(Debug, Clone)]
pub struct Inject {
    /// Capture time, as `Pkt::t`.
    pub t: f64,
    pub command: String,
}

enum Logged {
    Give { amount: i32, display: String },
    Convar(String),
}

/// `ItemDefinition.displayName.english` → its itemids, from the truth dump's items.json; a name can
/// be several items' ("Wood Storage Box": box.wooden and component.box.wood.large).
pub fn item_ids(items_json: &str) -> Result<HashMap<String, Vec<i32>>, String> {
    #[derive(Deserialize)]
    struct Raw {
        itemid: i32,
        #[serde(rename = "displayName", default)]
        display_name: String,
    }
    let raw: Vec<Raw> = serde_json::from_str(items_json).map_err(|e| format!("items.json: {e}"))?;
    let mut ids: HashMap<String, Vec<i32>> = HashMap::new();
    for r in raw {
        ids.entry(r.display_name).or_default().push(r.itemid);
    }
    Ok(ids)
}

fn parse_log(text: &str) -> Vec<Logged> {
    text.lines()
        .filter_map(|l| {
            if let Some(rest) = l.trim_start().strip_prefix("[ServerVar] giving ") {
                let (_, rest) = rest.split_once(' ')?;
                let (n, display) = rest.split_once(" x ")?;
                return Some(Logged::Give { amount: n.parse().ok()?, display: display.trim().to_owned() });
            }
            let (name, value) = l.trim().split_once(": ")?;
            (name.starts_with("decay.") && !name.contains(' '))
                .then(|| Logged::Convar(format!("{name} {}", value.trim_matches('"'))))
        })
        .collect()
}

/// `note.inv "itemid" "amount"` → (itemid, amount).
fn note_inv(cmd: &str) -> Option<(i32, i32)> {
    let mut w = cmd.split_whitespace();
    (w.next()? == "note.inv").then_some(())?;
    let mut n = || w.next()?.trim_matches('"').parse().ok();
    Some((n()?, n()?))
}

/// The server-console commands of `life`, in time order.
pub fn from_server_log(log: &str, ids: &HashMap<String, Vec<i32>>, plan: &Plan, life: &Life) -> Vec<Inject> {
    let in_life = |t: f64| t >= life.finish_loading && t < life.end;
    let mut notes = Vec::new();
    let mut own_gives = Vec::new();
    for p in plan.session.packets.iter().filter(|p| in_life(p.t)) {
        match (p.packet(), p.dir) {
            (Some(Packet::ConsoleCommandS2C(c)), Direction::ServerToClient) => {
                notes.extend(note_inv(&c.0).map(|n| (p.t, n)));
            }
            (Some(Packet::ConsoleCommandC2S(c)), Direction::ClientToServer)
                if c.0.trim_start().starts_with("inventory.give") =>
            {
                own_gives.push(p.t);
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    let mut cursor = 0;
    let mut last_give: Option<f64> = None;
    let mut pending = Vec::new();
    for entry in parse_log(log) {
        match entry {
            Logged::Convar(cmd) => match last_give {
                Some(t) => out.push(Inject { t: t + CONVAR_NUDGE, command: cmd }),
                None => pending.push(cmd),
            },
            Logged::Give { amount, display } => {
                let Some(candidates) = ids.get(&display) else { continue };
                let hit = |&(_, (id, n)): &(f64, (i32, i32))| n == amount && candidates.contains(&id);
                let Some(k) = notes[cursor..].iter().position(hit) else {
                    continue;
                };
                let (t, (itemid, _)) = notes[cursor + k];
                cursor += k + 1;
                for cmd in pending.drain(..) {
                    out.push(Inject { t: t - CONVAR_NUDGE, command: cmd });
                }
                last_give = Some(t);
                if !own_gives.iter().any(|&g| g <= t && t - g < OWN_GIVE_WINDOW) {
                    out.push(Inject { t, command: format!("inventory.giveid {itemid} {amount}") });
                }
            }
        }
    }
    out.sort_by(|a, b| a.t.total_cmp(&b.t));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_gives_and_decay_sets_from_vanilla_log_lines() {
        let log = " [ServerVar] giving yaxe 5000 x Wood\nCouldn't give item (inventory full?)\n\
                   decay.scale: \"100\"\n [ServerVar] giving yaxe 1 x Workbench Level 1\nConfig Saved\n";
        let got: Vec<String> = parse_log(log)
            .into_iter()
            .map(|e| match e {
                Logged::Give { amount, display } => format!("{amount} {display}"),
                Logged::Convar(c) => c,
            })
            .collect();
        assert_eq!(got, ["5000 Wood", "decay.scale 100", "1 Workbench Level 1"]);
        assert_eq!(note_inv("note.inv \"-151838493\" \"5000\""), Some((-151838493, 5000)));
    }
}
