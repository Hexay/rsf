//! `--console`: each action's `ConsoleMessage` replies (admin commands, convars, `ReplyWith`)
//! compared like its other responses, but kept apart — their own keys, differences and causes —
//! so the action counts stay comparable with replays run without the flag.

use std::collections::BTreeMap;

use capdiff::session::Session;
use rsf_net::{Direction, Packet};
use serde::Serialize;

use crate::align::{Action, WINDOW};

#[derive(Debug, Default, Serialize)]
pub struct Replies {
    /// The client console line's command (`ConsoleCommand` actions).
    pub command: Option<String>,
    pub vanilla: Vec<String>,
    pub ours: Vec<String>,
    pub missing: Vec<String>,
    pub extra: Vec<String>,
}

impl Replies {
    pub fn is_empty(&self) -> bool {
        self.vanilla.is_empty() && self.ours.is_empty()
    }

    pub fn differs(&self) -> bool {
        !(self.missing.is_empty() && self.extra.is_empty())
    }
}

/// A reply as a key: one line, entity ids in brackets masked (`spawned box[123] at …`).
fn key(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_id = false;
    for c in text.trim_end().replace('\n', " | ").chars() {
        match c {
            '[' => in_id = true,
            ']' => in_id = false,
            d if in_id && d.is_ascii_digit() => {
                if !out.ends_with('#') {
                    out.push('#');
                }
                continue;
            }
            _ => {}
        }
        out.push(c);
    }
    format!("reply {out}")
}

fn replies(s: &Session) -> Vec<(f64, String)> {
    s.packets
        .iter()
        .filter(|p| p.dir == Direction::ServerToClient)
        .filter_map(|p| match &p.packet {
            Some(Packet::ConsoleMessage(m)) => Some((p.t, key(&m.0))),
            _ => None,
        })
        .collect()
}

/// The command (`inventory.giveid`, `entity.spawn`, …) of the client console line sent at `t`.
fn command_at(s: &Session, t: f64) -> Option<String> {
    s.packets.iter().find_map(|p| match &p.packet {
        Some(Packet::ConsoleCommandC2S(c)) if (p.t - t).abs() < 1e-6 => {
            c.0.split_whitespace().next().map(str::to_lowercase)
        }
        _ => None,
    })
}

/// Fills each action's `replies` over the same windows as its other keys; `fl_*` = each side's
/// FinishLoading in session seconds.
pub fn attach(actions: &mut [Action], van: &Session, ours: &Session, fl_van: f64, fl_ours: f64) {
    let (rv, ro) = (replies(van), replies(ours));
    let between = |r: &[(f64, String)], from: f64, to: f64| -> Vec<String> {
        let mut k: Vec<String> = r.iter().filter(|(t, _)| *t >= from && *t < to).map(|(_, k)| k.clone()).collect();
        k.sort();
        k
    };
    let next: Vec<(f64, f64)> = actions
        .iter()
        .skip(1)
        .map(|a| (a.vanilla_t, a.ours_t))
        .chain([(f64::INFINITY, f64::INFINITY)])
        .collect();
    for (a, (vn, on)) in actions.iter_mut().zip(next) {
        let vk = between(&rv, a.vanilla_t + fl_van, vn.min(a.vanilla_t + WINDOW) + fl_van);
        let ok = between(&ro, a.ours_t + fl_ours, on.min(a.ours_t + WINDOW) + fl_ours);
        a.replies.command = (a.label == "ConsoleCommand").then(|| command_at(van, a.vanilla_t + fl_van)).flatten();
        a.replies.missing = crate::events::multiset_diff(&vk, &ok);
        a.replies.extra = crate::events::multiset_diff(&ok, &vk);
        a.replies.vanilla = vk;
        a.replies.ours = ok;
    }
}

#[derive(Debug, Serialize)]
pub struct Cause {
    /// `<command> missing|extra <first differing reply, digits masked>`.
    pub kind: String,
    pub target: String,
    pub reason: String,
    pub count: usize,
    pub actions: Vec<(u64, usize)>,
}

/// Actions whose replies differ, grouped by command and first differing reply; most first.
pub fn causes<'a>(reports: impl IntoIterator<Item = (u64, &'a [Action])>) -> Vec<Cause> {
    let mut by: BTreeMap<String, Vec<(u64, usize)>> = BTreeMap::new();
    for (conn, actions) in reports {
        for a in actions.iter().filter(|a| a.replies.differs()) {
            let r = &a.replies;
            let what = match (r.missing.first(), r.extra.first()) {
                (Some(m), _) => format!("missing {m}"),
                (None, Some(e)) => format!("extra {e}"),
                (None, None) => continue,
            };
            let cmd = r.command.as_deref().unwrap_or(&a.label);
            let what: String = crate::causes::mask(&what).chars().take(160).collect();
            by.entry(format!("console {cmd} {what}")).or_default().push((conn, a.n));
        }
    }
    let mut out: Vec<Cause> = by
        .into_iter()
        .map(|(kind, actions)| Cause { kind, target: "-".into(), reason: "-".into(), count: actions.len(), actions })
        .collect();
    out.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.kind.cmp(&b.kind)));
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn reply_keys_mask_bracketed_ids_and_join_lines() {
        assert_eq!(super::key("spawned box[4205] at (1.00, 2.50, 3.00)"), "reply spawned box[#] at (1.00, 2.50, 3.00)");
        assert_eq!(super::key("a: 1\nb: 2\n"), "reply a: 1 | b: 2");
    }
}
