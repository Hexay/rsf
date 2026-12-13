//! One draw of an original VS/PS pair over the scene quad into float render targets: input
//! layout from the VS input signature, constant buffers and textures at their slots, a point
//! sampler clamped to mip 0 at every sampler slot, no culling, depth or blending; or of a mesh,
//! with culling and a depth test.

use super::device::Dx;
use super::pipeline::Cull;
use super::resources::{constant_buffer, readback, sampler, texture_view};
use crate::assets::Res;
use crate::scene::{Image, Target, Vertex};
use rsf_assets::dxbc;
use windows::Win32::Graphics::Direct3D::D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::PCSTR;

pub struct Job<'a> {
    pub vs: &'a [u8],
    pub ps: &'a [u8],
    /// `(b slot, bytes)` per stage.
    pub vs_cbuffers: Vec<(u32, Vec<u8>)>,
    pub ps_cbuffers: Vec<(u32, Vec<u8>)>,
    /// `(t slot, image)` per stage.
    pub vs_textures: Vec<(u32, &'a Image)>,
    pub ps_textures: Vec<(u32, &'a Image)>,
    pub samplers: Vec<u32>,
    pub vertices: &'a [Vertex],
    pub indices: &'a [u32],
    /// Per output register: float (captured) or not (left unbound, writes discarded).
    pub targets: Vec<bool>,
    pub width: u32,
    pub height: u32,
    /// A mesh draw: depth test (reversed Z) with this cull mode and front-face winding
    /// (counter-clockwise or not). None: the quad's draw, no culling or depth.
    pub mesh: Option<(Cull, bool)>,
}

/// The mesh draw's rasteriser and depth states, and a cleared depth buffer.
unsafe fn mesh_states(
    d: &ID3D11Device,
    c: &ID3D11DeviceContext,
    job: &Job<'_>,
    (cull, ccw): (Cull, bool),
) -> Res<(ID3D11RasterizerState, ID3D11DepthStencilState, ID3D11DepthStencilView)> {
    let (mut rs, mut ds, mut depth, mut dsv) = (None, None, None, None);
    // SAFETY: plain create calls with descriptors that outlive them.
    unsafe {
        d.CreateRasterizerState(
            &D3D11_RASTERIZER_DESC {
                FillMode: D3D11_FILL_SOLID,
                CullMode: match cull {
                    Cull::Off => D3D11_CULL_NONE,
                    Cull::Front => D3D11_CULL_FRONT,
                    Cull::Back => D3D11_CULL_BACK,
                },
                FrontCounterClockwise: ccw.into(),
                DepthClipEnable: true.into(),
                ..Default::default()
            },
            Some(&mut rs),
        )?;
        d.CreateDepthStencilState(
            &D3D11_DEPTH_STENCIL_DESC {
                DepthEnable: true.into(),
                DepthWriteMask: D3D11_DEPTH_WRITE_MASK_ALL,
                DepthFunc: D3D11_COMPARISON_GREATER_EQUAL,
                ..Default::default()
            },
            Some(&mut ds),
        )?;
        let desc = D3D11_TEXTURE2D_DESC {
            Width: job.width,
            Height: job.height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_D32_FLOAT,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_DEPTH_STENCIL.0 as u32,
            ..Default::default()
        };
        d.CreateTexture2D(&desc, None, Some(&mut depth))?;
        d.CreateDepthStencilView(&depth.ok_or("depth buffer")?, None, Some(&mut dsv))?;
        let dsv = dsv.ok_or("depth view")?;
        c.ClearDepthStencilView(&dsv, D3D11_CLEAR_DEPTH.0, 0.0, 0);
        Ok((rs.ok_or("raster state")?, ds.ok_or("depth state")?, dsv))
    }
}

/// `(semantic, index)` of the VS inputs that come from vertex buffers.
pub(super) fn vs_inputs(vs: &[u8]) -> Res<Vec<(String, u32)>> {
    let isgn = dxbc::chunks(vs)?
        .into_iter()
        .find(|(t, _)| t == b"ISGN")
        .ok_or("VS has no ISGN")?
        .1;
    Ok(dxbc::parse_signature(isgn)?
        .into_iter()
        .filter(|e| !e.semantic.starts_with("SV_"))
        .map(|e| (e.semantic, e.index))
        .collect())
}

pub(super) fn element(semantic: &str, index: u32) -> Res<(u32, DXGI_FORMAT)> {
    Ok(match (semantic, index) {
        ("POSITION", 0) => (Vertex::POS, DXGI_FORMAT_R32G32B32_FLOAT),
        ("NORMAL", 0) => (Vertex::NORMAL, DXGI_FORMAT_R32G32B32_FLOAT),
        ("TANGENT", 0) => (Vertex::TANGENT, DXGI_FORMAT_R32G32B32A32_FLOAT),
        ("TEXCOORD", i @ 0..=3) => (Vertex::UV + 16 * i, DXGI_FORMAT_R32G32B32A32_FLOAT),
        ("COLOR", 0) => (Vertex::COLOR, DXGI_FORMAT_R32G32B32A32_FLOAT),
        _ => return Err(format!("VS input {semantic}{index} has no scene source").into()),
    })
}

/// The input layout feeding `vs` from `Vertex` buffers; None when it reads no vertex inputs.
pub(super) fn input_layout(d: &ID3D11Device, vs: &[u8]) -> Res<Option<ID3D11InputLayout>> {
    let inputs = vs_inputs(vs)?;
    let names: Vec<std::ffi::CString> = inputs
        .iter()
        .map(|(s, _)| std::ffi::CString::new(s.as_str()))
        .collect::<Result<_, _>>()?;
    let mut elems = Vec::new();
    for ((s, i), name) in inputs.iter().zip(&names) {
        let (offset, format) = element(s, *i)?;
        elems.push(D3D11_INPUT_ELEMENT_DESC {
            SemanticName: PCSTR(name.as_ptr() as *const u8),
            SemanticIndex: *i,
            Format: format,
            InputSlot: 0,
            AlignedByteOffset: offset,
            InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
            InstanceDataStepRate: 0,
        });
    }
    if elems.is_empty() {
        return Ok(None);
    }
    let mut layout = None;
    // SAFETY: `elems` and the names they point at outlive the call.
    unsafe { d.CreateInputLayout(&elems, vs, Some(&mut layout))? };
    Ok(layout)
}

pub fn run(dx: &Dx, job: &Job<'_>) -> Res<Vec<Option<Target>>> {
    let (d, c) = (&dx.device, &dx.ctx);
    let layout = input_layout(d, job.vs)?;
    // SAFETY: COM calls on a live device; every descriptor and slice outlives its call.
    unsafe {
        let mut vs = None;
        d.CreateVertexShader(job.vs, None, Some(&mut vs))?;
        let mut ps = None;
        d.CreatePixelShader(job.ps, None, Some(&mut ps))?;
        let vb = super::resources::buffer(
            d,
            bytemuck::cast_slice(job.vertices),
            D3D11_BIND_VERTEX_BUFFER,
        )?;
        let ib = super::resources::buffer(
            d,
            bytemuck::cast_slice(job.indices),
            D3D11_BIND_INDEX_BUFFER,
        )?;

        let mut rts = Vec::new();
        let mut rtvs = Vec::new();
        for &float in &job.targets {
            if !float {
                rts.push(None);
                rtvs.push(None);
                continue;
            }
            let desc = D3D11_TEXTURE2D_DESC {
                Width: job.width,
                Height: job.height,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
                ..Default::default()
            };
            let mut t = None;
            d.CreateTexture2D(&desc, None, Some(&mut t))?;
            let t = t.ok_or("render target")?;
            let mut v = None;
            d.CreateRenderTargetView(&t, None, Some(&mut v))?;
            let v = v.ok_or("render target view")?;
            c.ClearRenderTargetView(&v, &[0.0; 4]);
            rts.push(Some(t));
            rtvs.push(Some(v));
        }

        let mut rs = None;
        d.CreateRasterizerState(
            &D3D11_RASTERIZER_DESC {
                FillMode: D3D11_FILL_SOLID,
                CullMode: D3D11_CULL_NONE,
                DepthClipEnable: true.into(),
                ..Default::default()
            },
            Some(&mut rs),
        )?;

        let mesh = match job.mesh {
            Some(m) => Some(mesh_states(d, c, job, m)?),
            None => None,
        };
        c.ClearState();
        c.IASetInputLayout(layout.as_ref());
        c.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        c.IASetVertexBuffers(0, 1, Some(&Some(vb)), Some(&Vertex::STRIDE), Some(&0));
        c.IASetIndexBuffer(&ib, DXGI_FORMAT_R32_UINT, 0);
        c.VSSetShader(vs.as_ref(), None);
        c.PSSetShader(ps.as_ref(), None);
        for (slot, bytes) in &job.vs_cbuffers {
            c.VSSetConstantBuffers(*slot, Some(&[Some(constant_buffer(d, bytes)?)]));
        }
        for (slot, bytes) in &job.ps_cbuffers {
            c.PSSetConstantBuffers(*slot, Some(&[Some(constant_buffer(d, bytes)?)]));
        }
        for (slot, img) in &job.vs_textures {
            c.VSSetShaderResources(*slot, Some(&[Some(texture_view(d, img)?)]));
        }
        for (slot, img) in &job.ps_textures {
            c.PSSetShaderResources(*slot, Some(&[Some(texture_view(d, img)?)]));
        }
        let smp = sampler(d, job.mesh.is_some())?;
        for slot in &job.samplers {
            c.PSSetSamplers(*slot, Some(&[Some(smp.clone())]));
            c.VSSetSamplers(*slot, Some(&[Some(smp.clone())]));
        }
        match &mesh {
            Some((rs, ds, _)) => {
                c.RSSetState(rs);
                c.OMSetDepthStencilState(ds, 0);
            }
            None => c.RSSetState(rs.as_ref()),
        }
        c.RSSetViewports(Some(&[D3D11_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: job.width as f32,
            Height: job.height as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        }]));
        let capture = super::rdoc::begin(d);
        c.OMSetRenderTargets(Some(&rtvs), mesh.as_ref().map(|m| &m.2));
        c.DrawIndexed(job.indices.len() as u32, 0, 0);
        c.OMSetRenderTargets(None, None);
        if let Some(cap) = capture {
            cap.end();
        }
        rts.iter()
            .map(|t| {
                t.as_ref()
                    .map(|t| readback(d, c, t, job.width, job.height))
                    .transpose()
            })
            .collect()
    }
}

/// `(register, is float)` of the pixel shader's SV_Target outputs, in register order.
pub fn ps_targets(ps: &[u8]) -> Res<Vec<bool>> {
    let osgn = dxbc::chunks(ps)?
        .into_iter()
        .find(|(t, _)| t == b"OSGN")
        .ok_or("PS has no OSGN")?
        .1;
    let count = osgn.len().min(8 + 24 * 16).saturating_sub(8) / 24;
    let n = u32::from_le_bytes(osgn[0..4].try_into()?) as usize;
    let mut out: Vec<bool> = Vec::new();
    for i in 0..n.min(count) {
        let e = &osgn[8 + 24 * i..8 + 24 * (i + 1)];
        let word = |at: usize| u32::from_le_bytes([e[at], e[at + 1], e[at + 2], e[at + 3]]);
        // Component type 3 = float32. Targets are told by name: their sysval field is 0 here.
        let name_at = word(0) as usize;
        if !osgn
            .get(name_at..)
            .is_some_and(|s| s.starts_with(b"SV_Target"))
        {
            continue;
        }
        let reg = word(16) as usize;
        if out.len() <= reg {
            out.resize(reg + 1, false);
        }
        out[reg] = word(12) == 3;
    }
    Ok(out)
}
