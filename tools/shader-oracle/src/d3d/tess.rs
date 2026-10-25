//! Tessellated draws (vanilla's ocean: VS + hull + domain + PS over 4-point quad patches) into
//! caller-made float targets with their own reversed-Z depth buffer.

use super::device::Dx;
use super::draw::input_layout;
use super::pipeline::{Geometry, StageBind};
use super::resources::readback;
use crate::assets::Res;
use crate::scene::{Target, Vertex};
use windows::Win32::Graphics::Direct3D::D3D11_PRIMITIVE_TOPOLOGY_4_CONTROL_POINT_PATCHLIST;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;

pub struct TessProgram {
    vs: ID3D11VertexShader,
    hs: ID3D11HullShader,
    ds: ID3D11DomainShader,
    ps: ID3D11PixelShader,
    layout: Option<ID3D11InputLayout>,
}

impl TessProgram {
    /// `code` = VS, HS, DS, PS bytecode.
    pub fn new(dx: &Dx, code: [&[u8]; 4]) -> Res<Self> {
        let d = &dx.device;
        let (mut vs, mut hs, mut ds, mut ps) = (None, None, None, None);
        // SAFETY: bytecode slices outlive the calls.
        unsafe {
            d.CreateVertexShader(code[0], None, Some(&mut vs))?;
            d.CreateHullShader(code[1], None, Some(&mut hs))?;
            d.CreateDomainShader(code[2], None, Some(&mut ds))?;
            d.CreatePixelShader(code[3], None, Some(&mut ps))?;
        }
        Ok(Self {
            vs: vs.ok_or("vertex shader")?,
            hs: hs.ok_or("hull shader")?,
            ds: ds.ok_or("domain shader")?,
            ps: ps.ok_or("pixel shader")?,
            layout: input_layout(d, code[0])?,
        })
    }
}

/// Per stage: VS, HS, DS, PS.
pub type TessBindings = [StageBind; 4];

/// An RGBA32F colour target, optionally starting from a CPU frame (render-texture row order).
pub struct ColorTarget {
    tex: ID3D11Texture2D,
    pub rtv: ID3D11RenderTargetView,
    pub srv: ID3D11ShaderResourceView,
    width: u32,
    height: u32,
}

fn desc(w: u32, h: u32, format: DXGI_FORMAT, bind: u32) -> D3D11_TEXTURE2D_DESC {
    D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: bind,
        ..Default::default()
    }
}

impl ColorTarget {
    pub fn new(dx: &Dx, w: u32, h: u32, init: Option<&Target>) -> Res<Self> {
        let bind = (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32;
        let d = desc(w, h, DXGI_FORMAT_R32G32B32A32_FLOAT, bind);
        let zeros = vec![[0f32; 4]; (w * h) as usize];
        let px = init.map_or(&zeros, |t| &t.pixels);
        if px.len() != (w * h) as usize {
            return Err("colour target: initial frame has another size".into());
        }
        let data = D3D11_SUBRESOURCE_DATA {
            pSysMem: px.as_ptr() as *const _,
            SysMemPitch: w * 16,
            SysMemSlicePitch: 0,
        };
        // SAFETY: `data` points at `px` (w * h texels), alive through the calls.
        unsafe {
            let (mut t, mut rtv, mut srv) = (None, None, None);
            dx.device.CreateTexture2D(&d, Some(&data), Some(&mut t))?;
            let tex = t.ok_or("colour target")?;
            dx.device.CreateRenderTargetView(&tex, None, Some(&mut rtv))?;
            dx.device.CreateShaderResourceView(&tex, None, Some(&mut srv))?;
            Ok(Self {
                tex,
                rtv: rtv.ok_or("rtv")?,
                srv: srv.ok_or("srv")?,
                width: w,
                height: h,
            })
        }
    }

    pub fn read(&self, dx: &Dx) -> Res<Target> {
        readback(&dx.device, &dx.ctx, &self.tex, self.width, self.height)
    }
}

/// A reversed-Z D32 buffer cleared to far (0).
pub fn depth_buffer(dx: &Dx, w: u32, h: u32) -> Res<ID3D11DepthStencilView> {
    let d = desc(w, h, DXGI_FORMAT_D32_FLOAT, D3D11_BIND_DEPTH_STENCIL.0 as u32);
    // SAFETY: plain create calls.
    unsafe {
        let (mut t, mut v) = (None, None);
        dx.device.CreateTexture2D(&d, None, Some(&mut t))?;
        dx.device
            .CreateDepthStencilView(&t.ok_or("depth")?, None, Some(&mut v))?;
        let v = v.ok_or("dsv")?;
        dx.ctx.ClearDepthStencilView(&v, D3D11_CLEAR_DEPTH.0, 0.0, 0);
        Ok(v)
    }
}

/// Depth use of a patch draw (reversed Z: GREATER_EQUAL).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    TestWrite,
    Test,
}

