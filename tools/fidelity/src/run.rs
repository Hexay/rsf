//! `fidelity compare`: every scene's frame pair in a run directory -> metrics, verdicts and
//! heatmaps. Layout: `<run>/<reference>/<scene>.png` (+ `.json` sidecar), the same under
//! `<ours>`, outputs (heatmaps and reports) in `<run>/<report>/`. Ours is zoomed to the
//! reference's FOV first (each side's FOV from `pair`), so geometry metrics measure residuals.

use crate::allow::{Allow, find};
use crate::heatmap;
use crate::img::{Frame, mask};
use crate::metrics::{Failure, Metrics, diagnose, judge, measure};
use crate::pair::{self, FovOverrides, MAX_POSE_DEG};
use crate::scenes::Scene;
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Pass,
    /// Every miss is allow-listed.
    Allowed,
    Fail,
    /// A frame is missing.
    Missing,
}

#[derive(Debug, Clone, Serialize)]
pub struct Miss {
    #[serde(flatten)]
    pub failure: Failure,
    pub allowed: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SceneResult {
    pub name: String,
    pub status: Status,
    pub metrics: Option<Metrics>,
    pub misses: Vec<Miss>,
    pub causes: Vec<String>,
    pub note: String,
    /// Vertical FOV per side and where it came from.
    pub fov_ref: f64,
    pub fov_ours: f64,
}

pub struct RunDirs<'a> {
    pub root: &'a Path,
    pub reference: &'a str,
    pub ours: &'a str,
    /// Output subdirectory.
    pub report: &'a str,
}

impl RunDirs<'_> {
    pub fn out(&self) -> std::path::PathBuf {
        self.root.join(self.report)
    }
}

fn missing(s: &Scene, note: String) -> SceneResult {
    SceneResult {
        name: s.name.clone(),
        status: Status::Missing,
        metrics: None,
        misses: Vec::new(),
        causes: Vec::new(),
        note,
        fov_ref: 0.0,
        fov_ours: 0.0,
    }
}

/// Compares every scene, writing heatmaps; `used` collects the allow entries that matched.
pub fn compare_run(
    dirs: &RunDirs,
    scenes: &[Scene],
    scene_fov: f64,
    fovs: &FovOverrides,
    allow: &[Allow],
    used: &mut Vec<Allow>,
) -> Result<Vec<SceneResult>, String> {
    let out = dirs.out();
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let (ref_dir, ours_dir) = (dirs.root.join(dirs.reference), dirs.root.join(dirs.ours));
    let mut results = Vec::new();
    for s in scenes {
        let rp = ref_dir.join(format!("{}.png", s.name));
        let op = ours_dir.join(format!("{}.png", s.name));
        let (reference, ours) = match (Frame::load(&rp), Frame::load(&op)) {
            (Ok(r), Ok(o)) => (r, o),
            (r, o) => {
                let note = [r.err(), o.err()]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join("; ");
                results.push(missing(s, note));
                continue;
            }
        };
        let setup = pair::setup(&ref_dir, &ours_dir, s, fovs, scene_fov);
        let mut note = format!(
            "FOV ref {:.1}° ({}), ours {:.1}° ({})",
            setup.fov_ref, setup.fov_sources.0, setup.fov_ours, setup.fov_sources.1
        );
        if (reference.w, reference.h) != (ours.w, ours.h) {
            note += &format!(
                "; ours {}x{} resampled to {}x{}",
                ours.w, ours.h, reference.w, reference.h
            );
        }
        let (zoomed, valid) = ours
            .resized(reference.w, reference.h)
            .zoomed(setup.zoom as f32);
        let (m, maps) = measure(
            &reference,
            &zoomed,
            &s.masks,
            Some(&valid),
            setup.fov_ref,
            setup.zoom,
        );
        let mut keep = mask(maps.w, maps.h, &s.masks);
        keep.iter_mut().zip(&valid).for_each(|(a, b)| *a &= *b);
        let save = |img: image::RgbImage, kind: &str| {
            let p = out.join(format!("{}.{kind}.png", s.name));
            img.save(&p).map_err(|e| format!("{}: {e}", p.display()))
        };
        save(heatmap::delta_e(&maps.de, &keep), "de")?;
        save(heatmap::ssim(&maps.ssim, &keep), "ssim")?;
        save(
            heatmap::edges(maps.w, maps.h, &maps.edges_ref, &maps.edges_ours, &keep),
            "edges",
        )?;
        let (failures, causes) = match &setup.pose_issue {
            Some((deg, what)) => (
                vec![Failure {
                    metric: "pose",
                    value: f64::from(*deg),
                    limit: f64::from(MAX_POSE_DEG),
                }],
                vec![format!("views don't match (recorded poses): {what}")],
            ),
            None => {
                let f = judge(&m, &s.pass);
                let c = diagnose(&m, &f, setup.fov_ref);
                (f, c)
            }
        };
        let misses: Vec<Miss> = failures
            .into_iter()
            .map(|f| {
                let a = find(allow, &s.name, f.metric);
                if let Some(a) = a.filter(|a| !used.contains(a)) {
                    used.push(a.clone());
                }
                Miss {
                    allowed: a.map(|a| a.reason.clone()),
                    failure: f,
                }
            })
            .collect();
        let status = if misses.is_empty() {
            Status::Pass
        } else if misses.iter().all(|m| m.allowed.is_some()) {
            Status::Allowed
        } else {
            Status::Fail
        };
        results.push(SceneResult {
            name: s.name.clone(),
            status,
            metrics: Some(m),
            misses,
            causes,
            note,
            fov_ref: setup.fov_ref,
            fov_ours: setup.fov_ours,
        });
    }
    Ok(results)
}

/// Process exit code: 0 when every scene passed or is allowed, 1 otherwise.
pub fn exit_code(results: &[SceneResult]) -> i32 {
    i32::from(
        results
            .iter()
            .any(|r| matches!(r.status, Status::Fail | Status::Missing)),
    )
}
