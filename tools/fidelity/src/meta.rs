//! Per-frame sidecar `<scene>.json` next to each captured PNG: the FOV the frame was rendered
//! with and the camera pose its client actually had, so `compare` measures against what was
//! used rather than what the scene file asked for.

use serde::{Deserialize, Serialize};
use std::path::Path;

/// A camera pose in Unity space: feet position and view angles (degrees, pitch + looks down).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub pos: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
}

impl Pose {
    /// Largest angular difference (yaw or pitch, wrapped) and horizontal distance to `other`.
    pub fn distance(&self, other: &Pose) -> (f32, f32) {
        let wrap = |a: f32| (a + 180.0).rem_euclid(360.0) - 180.0;
        let angle = wrap(self.yaw - other.yaw)
            .abs()
            .max(wrap(self.pitch - other.pitch).abs());
        let metres = (self.pos[0] - other.pos[0]).hypot(self.pos[2] - other.pos[2]);
        (angle, metres)
    }
}

/// What the director's server saw of one player at the capture signal.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PlayerPose {
    pub userid: u64,
    #[serde(flatten)]
    pub pose: Pose,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct FrameMeta {
    /// `rsf-game` or `window-capture`.
    pub source: String,
    /// Vertical FOV the frame was rendered with, degrees.
    pub fov_v: Option<f32>,
    /// Where `fov_v` came from (`--fov`, `client.cfg`, `scene file`).
    pub fov_source: String,
    pub width: u32,
    pub height: u32,
    /// The client's own pose at capture (rsf-game knows it; window capture does not).
    pub pose: Option<Pose>,
    /// The director's view of every player at the capture signal.
    #[serde(default)]
    pub server_poses: Vec<PlayerPose>,
}

/// Writes `<dir>/<scene>.json`.
pub fn write(dir: &Path, scene: &str, meta: &FrameMeta) -> std::io::Result<()> {
    let text = serde_json::to_string_pretty(meta).map_err(std::io::Error::other)?;
    std::fs::write(dir.join(format!("{scene}.json")), text)
}

/// Reads `<dir>/<scene>.json`; absent or unreadable is `None` (older runs have none).
pub fn read(dir: &Path, scene: &str) -> Option<FrameMeta> {
    let text = std::fs::read_to_string(dir.join(format!("{scene}.json"))).ok()?;
    serde_json::from_str(&text).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_wraps_angles() {
        let a = Pose {
            pos: [0.0, 0.0, 0.0],
            yaw: 359.0,
            pitch: -5.0,
        };
        let b = Pose {
            pos: [3.0, 9.0, 4.0],
            yaw: 1.0,
            pitch: 355.0,
        };
        let (angle, metres) = a.distance(&b);
        assert!(
            (angle - 2.0).abs() < 1e-4 && (metres - 5.0).abs() < 1e-4,
            "{angle} {metres}"
        );
    }

    #[test]
    fn round_trips_through_a_file() -> std::io::Result<()> {
        let dir = std::env::temp_dir().join(format!("fidelity-meta-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let m = FrameMeta {
            source: "rsf-game".into(),
            fov_v: Some(90.0),
            width: 8,
            height: 4,
            server_poses: vec![PlayerPose {
                userid: 7,
                pose: Pose {
                    pos: [1.0, 2.0, 3.0],
                    yaw: 4.0,
                    pitch: 5.0,
                },
            }],
            ..Default::default()
        };
        write(&dir, "a", &m)?;
        assert_eq!(read(&dir, "a"), Some(m));
        assert_eq!(read(&dir, "missing"), None);
        std::fs::remove_dir_all(&dir)
    }
}
