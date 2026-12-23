//! Vanilla frames of client packets in captures without the tap's `f` stamps (before fix-frames),
//! from ClockTap's records.
//!
//! Proven frames ([`by_queue`]): `ServerMgr.Update` reads a frame's packets in `Net.sv.Cycle` and
//! later in the same call runs the food spoiling and livestock needs queues, so the packets between
//! two frames' first queue records are the later frame's, if no frame lies between. None does when
//! one job is in both: it was in the queue's list all along, and `PersistentObjectWorkQueue.RunList`
//! runs at least one job per frame of a list that isn't empty. Other records can't bound a frame:
//! corpse poses, launches or loot are written while its packets are read, crash damage (FixedUpdate)
//! before. An exception out
//! of `BasePlayer.ServerCycle` skips both queues for a frame ("Server Exception: Player Update" in
//! vanilla.log); the clocks don't show it.
//!
//! Packets no queue places ([`by_gap`]): the first recorded frame after them, where the records
//! around them are less than two of the capture's shortest frames apart (turret-only stretches
//! skip ~20 frames at a time, and lumping those frames' packets together answered a join's gives in
//! one frame where vanilla took several). TODO(exact): a record written before the frame's packets
//! places them a frame late here.
//!
//! Other packets, and those outside the records' span, keep their own times. Runs on warped stamps:
//! a frame starts at its first packet's warped time, not its `Time.time`. Gotcha: the frame after a
//! hitch keeps a `Time.time` one frame step on (the next one catches up), up to 60 ms behind the
//! warp that every pin and probe stamp is on; frame-start times put hang-spread-s29's shots that
//! far early.

use std::collections::BTreeSet;

use rsf_net::tap::{self, Frame, Record};

use crate::clock_ticks::Rec;

/// A frame that ran a queue: its first queue record's time, `Time.time` bits, and its jobs.
struct QueueFrame<'a> {
    t: f64,
    tt: u32,
    jobs: BTreeSet<(&'a str, u64)>,
}

/// The records that carry a `Time.time`, in time order.
fn timed(clocks: &[Rec]) -> Vec<(&Rec, u32)> {
    let mut at: Vec<(&Rec, u32)> = clocks.iter().filter_map(|c| Some((c, c.tt?))).collect();
    at.sort_by(|a, b| a.0.t.total_cmp(&b.0.t));
    at
}

fn queue_frames<'a>(at: &[(&'a Rec, u32)]) -> Vec<QueueFrame<'a>> {
    let mut out: Vec<QueueFrame> = Vec::new();
    for &(c, tt) in at.iter().filter(|(c, _)| matches!(c.clock.as_str(), "needs" | "spoil")) {
        if out.last().is_none_or(|f| f.tt != tt) {
            out.push(QueueFrame { t: c.t, tt, jobs: BTreeSet::new() });
        }
        if let Some(f) = out.last_mut() {
            f.jobs.extend(c.ids.iter().map(|&id| (c.clock.as_str(), id)));
        }
    }
    out
}

/// The `Time.time` bits of the frame that read a packet at `t`, where the queues prove it.
fn by_queue(frames: &[QueueFrame], t: f64) -> Option<u32> {
    let k = frames.partition_point(|f| f.t < t);
    let (prev, next) = (frames.get(k.checked_sub(1)?)?, frames.get(k)?);
    (!prev.jobs.is_disjoint(&next.jobs)).then_some(next.tt)
}

/// The first recorded frame after `t`, where the records around it are under `gap` apart.
fn by_gap(at: &[(&Rec, u32)], gap: f32, t: f64) -> Option<u32> {
    let k = at.partition_point(|c| c.0.t <= t);
    let (prev, next) = (at.get(k.checked_sub(1)?)?.1, at.get(k)?.1);
    (f32::from_bits(next) - f32::from_bits(prev) < gap).then_some(next)
}

/// Stamps each unstamped client packet whose frame the clocks tell (`count` = its `Time.time`
/// bits) and regroups the frames.
pub fn derive(recs: &mut [Record], clocks: &[Rec]) {
    if recs.iter().any(|r| r.frame.is_some()) {
        return;
    }
    let at = timed(clocks);
    let mut times: Vec<f32> = at.iter().map(|a| f32::from_bits(a.1)).collect();
    times.sort_by(f32::total_cmp);
    times.dedup();
    let Some(shortest) = times.windows(2).map(|w| w[1] - w[0]).min_by(f32::total_cmp) else { return };
    let queues = queue_frames(&at);
    for r in recs.iter_mut().filter(|r| r.dir == "in") {
        if let Some(tt) = by_queue(&queues, r.t).or_else(|| by_gap(&at, 2.0 * shortest, r.t)) {
            r.frame = Some(Frame { count: tt, start: r.t, time: f32::from_bits(tt) });
        }
    }
    tap::group_frames(recs);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pkt(t: f64) -> Result<Record, String> {
        tap::parse(&format!("{{\"t\":{t},\"conn\":1,\"dir\":\"in\",\"type\":\"Tick\",\"len\":1,\"raw\":\"8c\"}}"))
    }

    fn clock(t: f64, tt: f32) -> Rec {
        Rec { t, tt: Some(tt.to_bits()), clock: "needs".into(), ..Default::default() }
    }

    fn job(t: f64, tt: f32, id: u64) -> Rec {
        Rec { ids: vec![id], ..clock(t, tt) }
    }

    fn derived(times: &[f64], clocks: &[Rec]) -> Result<Vec<Option<(f64, f32)>>, String> {
        let mut recs = times.iter().map(|&t| pkt(t)).collect::<Result<Vec<_>, _>>()?;
        derive(&mut recs, clocks);
        Ok(recs.iter().map(|r| r.frame.map(|f| (f.start, f.time))).collect())
    }

    #[test]
    fn packets_before_a_frames_first_record_share_its_frame() -> Result<(), String> {
        // 1.008 → 1.020 may hide unrecorded frames: its packet keeps its own time.
        let clocks = [clock(10.0, 1.0), clock(10.004, 1.004), clock(10.008, 1.008), clock(10.020, 1.020)];
        let got = derived(&[9.0, 10.0021, 10.0022, 10.005, 10.01, 11.0], &clocks)?;
        assert_eq!(got, [None, Some((10.0021, 1.004)), Some((10.0021, 1.004)), Some((10.005, 1.008)), None, None]);
        Ok(())
    }

    #[test]
    fn a_job_in_both_frames_proves_no_frame_between() -> Result<(), String> {
        let clocks = [clock(10.0, 1.0), clock(10.004, 1.004), job(10.008, 1.008, 7), job(10.1, 1.1, 7), job(10.2, 1.2, 8)];
        let got = derived(&[10.02, 10.09, 10.15], &clocks)?;
        assert_eq!(got, [Some((10.02, 1.1)), Some((10.02, 1.1)), None]);
        Ok(())
    }

    #[test]
    fn a_record_written_while_the_packets_are_read_does_not_split_their_frame() -> Result<(), String> {
        let body = Rec { clock: "body".into(), ..clock(10.05, 1.1) };
        let clocks = [clock(9.996, 0.996), job(10.0, 1.0, 7), body, job(10.1, 1.1, 7), job(10.2, 1.2, 7)];
        let got = derived(&[10.04, 10.06, 10.15], &clocks)?;
        assert_eq!(got, [Some((10.04, 1.1)), Some((10.04, 1.1)), Some((10.15, 1.2))]);
        Ok(())
    }
}
