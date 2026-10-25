//! `--gpu-timings`: Bevy's render diagnostics (wgpu timestamp queries around each render span),
//! summarised per span as the median over the recent frames for the offline scene line.

use bevy::diagnostic::{Diagnostic, DiagnosticsStore};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::render::diagnostic::RenderDiagnosticsPlugin;
use bevy::render::settings::WgpuFeatures;

pub const FEATURES: WgpuFeatures = WgpuFeatures::TIMESTAMP_QUERY
    .union(WgpuFeatures::TIMESTAMP_QUERY_INSIDE_ENCODERS)
    .union(WgpuFeatures::TIMESTAMP_QUERY_INSIDE_PASSES);

pub struct GpuTimingsPlugin;

impl Plugin for GpuTimingsPlugin {
    fn build(&self, app: &mut App) {
        // Bevy's trace_tracy (`--features tracy`) already adds it.
        if !app.is_plugin_added::<RenderDiagnosticsPlugin>() {
            app.add_plugins(RenderDiagnosticsPlugin);
        }
    }
}

/// Per-frame totals of one span: a span recorded several times in a frame (early and late shadow
/// passes share a label) arrives as several measurements with the same sync instant.
fn frame_totals(d: &Diagnostic) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    let mut last = None;
    for m in d.measurements() {
        match out.last_mut() {
            Some(v) if last == Some(m.time) => *v += m.value,
            _ => out.push(m.value),
        }
        last = Some(m.time);
    }
    out
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(0.0)
}

/// What the offline scene line reports besides frame time.
#[derive(SystemParam)]
pub struct Timings<'w> {
    store: Option<Res<'w, DiagnosticsStore>>,
    casters: Option<Res<'w, crate::rrp::CasterCounts>>,
}

impl Timings<'_> {
    /// GPU spans and sun-shadow casters per cascade (kept / bevy's frustum test); empty without
    /// `--gpu-timings`.
    pub fn line(&self) -> String {
        let gpu = self.store.as_ref().map_or_else(String::new, |s| summary(s));
        if gpu.is_empty() {
            return gpu;
        }
        match &self.casters {
            Some(c) => format!("{gpu}; casters {:?} of {:?}", c.after, c.before),
            None => gpu,
        }
    }

    /// [`span_medians`]; empty without `--gpu-timings`.
    pub fn spans(&self) -> Vec<(String, f64)> {
        self.store.as_ref().map_or_else(Vec::new, |s| span_medians(s))
    }
}

/// Spans over 0.02 ms with the median of their stored frames in ms, largest first.
fn span_medians(store: &DiagnosticsStore) -> Vec<(String, f64)> {
    let mut spans: Vec<(String, f64)> = store
        .iter()
        .filter_map(|d| {
            let path = d.path().as_str();
            let name = path.strip_prefix("render/")?.strip_suffix("/elapsed_gpu")?;
            Some((name.to_string(), median(frame_totals(d))))
        })
        .filter(|(_, ms)| *ms >= 0.02)
        .collect();
    spans.sort_by(|a, b| b.1.total_cmp(&a.1));
    spans
}

/// `<span> <ms>, ...` of [`span_medians`]; empty without the plugin.
fn summary(store: &DiagnosticsStore) -> String {
    span_medians(store)
        .iter()
        .map(|(n, ms)| format!("{n} {ms:.3}"))
        .collect::<Vec<_>>()
        .join(", ")
}
