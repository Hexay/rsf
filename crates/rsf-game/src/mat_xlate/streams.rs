//! Which mesh stream a translated vertex stage's input reads, and how a draw is rasterised.
//! Bevy-free: shader-oracle's `xlate-mesh` draws with the same rules.

use crate::material::surface::Cull;
use rsf_shader_xlate::gpu::wgpu;
use rsf_shader_xlate::interface::Semantic;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stream {
    Position,
    Normal,
    Tangent,
    Color,
    /// TEXCOORD0..3.
    Uv(u32),
}

pub fn stream(sem: &Semantic) -> Option<Stream> {
    Some(match (sem.name.to_ascii_uppercase().as_str(), sem.index) {
        ("POSITION", 0) => Stream::Position,
        ("NORMAL", 0) => Stream::Normal,
        ("TANGENT", 0) => Stream::Tangent,
        ("COLOR", 0) => Stream::Color,
        ("TEXCOORD", i @ 0..=3) => Stream::Uv(i),
        _ => return None,
    })
}

/// Cull mode and front face of a draw: clip positions equal Bevy's, so fronts wind
/// counter-clockwise unless the transform turns them over (`globals::flipped`).
pub fn winding(cull: Cull, flipped: bool) -> (Option<wgpu::Face>, wgpu::FrontFace) {
    let face = match cull {
        Cull::Off => None,
        Cull::Front => Some(wgpu::Face::Front),
        Cull::Back => Some(wgpu::Face::Back),
    };
    (face, if flipped { wgpu::FrontFace::Cw } else { wgpu::FrontFace::Ccw })
}
