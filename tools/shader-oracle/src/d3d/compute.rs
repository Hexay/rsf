//! Compute-side D3D11 objects for the reference's compute passes (volumetric clouds): programs,
//! storage textures (2D/3D, float formats) with SRV + UAV, structured buffers, dispatch and
//! readback of a storage texture as linear RGBA floats.

use super::device::Dx;
use super::readback::{RtFormat, read};
use crate::assets::Res;
use crate::scene::Target;
use windows::Win32::Graphics::Direct3D::{
    D3D11_SRV_DIMENSION_BUFFEREX, D3D11_SRV_DIMENSION_TEXTURE2D, D3D11_SRV_DIMENSION_TEXTURE3D,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;

pub fn program(dx: &Dx, code: &[u8]) -> Res<ID3D11ComputeShader> {
    let mut cs = None;
    // SAFETY: the bytecode slice outlives the call.
    unsafe { dx.device.CreateComputeShader(code, None, Some(&mut cs))? };
    Ok(cs.ok_or("compute shader")?)
}

/// A 2D or 3D float texture readable (SRV) and writable (UAV) by compute.
pub struct Storage {
    pub tex: ID3D11Resource,
    pub srv: ID3D11ShaderResourceView,
    pub uav: ID3D11UnorderedAccessView,
    pub width: u32,
    pub height: u32,
}

/// `format` is R16G16B16A16_FLOAT or R32_FLOAT (what the cloud kernels store).
pub fn storage_2d(dx: &Dx, width: u32, height: u32, format: DXGI_FORMAT) -> Res<Storage> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_UNORDERED_ACCESS.0) as u32,
        ..Default::default()
    };
    // SAFETY: plain create calls; views use the texture's own format (desc None).
    unsafe {
        let mut t = None;
        dx.device.CreateTexture2D(&desc, None, Some(&mut t))?;
        let t: ID3D11Texture2D = t.ok_or("storage texture")?;
        let (mut srv, mut uav) = (None, None);
        dx.device.CreateShaderResourceView(&t, None, Some(&mut srv))?;
        dx.device.CreateUnorderedAccessView(&t, None, Some(&mut uav))?;
        Ok(Storage {
            tex: windows::core::Interface::cast(&t)?,
            srv: srv.ok_or("storage srv")?,
            uav: uav.ok_or("storage uav")?,
            width,
            height,
        })
    }
}

/// Reads a storage texture created by [`storage_2d`] with `f`'s format.
pub fn read_storage(dx: &Dx, s: &Storage, f: RtFormat) -> Res<Target> {
    let t: ID3D11Texture2D = windows::core::Interface::cast(&s.tex)?;
    read(dx, &t, f, s.width, s.height)
}

/// An immutable RGBA8 UNORM 2D or 3D texture with its full mip chain (`mips[m]` = level m,
/// slices back to back) for sampling.
pub fn texture_rgba8(dx: &Dx, w: u32, h: u32, d: u32, mips: &[Vec<u8>]) -> Res<ID3D11ShaderResourceView> {
    let lv = |n: u32, m: usize| (n >> m).max(1);
    let init: Vec<D3D11_SUBRESOURCE_DATA> = mips
        .iter()
        .enumerate()
        .map(|(m, data)| D3D11_SUBRESOURCE_DATA {
            pSysMem: data.as_ptr() as *const _,
            SysMemPitch: lv(w, m) * 4,
            SysMemSlicePitch: lv(w, m) * lv(h, m) * 4,
        })
        .collect();
    let n = mips.len() as u32;
    let format = DXGI_FORMAT_R8G8B8A8_UNORM;
    // SAFETY: `init` points into `mips`, alive through the calls.
    unsafe {
        let mut srv = None;
        if d > 1 {
            let desc = D3D11_TEXTURE3D_DESC {
                Width: w,
                Height: h,
                Depth: d,
                MipLevels: n,
                Format: format,
                Usage: D3D11_USAGE_IMMUTABLE,
                BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                ..Default::default()
            };
            let mut t = None;
            dx.device.CreateTexture3D(&desc, Some(init.as_ptr()), Some(&mut t))?;
            let t = t.ok_or("texture3d")?;
            let mut sd = D3D11_SHADER_RESOURCE_VIEW_DESC {
                Format: format,
                ViewDimension: D3D11_SRV_DIMENSION_TEXTURE3D,
                ..Default::default()
            };
            sd.Anonymous.Texture3D = D3D11_TEX3D_SRV {
                MostDetailedMip: 0,
                MipLevels: n,
            };
            dx.device.CreateShaderResourceView(&t, Some(&sd), Some(&mut srv))?;
        } else {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: w,
                Height: h,
                MipLevels: n,
                ArraySize: 1,
                Format: format,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_IMMUTABLE,
                BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                ..Default::default()
            };
            let mut t = None;
            dx.device.CreateTexture2D(&desc, Some(init.as_ptr()), Some(&mut t))?;
            let t = t.ok_or("texture2d")?;
            let mut sd = D3D11_SHADER_RESOURCE_VIEW_DESC {
                Format: format,
                ViewDimension: D3D11_SRV_DIMENSION_TEXTURE2D,
                ..Default::default()
            };
            sd.Anonymous.Texture2D = D3D11_TEX2D_SRV {
                MostDetailedMip: 0,
                MipLevels: n,
            };
            dx.device.CreateShaderResourceView(&t, Some(&sd), Some(&mut srv))?;
        }
        Ok(srv.ok_or("noise srv")?)
    }
}

