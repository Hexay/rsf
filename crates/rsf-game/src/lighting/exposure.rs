//! Auto exposure the way the Rust Render Pipeline's histogram pass does it: every few tenths of a
//! second the latest GPU histogram of scene luminance (`metering`) gives the mean luminance
//! between the low and high percentiles, and the exposure becomes compensation / that mean,
//! clamped to the profile's EV range. Brightening adapts at `speedDown`, darkening is near-instant
//! (`speedUp` 1000).

use super::grade::PostSettings;
use super::metering::{BINS, LOG_MAX, LOG_MIN, Meter};
use super::post::RustPost;
use bevy::camera::Exposure;
use bevy::prelude::*;

const INTERVAL: f32 = 0.25;
/// Brightening rate (AutoExposure.speedDown); darkening is immediate.
const SPEED_DOWN: f32 = 5.0;
/// Exposure is held on a 1/16 EV grid.
const STEP_EV: f32 = 1.0 / 16.0;

#[derive(Resource)]
pub struct AutoExposure {
    pub settings: PostSettings,
    /// The multiplier the post pass applies now.
    pub exposure: f32,
    next: f32,
}

impl AutoExposure {
    pub fn new(settings: PostSettings) -> Self {
        let exposure = settings.exposure_compensation / settings.exposure_min_ev.exp2();
        Self {
            settings,
            exposure,
            next: 0.0,
        }
    }
}

/// Mean scene luminance between the percentiles of a log2 histogram whose bins were filled at
/// `scale` x scene luminance.
pub fn average_luminance(hist: &[u32; BINS], s: &PostSettings, scale: f32) -> Option<f32> {
    let total: u32 = hist.iter().sum();
    if total == 0 {
        return None;
    }
    let (mut skip, mut keep) = (total as f32 * s.filter[0], total as f32 * s.filter[1]);
    let (mut sum, mut weight) = (0.0f32, 0.0f32);
    for (bin, &n) in hist.iter().enumerate() {
        let mut v = n as f32;
        let off = skip.min(v);
        v -= off;
        skip -= off;
        keep -= off;
        let v = v.min(keep);
        keep -= v;
        let lum = (LOG_MIN + (bin as f32 / (BINS - 1) as f32) * (LOG_MAX - LOG_MIN)).exp2();
        sum += lum * v;
        weight += v;
    }
    let avg = sum / weight.max(1e-4) / scale;
    Some(avg.clamp(s.exposure_min_ev.exp2(), s.exposure_max_ev.exp2()))
}

/// Moves the exposure toward the latest histogram's target.
pub fn update_exposure(
    time: Res<Time<Real>>,
    ae: Option<ResMut<AutoExposure>>,
    meter: Option<Res<Meter>>,
    mut cams: Query<(&mut RustPost, Option<&Exposure>), With<Camera3d>>,
) {
    let Some(mut ae) = ae else { return };
    // Fidelity's exposure perturbation moves the camera EV, which scales the HDR target the
    // histogram reads; the metering must not adapt it away.
    let perturb = cams
        .iter()
        .next()
        .and_then(|(_, e)| e)
        .map_or(1.0, |e| (Exposure::EV100_BLENDER - e.ev100).exp2());
    let now = time.elapsed_secs();
    if now >= ae.next
        && let Some(hist) = meter.and_then(|m| m.take())
    {
        ae.next = now + INTERVAL;
        if let Some(avg) = average_luminance(&hist, &ae.settings, perturb) {
            let (target, e) = (ae.settings.exposure_compensation / avg, ae.exposure);
            // A dead band of one step keeps converged frames identical run to run.
            if (target.log2() - e.log2()).abs() > STEP_EV {
                let next = if target < e {
                    target
                } else {
                    e + (target - e) * (1.0 - (-INTERVAL * SPEED_DOWN).exp2())
                };
                ae.exposure = ((next.log2() / STEP_EV).round() * STEP_EV).exp2();
                debug!("auto exposure {:.3} (target {target:.3})", ae.exposure);
            }
        }
    }
    for (mut post, _) in &mut cams {
        post.exposure.x = ae.exposure;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mean_between_percentiles() {
        let s = PostSettings::from_volumes(&[]);
        let mut hist = [0u32; BINS];
        // Half the pixels at 2^-9, half at the bin of 2^0: the 50-95 % band is all the latter.
        hist[0] = 100;
        let one = ((0.0 - LOG_MIN) / (LOG_MAX - LOG_MIN) * (BINS - 1) as f32).round() as usize;
        hist[one] = 100;
        let lum = (LOG_MIN + one as f32 / (BINS - 1) as f32 * (LOG_MAX - LOG_MIN)).exp2();
        let s = PostSettings {
            exposure_min_ev: -9.0,
            exposure_max_ev: 9.0,
            ..s
        };
        let avg = average_luminance(&hist, &s, 1.0);
        assert!(avg.is_some_and(|a| (a - lum).abs() < 1e-4), "{avg:?} {lum}");
        let half = average_luminance(&hist, &s, 2.0);
        assert!(half.is_some_and(|a| (a - lum / 2.0).abs() < 1e-4), "{half:?}");
    }
}
