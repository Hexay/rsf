//! Vanilla's responses vs ours, per replayed client action (each non-tick packet, its window
//! running to the next action or `WINDOW`) and over the life's tick stream (ForcePosition
//! corrections). Times are seconds after each side's FinishLoading of the life.

use std::collections::BTreeMap;

use capdiff::names::Names;
use capdiff::session::Session;
use rsf_net::Packet;
use rsf_proto::generated::protobuf::PlayerAttack;
use rsf_proto::Limits;
use serde::Serialize;

use crate::client::Outcome;
use crate::plan::{Life, Plan, rpc_name};
use crate::replies::Replies;
use crate::server::LogLine;

pub const WINDOW: f64 = 1.5;
/// Actions this close on vanilla's clock form one burst for cancelling shifted responses.
const BURST: f64 = 0.05;
/// A correction on one side with none on the other within this many seconds diverges.
const FORCE_SLACK: f64 = 1.0;

#[derive(Debug, Serialize)]
pub struct Action {
    pub n: usize,
    pub label: String,
    /// Vanilla's id of the entity it acts on.
    pub target: Option<u64>,
    /// Seconds after FinishLoading on each side.
    pub vanilla_t: f64,
    pub ours_t: f64,
    pub vanilla: Vec<String>,
    pub ours: Vec<String>,
    pub missing: Vec<String>,
    pub extra: Vec<String>,
    /// Differences the allow-list accepts: `missing|extra key — reason`.
    pub allowed: Vec<String>,
    /// The action's target has no counterpart in ours (a runtime entity vanilla spawned
    /// elsewhere): its differences are reported, not counted.
    pub unmapped: Option<String>,
    pub log: Vec<String>,
    /// `--console` only.
    #[serde(skip_serializing_if = "Replies::is_empty")]
    pub replies: Replies,
}

impl Action {
    pub fn differs(&self) -> bool {
        self.unmapped.is_none() && !(self.missing.is_empty() && self.extra.is_empty())
    }
}

#[derive(Debug, Serialize)]
pub struct Divergence {
    pub vanilla_t: f64,
    pub what: String,
    pub log: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct LifeReport {
    pub life: usize,
    pub spawn: [f32; 3],
    pub yaw: f32,
    pub window: (f64, f64),
    pub end_reason: String,
    pub kicked: Option<String>,
    pub actions: Vec<Action>,
    pub notes_vanilla: Vec<(f64, String)>,
    pub notes_ours: Vec<(f64, String)>,
    pub forces_vanilla: Vec<f64>,
    pub forces_ours: Vec<f64>,
    pub first_divergence: Option<Divergence>,
    pub unresolved: BTreeMap<u64, String>,
    pub errors: Vec<String>,
}

pub fn multiset_diff(a: &[String], b: &[String]) -> Vec<String> {
    let mut rest = b.to_vec();
    a.iter()
        .filter(|k| match rest.iter().position(|r| r == *k) {
            Some(i) => {
                rest.swap_remove(i);
                false
            }
            None => true,
        })
        .cloned()
        .collect()
}

/// The entity a client action is about: PlayerAttack's hit, else the RPC's target.
fn target(p: &Packet, own: Option<u64>, names: &Names) -> Option<u64> {
    let Packet::RpcMessage(r) = p else { return None };
    let hit = (names.get(r.name_id) == "playerattack")
        .then(|| rsf_net::NetReader::new(&r.args).proto::<PlayerAttack>(Limits::rpc()).ok())
        .flatten()
        .and_then(|a| a.attack.map(|a| a.hit_id.0))
        .filter(|&h| h != 0);
    hit.or(Some(r.entity).filter(|&e| Some(e) != own))
}

fn logs_between(logs: &[LogLine], from: f64, to: f64) -> Vec<String> {
    logs.iter()
        .filter(|l| l.t >= from && l.t < to)
        .map(|l| format!("{:.3} {} {}: {}", l.t - from, l.level, l.target, l.message))
        .take(20)
        .collect()
}

pub struct Sides<'a> {
    pub plan: &'a Plan,
    pub ours: &'a Session,
    pub names: &'a Names,
    pub logs: &'a [LogLine],
    pub allow: &'a crate::allow::AllowList,
    /// Unix seconds our side's life starts at, when not at its first FinishLoading (a player
    /// already in game when a replayed window opens).
    pub ours_start: Option<f64>,
    /// `--console`: compare ConsoleMessage replies too (`replies.rs`).
    pub console: bool,
}