/// A structured buffer of float3s (stride 12, as `_CloudAmbientLight`) with SRV and UAV.
pub struct Structured {
    pub buf: ID3D11Buffer,
    pub srv: ID3D11ShaderResourceView,
    pub uav: ID3D11UnorderedAccessView,
}

pub fn structured(dx: &Dx, count: u32) -> Res<Structured> {
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: 12 * count,
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_UNORDERED_ACCESS.0) as u32,
        MiscFlags: D3D11_RESOURCE_MISC_BUFFER_STRUCTURED.0 as u32,
        StructureByteStride: 12,
        ..Default::default()
    };
    let mut sd = D3D11_SHADER_RESOURCE_VIEW_DESC {
        Format: DXGI_FORMAT_UNKNOWN,
        ViewDimension: D3D11_SRV_DIMENSION_BUFFEREX,
        ..Default::default()
    };
    sd.Anonymous.BufferEx = D3D11_BUFFEREX_SRV {
        FirstElement: 0,
        NumElements: count,
        Flags: 0,
    };
    let mut ud = D3D11_UNORDERED_ACCESS_VIEW_DESC {
        Format: DXGI_FORMAT_UNKNOWN,
        ViewDimension: D3D11_UAV_DIMENSION_BUFFER,
        ..Default::default()
    };
    ud.Anonymous.Buffer = D3D11_BUFFER_UAV {
        FirstElement: 0,
        NumElements: count,
        Flags: 0,
    };
    // SAFETY: plain create calls.
    unsafe {
        let mut b = None;
        dx.device.CreateBuffer(&desc, None, Some(&mut b))?;
        let b = b.ok_or("structured buffer")?;
        let (mut srv, mut uav) = (None, None);
        dx.device.CreateShaderResourceView(&b, Some(&sd), Some(&mut srv))?;
        dx.device.CreateUnorderedAccessView(&b, Some(&ud), Some(&mut uav))?;
        Ok(Structured {
            buf: b,
            srv: srv.ok_or("structured srv")?,
            uav: uav.ok_or("structured uav")?,
        })
    }
}

/// What one dispatch binds: `(register, object)` lists.
#[derive(Default)]
pub struct ComputeBind {
    pub cb: Vec<(u32, ID3D11Buffer)>,
    pub srv: Vec<(u32, ID3D11ShaderResourceView)>,
    pub smp: Vec<(u32, ID3D11SamplerState)>,
    pub uav: Vec<(u32, ID3D11UnorderedAccessView)>,
}

/// Binds, dispatches `groups`, then unbinds the UAVs so the outputs can be read as SRVs.
pub fn dispatch(dx: &Dx, cs: &ID3D11ComputeShader, b: &ComputeBind, groups: [u32; 3]) {
    // SAFETY: every bound object is alive for the call; slices are single elements.
    unsafe {
        let c = &dx.ctx;
        c.CSSetShader(cs, None);
        for (s, x) in &b.cb {
            c.CSSetConstantBuffers(*s, Some(&[Some(x.clone())]));
        }
        for (s, x) in &b.srv {
            c.CSSetShaderResources(*s, Some(&[Some(x.clone())]));
        }
        for (s, x) in &b.smp {
            c.CSSetSamplers(*s, Some(&[Some(x.clone())]));
        }
        for (s, x) in &b.uav {
            c.CSSetUnorderedAccessViews(*s, 1, Some(&Some(x.clone())), None);
        }
        c.Dispatch(groups[0], groups[1], groups[2]);
        for (s, _) in &b.uav {
            c.CSSetUnorderedAccessViews(*s, 1, Some(&None), None);
        }
        for (s, _) in &b.srv {
            c.CSSetShaderResources(*s, Some(&[None]));
        }
    }
}

/// Copies a [`structured`] buffer back to the CPU.
pub fn read_structured(dx: &Dx, s: &Structured, count: u32) -> Res<Vec<[f32; 3]>> {
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: 12 * count,
        Usage: D3D11_USAGE_STAGING,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        ..Default::default()
    };
    // SAFETY: the mapped pointer is valid for ByteWidth bytes until Unmap.
    unsafe {
        let mut st = None;
        dx.device.CreateBuffer(&desc, None, Some(&mut st))?;
        let st = st.ok_or("staging buffer")?;
        dx.ctx.CopyResource(&st, &s.buf);
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        dx.ctx.Map(&st, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
        let out = std::slice::from_raw_parts(m.pData as *const [f32; 3], count as usize).to_vec();
        dx.ctx.Unmap(&st, 0);
        Ok(out)
    }
}
