//! The `scaler` kind's replay.

use rsf_ugui::*;
use serde_json::Value;

use super::{flag, float, int, vec2, xy};

fn scaler_fields(scaler: &mut CanvasScaler, f: &Value) {
    for (name, v) in f.as_object().unwrap() {
        match name.as_str() {
            "m_UiScaleMode" => scaler.ui_scale_mode = [ScaleMode::ConstantPixelSize, ScaleMode::ScaleWithScreenSize, ScaleMode::ConstantPhysicalSize][int(v) as usize],
            "m_ReferencePixelsPerUnit" => scaler.reference_pixels_per_unit = float(v),
            "m_ScaleFactor" => scaler.scale_factor = float(v),
            "m_ReferenceResolution" => scaler.reference_resolution = xy(v),
            "m_ScreenMatchMode" => scaler.screen_match_mode = [ScreenMatchMode::MatchWidthOrHeight, ScreenMatchMode::Expand, ScreenMatchMode::Shrink][int(v) as usize],
            "m_MatchWidthOrHeight" => scaler.match_width_or_height = float(v),
            "m_PhysicalUnit" => scaler.physical_unit = [Unit::Centimeters, Unit::Millimeters, Unit::Inches, Unit::Points, Unit::Picas][int(v) as usize],
            "m_FallbackScreenDPI" => scaler.fallback_screen_dpi = float(v),
            "m_DefaultSpriteDPI" => scaler.default_sprite_dpi = float(v),
            "m_DynamicPixelsPerUnit" => scaler.dynamic_pixels_per_unit = float(v),
            // Editor-only state.
            "m_PresetInfoIsWorld" => {}
            _ => panic!("CanvasScaler has no field {name}"),
        }
    }
}

/// `ScalerKind.Run`: enable, a frame, then per step its changes and a frame.
pub fn replay(scenario: &Value) -> Vec<String> {
    let pre = &scenario["pre"];
    let mut canvas = Canvas { is_root_canvas: !pre.get("nested").is_some_and(flag), world_space: pre.get("world").is_some_and(flag), ..Canvas::default() };
    let screen = |canvas: &mut Canvas, e: &Value| {
        if let Some(s) = e.get("screen") {
            canvas.rendering_display_size = vec2(s);
        }
        if let Some(dpi) = e.get("dpi") {
            canvas.dpi = float(dpi);
        }
    };
    let snapshot = |canvas: &Canvas| format!("{:08x}{:08x}", canvas.scale_factor.to_bits(), canvas.reference_pixels_per_unit.to_bits());
    screen(&mut canvas, pre);
    let mut scaler = CanvasScaler::default();
    scaler_fields(&mut scaler, &pre["f"]);
    let mut enabled = true;
    scaler.on_enable(&mut canvas);
    let mut post = vec![snapshot(&canvas)];
    scaler.handle(&mut canvas);
    post.push(snapshot(&canvas));
    for step in scenario["steps"].as_array().unwrap() {
        screen(&mut canvas, step);
        if let Some(f) = step.get("f") {
            scaler_fields(&mut scaler, f);
        }
        if let Some(value) = step.get("enabled").map(flag)
            && value != enabled
        {
            enabled = value;
            if value { scaler.on_enable(&mut canvas) } else { scaler.on_disable(&mut canvas) }
        }
        if enabled {
            scaler.handle(&mut canvas);
        }
        post.push(snapshot(&canvas));
    }
    post
}
