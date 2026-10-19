//! The Rust Render Pipeline's post chain as a fullscreen pass before Bevy's (disabled)
//! tonemapping: exposure x grading x Hable curve (`assets/shaders/rust_post.wgsl`, maths in
//! `grade`). The camera renders HDR with `Tonemapping::None`.

use super::grade::PostSettings;
use super::hable::Segment;
use bevy::asset::{Assets, Handle, uuid_handle};
use bevy::core_pipeline::fullscreen_material::FullscreenMaterial;
use bevy::math::Vec4;
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::extract_component::ExtractComponent;
use bevy::render::render_resource::ShaderType;
use bevy::shader::{Shader, ShaderRef};

const SHADER: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7a52");

/// Per-camera uniform; `exposure.x` is the auto-exposure multiplier.
#[derive(Component, ExtractComponent, Clone, Copy, ShaderType, Default, Debug)]
#[extract_app(RenderApp)]
pub struct RustPost {
    /// x exposure, y post exposure, z contrast, w saturation
    pub exposure: Vec4,
    pub wb_lms: Vec4,
    pub lift: Vec4,
    pub inv_gamma: Vec4,
    pub gain: Vec4,
    /// x 1/W, y x0, z x1
    pub curve: Vec4,
    /// Per segment (toe, mid, shoulder): offset xy + scale zw, then lnA, B.
    pub toe_a: Vec4,
    pub toe_b: Vec4,
    pub mid_a: Vec4,
    pub mid_b: Vec4,
    pub shoulder_a: Vec4,
    pub shoulder_b: Vec4,
}

impl FullscreenMaterial for RustPost {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

pub fn insert_post_shader(shaders: &mut Assets<Shader>) {
    // Uuid handles never fail to insert; they must be unique across rsf-game's shaders.
    let _ = shaders.insert(
        &SHADER,
        Shader::from_wgsl(
            include_str!("../../assets/shaders/rust_post.wgsl"),
            "embedded://rsf_game/rust_post.wgsl",
        ),
    );
}

fn seg(s: &Segment) -> (Vec4, Vec4) {
    (
        Vec4::new(s.offset[0], s.offset[1], s.scale[0], s.scale[1]),
        Vec4::new(s.ln_a, s.b, 0.0, 0.0),
    )
}

fn v3(v: [f32; 3]) -> Vec4 {
    Vec4::new(v[0], v[1], v[2], 0.0)
}

impl RustPost {
    pub fn new(p: &PostSettings, exposure: f32) -> Self {
        let c = &p.curve;
        let (toe_a, toe_b) = seg(&c.toe);
        let (mid_a, mid_b) = seg(&c.mid);
        let (shoulder_a, shoulder_b) = seg(&c.shoulder);
        Self {
            exposure: Vec4::new(exposure, p.post_exposure, p.contrast, p.saturation),
            wb_lms: v3(p.wb_lms),
            lift: v3(p.lift),
            inv_gamma: v3(p.inv_gamma),
            gain: v3(p.gain),
            curve: Vec4::new(c.inv_w, c.x0, c.x1, 0.0),
            toe_a,
            toe_b,
            mid_a,
            mid_b,
            shoulder_a,
            shoulder_b,
        }
    }
}
