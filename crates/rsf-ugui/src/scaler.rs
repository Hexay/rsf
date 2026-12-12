//! CanvasScaler. The Canvas it writes to is native: `Canvas` here holds what the scaler reads and sets.

use rsf_unity::mathf;

use crate::tree::Vec2;
use crate::utility::{lerp, log};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScaleMode {
    #[default]
    ConstantPixelSize,
    ScaleWithScreenSize,
    ConstantPhysicalSize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScreenMatchMode {
    #[default]
    MatchWidthOrHeight,
    Expand,
    Shrink,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Unit {
    Centimeters,
    Millimeters,
    Inches,
    #[default]
    Points,
    Picas,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Canvas {
    pub is_root_canvas: bool,
    /// `renderMode == RenderMode.WorldSpace`
    pub world_space: bool,
    pub scale_factor: f32,
    pub reference_pixels_per_unit: f32,
    pub rendering_display_size: Vec2,
    pub target_display: i32,
    /// `Display.displays`, as (renderingWidth, renderingHeight).
    pub displays: Vec<[i32; 2]>,
    /// `Screen.dpi`
    pub dpi: f32,
}

impl Default for Canvas {
    fn default() -> Self {
        Self { is_root_canvas: true, world_space: false, scale_factor: 1.0, reference_pixels_per_unit: 100.0, rendering_display_size: [0.0; 2], target_display: 0, displays: Vec::new(), dpi: 0.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasScaler {
    pub ui_scale_mode: ScaleMode,
    pub reference_pixels_per_unit: f32,
    pub scale_factor: f32,
    pub reference_resolution: Vec2,
    pub screen_match_mode: ScreenMatchMode,
    pub match_width_or_height: f32,
    pub physical_unit: Unit,
    pub fallback_screen_dpi: f32,
    pub default_sprite_dpi: f32,
    pub dynamic_pixels_per_unit: f32,
    prev_scale_factor: f32,
    prev_reference_pixels_per_unit: f32,
}

impl Default for CanvasScaler {
    fn default() -> Self {
        Self {
            ui_scale_mode: ScaleMode::ConstantPixelSize,
            reference_pixels_per_unit: 100.0,
            scale_factor: 1.0,
            reference_resolution: [800.0, 600.0],
            screen_match_mode: ScreenMatchMode::MatchWidthOrHeight,
            match_width_or_height: 0.0,
            physical_unit: Unit::Points,
            fallback_screen_dpi: 96.0,
            default_sprite_dpi: 96.0,
            dynamic_pixels_per_unit: 1.0,
            prev_scale_factor: 1.0,
            prev_reference_pixels_per_unit: 100.0,
        }
    }
}

impl CanvasScaler {
    /// port: CanvasScaler.set_referenceResolution
    pub fn set_reference_resolution(&mut self, value: Vec2) {
        self.reference_resolution = value;
        for axis in 0..2 {
            if self.reference_resolution[axis] > -1e-5 && self.reference_resolution[axis] < 1e-5 {
                self.reference_resolution[axis] = 1e-5 * mathf::sign(self.reference_resolution[axis]);
            }
        }
    }

    /// port: CanvasScaler.OnEnable — and Canvas_preWillRenderCanvases, which it subscribes: call `handle` once per frame while enabled.
    pub fn on_enable(&mut self, canvas: &mut Canvas) {
        self.handle(canvas);
    }

    /// port: CanvasScaler.OnDisable
    pub fn on_disable(&mut self, canvas: &mut Canvas) {
        self.set_scale_factor(canvas, 1.0);
        self.set_reference_pixels_per_unit(canvas, 100.0);
    }

    /// port: CanvasScaler.Handle
    /// port: CanvasScaler.Canvas_preWillRenderCanvases
    pub fn handle(&mut self, canvas: &mut Canvas) {
        if !canvas.is_root_canvas {
            return;
        }
        if canvas.world_space {
            self.handle_world_canvas(canvas);
            return;
        }
        match self.ui_scale_mode {
            ScaleMode::ConstantPixelSize => self.handle_constant_pixel_size(canvas),
            ScaleMode::ScaleWithScreenSize => self.handle_scale_with_screen_size(canvas),
            ScaleMode::ConstantPhysicalSize => self.handle_constant_physical_size(canvas),
        }
    }

    /// port: CanvasScaler.HandleWorldCanvas
    fn handle_world_canvas(&mut self, canvas: &mut Canvas) {
        self.set_scale_factor(canvas, self.dynamic_pixels_per_unit);
        self.set_reference_pixels_per_unit(canvas, self.reference_pixels_per_unit);
    }

    /// port: CanvasScaler.HandleConstantPixelSize
    fn handle_constant_pixel_size(&mut self, canvas: &mut Canvas) {
        self.set_scale_factor(canvas, self.scale_factor);
        self.set_reference_pixels_per_unit(canvas, self.reference_pixels_per_unit);
    }

    /// port: CanvasScaler.HandleScaleWithScreenSize
    fn handle_scale_with_screen_size(&mut self, canvas: &mut Canvas) {
        let mut vector = canvas.rendering_display_size;
        let target_display = canvas.target_display;
        if target_display > 0 && (target_display as usize) < canvas.displays.len() {
            let display = canvas.displays[target_display as usize];
            vector = [display[0] as f32, display[1] as f32];
        }
        let num = match self.screen_match_mode {
            ScreenMatchMode::MatchWidthOrHeight => {
                let a = log(vector[0] / self.reference_resolution[0], 2.0);
                let b = log(vector[1] / self.reference_resolution[1], 2.0);
                let p = lerp(a, b, self.match_width_or_height);
                mathf::pow(2.0, p)
            }
            ScreenMatchMode::Expand => mathf::min(vector[0] / self.reference_resolution[0], vector[1] / self.reference_resolution[1]),
            ScreenMatchMode::Shrink => mathf::max(vector[0] / self.reference_resolution[0], vector[1] / self.reference_resolution[1]),
        };
        self.set_scale_factor(canvas, num);
        self.set_reference_pixels_per_unit(canvas, self.reference_pixels_per_unit);
    }

    /// port: CanvasScaler.HandleConstantPhysicalSize
    fn handle_constant_physical_size(&mut self, canvas: &mut Canvas) {
        let dpi = canvas.dpi;
        let num = if dpi == 0.0 { self.fallback_screen_dpi } else { dpi };
        let num2: f32 = match self.physical_unit {
            Unit::Centimeters => 2.54,
            Unit::Millimeters => 25.4,
            Unit::Inches => 1.0,
            Unit::Points => 72.0,
            Unit::Picas => 6.0,
        };
        self.set_scale_factor(canvas, num / num2);
        self.set_reference_pixels_per_unit(canvas, self.reference_pixels_per_unit * num2 / self.default_sprite_dpi);
    }

    /// port: CanvasScaler.SetScaleFactor
    fn set_scale_factor(&mut self, canvas: &mut Canvas, scale_factor: f32) {
        if !(mathf::abs(scale_factor - self.prev_scale_factor) < 5e-6) {
            canvas.scale_factor = scale_factor;
            self.prev_scale_factor = scale_factor;
        }
    }

    /// port: CanvasScaler.SetReferencePixelsPerUnit
    fn set_reference_pixels_per_unit(&mut self, canvas: &mut Canvas, reference_pixels_per_unit: f32) {
        if reference_pixels_per_unit != self.prev_reference_pixels_per_unit {
            canvas.reference_pixels_per_unit = reference_pixels_per_unit;
            self.prev_reference_pixels_per_unit = reference_pixels_per_unit;
        }
    }
}
