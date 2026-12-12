//! Vanilla's `Time.realtimeSinceStartup`: per frame (SaveClockTap `frames` `rt` + `drts`) and as
//! `BasePlayer.UpdateSubscriptions` read it on each timed pass (SubsClockTap `subs`). Exposed to
//! the replay through its loaded clock records; nothing pins it yet (docs/net/TAP.md). Each
//! player's admitted update frames (GatherClockTap `gather`) are pinned: [`update_frames`].

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;

use super::Rec;

/// `replay groups <dir> --passes`: the frame realtime span and each player's timed passes (up to
/// `top`) from the `rand.jsonl` beside `tap`.
pub fn print(tap: &Path, top: usize) -> Result<(), String> {
    let recs = super::load(&tap.display().to_string())?;
    let frames = frame_realtimes(&recs);
    let span = frames.first().zip(frames.last()).map_or(String::new(), |(a, b)| format!(", rt {}..{} s", f32::from_bits(*a), f32::from_bits(*b)));
    println!("realtime: {} frames{span}", frames.len());
    for (user, passes) in subscription_passes(&recs, 0.0) {
        println!("{user}: {} timed passes", passes.len());
        let mut last: Option<f32> = None;
        for p in passes.iter().take(top) {
            let rt = f32::from_bits(p.rt);
            let gap = last.map_or(String::new(), |l| format!(" +{}", rt - l));
            println!("  f{} rt {rt}{gap} (previous call {})", p.f, f32::from_bits(p.prev));
            last = Some(rt);
        }
    }
    Ok(())
}

/// Each frame's realtime (f32 bits) at `HalloweenDungeon.Update`, index for index with
/// `clock_ticks`' `frames`; empty when a run predates the field.
pub fn frame_realtimes(recs: &[Rec]) -> Vec<u32> {
    let all: Vec<&Rec> = recs.iter().collect();
    let pre = super::pre_roll::selected(&all);
    let slice = recs.iter().filter(|r| r.clock == "frames" && r.tt.is_some()).map(|r| (r, r.dts.len()));
    let mut out = Vec::new();
    for (r, n) in pre.into_iter().chain(slice) {
        let Some(mut rt) = r.rt.filter(|_| r.drts.len() + 1 == r.dts.len()) else { return Vec::new() };
        out.push(rt);
        for d in r.drts.iter().take(n.saturating_sub(1)) {
            rt = rt.wrapping_add(*d);
            out.push(rt);
        }
    }
    out
}

/// One `UpdateSubscriptions` call that passed a player's `entitybatchtime` gate.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SubsPass {
    /// Pins' clock (capture t − origin).
    pub t: f64,
    pub tt: u32,
    /// `Time.frameCount`.
    pub f: i64,
    /// The `currTime` it read and the previous call's (f32 bits).
    pub rt: u32,
    pub prev: u32,
}

/// Each player's timed subscription passes by SteamID, in call order.
pub fn subscription_passes(recs: &[Rec], origin: f64) -> BTreeMap<u64, Vec<SubsPass>> {
    let mut out: BTreeMap<u64, Vec<SubsPass>> = BTreeMap::new();
    for r in recs.iter().filter(|r| r.clock == "subs") {
        let (Some(tt), Some(f), Some(rt), Some(prev)) = (r.tt, r.f, r.rt, r.prev) else { continue };
        for user in &r.pass {
            out.entry(*user).or_default().push(SubsPass { t: r.t - origin, tt, f, rt, prev });
        }
    }
    out
}

/// `update_frames_by_user`: per SteamID, the `Time.time` (f32 bits) of each frame whose
/// GatherPlayersToUpdate admitted the player (GatherClockTap `gather`), in frame order; empty
/// when the capture predates the record (rsf_server::entity::admission then keeps the phases).
pub fn update_frames(recs: &[Rec]) -> BTreeMap<String, Vec<u32>> {
    let mut out: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    for r in recs.iter().filter(|r| r.clock == "gather") {
        let Some(tt) = r.tt else { continue };
        for &(user, _) in &r.users {
            out.entry(user.to_string()).or_default().push(tt);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_runs_expand_their_deltas_and_passes_split_per_player() {
        let run = |dts: Vec<u32>, rt: Option<u32>, drts: Vec<u32>| Rec { tt: Some(1), clock: "frames".into(), dts, rt, drts, ..Default::default() };
        let recs = [run(vec![9, 9, 9], Some(100), vec![3, 4]), run(vec![9], Some(200), vec![])];
        assert_eq!(frame_realtimes(&recs), vec![100, 103, 107, 200]);
        assert!(frame_realtimes(&[run(vec![9, 9], None, vec![])]).is_empty());
        let subs = Rec { t: 12.0, tt: Some(5), clock: "subs".into(), f: Some(40), rt: Some(7), prev: Some(6), pass: vec![76, 77], ..Default::default() };
        let v = subscription_passes(&[subs], 10.0);
        assert_eq!(v[&77], vec![SubsPass { t: 2.0, tt: 5, f: 40, rt: 7, prev: 6 }]);
        assert_eq!(v.len(), 2);
        let pinned = serde_json::to_value(super::super::clock_ticks(&[Rec { clock: "subs".into(), tt: Some(1), user: Some(76), ..Default::default() }], 0.0));
        assert_eq!(pinned.ok().and_then(|p| p.get("subs").cloned()), None);
    }

    #[test]
    fn gather_records_list_each_admitted_players_frames() {
        let gather = |tt: u32, users: Vec<(u64, u64)>| Rec { tt: Some(tt), clock: "gather".into(), users, ..Default::default() };
        let v = update_frames(&[gather(10, vec![(76, 1), (77, 2)]), gather(11, vec![(77, 3)])]);
        assert_eq!(v["76"], vec![10]);
        assert_eq!(v["77"], vec![10, 11]);
        assert!(update_frames(&[]).is_empty());
    }
}
