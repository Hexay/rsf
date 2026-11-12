//! Vanilla frames of client packets in captures without the tap's `f` stamps (before fix-frames),
//! from ClockTap's records: vanilla reads a frame's packets in `Net.sv.Cycle` at the start of
//! `ServerMgr.Update`, before any record of that frame is written, so a packet's frame is the
//! first recorded frame after it (checked on stamped captures: every packet of 10 windows agreed).
//! Only where the records before and after a packet are of adjacent frames: their `Time.time`s
//! less than two of the capture's shortest frames apart (spoil/needs records show most frames of
//! a botfarm window; turret-only stretches skip ~20 at a time, and lumping those frames' packets
//! together answered a join's gives in one frame where vanilla took several). Other packets, and
//! those outside the records' span, keep their own times. Runs on warped stamps: a frame starts
//! at its first packet's warped time, not its `Time.time`. Gotcha: the frame after a hitch keeps
//! a `Time.time` one frame step on (the next one catches up), up to 60 ms behind the warp that
//! every pin and probe stamp is on; frame-start times put hang-spread-s29's shots that far early.

use rsf_net::tap::{self, Frame, Record};

use crate::clock_ticks::Rec;

/// Stamps each unstamped client packet between records of adjacent frames with the later frame
/// (`count` = its `Time.time` bits) and regroups the frames.
pub fn derive(recs: &mut [Record], clocks: &[Rec]) {
    let mut at: Vec<(f64, u32)> = clocks.iter().filter_map(|c| Some((c.t, c.tt?))).collect();
    if at.is_empty() || recs.iter().any(|r| r.frame.is_some()) {
        return;
    }
    at.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut times: Vec<f32> = at.iter().map(|a| f32::from_bits(a.1)).collect();
    times.sort_by(f32::total_cmp);
    times.dedup();
    let Some(shortest) = times.windows(2).map(|w| w[1] - w[0]).min_by(f32::total_cmp) else { return };
    for r in recs.iter_mut().filter(|r| r.dir == "in") {
        let k = at.partition_point(|c| c.0 <= r.t);
        if k == 0 || k == at.len() {
            continue;
        }
        let (prev, tt) = (f32::from_bits(at[k - 1].1), at[k].1);
        if f32::from_bits(tt) - prev < 2.0 * shortest {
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

    #[test]
    fn packets_before_a_frames_first_record_share_its_frame() -> Result<(), String> {
        // 1.008 → 1.020 may hide unrecorded frames: its packet keeps its own time.
        let clocks = [clock(10.0, 1.0), clock(10.004, 1.004), clock(10.008, 1.008), clock(10.020, 1.020)];
        let mut recs = vec![pkt(9.0)?, pkt(10.0021)?, pkt(10.0022)?, pkt(10.005)?, pkt(10.01)?, pkt(11.0)?];
        derive(&mut recs, &clocks);
        let got: Vec<Option<(f64, f32)>> = recs.iter().map(|r| r.frame.map(|f| (f.start, f.time))).collect();
        assert_eq!(got, [None, Some((10.0021, 1.004)), Some((10.0021, 1.004)), Some((10.005, 1.008)), None, None]);
        Ok(())
    }
}
