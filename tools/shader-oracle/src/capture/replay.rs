//! Re-runs one captured D3D11 draw outside the game with every input as captured: the original
//! bytecode, constant buffer bytes, texture subresources, samplers, vertex/index data, fixed
//! state, and each render/depth target initialised to its contents just before the draw. The
//! result against the captured "after" contents is the hardware/driver floor.

use super::formats::{self, Format};
use super::model::{DrawDir, TargetFile};
use super::state;
use super::textures::{Shape, readback, srvs, texture2d};
use crate::assets::Res;
use crate::d3d::device::Dx;
use crate::d3d::resources::{buffer, constant_buffer};
use crate::scene::Target;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::PCSTR;

/// Per bound target: (slot, before, captured after, replayed).
pub struct Replayed {
    pub targets: Vec<(String, Target, Target, Target)>,
}

struct Bound<'a> {
    file: &'a TargetFile,
    format: Format,
    texture: ID3D11Texture2D,
    before: Vec<u8>,
}

/// Render-target views by register and the depth view.
type Views = (
    Vec<Option<ID3D11RenderTargetView>>,
    Option<ID3D11DepthStencilView>,
);

/// Every bound target, initialised to its pre-draw bytes, and its views.
fn targets<'a>(dx: &Dx, dd: &'a DrawDir) -> Res<(Views, Vec<Bound<'a>>)> {
    let (mut rts, mut dsv, mut bound) = (Vec::new(), None, Vec::new());
    for t in &dd.draw.targets {
        let format = formats::parse(&t.format)?;
        let before = dd.bytes(&t.before)?;
        let depth = t.slot == "depth";
        let bind = if depth {
            D3D11_BIND_DEPTH_STENCIL
        } else {
            D3D11_BIND_RENDER_TARGET
        };
        let shape = Shape {
            w: t.width,
            h: t.height,
            mips: 1,
            slices: 1,
            misc: 0,
            bind: bind.0 as u32,
        };
        let texture = texture2d(dx, &format, &shape, std::slice::from_ref(&before))?;
        // SAFETY: plain creates on a live device.
        unsafe {
            if depth {
                let desc = D3D11_DEPTH_STENCIL_VIEW_DESC {
                    Format: format.dxgi,
                    ViewDimension: D3D11_DSV_DIMENSION_TEXTURE2D,
                    ..Default::default()
                };
                dx.device
                    .CreateDepthStencilView(&texture, Some(&desc), Some(&mut dsv))?;
            } else {
                let mut v = None;
                dx.device
                    .CreateRenderTargetView(&texture, None, Some(&mut v))?;
                let i: usize = t.slot.trim_start_matches("rt").parse()?;
                rts.resize(rts.len().max(i + 1), None);
                rts[i] = v;
            }
        }
        bound.push(Bound {
            file: t,
            format,
            texture,
            before,
        });
    }
    Ok(((rts, dsv), bound))
}

fn input_layout(dx: &Dx, dd: &DrawDir, vs: &[u8]) -> Res<Option<ID3D11InputLayout>> {
    let names: Vec<std::ffi::CString> = dd
        .draw
        .layout
        .iter()
        .map(|e| std::ffi::CString::new(e.semantic.as_str()))
        .collect::<Result<_, _>>()?;
    let mut elems = Vec::new();
    for (e, n) in dd.draw.layout.iter().zip(&names) {
        elems.push(D3D11_INPUT_ELEMENT_DESC {
            SemanticName: PCSTR(n.as_ptr() as *const u8),
            SemanticIndex: e.index,
            Format: formats::parse(&e.format)?.dxgi,
            InputSlot: e.slot,
            AlignedByteOffset: e.offset,
            InputSlotClass: if e.per_instance {
                D3D11_INPUT_PER_INSTANCE_DATA
            } else {
                D3D11_INPUT_PER_VERTEX_DATA
            },
            InstanceDataStepRate: e.step_rate,
        });
    }
    let mut layout = None;
    if !elems.is_empty() {
        // SAFETY: `elems` borrows `names`, both alive for the call.
        unsafe { dx.device.CreateInputLayout(&elems, vs, Some(&mut layout))? };
    }
    Ok(layout)
}

