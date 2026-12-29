//! Vanilla's online metabolism ticks per user from its `UpdateMetabolism` RPCs to the owner, for users
//! the probe has no `PlayerMetabolism.RunMetabolism` records of (pins `metabolism_rpc_ticks_by_user`,
//! rsf_server::metabolism::pins). A tick sends in its own frame (`PlayerMetabolism.ServerUpdate` →
//! `SendChanges`), 17 admissions (2.125 s) after the last; `SendChanges` also sends without one (dirty,
//! full snapshot) and skips a tick that changed nothing, so only sends chained on that cadence count.
//! Hold-out against the probe: research/metabpin-handover.md § (a). Also which users vanilla had
//! already sent their metabolism to before the window ([`sent_users`]).

use std::collections::{BTreeMap, BTreeSet, HashSet};

use capdiff::names::Names;
use rsf_net::{Direction, NetReader, Packet};
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::PlayerMetabolism;

use crate::group::{Group, Member};

/// Seconds between a player's ticks: 17 admissions of 0.125 s (rsf_server::metabolism::update).
const PERIOD: f64 = 2.125;
/// Chain links: one period, or two around a tick that sent nothing.
const LINKS: [f64; 2] = [PERIOD, 2.0 * PERIOD];
/// A link's slack: admissions jitter by a frame (p1–p99 of probed 17-step gaps ±15 ms).
const TOL: f64 = 0.02;
/// The send follows the tick's `RunMetabolism` in its frame by this or more (probed p5).
const SEND_LAG: f64 = 0.0002;
/// Every probed online tick ran 17 updates of 1/16 s (chain-first ticks too).
const DELTA: f64 = 1.0625;
/// Sends this close are one frame's.
const SAME_FRAME: f64 = 0.001;

/// `{userid: [[t, delta], …]}` on the pins' clock, ascending, for users not in `probed`.
pub fn ticks(g: &Group, names: &Names, probed: &HashSet<String>) -> BTreeMap<String, Vec<[f64; 2]>> {
    let origin = g.origin();
    let mut out: BTreeMap<String, Vec<[f64; 2]>> = BTreeMap::new();
    for m in &g.members {
        let s = &m.plan.session;
        let user = s.userid.to_string();
        let Some(own) = s.own_id.filter(|_| !probed.contains(&user)) else { continue };
        let mut sends: Vec<f64> = Vec::new();
        for (t, _) in owner_sends(m, own, names, origin) {
            if sends.last().is_none_or(|&l| t - l >= SAME_FRAME) {
                sends.push(t);
            }
        }
        let ticks = out.entry(user).or_default();
        ticks.extend(chained(&sends).into_iter().filter(|&t| t > -PERIOD).map(|t| [t - SEND_LAG, DELTA]));
    }
    out.retain(|_, v| !v.is_empty());
    for v in out.values_mut() {
        v.sort_by(|a, b| a[0].total_cmp(&b[0]));
    }
    out
}

/// By then a joined player had its first update: one is admitted every 0.125 s, at its own phase.
const FIRST_UPDATE: f64 = 0.125;

/// Users whose first `UpdateMetabolism` in the window is a delta (`changedMask` set), or comes after the join's
/// first update, where a full one still owed goes out (a later full one is a healing player's): vanilla had sent
/// their full snapshot before it (pins `metabolism_sent_users`, rsf_server::metabolism::pins::take_sent).
pub fn sent_users(g: &Group, names: &Names) -> BTreeSet<String> {
    let origin = g.origin();
    let mut first: BTreeMap<String, (f64, bool)> = BTreeMap::new();
    for m in &g.members {
        let Some(own) = m.plan.session.own_id else { continue };
        let Some((t, args)) = owner_sends(m, own, names, origin).find(|&(t, _)| t >= 0.0) else { continue };
        let delta = NetReader::new(args).proto::<PlayerMetabolism>(Limits::rpc()).is_ok_and(|p| p.changed_mask != 0);
        // the frame that answered the Ready started up to a frame after its arrival: two admissions cover it
        let late = t > m.unix(m.plan.ready_frame()) - origin + 2.0 * FIRST_UPDATE;
        let user = m.plan.session.userid.to_string();
        if first.get(&user).is_none_or(|f| t < f.0) {
            first.insert(user, (t, delta || late));
        }
    }
    first.into_iter().filter(|(_, (_, sent))| *sent).map(|(u, _)| u).collect()
}

