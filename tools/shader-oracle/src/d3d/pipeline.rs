//! Draw-side objects for scene renders: programs with their input layouts, per-draw bindings,
//! vertex/index geometry, and the fixed raster/depth/blend states.

use super::device::Dx;
use super::draw::input_layout;
use super::resources::buffer;
use crate::assets::Res;
use crate::scene::Vertex;
use windows::Win32::Graphics::Direct3D11::*;

/// Unity `CullMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cull {
    Off,
    Front,
    Back,
}

pub struct Program {
    pub vs: ID3D11VertexShader,
    pub ps: ID3D11PixelShader,
    pub layout: Option<ID3D11InputLayout>,
}

impl Program {
    pub fn new(dx: &Dx, vs: &[u8], ps: &[u8]) -> Res<Self> {
        let layout = input_layout(&dx.device, vs)?;
        let (mut v, mut p) = (None, None);
        // SAFETY: bytecode slices outlive the calls.
        unsafe {
            dx.device.CreateVertexShader(vs, None, Some(&mut v))?;
            dx.device.CreatePixelShader(ps, None, Some(&mut p))?;
        }
        Ok(Self {
            vs: v.ok_or("vertex shader")?,
            ps: p.ok_or("pixel shader")?,
            layout,
        })
    }
}

/// What one stage binds: `(register, object)` lists.
#[derive(Default, Clone)]
pub struct StageBind {
    pub cb: Vec<(u32, ID3D11Buffer)>,
    pub srv: Vec<(u32, ID3D11ShaderResourceView)>,
    pub smp: Vec<(u32, ID3D11SamplerState)>,
}

/// Resources one draw binds.
#[derive(Default, Clone)]
pub struct Bindings {
    pub vs: StageBind,
    pub ps: StageBind,
}

pub struct Geometry {
    pub vb: ID3D11Buffer,
    pub ib: ID3D11Buffer,
    pub count: u32,
}

impl Geometry {
    pub fn new(dx: &Dx, vertices: &[Vertex], indices: &[u32]) -> Res<Self> {
        Ok(Self {
            vb: buffer(
                &dx.device,
                bytemuck::cast_slice(vertices),
                D3D11_BIND_VERTEX_BUFFER,
            )?,
            ib: buffer(
                &dx.device,
                bytemuck::cast_slice(indices),
                D3D11_BIND_INDEX_BUFFER,
            )?,
            count: indices.len() as u32,
        })
    }
}

/// Replaces a whole constant buffer's contents (`bytes` = its padded size).
pub fn update(dx: &Dx, b: &ID3D11Buffer, bytes: &[u8]) {
    // SAFETY: callers pass the buffer's full padded length.
    unsafe {
        dx.ctx
            .UpdateSubresource(b, 0, None, bytes.as_ptr() as *const _, 0, 0)
    };
}

pub struct States {
    /// Cull off, front, back; counter-clockwise front faces (Unity's render-texture flip).
    pub raster: [ID3D11RasterizerState; 3],
    /// Reversed Z: GREATER_EQUAL with writes.
    pub depth_test: ID3D11DepthStencilState,
    pub depth_off: ID3D11DepthStencilState,
    /// One One on RT0.
    pub additive: ID3D11BlendState,
}

impl States {
    pub fn new(d: &ID3D11Device) -> Res<Self> {
        let rs = |cull| -> Res<ID3D11RasterizerState> {
            let desc = D3D11_RASTERIZER_DESC {
                FillMode: D3D11_FILL_SOLID,
                CullMode: cull,
                FrontCounterClockwise: true.into(),
                DepthClipEnable: true.into(),
                ..Default::default()
            };
            let mut s = None;
            // SAFETY: plain create call.
            unsafe { d.CreateRasterizerState(&desc, Some(&mut s))? };
            Ok(s.ok_or("raster state")?)
        };
        let ds = |enable: bool| -> Res<ID3D11DepthStencilState> {
            let desc = D3D11_DEPTH_STENCIL_DESC {
                DepthEnable: enable.into(),
                DepthWriteMask: if enable {
                    D3D11_DEPTH_WRITE_MASK_ALL
                } else {
                    D3D11_DEPTH_WRITE_MASK_ZERO
                },
                DepthFunc: D3D11_COMPARISON_GREATER_EQUAL,
                ..Default::default()
            };
            let mut s = None;
            // SAFETY: plain create call.
            unsafe { d.CreateDepthStencilState(&desc, Some(&mut s))? };
            Ok(s.ok_or("depth state")?)
        };
        let mut bd = D3D11_BLEND_DESC::default();
        bd.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
            BlendEnable: true.into(),
            SrcBlend: D3D11_BLEND_ONE,
            DestBlend: D3D11_BLEND_ONE,
            BlendOp: D3D11_BLEND_OP_ADD,
            SrcBlendAlpha: D3D11_BLEND_ONE,
            DestBlendAlpha: D3D11_BLEND_ONE,
            BlendOpAlpha: D3D11_BLEND_OP_ADD,
            RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
        };
        let mut additive = None;
        // SAFETY: plain create call.
        unsafe { d.CreateBlendState(&bd, Some(&mut additive))? };
        Ok(Self {
            raster: [
                rs(D3D11_CULL_NONE)?,
                rs(D3D11_CULL_FRONT)?,
                rs(D3D11_CULL_BACK)?,
            ],
            depth_test: ds(true)?,
            depth_off: ds(false)?,
            additive: additive.ok_or("blend state")?,
        })
    }
}
