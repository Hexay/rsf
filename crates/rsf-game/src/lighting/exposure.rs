//! Auto exposure the way the Rust Render Pipeline's histogram pass does it, measured from our own
//! frames: every few tenths of a second the window is read back, each pixel's scene luminance is
//! recovered by inverting the post curve, and the exposure becomes compensation / (mean luminance
//! of a 128-bin log2 histogram between the low and high percentiles), clamped to the profile's
//! EV range. Brightening adapts at `speedDown`, darkening is near-instant (`speedUp` 1000).

use super::grade::PostSettings;
use super::post::RustPost;
use bevy::camera::Exposure;
use bevy::image::Image;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use std::sync::{Arc, Mutex};

const INTERVAL: f32 = 0.25;
const BINS: usize = 128;
/// Histogram range in log2 luminance.
const LOG_MIN: f32 = -9.0;
const LOG_MAX: f32 = 9.0;
/// Brightening rate (AutoExposure.speedDown); darkening is immediate.
const SPEED_DOWN: f32 = 5.0;
/// Exposure is held on a 1/16 EV grid.
const STEP_EV: f32 = 1.0 / 16.0;

#[derive(Resource)]
pub struct AutoExposure {
    pub settings: PostSettings,
    /// The multiplier the post pass applies now.
    pub exposure: f32,
    /// Latest target from a readback.
    target: Arc<Mutex<Option<f32>>>,
    next: f32,
    pending: bool,
}

impl AutoExposure {
    pub fn new(settings: PostSettings) -> Self {
        let exposure = settings.exposure_compensation / settings.exposure_min_ev.exp2();
        Self {
            settings,
            exposure,
            target: Arc::new(Mutex::new(None)),
            next: 0.0,
            pending: false,
        }
    }
}

fn srgb_to_linear(v: u8) -> f32 {
    let c = f32::from(v) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Mean scene luminance between the percentiles, from a readback taken at `exposure`.
pub fn average_luminance(img: &Image, s: &PostSettings, exposure: f32) -> Option<f32> {
    let data = img.data.as_ref()?;
    let bgra = matches!(
        img.texture_descriptor.format,
        bevy::render::render_resource::TextureFormat::Bgra8Unorm
            | bevy::render::render_resource::TextureFormat::Bgra8UnormSrgb
    );
    let lut: Vec<f32> = (0..=255u8).map(srgb_to_linear).collect();
    let mut hist = [0u32; BINS];
    // Every 4th pixel in both directions: plenty for a 128-bin histogram.
    let w = img.width() as usize;
    for (i, px) in data.as_chunks::<4>().0.iter().enumerate() {
        if !(i % w).is_multiple_of(4) || !(i / w).is_multiple_of(4) {
            continue;
        }
        let (r, b) = if bgra { (px[2], px[0]) } else { (px[0], px[2]) };
        let y = 0.2126 * lut[r as usize] + 0.7152 * lut[px[1] as usize] + 0.0722 * lut[b as usize];
        let scene = s.invert_luma(y) / exposure;
        let t = ((scene.max(1e-6).log2() - LOG_MIN) / (LOG_MAX - LOG_MIN)).clamp(0.0, 1.0);
        hist[((t * (BINS - 1) as f32) as usize).min(BINS - 1)] += 1;
    }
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
    let avg = sum / weight.max(1e-4);
    Some(avg.clamp(s.exposure_min_ev.exp2(), s.exposure_max_ev.exp2()))
}

/// Requests readbacks and moves the exposure toward the latest target.
pub fn update_exposure(
    mut commands: Commands,
    time: Res<Time<Real>>,
    ae: Option<ResMut<AutoExposure>>,
    mut cams: Query<(&mut RustPost, Option<&Exposure>), With<Camera3d>>,
) {
    let Some(mut ae) = ae else { return };
    let now = time.elapsed_secs();
    if let Some(target) = ae.target.lock().ok().and_then(|mut t| t.take()) {
        ae.pending = false;
        let e = ae.exposure;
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
    // Fidelity's exposure perturbation moves the camera EV; the histogram must not adapt it away.
    let perturb = cams
        .iter()
        .next()
        .and_then(|(_, e)| e)
        .map_or(1.0, |e| (Exposure::EV100_BLENDER - e.ev100).exp2());
    // A readback that never reports (no window frame) must not stall adaptation.
    if ae.pending && now >= ae.next + 2.0 {
        ae.pending = false;
    }
    if !ae.pending && now >= ae.next {
        ae.next = now + INTERVAL;
        ae.pending = true;
        let (slot, settings) = (ae.target.clone(), ae.settings.clone());
        let exposure = ae.exposure * perturb;
        commands.spawn(Screenshot::primary_window()).observe(
            move |captured: On<ScreenshotCaptured>| {
                if let Some(avg) = average_luminance(&captured.image, &settings, exposure)
                    && let Ok(mut t) = slot.lock()
                {
                    *t = Some(settings.exposure_compensation / avg);
                }
            },
        );
    }
    for (mut post, _) in &mut cams {
        post.exposure.x = ae.exposure;
    }
}
