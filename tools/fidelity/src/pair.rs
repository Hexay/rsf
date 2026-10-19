//! What a frame pair was actually rendered with, from the frames' sidecars (`meta`): each side's
//! vertical FOV (CLI override > sidecar > scene file) and pose. A pose that disagrees with the
//! scene or the other side means the frames show different views, whatever the pixels say.

use crate::meta::{self, FrameMeta, Pose};
use crate::scenes::Scene;
use std::path::Path;

/// Views further apart than this (degrees, or metres horizontally) are not comparable.
pub const MAX_POSE_DEG: f32 = 3.0;
pub const MAX_POSE_M: f32 = 1.5;

#[derive(Debug, Clone, Default)]
pub struct FovOverrides {
    pub reference: Option<f64>,
    pub ours: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PairSetup {
    pub fov_ref: f64,
    pub fov_ours: f64,
    /// Applied to ours so its FOV matches the reference's (> 1 zooms in).
    pub zoom: f64,
    /// `--reference-fov`, `client.cfg`, `scene file`, ... per side.
    pub fov_sources: (String, String),
    /// Set when a recorded pose is off: (largest error in degrees, description).
    pub pose_issue: Option<(f32, String)>,
}

fn fov_of(over: Option<f64>, m: Option<&FrameMeta>, scene_fov: f64) -> (f64, String) {
    match (
        over,
        m.and_then(|m| m.fov_v.map(|f| (f, m.fov_source.clone()))),
    ) {
        (Some(f), _) => (f, "command line".into()),
        (None, Some((f, src))) => (f64::from(f), src),
        (None, None) => (scene_fov, "scene file".into()),
    }
}

/// The frame's own pose, else the single player the server saw at its capture signal.
fn pose_of(m: Option<&FrameMeta>) -> Option<Pose> {
    let m = m?;
    let server = match m.server_poses.as_slice() {
        [one] => Some(one.pose),
        _ => None,
    };
    m.pose.or(server)
}

fn describe(p: &Pose) -> String {
    format!(
        "yaw {:.1} pitch {:.1} at {:.1},{:.1}",
        p.yaw, p.pitch, p.pos[0], p.pos[2]
    )
}

pub fn setup(
    ref_dir: &Path,
    ours_dir: &Path,
    s: &Scene,
    over: &FovOverrides,
    scene_fov: f64,
) -> PairSetup {
    let (rm, om) = (meta::read(ref_dir, &s.name), meta::read(ours_dir, &s.name));
    let (fov_ref, ref_src) = fov_of(over.reference, rm.as_ref(), scene_fov);
    let (fov_ours, ours_src) = fov_of(over.ours, om.as_ref(), scene_fov);
    let half = |f: f64| (f.to_radians() / 2.0).tan();
    let want = Pose {
        pos: s.pos,
        yaw: s.yaw,
        pitch: s.pitch,
    };
    let mut worst: Option<(f32, String)> = None;
    let mut note = |label: &str, p: Option<Pose>, against: &Pose, what: &str| {
        let Some(p) = p else { return };
        let (deg, m) = p.distance(against);
        if (deg > MAX_POSE_DEG || m > MAX_POSE_M) && worst.as_ref().is_none_or(|w| deg > w.0) {
            worst = Some((
                deg,
                format!("{label} {} vs {what} {}", describe(&p), describe(against)),
            ));
        }
    };
    let (rp, op) = (pose_of(rm.as_ref()), pose_of(om.as_ref()));
    note("reference", rp, &want, "scene");
    note("ours", op, &want, "scene");
    if let (Some(r), Some(o)) = (rp, op) {
        note("ours", Some(o), &r, "reference");
    }
    PairSetup {
        fov_ref,
        fov_ours,
        zoom: half(fov_ours) / half(fov_ref),
        fov_sources: (ref_src, ours_src),
        pose_issue: worst,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meta::{PlayerPose, write};

    #[test]
    fn fov_precedence_zoom_and_pose_checks() -> std::io::Result<()> {
        let root = std::env::temp_dir().join(format!("fidelity-pair-{}", std::process::id()));
        let (r, o) = (root.join("r"), root.join("o"));
        std::fs::create_dir_all(&r)?;
        std::fs::create_dir_all(&o)?;
        let scene = crate::scenes::SceneFile::parse(
            "[run]\nmap='m'\npreset='p'\nfov=75\nwidth=1\nheight=1\nsignal_file='s'\n\
             [[scene]]\nname='a'\npos=[10,20]\nyaw=270\n",
        )
        .map_err(std::io::Error::other)?
        .resolve()
        .remove(0);
        let at = |yaw| Pose {
            pos: [10.0, 1.0, 20.0],
            yaw,
            pitch: 0.0,
        };
        let vanilla = FrameMeta {
            fov_v: Some(90.0),
            fov_source: "client.cfg".into(),
            server_poses: vec![PlayerPose {
                userid: 1,
                pose: at(115.0),
            }],
            ..Default::default()
        };
        write(&r, "a", &vanilla)?;
        write(
            &o,
            "a",
            &FrameMeta {
                fov_v: Some(90.0),
                pose: Some(at(270.0)),
                ..Default::default()
            },
        )?;
        let p = setup(&r, &o, &scene, &FovOverrides::default(), 75.0);
        assert_eq!((p.fov_ref, p.fov_ours, p.zoom), (90.0, 90.0, 1.0));
        let issue = p.pose_issue.map(|i| i.1).unwrap_or_default();
        assert!(issue.starts_with("reference yaw 115.0"), "{issue}");
        let over = FovOverrides {
            reference: None,
            ours: Some(75.0),
        };
        let p = setup(&r, &root.join("none"), &scene, &over, 75.0);
        assert!(p.zoom < 1.0, "ours narrower: zoom out");
        std::fs::remove_dir_all(&root)
    }
}