/// A member's `UpdateMetabolism` sends to its own player `own`: (pins' clock, args), in order.
fn owner_sends<'a>(m: &'a Member, own: u64, names: &'a Names, origin: f64) -> impl Iterator<Item = (f64, &'a [u8])> + 'a {
    let s = &m.plan.session;
    s.packets.iter().filter(|p| p.dir == Direction::ServerToClient).filter_map(move |p| match p.packet() {
        Some(Packet::RpcMessage(r)) if r.entity == own && names.get(r.name_id) == "updatemetabolism" => Some((s.start + p.t - origin, r.args.as_slice())),
        _ => None,
    })
}

/// The sends on the tick cadence: chains of [`LINKS`] (each send's successor one cadence on, else two;
/// kept when that successor has no earlier claim) of 2+ sends; where chains overlap the longest wins. A double
/// link's silent middle tick is left to the player's own count (rsf_server::metabolism::pins).
fn chained(ts: &[f64]) -> Vec<f64> {
    let succ: Vec<Option<usize>> = (0..ts.len())
        .map(|i| {
            let reach = ts[i] + LINKS[1] + TOL;
            let near = |link: f64| (i + 1..ts.len()).take_while(|&j| ts[j] <= reach).filter(|&j| (ts[j] - ts[i] - link).abs() <= TOL).min_by(|&a, &b| (ts[a] - ts[i] - link).abs().total_cmp(&(ts[b] - ts[i] - link).abs()));
            near(LINKS[0]).or_else(|| near(LINKS[1]))
        })
        .collect();
    let mut pred: Vec<Option<usize>> = vec![None; ts.len()];
    for (i, s) in succ.iter().enumerate() {
        if let Some(j) = *s
            && pred[j].is_none()
        {
            pred[j] = Some(i);
        }
    }
    let mut chains: Vec<Vec<usize>> = (0..ts.len())
        .filter(|&i| pred[i].is_none())
        .map(|i| {
            let mut c = vec![i];
            while let Some(j) = succ[c[c.len() - 1]].filter(|&j| pred[j] == Some(c[c.len() - 1])) {
                c.push(j);
            }
            c
        })
        .filter(|c| c.len() >= 2)
        .collect();
    chains.sort_by_key(|c| std::cmp::Reverse(c.len()));
    let mut taken: Vec<(f64, f64)> = Vec::new();
    let mut out = Vec::new();
    for c in chains {
        let (lo, hi) = (ts[c[0]], ts[c[c.len() - 1]]);
        if taken.iter().any(|&(a, b)| lo <= b && a <= hi) {
            continue;
        }
        taken.push((lo, hi));
        out.extend(c.iter().map(|&i| ts[i]));
    }
    out.sort_by(f64::total_cmp);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_cadence_drops_dirty_sends() {
        let ts = [0.09, 1.2, 2.1, 3.0, 4.224, 6.348, 6.9];
        assert_eq!(chained(&ts), vec![2.1, 4.224, 6.348]);
    }

    #[test]
    fn a_single_link_beats_a_closer_double() {
        assert_eq!(chained(&[0.0, 2.11, 4.25, 6.36]), vec![0.0, 2.11, 4.25, 6.36]);
    }

    #[test]
    fn a_silent_tick_keeps_the_chain() {
        assert_eq!(chained(&[1.0, 3.125, 7.375]), vec![1.0, 3.125, 7.375]);
    }

    #[test]
    fn a_lone_send_or_off_cadence_pair_is_no_tick() {
        assert!(chained(&[1.0]).is_empty());
        assert!(chained(&[1.0, 3.0]).is_empty());
    }

    #[test]
    fn longest_overlapping_chain_wins() {
        // Cadence at 0.0 + k·2.125; a dirty pair one period apart inside it.
        let ts = [0.0, 1.0, 2.125, 3.125, 4.25, 6.375];
        assert_eq!(chained(&ts), vec![0.0, 2.125, 4.25, 6.375]);
    }
}