pub fn life_report(s: &Sides, life: &Life, out: &Outcome, until: Option<f64>) -> Result<LifeReport, String> {
    let van = &s.plan.session;
    let (ve, oe) = (crate::events::collect(van, s.names), crate::events::collect(s.ours, s.names));
    let fl_ours = match s.ours_start {
        Some(t) => t - s.ours.start,
        None => s
            .ours
            .packets
            .iter()
            .find(|p| p.label == "out RPCMessage finishloading(own)")
            .map(|p| p.t)
            .ok_or("our capture has no FinishLoading")?,
    };
    let fl_van = life.finish_loading;
    let end_van = until.map_or(life.end, |u| u.min(life.end));
    let ours_rel = |abs: f64| abs - s.ours.start - fl_ours;
    let acts: Vec<(usize, f64)> = out
        .sent
        .iter()
        .filter(|x| !matches!(van.packets[x.index].packet, Some(Packet::Tick(_))))
        .filter(|x| van.packets[x.index].t >= fl_van)
        .map(|x| (x.index, ours_rel(x.at)))
        .collect();
    let mut actions = Vec::new();
    for (n, &(i, ot)) in acts.iter().enumerate() {
        let p = &van.packets[i];
        let vt = p.t - fl_van;
        let (vnext, onext) = acts
            .get(n + 1)
            .map_or((f64::INFINITY, f64::INFINITY), |&(j, o)| (van.packets[j].t - fl_van, o));
        let vtarget = p.packet.as_ref().and_then(|q| target(q, van.own_id, s.names));
        let otarget = vtarget.map(|v| out.remap.last(v).unwrap_or(v));
        let vk = ve.keys(vt + fl_van, vnext.min(vt + WINDOW) + fl_van, vtarget);
        let ok = oe.keys(ot + fl_ours, onext.min(ot + WINDOW) + fl_ours, otarget);
        let abs = ot + fl_ours + s.ours.start;
        let label = match rpc_name(p, s.names) {
            Some(r) => format!("rpc {r}"),
            None => p.ty.clone(),
        };
        actions.push(Action {
            n: n + 1,
            label,
            target: vtarget,
            vanilla_t: vt,
            ours_t: ot,
            missing: multiset_diff(&vk, &ok),
            extra: multiset_diff(&ok, &vk),
            allowed: Vec::new(),
            unmapped: vtarget.and_then(|v| out.remap.unresolved.get(&v).cloned()),
            log: logs_between(s.logs, abs - 0.02, abs + onext.min(ot + WINDOW) - ot),
            vanilla: vk,
            ours: ok,
            replies: Replies::default(),
        });
    }
    if s.console {
        crate::replies::attach(&mut actions, van, s.ours, fl_van, fl_ours);
    }
    shift_neighbours(&mut actions);
    for a in &mut actions {
        a.allowed = s.allow.take(&a.label, &mut a.missing, "missing");
        a.allowed.extend(s.allow.take(&a.label, &mut a.extra, "extra"));
    }
    let in_life = |t: f64, fl: f64, end: f64| t >= fl && t < end;
    let ours_end = acts.last().map_or(f64::INFINITY, |a| a.1 + WINDOW) + fl_ours;
    let forces_vanilla: Vec<f64> =
        ve.forces().into_iter().filter(|&t| in_life(t, fl_van, end_van)).map(|t| t - fl_van).collect();
    let forces_ours: Vec<f64> =
        oe.forces().into_iter().filter(|&t| in_life(t, fl_ours, ours_end)).map(|t| t - fl_ours).collect();
    let rel = |v: Vec<(f64, String)>, fl: f64, end: f64| -> Vec<(f64, String)> {
        v.into_iter().filter(|(t, _)| in_life(*t, fl, end)).map(|(t, k)| (t - fl, k)).collect()
    };
    let mut r = LifeReport {
        life: life.index,
        spawn: life.spawn,
        yaw: life.yaw,
        window: (fl_van, end_van),
        end_reason: life.end_reason.into(),
        kicked: out.kicked.clone(),
        notes_vanilla: rel(ve.notes(), fl_van, end_van),
        notes_ours: rel(oe.notes(), fl_ours, ours_end),
        forces_vanilla,
        forces_ours,
        actions,
        first_divergence: None,
        unresolved: out.remap.unresolved.clone(),
        errors: out.errors.clone(),
    };
    r.first_divergence = first_divergence(&r, s.logs, s.ours.start + fl_ours);
    Ok(r)
}

