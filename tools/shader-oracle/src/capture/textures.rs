//! D3D11 textures for a captured draw: every bound SRV from its dumped subresources, render and
//! depth targets initialised to their pre-draw bytes, and raw readback of a target.

use super::formats::{self, Format};
use super::model::DrawDir;
use crate::assets::Res;
use crate::d3d::device::Dx;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;

pub struct Shape {
    pub w: u32,
    pub h: u32,
    pub mips: u32,
    pub slices: u32,
    pub misc: u32,
    pub bind: u32,
}

/// `init` holds subresource i = mip + slice * mips.
pub fn texture2d(dx: &Dx, f: &Format, s: &Shape, init: &[Vec<u8>]) -> Res<ID3D11Texture2D> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: s.w,
        Height: s.h,
        MipLevels: s.mips,
        ArraySize: s.slices,
        Format: formats::depth_typeless(f.dxgi).unwrap_or(f.dxgi),
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: s.bind,
        MiscFlags: s.misc,
        ..Default::default()
    };
    let data: Vec<D3D11_SUBRESOURCE_DATA> = init
        .iter()
        .enumerate()
        .map(|(i, bytes)| D3D11_SUBRESOURCE_DATA {
            pSysMem: bytes.as_ptr() as *const _,
            SysMemPitch: f.row_pitch((s.w >> (i as u32 % s.mips)).max(1)),
            SysMemSlicePitch: bytes.len() as u32,
        })
        .collect();
    let mut t = None;
    // SAFETY: `data` points into `init`, alive for the call.
    unsafe {
        dx.device
            .CreateTexture2D(&desc, Some(data.as_ptr()), Some(&mut t))?
    };
    Ok(t.ok_or("texture")?)
}

fn view_desc(f: &Format, kind: &str, mips: u32, slices: u32) -> D3D11_SHADER_RESOURCE_VIEW_DESC {
    let mut d = D3D11_SHADER_RESOURCE_VIEW_DESC {
        Format: f.dxgi,
        ..Default::default()
    };
    if kind.contains("Cube") {
        d.ViewDimension = D3D11_SRV_DIMENSION_TEXTURECUBE;
        d.Anonymous.TextureCube = D3D11_TEXCUBE_SRV {
            MostDetailedMip: 0,
            MipLevels: mips,
        };
    } else if kind.contains("Array") {
        d.ViewDimension = D3D11_SRV_DIMENSION_TEXTURE2DARRAY;
        d.Anonymous.Texture2DArray = D3D11_TEX2D_ARRAY_SRV {
            MostDetailedMip: 0,
            MipLevels: mips,
            FirstArraySlice: 0,
            ArraySize: slices,
        };
    } else {
        d.ViewDimension = D3D11_SRV_DIMENSION_TEXTURE2D;
        d.Anonymous.Texture2D = D3D11_TEX2D_SRV {
            MostDetailedMip: 0,
            MipLevels: mips,
        };
    }
    d
}

/// `(t slot, view)` for every texture a stage had bound, rebuilt from its dumped subresources
/// (the view's mip/slice range becomes the whole texture).
pub fn srvs(dx: &Dx, dd: &DrawDir, stage: &str) -> Res<Vec<(u32, ID3D11ShaderResourceView)>> {
    let Some(s) = dd.draw.stages.get(stage) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for t in &s.textures {
        let f = formats::parse(&t.view_format)?;
        let (mips, slices) = (t.num_mips.max(1), t.num_slices.max(1));
        let mut init = Vec::new();
        for sl in t.first_slice..t.first_slice + slices {
            for m in t.first_mip..t.first_mip + mips {
                let file = t
                    .files
                    .iter()
                    .find(|x| x.slice == sl && x.mip == m)
                    .ok_or("missing subresource file")?;
                init.push(dd.bytes(&file.file)?);
            }
        }
        let cube = t.texture_type.contains("Cube");
        let shape = Shape {
            w: (t.width >> t.first_mip).max(1),
            h: (t.height >> t.first_mip).max(1),
            mips,
            slices,
            misc: if cube {
                D3D11_RESOURCE_MISC_TEXTURECUBE.0 as u32
            } else {
                0
            },
            bind: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        };
        let tex = texture2d(dx, &f, &shape, &init)?;
        let d = view_desc(&f, &t.texture_type, mips, slices);
        let mut v = None;
        // SAFETY: plain create on a live device.
        unsafe {
            dx.device
                .CreateShaderResourceView(&tex, Some(&d), Some(&mut v))?
        };
        out.push((t.slot, v.ok_or("srv")?));
    }
    Ok(out)
}

/// A target's top mip as tightly packed rows in its own format.
pub fn readback(dx: &Dx, f: &Format, t: &ID3D11Texture2D, w: u32, h: u32) -> Res<Vec<u8>> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 1,
        ArraySize: 1,
        Format: formats::depth_typeless(f.dxgi).unwrap_or(f.dxgi),
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_STAGING,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        ..Default::default()
    };
    let row = f.row_pitch(w) as usize;
    // SAFETY: the mapped pointer is valid for RowPitch * rows until Unmap.
    unsafe {
        let mut s = None;
        dx.device.CreateTexture2D(&desc, None, Some(&mut s))?;
        let s = s.ok_or("staging")?;
        dx.ctx.CopySubresourceRegion(&s, 0, 0, 0, 0, t, 0, None);
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        dx.ctx.Map(&s, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
        let mut out = Vec::with_capacity(row * h as usize);
        for y in 0..f.rows(h) as usize {
            out.extend_from_slice(std::slice::from_raw_parts(
                (m.pData as *const u8).add(y * m.RowPitch as usize),
                row,
            ));
        }
        dx.ctx.Unmap(&s, 0);
        Ok(out)
    }
}
