//! Differing actions grouped by likely cause, for the botfarm's ranked report: the first
//! differing response key's message kind (role stripped), the action's target entity type, and
//! our server's first `rsf_server::validate` reason in the action's window (digits masked), else
//! `upstream.rs`'s.

use std::collections::{BTreeMap, HashMap};

use capdiff::names::Names;
use capdiff::session::Session;
use rsf_net::{Direction, Packet};
use serde::Serialize;

use crate::align::{Action, LifeReport};
use crate::events::short;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Key {
    /// `missing <kind>` or `extra <kind>`.
    pub kind: String,
    pub target: String,
    pub reason: String,
}

/// Where a rejection's message starts in a formatted log line.
const VALIDATE: &str = " rsf_server::validate: ";
/// Hurt lines (metabolism, bleed, bites) land in almost every window: never a cause.
const HURT: &[&str] = &["player hurt", "metabolism hurt"];

/// The first validate line in `log` that is not a hurt line, digits masked.
pub fn validate_reason(log: &[String]) -> Option<String> {
    log.iter()
        .filter_map(|l| l.split_once(VALIDATE).map(|(_, m)| m))
        .find(|m| !HURT.iter().any(|h| m.starts_with(h)))
        .map(mask)
}

#[derive(Debug, Serialize)]
pub struct Cause {
    #[serde(flatten)]
    pub key: Key,
    pub count: usize,
    /// `(conn, action n)` of each occurrence, in report order.
    pub actions: Vec<(u64, usize)>,
    /// `upstream.rs`'s causes of the actions no non-hurt validate line explains, most frequent first;
    /// not part of the key, so regress cause keys stay as they were.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub upstream: Vec<(String, usize)>,
}

/// Entity → short prefab name, from everything the session's server sent.
pub fn prefabs(s: &Session, names: &Names) -> HashMap<u64, String> {
    let mut out = HashMap::new();
    for p in s.packets.iter().filter(|p| p.dir == Direction::ServerToClient) {
        if let Some(Packet::Entities(e)) = p.packet()
            && let Some(n) = &e.entity.base_networkable
        {
            let name = if e.entity.base_player.is_some() { "player".to_owned() } else { short(&names.get(n.prefab_id)).to_owned() };
            out.insert(n.uid.0, name);
        }
    }
    out
}

fn kind(key: &str) -> String {
    let k = key.split('(').next().unwrap_or(key).trim();
    if k.starts_with("note.inv") { "note.inv".into() } else { k.to_owned() }
}

/// Digits masked, so ids and amounts don't split a reason.
pub fn mask(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii_digit() {
            if !out.ends_with('#') {
                out.push('#');
            }
        } else {
            out.push(c);
        }
    }
    out
}

pub fn key(a: &Action, prefabs: &HashMap<u64, String>) -> Key {
    let kind = match (a.missing.first(), a.extra.first()) {
        (Some(m), _) => format!("missing {}", kind(m)),
        (None, Some(e)) => format!("extra {}", kind(e)),
        (None, None) => "none".into(),
    };
    let target = a.target.map_or("-".into(), |t| prefabs.get(&t).cloned().unwrap_or_else(|| "unknown".into()));
    // gotcha: hurt lines stay in `reason` (regress cause keys: a moved key reads as "cause back"); `upstream` skips them
    let reason = a.log.iter().find_map(|l| l.split_once(VALIDATE).map(|(_, m)| mask(m))).unwrap_or_else(|| "-".into());
    Key { kind: format!("{} {kind}", a.label), target, reason }
}

/// A group's upstream causes and how many of its actions each explains.
type Upstreams<'a> = BTreeMap<&'a str, usize>;

/// Every counted differing action of every connection, grouped; most frequent first.
pub fn group(reports: &[(u64, &LifeReport, &HashMap<u64, String>)]) -> Vec<Cause> {
    let mut by: BTreeMap<Key, (Vec<(u64, usize)>, Upstreams)> = BTreeMap::new();
    for &(conn, r, prefabs) in reports {
        for a in r.actions.iter().filter(|a| a.differs()) {
            let (actions, up) = by.entry(key(a, prefabs)).or_default();
            actions.push((conn, a.n));
            if let Some(u) = &a.upstream {
                *up.entry(u.as_str()).or_default() += 1;
            }
        }
    }
    let mut out: Vec<Cause> = by
        .into_iter()
        .map(|(key, (actions, up))| {
            let mut upstream: Vec<(String, usize)> = up.into_iter().map(|(u, n)| (u.to_owned(), n)).collect();
            upstream.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            Cause { key, count: actions.len(), actions, upstream }
        })
        .collect();
    out.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.key.cmp(&b.key)));
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn kinds_drop_roles_and_amounts_reasons_mask_digits() {
        assert_eq!(super::kind("rpc updateditemcontainer(own)"), "rpc updateditemcontainer");
        assert_eq!(super::kind("note.inv 69511070 1"), "note.inv");
        assert_eq!(super::mask("melee 12345 too far: 3.25 m"), "melee # too far: #.# m");
    }
}