/// A response that lands in a neighbouring action's window on one side (actions milliseconds
/// apart) is not a difference: cancel extra(n)/missing(n±1) pairs, then across a burst — every
/// pair of actions within `BURST` of each other on vanilla's clock (a bot's back-to-back
/// commands, which vanilla answers in one frame and ours over several).
fn shift_neighbours(actions: &mut [Action]) {
    for n in 1..actions.len() {
        cancel_pair(actions, n - 1, n);
    }
    for n in 0..actions.len() {
        for m in n + 2..actions.len() {
            if actions[m].vanilla_t - actions[n].vanilla_t > BURST {
                break;
            }
            cancel_pair(actions, n, m);
        }
    }
}

fn cancel_pair(actions: &mut [Action], n: usize, m: usize) {
    let (a, b) = actions.split_at_mut(m);
    let (prev, next) = (&mut a[n], &mut b[0]);
    cancel(&mut prev.extra, &mut next.missing);
    cancel(&mut prev.missing, &mut next.extra);
    cancel(&mut prev.replies.extra, &mut next.replies.missing);
    cancel(&mut prev.replies.missing, &mut next.replies.extra);
}

/// Gotcha: roles are relative to each window's target, so the gun a `CLProject` targets is the
/// `held` entity of the player-targeted RPC next to it; across neighbours the two roles match.
fn same_across_windows(a: &str, b: &str) -> bool {
    a == b || a.replace("(held)", "(target)") == b.replace("(held)", "(target)")
}

fn cancel(a: &mut Vec<String>, b: &mut Vec<String>) {
    a.retain(|k| match b.iter().position(|x| same_across_windows(x, k)) {
        Some(i) => {
            b.remove(i);
            false
        }
        None => true,
    });
}

fn first_divergence(r: &LifeReport, logs: &[LogLine], ours_fl_abs: f64) -> Option<Divergence> {
    let unmatched = |a: &[f64], b: &[f64]| a.iter().copied().find(|t| !b.iter().any(|u| (u - t).abs() <= FORCE_SLACK));
    let mut cands: Vec<Divergence> = Vec::new();
    if let Some(a) = r.actions.iter().find(|a| a.differs()) {
        cands.push(Divergence {
            vanilla_t: a.vanilla_t,
            what: format!(
                "action #{} {} at {:.3}s: missing {:?}, extra {:?}",
                a.n, a.label, a.vanilla_t, a.missing, a.extra
            ),
            log: a.log.clone(),
        });
    }
    if let Some(t) = unmatched(&r.forces_ours, &r.forces_vanilla) {
        cands.push(Divergence {
            vanilla_t: t,
            what: format!("ForcePosition from ours at {t:.3}s, none from vanilla within {FORCE_SLACK}s"),
            log: logs_between(logs, ours_fl_abs + t - 0.3, ours_fl_abs + t + 0.05),
        });
    }
    if let Some(t) = unmatched(&r.forces_vanilla, &r.forces_ours) {
        cands.push(Divergence {
            vanilla_t: t,
            what: format!("ForcePosition from vanilla at {t:.3}s, none from ours within {FORCE_SLACK}s"),
            log: Vec::new(),
        });
    }
    cands.into_iter().min_by(|a, b| a.vanilla_t.total_cmp(&b.vanilla_t))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_gun_signal_shifted_into_the_next_window_cancels_across_roles() {
        let mut missing = vec!["rpc signalfromserverex(target)".to_owned()];
        let mut extra = vec!["rpc signalfromserverex(held)".to_owned(), "rpc x(own)".to_owned()];
        super::cancel(&mut missing, &mut extra);
        assert!(missing.is_empty());
        assert_eq!(extra, ["rpc x(own)"]);
    }

    fn act(t: f64, missing: &[&str], extra: &[&str]) -> super::Action {
        let v = |s: &[&str]| s.iter().map(|k| (*k).to_owned()).collect();
        super::Action {
            n: 0,
            label: "ConsoleCommand".into(),
            target: None,
            vanilla_t: t,
            ours_t: t,
            vanilla: Vec::new(),
            ours: Vec::new(),
            missing: v(missing),
            extra: v(extra),
            allowed: Vec::new(),
            unmapped: None,
            log: Vec::new(),
            replies: Default::default(),
        }
    }

    #[test]
    fn a_response_shifted_across_a_burst_cancels_but_not_beyond_it() {
        let chat = "console chat.add";
        let mut a = [
            act(0.100, &[chat], &[]),
            act(0.101, &[], &[]),
            act(0.102, &[], &[chat]),
            act(0.300, &[], &[chat]),
        ];
        super::shift_neighbours(&mut a);
        assert!(a[0].missing.is_empty() && a[2].extra.is_empty());
        assert_eq!(a[3].extra, [chat]);
    }
}
