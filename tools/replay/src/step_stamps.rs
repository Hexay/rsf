//! Each pinned pose's physics step (rsf_server::vehicle::track). Vanilla steps its scene in the
//! first frame whose `Time.time` reaches k/16 (k/16 + the warp's anchor on the warped clock;
//! checked on 4 windows: 186 of 188 trigger enter/leave/`ProcessContentsFixed` probe records sit
//! in such a frame). A pose goes out later, from that frame's LateUpdate (`BaseVehicle`'s
//! fixed-time `NetworkPositionTick`) or any later frame (other bodies' 0.1 s invoke), and is the
//! pose of the last step at or before its frame: step floor(`Time.time`(F)·16).
//! It is stamped at ours' run of that step (the `fixed_grid` point at or after k/16, as
//! `body_pins::next_fixed_step` places it), so it lands in that step's frame after `hurt::frame`:
//! the step's trigger pass sees the pose before it (PhysX finds trigger pairs on the poses the
//! step starts from; turret-hostile-s7 31547's front-trigger hurt), the frame's later work sees
//! it (clocks3-loot-s30's OnTick kill, social2-lootcountdowns-s23's gun ticks).

use serde_json::Value;

use crate::bodies::FIXED_DT;
use crate::clock_ticks::Rec;

/// Recorded frames, by `Time.time`, with the warp's anchor (warped − `Time.time` at a frame's start).
pub struct Frames {
    times: Vec<f64>,
    anchor: f64,
}

impl Frames {
    /// From warped ClockTap records: a frame's start is its earliest record (`warp::Warp` maps
    /// every frame start to `Time.time` + anchor and later records after it).
    pub fn new(clocks: &[Rec]) -> Option<Self> {
        let mut times: Vec<(f64, f64)> = clocks.iter().filter_map(|c| Some((f64::from(f32::from_bits(c.tt?)), c.t))).collect();
        let anchor = times.iter().map(|(tt, t)| t - tt).min_by(f64::total_cmp)?;
        times.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut times: Vec<f64> = times.into_iter().map(|x| x.0).collect();
        times.dedup();
        Some(Self { times, anchor })
    }

    /// The grid time (warped) of the step whose pose a send at warped `w` carries: the last
    /// step at or before the latest recorded frame started by `w`.
    pub fn step_of(&self, w: f64) -> f64 {
        let game = w - self.anchor;
        let k = self.times.partition_point(|&tt| tt <= game + 1e-9);
        let frame = k.checked_sub(1).map_or(game, |i| self.times[i]);
        (frame / FIXED_DT).floor() * FIXED_DT + self.anchor
    }
}

/// Ours' grid point at or after `t` (pins' clock): the phase of the `grid` sample nearest `t`.
fn ours_step(grid: &[[f64; 2]], t: f64) -> f64 {
    let Some(near) = grid.iter().min_by(|a, b| (a[0] - t).abs().total_cmp(&(b[0] - t).abs())) else { return t };
    near[1] + ((t - near[1] - 1e-6) / FIXED_DT).ceil() * FIXED_DT
}

/// Sets `fixed_grid` to the one exact phase, replacing the sampled ones (bodies.rs, probe_grid.rs:
/// a step's records come late in its frame), then restamps every `vehicle_tracks` pose at ours'
/// run of its step (pins' clock = warped − `origin`).
pub fn pin(pins: &mut Value, clocks: &[Rec], origin: f64) {
    let Some(frames) = Frames::new(clocks) else { return };
    pins["fixed_grid"] = serde_json::json!([[0.0, (frames.anchor - origin).rem_euclid(FIXED_DT)]]);
    let grid: Vec<[f64; 2]> = serde_json::from_value(pins["fixed_grid"].clone()).unwrap_or_default();
    let (mut n, mut before) = (0, 0);
    for s in pins["vehicle_tracks"].as_array_mut().into_iter().flatten().filter_map(|t| t["steps"].as_array_mut()).flatten() {
        if let Some(t) = s["t"].as_f64() {
            let step = frames.step_of(t + origin);
            n += 1;
            before += usize::from(t + origin - step >= FIXED_DT);
            s["t"] = serde_json::json!(ours_step(&grid, step - origin));
        }
    }
    tracing::info!("vehicle_tracks: {n} poses stamped at their physics step ({before} sent past the next grid point)");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(t: f64, tt: f32) -> Rec {
        Rec { t, tt: Some(tt.to_bits()), clock: "needs".into(), ..Default::default() }
    }

    #[test]
    fn a_send_takes_its_frames_last_step() {
        // anchor 100; frames at 10.0, 10.06, 10.07 (crosses 10.0625), 10.08
        let f = Frames::new(&[rec(110.0, 10.0), rec(110.061, 10.06), rec(110.07, 10.07), rec(110.08, 10.08)]).unwrap();
        let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
        assert!(near(f.step_of(110.065), 110.0), "sent in the frame before the step's");
        assert!(near(f.step_of(110.075), 110.0625));
        assert!(near(f.step_of(110.09), 110.0625));
    }

    #[test]
    fn a_step_lands_on_ours_next_grid_point() {
        let grid = [[0.0, 0.033], [50.0, 0.040]];
        assert!((ours_step(&grid, 10.0) - 10.033).abs() < 1e-9);
        assert!((ours_step(&grid, 10.033) - 10.033).abs() < 1e-9, "on the point itself");
        assert!((ours_step(&grid, 60.0) - 60.040).abs() < 1e-9);
        assert_eq!(ours_step(&[], 3.0), 3.0);
    }
}