/// Shaders, resources and fixed-function state of the draw on the context.
fn bind(dx: &Dx, dd: &DrawDir, vs: &[u8], ps: &[u8]) -> Res<()> {
    let (dev, c, d) = (&dx.device, &dx.ctx, &dd.draw);
    let layout = input_layout(dx, dd, vs)?;
    let (vs_srv, ps_srv) = (srvs(dx, dd, "vs")?, srvs(dx, dd, "ps")?);
    // SAFETY: COM calls on a live device; descriptors and slices outlive their calls.
    unsafe {
        let (mut v, mut p) = (None, None);
        dev.CreateVertexShader(vs, None, Some(&mut v))?;
        dev.CreatePixelShader(ps, None, Some(&mut p))?;
        c.IASetInputLayout(layout.as_ref());
        c.IASetPrimitiveTopology(state::topology(&d.topology)?);
        for vb in &d.vertex_buffers {
            let b = buffer(dev, &dd.bytes(&vb.file)?, D3D11_BIND_VERTEX_BUFFER)?;
            c.IASetVertexBuffers(vb.slot, 1, Some(&Some(b)), Some(&vb.stride), Some(&0));
        }
        if let Some(ib) = &d.index_buffer {
            let b = buffer(dev, &dd.bytes(&ib.file)?, D3D11_BIND_INDEX_BUFFER)?;
            let fmt = if ib.stride == 2 {
                DXGI_FORMAT_R16_UINT
            } else {
                DXGI_FORMAT_R32_UINT
            };
            c.IASetIndexBuffer(&b, fmt, 0);
        }
        c.VSSetShader(v.as_ref(), None);
        c.PSSetShader(p.as_ref(), None);
        for (slot, bytes) in dd.cbuffers("vs")? {
            c.VSSetConstantBuffers(slot, Some(&[Some(constant_buffer(dev, &bytes)?)]));
        }
        for (slot, bytes) in dd.cbuffers("ps")? {
            c.PSSetConstantBuffers(slot, Some(&[Some(constant_buffer(dev, &bytes)?)]));
        }
        for (slot, v) in &vs_srv {
            c.VSSetShaderResources(*slot, Some(&[Some(v.clone())]));
        }
        for (slot, v) in &ps_srv {
            c.PSSetShaderResources(*slot, Some(&[Some(v.clone())]));
        }
        for (stage, vertex) in [("vs", true), ("ps", false)] {
            for s in d.stages.get(stage).map_or(&[][..], |s| &s.samplers[..]) {
                let mut smp = None;
                dev.CreateSamplerState(&state::sampler(&s.state), Some(&mut smp))?;
                if vertex {
                    c.VSSetSamplers(s.slot, Some(&[smp]))
                } else {
                    c.PSSetSamplers(s.slot, Some(&[smp]))
                }
            }
        }
        let mut rs = None;
        dev.CreateRasterizerState(&state::raster(&d.raster), Some(&mut rs))?;
        c.RSSetState(rs.as_ref());
        let [x, y, w, h, mn, mx] = d.viewport;
        c.RSSetViewports(Some(&[D3D11_VIEWPORT {
            TopLeftX: x,
            TopLeftY: y,
            Width: w,
            Height: h,
            MinDepth: mn,
            MaxDepth: mx,
        }]));
        let mut ds = None;
        dev.CreateDepthStencilState(&state::depth(&d.depth), Some(&mut ds))?;
        c.OMSetDepthStencilState(ds.as_ref(), 0);
        let mut bs = None;
        dev.CreateBlendState(&state::blend(&d.blend), Some(&mut bs))?;
        c.OMSetBlendState(bs.as_ref(), None, 0xffff_ffff);
    }
    Ok(())
}

pub fn run(dx: &Dx, dd: &DrawDir) -> Res<Replayed> {
    let d = &dd.draw;
    let code = |s: &str| -> Res<Vec<u8>> {
        let st = d.stages.get(s).ok_or_else(|| format!("draw has no {s}"))?;
        if st.encoding != "DXBC" {
            return Err(format!("{s} is {} (D3D11 replay needs DXBC)", st.encoding).into());
        }
        dd.bytes(&st.code)
    };
    let (vs, ps) = (code("vs")?, code("ps")?);
    let ((rts, dsv), bound) = targets(dx, dd)?;
    // SAFETY: plain context calls on a live device.
    unsafe { dx.ctx.ClearState() };
    bind(dx, dd, &vs, &ps)?;
    // SAFETY: as above; the views outlive the draw.
    unsafe {
        let c = &dx.ctx;
        c.OMSetRenderTargets(Some(&rts), dsv.as_ref());
        let inst = d.num_instances.max(1);
        if d.indexed {
            c.DrawIndexedInstanced(
                d.num_indices,
                inst,
                d.index_offset,
                d.base_vertex,
                d.instance_offset,
            );
        } else {
            c.DrawInstanced(d.num_indices, inst, d.vertex_offset, d.instance_offset);
        }
        c.OMSetRenderTargets(None, None);
    }
    let mut out = Vec::new();
    for b in bound {
        let t = b.file;
        let got = readback(dx, &b.format, &b.texture, t.width, t.height)?;
        let after = dd.bytes(&t.after)?;
        let img = |bytes: &[u8]| -> Res<Target> {
            Ok(Target {
                width: t.width,
                height: t.height,
                pixels: formats::decode_target(&b.format, t.width, t.height, bytes)?,
            })
        };
        out.push((t.slot.clone(), img(&b.before)?, img(&after)?, img(&got)?));
    }
    Ok(Replayed { targets: out })
}