fn depth_state(dx: &Dx, mode: Depth) -> Res<ID3D11DepthStencilState> {
    let desc = D3D11_DEPTH_STENCIL_DESC {
        DepthEnable: true.into(),
        DepthWriteMask: match mode {
            Depth::TestWrite => D3D11_DEPTH_WRITE_MASK_ALL,
            Depth::Test => D3D11_DEPTH_WRITE_MASK_ZERO,
        },
        DepthFunc: D3D11_COMPARISON_GREATER_EQUAL,
        ..Default::default()
    };
    let mut s = None;
    // SAFETY: plain create call.
    unsafe { dx.device.CreateDepthStencilState(&desc, Some(&mut s))? };
    Ok(s.ok_or("depth state")?)
}

fn bind_stage(c: &ID3D11DeviceContext, stage: usize, b: &StageBind) {
    // SAFETY: binding live COM objects.
    unsafe {
        for (s, x) in &b.cb {
            let x = Some(&[Some(x.clone())][..]);
            match stage {
                0 => c.VSSetConstantBuffers(*s, x),
                1 => c.HSSetConstantBuffers(*s, x),
                2 => c.DSSetConstantBuffers(*s, x),
                _ => c.PSSetConstantBuffers(*s, x),
            }
        }
        for (s, x) in &b.srv {
            let x = Some(&[Some(x.clone())][..]);
            match stage {
                0 => c.VSSetShaderResources(*s, x),
                1 => c.HSSetShaderResources(*s, x),
                2 => c.DSSetShaderResources(*s, x),
                _ => c.PSSetShaderResources(*s, x),
            }
        }
        for (s, x) in &b.smp {
            let x = Some(&[Some(x.clone())][..]);
            match stage {
                0 => c.VSSetSamplers(*s, x),
                1 => c.HSSetSamplers(*s, x),
                2 => c.DSSetSamplers(*s, x),
                _ => c.PSSetSamplers(*s, x),
            }
        }
    }
}

/// Where a patch draw goes.
pub struct PatchTargets<'a> {
    pub rtvs: &'a [&'a ID3D11RenderTargetView],
    pub dsv: &'a ID3D11DepthStencilView,
    pub depth: Depth,
    pub size: (u32, u32),
}

/// Draws `g`'s patches (4 indices each) with no culling (Unity `Cull Off`; counter-clockwise
/// front faces, the render-texture flip).
pub fn draw_patches(
    dx: &Dx,
    p: &TessProgram,
    b: &TessBindings,
    g: &Geometry,
    out: &PatchTargets<'_>,
) -> Res<()> {
    let raster = D3D11_RASTERIZER_DESC {
        FillMode: D3D11_FILL_SOLID,
        CullMode: D3D11_CULL_NONE,
        FrontCounterClockwise: true.into(),
        DepthClipEnable: true.into(),
        ..Default::default()
    };
    let ds = depth_state(dx, out.depth)?;
    let (w, h) = out.size;
    let c = &dx.ctx;
    let rtvs: Vec<Option<ID3D11RenderTargetView>> =
        out.rtvs.iter().map(|r| Some((*r).clone())).collect();
    // SAFETY: live COM objects; slices outlive the calls.
    unsafe {
        let mut rs = None;
        dx.device.CreateRasterizerState(&raster, Some(&mut rs))?;
        c.ClearState();
        c.IASetInputLayout(p.layout.as_ref());
        c.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_4_CONTROL_POINT_PATCHLIST);
        c.IASetVertexBuffers(0, 1, Some(&Some(g.vb.clone())), Some(&Vertex::STRIDE), Some(&0));
        c.IASetIndexBuffer(&g.ib, DXGI_FORMAT_R32_UINT, 0);
        c.VSSetShader(&p.vs, None);
        c.HSSetShader(&p.hs, None);
        c.DSSetShader(&p.ds, None);
        c.PSSetShader(&p.ps, None);
        for (i, s) in b.iter().enumerate() {
            bind_stage(c, i, s);
        }
        c.RSSetState(rs.as_ref());
        c.RSSetViewports(Some(&[D3D11_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: w as f32,
            Height: h as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        }]));
        c.OMSetDepthStencilState(&ds, 0);
        c.OMSetRenderTargets(Some(&rtvs), out.dsv);
        c.DrawIndexed(g.count, 0, 0);
        c.OMSetRenderTargets(None, None);
        c.ClearState();
    }
    Ok(())
}
