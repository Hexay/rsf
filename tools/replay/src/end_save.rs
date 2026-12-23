//! `--save-end <vanilla's end .sav>`: ours' world written as a `.sav` (`persist::write`, the
//! `+rsf.persist` writer) at the moment vanilla saved at the window's end, for the world-state
//! diff. See docs/net/replay/STATEDIFF.md § World-state diff.

use std::path::{Path, PathBuf};
use std::time::Duration;

use bevy_ecs::prelude::World;
use capdiff::session::Mark;
use serde_json::{Value, json};

pub struct EndSave {
    /// Vanilla's end-of-window save (recorded, not read).
    pub vanilla: PathBuf,
    pub ours: PathBuf,
    /// The marker the save is timed by, and what timed it: `mark`, `end-mark` (no such marker:
    /// the window's end) or `replay-end` (no window end either).
    pub label: Option<String>,
    pub how: &'static str,
    /// Vanilla unix seconds of the save.
    pub at: Option<f64>,
    /// Seconds the window opens after the load, and the clock that measured it (`save_gap`).
    pub preroll: Option<(f64, &'static str)>,
    /// `RealTimeSkew` at the save (`save_gap::real_skew`).
    pub real_skew: Option<f64>,
    written: Option<Value>,
}

impl EndSave {
    /// `label` (default `save-<to-mark>`) looked up after the window's start.
    pub fn new(vanilla: &Path, out: &Path, marks: &[Mark], label: Option<String>, window: (Option<f64>, Option<f64>)) -> Self {
        let after = window.0.unwrap_or(f64::NEG_INFINITY);
        let found = label.as_deref().and_then(|l| marks.iter().find(|m| m.label == l && m.t >= after)).map(|m| m.t);
        let (how, at) = match (found, window.1) {
            (Some(t), _) => ("mark", Some(t)),
            (None, Some(t)) => ("end-mark", Some(t)),
            (None, None) => ("replay-end", None),
        };
        Self { vanilla: vanilla.into(), ours: out.join(crate::statediff::OURS_END), label, how, at, preroll: None, real_skew: None, written: None }
    }

    pub fn pending(&self) -> bool {
        self.written.is_none()
    }

    /// Sim time of the save, once the window's origin (sim seconds) is known; vanilla's origin is
    /// `van_origin` (unix).
    pub fn due(&self, origin: Option<f64>, van_origin: f64) -> Option<Duration> {
        let t = origin? + self.at? - van_origin;
        Some(Duration::from_secs_f64(t.max(0.0)))
    }

    /// The preroll's end part: vanilla's `save-end` mark → its save frame, which runs after the
    /// mark, not before the window. The opening's `Time.time` (`frame_origin`) splits the preroll:
    /// load → opening is the start gap, the rest the end gap. Held at the start, it put every
    /// packet that much late against `Time.time`-keyed ticks (turret-flap-s12: 0.080 s); 0
    /// without the origin.
    pub fn end_gap(&self, world: &World) -> f64 {
        let (Some((pre, _)), Some(c)) = (self.preroll, world.get_resource::<rsf_server::gather::pins::SpawnPins>().map(|p| &p.clocks)) else {
            return 0.0;
        };
        let Some(origin) = c.frame_origin else { return 0.0 };
        let load = world.resource::<rsf_server::sim::SimTime>().now.as_secs_f64();
        (load + pre - origin + c.frame_lag).clamp(0.0, pre)
    }

    /// Writes ours' save now (`unix` = our clock) unless already written.
    pub fn write(&mut self, world: &mut World, unix: f64, late: bool) -> Result<(), String> {
        if !self.pending() {
            return Ok(());
        }
        rsf_server::sim::pin_real_skew(world, self.real_skew.unwrap_or(0.0) as f32);
        rsf_server::livestock::save_pose::pin_save_poses(world);
        rsf_server::persist::boot_cache::warm_up(world);
        let (bytes, n) = rsf_server::persist::write::to_bytes(world);
        crate::write_bytes(&self.ours, &bytes)?;
        tracing::info!("end save: {n} entities to {} ({})", self.ours.display(), self.how);
        self.written = Some(json!({ "ours_unix": unix, "entities": n, "bytes": bytes.len(), "late": late }));
        Ok(())
    }

    /// report.json's `end_save` (with the idmap's path and counts).
    pub fn json(&self, idmap: &Path, counts: &crate::idmap::Counts) -> Value {
        json!({
            "vanilla": self.vanilla, "vanilla_exists": self.vanilla.exists(), "ours": self.ours, "idmap": idmap,
            "mark": self.label, "how": self.how, "vanilla_unix": self.at, "written": self.written,
            "idmap_counts": counts, "preroll": self.preroll.map(|(s, clock)| json!({ "seconds": s, "clock": clock, "real_skew": self.real_skew })),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(label: &str, t: f64) -> Mark {
        Mark { t, label: label.into(), uid: None }
    }

    #[test]
    fn the_save_marker_times_the_save_else_the_window_end() {
        let marks = [m("save-end-1", 5.0), m("start-2", 10.0), m("end-2", 20.0), m("save-end-2", 20.2)];
        let (v, o) = (Path::new("v.sav"), Path::new("out"));
        let at = |l: &str, w| {
            let s = EndSave::new(v, o, &marks, Some(l.into()), w);
            (s.how, s.at)
        };
        assert_eq!(at("save-end-2", (Some(10.0), Some(20.0))), ("mark", Some(20.2)));
        assert_eq!(at("save-end-1", (Some(10.0), Some(20.0))), ("end-mark", Some(20.0)), "only after the start");
        assert_eq!(at("save-end-3", (None, None)), ("replay-end", None));
        let s = EndSave::new(v, o, &marks, Some("save-end-2".into()), (Some(10.0), Some(20.0)));
        assert!(s.due(Some(3.0), 10.0).is_some_and(|d| (d.as_secs_f64() - 13.2).abs() < 1e-9));
        assert_eq!(s.due(None, 10.0), None);
    }
}
