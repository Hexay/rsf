//! D3D11 pieces of vanilla's sun shadow for `reference`: the D32 cascade atlas (reversed Z,
//! cleared to 0), caster raster states with RRP's `SetGlobalDepthBias(1, 1)`, the comparison
//! sampler of Unity's inline `sampler_linear_clamp_compare`, and structured-buffer views.

use super::device::Dx;
use super::pipeline::{Bindings, Cull, Geometry, Program};
use super::scene::{SceneTargets, bind_program};
use crate::assets::Res;
use windows::Win32::Graphics::Direct3D::D3D11_SRV_DIMENSION_BUFFEREX;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;

pub struct Atlas {
    pub size: u32,
    pub dsv: ID3D11DepthStencilView,
    pub srv: ID3D11ShaderResourceView,
    /// Cull off, front, back with the caster depth bias; CCW front faces as the scene targets.
    raster: [ID3D11RasterizerState; 3],
    /// GREATER_EQUAL with writes.
    depth: ID3D11DepthStencilState,
}

impl Atlas {
    pub fn new(dx: &Dx, size: u32) -> Res<Self> {
        let d = &dx.device;
        let desc = D3D11_TEXTURE2D_DESC {
            Width: size,
            Height: size,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_R32_TYPELESS,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_DEPTH_STENCIL.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            ..Default::default()
        };
        let dsv_desc = D3D11_DEPTH_STENCIL_VIEW_DESC {
            Format: DXGI_FORMAT_D32_FLOAT,
            ViewDimension: D3D11_DSV_DIMENSION_TEXTURE2D,
            ..Default::default()
        };
        let mut srv_desc = D3D11_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_R32_FLOAT,
            ViewDimension: windows::Win32::Graphics::Direct3D::D3D11_SRV_DIMENSION_TEXTURE2D,
            ..Default::default()
        };
        srv_desc.Anonymous.Texture2D = D3D11_TEX2D_SRV {
            MostDetailedMip: 0,
            MipLevels: 1,
        };
        // Reversed Z: the hardware bias must push away from the light, i.e. toward 0 (SPEC (f) 4:
        // Unity's exact values are unverified).
        let rs = |cull| -> Res<ID3D11RasterizerState> {
            let desc = D3D11_RASTERIZER_DESC {
                FillMode: D3D11_FILL_SOLID,
                CullMode: cull,
                FrontCounterClockwise: true.into(),
                DepthBias: -1,
                SlopeScaledDepthBias: -1.0,
                DepthClipEnable: true.into(),
                ..Default::default()
            };
            let mut s = None;
            // SAFETY: plain create call.
            unsafe { d.CreateRasterizerState(&desc, Some(&mut s))? };
            Ok(s.ok_or("raster state")?)
        };
        // SAFETY: COM create calls with descriptors that outlive them.
        unsafe {
            let mut tex = None;
            d.CreateTexture2D(&desc, None, Some(&mut tex))?;
            let tex = tex.ok_or("atlas")?;
            let (mut dsv, mut srv) = (None, None);
            d.CreateDepthStencilView(&tex, Some(&dsv_desc), Some(&mut dsv))?;
            d.CreateShaderResourceView(&tex, Some(&srv_desc), Some(&mut srv))?;
            let dsv = dsv.ok_or("atlas dsv")?;
            dx.ctx.ClearDepthStencilView(&dsv, D3D11_CLEAR_DEPTH.0, 0.0, 0);
            let ds_desc = D3D11_DEPTH_STENCIL_DESC {
                DepthEnable: true.into(),
                DepthWriteMask: D3D11_DEPTH_WRITE_MASK_ALL,
                DepthFunc: D3D11_COMPARISON_GREATER_EQUAL,
                ..Default::default()
            };
            let mut depth = None;
            d.CreateDepthStencilState(&ds_desc, Some(&mut depth))?;
            Ok(Self {
                size,
                dsv,
                srv: srv.ok_or("atlas srv")?,
                raster: [rs(D3D11_CULL_NONE)?, rs(D3D11_CULL_FRONT)?, rs(D3D11_CULL_BACK)?],
                depth: depth.ok_or("atlas depth state")?,
            })
        }
    }

    /// One caster draw (depth only) into the `tile`-sized square at `(x, y)` tiles.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        dx: &Dx,
        p: &Program,
        b: &Bindings,
        g: &Geometry,
        cull: Cull,
        (x, y): (u32, u32),
        tile: u32,
    ) {
        bind_program(dx, p, b);
        SceneTargets::set_geometry(dx, g);
        let raster = match cull {
            Cull::Off => &self.raster[0],
            Cull::Front => &self.raster[1],
            Cull::Back => &self.raster[2],
        };
        let c = &dx.ctx;
        // SAFETY: live COM objects.
        unsafe {
            c.RSSetState(raster);
            c.RSSetViewports(Some(&[D3D11_VIEWPORT {
                TopLeftX: (x * tile) as f32,
                TopLeftY: (y * tile) as f32,
                Width: tile as f32,
                Height: tile as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]));
            c.OMSetDepthStencilState(&self.depth, 0);
            c.OMSetRenderTargets(Some(&[]), &self.dsv);
            c.DrawIndexed(g.count, 0, 0);
            c.OMSetRenderTargets(None, None);
        }
    }
}

/// Bilinear compare, clamp: lit where the receiver depth >= the stored (reversed Z).
pub fn comparison_sampler(d: &ID3D11Device) -> Res<ID3D11SamplerState> {
    let desc = D3D11_SAMPLER_DESC {
        Filter: D3D11_FILTER_COMPARISON_MIN_MAG_LINEAR_MIP_POINT,
        AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
        AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
        AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
        MaxAnisotropy: 1,
        ComparisonFunc: D3D11_COMPARISON_GREATER_EQUAL,
        MinLOD: 0.0,
        MaxLOD: f32::MAX,
        ..Default::default()
    };
    let mut s = None;
    // SAFETY: plain create call.
    unsafe { d.CreateSamplerState(&desc, Some(&mut s))? };
    Ok(s.ok_or("comparison sampler")?)
}

/// A `StructuredBuffer<T>` of `bytes.len() / stride` elements and its view.
pub fn structured(d: &ID3D11Device, bytes: &[u8], stride: u32) -> Res<ID3D11ShaderResourceView> {
    let count = bytes.len() as u32 / stride;
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: count * stride,
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        MiscFlags: D3D11_RESOURCE_MISC_BUFFER_STRUCTURED.0 as u32,
        StructureByteStride: stride,
        ..Default::default()
    };
    let init = D3D11_SUBRESOURCE_DATA {
        pSysMem: bytes.as_ptr() as *const _,
        ..Default::default()
    };
    let mut srv_desc = D3D11_SHADER_RESOURCE_VIEW_DESC {
        Format: DXGI_FORMAT_UNKNOWN,
        ViewDimension: D3D11_SRV_DIMENSION_BUFFEREX,
        ..Default::default()
    };
    srv_desc.Anonymous.BufferEx = D3D11_BUFFEREX_SRV {
        FirstElement: 0,
        NumElements: count,
        Flags: 0,
    };
    // SAFETY: `init` points at `bytes`, which lives through the calls.
    unsafe {
        let mut b = None;
        d.CreateBuffer(&desc, Some(&init), Some(&mut b))?;
        let b = b.ok_or("structured buffer")?;
        let mut v = None;
        d.CreateShaderResourceView(&b, Some(&srv_desc), Some(&mut v))?;
        Ok(v.ok_or("structured view")?)
    }
}
