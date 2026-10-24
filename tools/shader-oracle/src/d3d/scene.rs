//! Persistent scene targets for `reference`: RTs in vanilla's G-buffer formats plus a D32 depth
//! buffer (reversed Z: cleared to 0), G-buffer draws with depth test, fullscreen passes that read
//! the G-buffer, and readback as linear floats (`readback`).

use super::device::Dx;
use super::pipeline::{Bindings, Cull, Geometry, Program, States};
use super::readback::{self, RtFormat};
use crate::assets::Res;
use crate::scene::{Target, Vertex};
use windows::Win32::Graphics::Direct3D::{
    D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST, D3D11_SRV_DIMENSION_TEXTURE2D,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;

pub struct Rt {
    pub tex: ID3D11Texture2D,
    pub rtv: ID3D11RenderTargetView,
    pub srv: ID3D11ShaderResourceView,
    pub format: RtFormat,
}

pub struct SceneTargets {
    pub width: u32,
    pub height: u32,
    pub rts: Vec<Rt>,
    depth: ID3D11Texture2D,
    dsv: ID3D11DepthStencilView,
    pub depth_srv: ID3D11ShaderResourceView,
    states: States,
}

fn tex2d(d: &ID3D11Device, w: u32, h: u32, format: DXGI_FORMAT, bind: u32) -> Res<ID3D11Texture2D> {
    let desc = D3D11_TEXTURE2D_DESC {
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
    };
    let mut t = None;
    // SAFETY: plain create call.
    unsafe { d.CreateTexture2D(&desc, None, Some(&mut t))? };
    Ok(t.ok_or("texture")?)
}

/// Clears the context and binds a program with its constant buffers, views and samplers.
pub fn bind_program(dx: &Dx, p: &Program, b: &Bindings) {
    let c = &dx.ctx;
    // SAFETY: binding live COM objects.
    unsafe {
        c.ClearState();
        c.IASetInputLayout(p.layout.as_ref());
        c.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        c.VSSetShader(&p.vs, None);
        c.PSSetShader(&p.ps, None);
        for (s, x) in &b.vs.cb {
            c.VSSetConstantBuffers(*s, Some(&[Some(x.clone())]));
        }
        for (s, x) in &b.ps.cb {
            c.PSSetConstantBuffers(*s, Some(&[Some(x.clone())]));
        }
        for (s, x) in &b.vs.srv {
            c.VSSetShaderResources(*s, Some(&[Some(x.clone())]));
        }
        for (s, x) in &b.ps.srv {
            c.PSSetShaderResources(*s, Some(&[Some(x.clone())]));
        }
        for (s, x) in &b.vs.smp {
            c.VSSetSamplers(*s, Some(&[Some(x.clone())]));
        }
        for (s, x) in &b.ps.smp {
            c.PSSetSamplers(*s, Some(&[Some(x.clone())]));
        }
    }
}

impl SceneTargets {
    /// One RT per entry of `formats` (cleared to 0) and the depth buffer (cleared to far).
    pub fn new(dx: &Dx, width: u32, height: u32, formats: &[RtFormat]) -> Res<Self> {
        let d = &dx.device;
        let rt_bind = (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32;
        let mut rts = Vec::new();
        // SAFETY: COM create calls with descriptors that outlive them.
        unsafe {
            for &format in formats {
                let tex = tex2d(d, width, height, format.dxgi(), rt_bind)?;
                let (mut rtv, mut srv) = (None, None);
                d.CreateRenderTargetView(&tex, None, Some(&mut rtv))?;
                d.CreateShaderResourceView(&tex, None, Some(&mut srv))?;
                let rtv = rtv.ok_or("rtv")?;
                dx.ctx.ClearRenderTargetView(&rtv, &[0.0; 4]);
                rts.push(Rt {
                    tex,
                    rtv,
                    srv: srv.ok_or("srv")?,
                    format,
                });
            }
            let ds_bind = (D3D11_BIND_DEPTH_STENCIL.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32;
            let depth = tex2d(d, width, height, DXGI_FORMAT_R32_TYPELESS, ds_bind)?;
            let dsv_desc = D3D11_DEPTH_STENCIL_VIEW_DESC {
                Format: DXGI_FORMAT_D32_FLOAT,
                ViewDimension: D3D11_DSV_DIMENSION_TEXTURE2D,
                ..Default::default()
            };
            let mut dsv = None;
            d.CreateDepthStencilView(&depth, Some(&dsv_desc), Some(&mut dsv))?;
            let dsv = dsv.ok_or("dsv")?;
            dx.ctx
                .ClearDepthStencilView(&dsv, D3D11_CLEAR_DEPTH.0, 0.0, 0);
            let mut srv_desc = D3D11_SHADER_RESOURCE_VIEW_DESC {
                Format: DXGI_FORMAT_R32_FLOAT,
                ViewDimension: D3D11_SRV_DIMENSION_TEXTURE2D,
                ..Default::default()
            };
            srv_desc.Anonymous.Texture2D = D3D11_TEX2D_SRV {
                MostDetailedMip: 0,
                MipLevels: 1,
            };
            let mut depth_srv = None;
            d.CreateShaderResourceView(&depth, Some(&srv_desc), Some(&mut depth_srv))?;
            Ok(Self {
                width,
                height,
                rts,
                depth,
                dsv,
                depth_srv: depth_srv.ok_or("depth srv")?,
                states: States::new(d)?,
            })
        }
    }

    fn bind(&self, dx: &Dx, p: &Program, b: &Bindings, cull: Cull) {
        bind_program(dx, p, b);
        let c = &dx.ctx;
        // SAFETY: binding live COM objects.
        unsafe {
            let i = match cull {
                Cull::Off => 0,
                Cull::Front => 1,
                Cull::Back => 2,
            };
            c.RSSetState(&self.states.raster[i]);
            c.RSSetViewports(Some(&[D3D11_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: self.width as f32,
                Height: self.height as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]));
        }
    }

    pub fn set_geometry(dx: &Dx, g: &Geometry) {
        // SAFETY: live buffers.
        unsafe {
            dx.ctx.IASetVertexBuffers(
                0,
                1,
                Some(&Some(g.vb.clone())),
                Some(&Vertex::STRIDE),
                Some(&0),
            );
            dx.ctx.IASetIndexBuffer(&g.ib, DXGI_FORMAT_R32_UINT, 0);
        }
    }

    /// One G-buffer draw with depth test and write; output `i` goes to RT `i` where
    /// `targets[i]`, else it is left unbound.
    pub fn draw(
        &self,
        dx: &Dx,
        p: &Program,
        b: &Bindings,
        g: &Geometry,
        cull: Cull,
        targets: &[bool],
    ) {
        self.bind(dx, p, b, cull);
        Self::set_geometry(dx, g);
        let rtvs: Vec<Option<ID3D11RenderTargetView>> = targets
            .iter()
            .enumerate()
            .map(|(i, &on)| {
                if on {
                    self.rts.get(i).map(|r| r.rtv.clone())
                } else {
                    None
                }
            })
            .collect();
        let c = &dx.ctx;
        // SAFETY: live COM objects; slices outlive the calls.
        unsafe {
            c.OMSetDepthStencilState(&self.states.depth_test, 0);
            c.OMSetRenderTargets(Some(&rtvs), &self.dsv);
            c.DrawIndexed(g.count, 0, 0);
            c.OMSetRenderTargets(None, None);
        }
    }

    /// A full-screen draw (no depth test) into the RTs `outs` (output register order), additive
    /// or replacing: `g` is a quad, or None for a vertex-id triangle (`Draw(3)`). The bindings
    /// may read any RT not in `outs` and the depth SRV.
    pub fn fullscreen(
        &self,
        dx: &Dx,
        p: &Program,
        b: &Bindings,
        g: Option<&Geometry>,
        outs: &[usize],
        add: bool,
    ) {
        self.bind(dx, p, b, Cull::Off);
        let rtvs: Vec<Option<ID3D11RenderTargetView>> = outs
            .iter()
            .map(|&i| Some(self.rts[i].rtv.clone()))
            .collect();
        let c = &dx.ctx;
        // SAFETY: live COM objects; slices outlive the calls.
        unsafe {
            c.OMSetDepthStencilState(&self.states.depth_off, 0);
            if add {
                c.OMSetBlendState(&self.states.additive, None, 0xffff_ffff);
            }
            c.OMSetRenderTargets(Some(&rtvs), None);
            match g {
                Some(g) => {
                    Self::set_geometry(dx, g);
                    c.DrawIndexed(g.count, 0, 0);
                }
                None => c.Draw(3, 0),
            }
            c.OMSetRenderTargets(None, None);
            c.ClearState();
        }
    }

    pub fn clear(&self, dx: &Dx, i: usize, rgba: [f32; 4]) {
        // SAFETY: live view.
        unsafe { dx.ctx.ClearRenderTargetView(&self.rts[i].rtv, &rgba) };
    }

    /// Copies RT `from` into RT `to` (same format).
    pub fn copy(&self, dx: &Dx, from: usize, to: usize) {
        // SAFETY: same size; callers pair same-format targets.
        unsafe { dx.ctx.CopyResource(&self.rts[to].tex, &self.rts[from].tex) };
    }

    pub fn read(&self, dx: &Dx, i: usize) -> Res<Target> {
        let r = &self.rts[i];
        readback::read(dx, &r.tex, r.format, self.width, self.height)
    }

    /// Device depth as RGB (reversed Z: 1 near, 0 far/empty).
    pub fn read_depth(&self, dx: &Dx) -> Res<Target> {
        readback::read(dx, &self.depth, RtFormat::Depth32, self.width, self.height)
    }
}
