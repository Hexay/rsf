//! Mesh draws of a translated pass: the vertex layout a VS's input signature asks for, fed from
//! the caller's vertex buffer (slot 0) and, for streams the mesh lacks, from a constant buffer
//! (slot 1, instance-stepped): zero, white for COLOR, +x for TANGENT.

use crate::Stage;
use crate::interface::Semantic;
use wgpu::util::DeviceExt;

/// Vertex buffer 0 as the VS inputs read it.
pub struct VertexFeed<'a> {
    pub stride: u64,
    /// `(offset, format)` of a semantic's stream; None = the mesh has none.
    pub element: &'a dyn Fn(&Semantic) -> Option<(u64, wgpu::VertexFormat)>,
}

/// Rasteriser and output state of a pass. `Default`: a vertex-id fullscreen triangle, no depth,
/// no culling, every written target replaced.
#[derive(Default)]
pub struct Raster<'a> {
    pub vertex: Option<VertexFeed<'a>>,
    pub depth: Option<wgpu::DepthStencilState>,
    pub cull: Option<wgpu::Face>,
    pub front_face: wgpu::FrontFace,
    /// Blend state and write mask of every target the pixel stage writes.
    pub blend: Option<(wgpu::BlendState, wgpu::ColorWrites)>,
}

const DEFAULTS: [f32; 12] = [0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 1.0];
const DEFAULT_ZERO: u64 = 0;
const DEFAULT_WHITE: u64 = 16;
// Gotcha: a zero tangent normalises to NaN and the draw vanishes (the disco floor's tiles have
// none and draw in vanilla). +x is certain only in being non-zero; w = 1 is unverified.
const DEFAULT_TANGENT: u64 = 32;

/// Attributes of slot 0 and of slot 1, one per VS input location.
pub(super) struct Attributes {
    mesh: Vec<wgpu::VertexAttribute>,
    constant: Vec<wgpu::VertexAttribute>,
}

pub(super) fn attributes(vs: &Stage, feed: &VertexFeed<'_>) -> Result<Attributes, String> {
    let mut out = Attributes {
        mesh: Vec::new(),
        constant: Vec::new(),
    };
    for io in &vs.inputs {
        let sem = vs
            .semantics
            .iter()
            .find(|s| s.register == io.location)
            .ok_or_else(|| format!("VS input location {} has no semantic", io.location))?;
        match (feed.element)(sem) {
            Some((offset, format)) => out.mesh.push(wgpu::VertexAttribute {
                format,
                offset,
                shader_location: io.location,
            }),
            None => out.constant.push(wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: match sem.name.as_str() {
                    "COLOR" => DEFAULT_WHITE,
                    "TANGENT" => DEFAULT_TANGENT,
                    _ => DEFAULT_ZERO,
                },
                shader_location: io.location,
            }),
        }
    }
    Ok(out)
}

pub(super) fn buffer_layouts(a: &Attributes, stride: u64) -> [Option<wgpu::VertexBufferLayout<'_>>; 2] {
    [
        Some(wgpu::VertexBufferLayout {
            array_stride: stride,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &a.mesh,
        }),
        Some(wgpu::VertexBufferLayout {
            array_stride: 0,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &a.constant,
        }),
    ]
}

pub(super) fn defaults(device: &wgpu::Device) -> wgpu::Buffer {
    let bytes: Vec<u8> = DEFAULTS.iter().flat_map(|v| v.to_le_bytes()).collect();
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("xlate vertex defaults"),
        contents: &bytes,
        usage: wgpu::BufferUsages::VERTEX,
    })
}
