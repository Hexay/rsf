//! D3D11 resources for a draw: buffers, texture views from scene images, the shared sampler,
//! and render-target readback.

use crate::assets::Res;
use crate::scene::{Image, ImageKind, Target};
use rsf_assets::typed::TextureSettings;
use rsf_assets::upload::GpuFormat;
use windows::Win32::Graphics::Direct3D::{
    D3D11_SRV_DIMENSION_TEXTURE2D, D3D11_SRV_DIMENSION_TEXTURE2DARRAY,
    D3D11_SRV_DIMENSION_TEXTURECUBE,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;

pub fn dxgi_format(f: GpuFormat, srgb: bool) -> DXGI_FORMAT {
    match (f, srgb) {
        (GpuFormat::Bc1, false) => DXGI_FORMAT_BC1_UNORM,
        (GpuFormat::Bc1, true) => DXGI_FORMAT_BC1_UNORM_SRGB,
        (GpuFormat::Bc3, false) => DXGI_FORMAT_BC3_UNORM,
        (GpuFormat::Bc3, true) => DXGI_FORMAT_BC3_UNORM_SRGB,
        (GpuFormat::Bc4, _) => DXGI_FORMAT_BC4_UNORM,
        (GpuFormat::Bc5, _) => DXGI_FORMAT_BC5_UNORM,
        (GpuFormat::Bc6h, _) => DXGI_FORMAT_BC6H_UF16,
        (GpuFormat::Bc7, false) => DXGI_FORMAT_BC7_UNORM,
        (GpuFormat::Bc7, true) => DXGI_FORMAT_BC7_UNORM_SRGB,
        (GpuFormat::Rgba8, false) => DXGI_FORMAT_R8G8B8A8_UNORM,
        (GpuFormat::Rgba8, true) => DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
        (GpuFormat::R8, _) => DXGI_FORMAT_R8_UNORM,
        (GpuFormat::Rg8, _) => DXGI_FORMAT_R8G8_UNORM,
        (GpuFormat::R16f, _) => DXGI_FORMAT_R16_FLOAT,
        (GpuFormat::Rg16f, _) => DXGI_FORMAT_R16G16_FLOAT,
        (GpuFormat::Rgba16f, _) => DXGI_FORMAT_R16G16B16A16_FLOAT,
        (GpuFormat::R32f, _) => DXGI_FORMAT_R32_FLOAT,
        (GpuFormat::Rg32f, _) => DXGI_FORMAT_R32G32_FLOAT,
        (GpuFormat::Rgba32f, _) => DXGI_FORMAT_R32G32B32A32_FLOAT,
    }
}

pub fn buffer(d: &ID3D11Device, bytes: &[u8], bind: D3D11_BIND_FLAG) -> Res<ID3D11Buffer> {
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: bytes.len().next_multiple_of(16) as u32,
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: bind.0 as u32,
        ..Default::default()
    };
    let mut padded = bytes.to_vec();
    padded.resize(desc.ByteWidth as usize, 0);
    let init = D3D11_SUBRESOURCE_DATA {
        pSysMem: padded.as_ptr() as *const _,
        ..Default::default()
    };
    let mut b = None;
    // SAFETY: `init` points at `padded`, which lives through the call.
    unsafe { d.CreateBuffer(&desc, Some(&init), Some(&mut b))? };
    Ok(b.ok_or("buffer")?)
}

pub fn constant_buffer(d: &ID3D11Device, bytes: &[u8]) -> Res<ID3D11Buffer> {
    let mut b = bytes.to_vec();
    if b.is_empty() {
        b.resize(16, 0);
    }
    buffer(d, &b, D3D11_BIND_CONSTANT_BUFFER)
}

fn volume_view(d: &ID3D11Device, img: &Image) -> Res<ID3D11ShaderResourceView> {
    let (_, _, pitch, rows) = img.level(0);
    let slice = pitch * rows;
    if img.data.len() < (slice * img.layers) as usize {
        return Err(format!("{}: short image data", img.name).into());
    }
    let desc = D3D11_TEXTURE3D_DESC {
        Width: img.width,
        Height: img.height,
        Depth: img.layers,
        MipLevels: 1,
        Format: dxgi_format(img.format, img.srgb),
        Usage: D3D11_USAGE_IMMUTABLE,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        ..Default::default()
    };
    let init = D3D11_SUBRESOURCE_DATA {
        pSysMem: img.data.as_ptr() as *const _,
        SysMemPitch: pitch,
        SysMemSlicePitch: slice,
    };
    // SAFETY: `init` points into `img.data` (length checked above).
    unsafe {
        let mut t = None;
        d.CreateTexture3D(&desc, Some(&init), Some(&mut t))?;
        let mut v = None;
        d.CreateShaderResourceView(&t.ok_or("texture")?, None, Some(&mut v))?;
        Ok(v.ok_or("texture view")?)
    }
}

pub fn texture_view(d: &ID3D11Device, img: &Image) -> Res<ID3D11ShaderResourceView> {
    if img.kind == ImageKind::Volume {
        return volume_view(d, img);
    }
    let format = dxgi_format(img.format, img.srgb);
    let mips = img.mips.max(1);
    let desc = D3D11_TEXTURE2D_DESC {
        Width: img.width,
        Height: img.height,
        MipLevels: mips,
        ArraySize: img.layers,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_IMMUTABLE,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        MiscFlags: if img.kind == ImageKind::Cube {
            D3D11_RESOURCE_MISC_TEXTURECUBE.0 as u32
        } else {
            0
        },
        ..Default::default()
    };
    let chain = img.chain_bytes();
    if img.data.len() < chain * img.layers as usize {
        return Err(format!("{}: short image data", img.name).into());
    }
    // Subresource order is layer-major, mips within a layer: the same order as `data`.
    let mut init = Vec::new();
    for l in 0..img.layers as usize {
        let mut at = l * chain;
        for m in 0..mips {
            let (_, _, pitch, rows) = img.level(m);
            init.push(D3D11_SUBRESOURCE_DATA {
                pSysMem: img.data[at..].as_ptr() as *const _,
                SysMemPitch: pitch,
                SysMemSlicePitch: pitch * rows,
            });
            at += (pitch * rows) as usize;
        }
    }
    let mut srv_desc = D3D11_SHADER_RESOURCE_VIEW_DESC {
        Format: format,
        ..Default::default()
    };
    match img.kind {
        ImageKind::D2 => {
            srv_desc.ViewDimension = D3D11_SRV_DIMENSION_TEXTURE2D;
            srv_desc.Anonymous.Texture2D = D3D11_TEX2D_SRV {
                MostDetailedMip: 0,
                MipLevels: mips,
            };
        }
        ImageKind::Cube => {
            srv_desc.ViewDimension = D3D11_SRV_DIMENSION_TEXTURECUBE;
            srv_desc.Anonymous.TextureCube = D3D11_TEXCUBE_SRV {
                MostDetailedMip: 0,
                MipLevels: mips,
            };
        }
        ImageKind::Array => {
            srv_desc.ViewDimension = D3D11_SRV_DIMENSION_TEXTURE2DARRAY;
            srv_desc.Anonymous.Texture2DArray = D3D11_TEX2D_ARRAY_SRV {
                MostDetailedMip: 0,
                MipLevels: mips,
                FirstArraySlice: 0,
                ArraySize: img.layers,
            };
        }
        ImageKind::Volume => unreachable!("volume_view"),
    }
    // SAFETY: `init` entries point into `img.data` (length checked above).
    unsafe {
        let mut t = None;
        d.CreateTexture2D(&desc, Some(init.as_ptr()), Some(&mut t))?;
        let t = t.ok_or("texture")?;
        let mut v = None;
        d.CreateShaderResourceView(&t, Some(&srv_desc), Some(&mut v))?;
        Ok(v.ok_or("texture view")?)
    }
}

/// Wrap, top mip only. Point: texel values reach the maths unfiltered. `bilinear` for meshes,
/// where two rasterisers' UVs differ in the last bits and a point sample would flip texels.
pub fn sampler(d: &ID3D11Device, bilinear: bool) -> Res<ID3D11SamplerState> {
    let desc = D3D11_SAMPLER_DESC {
        Filter: if bilinear { D3D11_FILTER_MIN_MAG_LINEAR_MIP_POINT } else { D3D11_FILTER_MIN_MAG_MIP_POINT },
        AddressU: D3D11_TEXTURE_ADDRESS_WRAP,
        AddressV: D3D11_TEXTURE_ADDRESS_WRAP,
        AddressW: D3D11_TEXTURE_ADDRESS_WRAP,
        MaxAnisotropy: 1,
        ComparisonFunc: D3D11_COMPARISON_NEVER,
        MinLOD: 0.0,
        MaxLOD: 0.0,
        ..Default::default()
    };
    let mut s = None;
    // SAFETY: plain create call.
    unsafe { d.CreateSamplerState(&desc, Some(&mut s))? };
    Ok(s.ok_or("sampler")?)
}

/// A texture's own sampler (Unity `GLTextureSettings`): filter, anisotropy, wrap per axis.
pub fn texture_sampler(d: &ID3D11Device, s: &TextureSettings) -> Res<ID3D11SamplerState> {
    let wrap = |w: i32| match w {
        1 => D3D11_TEXTURE_ADDRESS_CLAMP,
        2 => D3D11_TEXTURE_ADDRESS_MIRROR,
        3 => D3D11_TEXTURE_ADDRESS_MIRROR_ONCE,
        _ => D3D11_TEXTURE_ADDRESS_WRAP,
    };
    let filter = match (s.filter_mode, s.aniso) {
        (0, _) => D3D11_FILTER_MIN_MAG_MIP_POINT,
        (_, a) if a > 1 => D3D11_FILTER_ANISOTROPIC,
        (1, _) => D3D11_FILTER_MIN_MAG_LINEAR_MIP_POINT,
        _ => D3D11_FILTER_MIN_MAG_MIP_LINEAR,
    };
    let desc = D3D11_SAMPLER_DESC {
        Filter: filter,
        AddressU: wrap(s.wrap_u),
        AddressV: wrap(s.wrap_v),
        AddressW: wrap(s.wrap_w),
        MipLODBias: s.mip_bias,
        MaxAnisotropy: s.aniso.clamp(1, 16) as u32,
        ComparisonFunc: D3D11_COMPARISON_NEVER,
        MinLOD: 0.0,
        MaxLOD: f32::MAX,
        ..Default::default()
    };
    let mut out = None;
    // SAFETY: plain create call.
    unsafe { d.CreateSamplerState(&desc, Some(&mut out))? };
    Ok(out.ok_or("sampler")?)
}

pub fn readback(
    d: &ID3D11Device,
    c: &ID3D11DeviceContext,
    t: &ID3D11Texture2D,
    width: u32,
    height: u32,
) -> Res<Target> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_STAGING,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        ..Default::default()
    };
    // SAFETY: the mapped pointer is valid for RowPitch * height bytes until Unmap.
    unsafe {
        let mut s = None;
        d.CreateTexture2D(&desc, None, Some(&mut s))?;
        let s = s.ok_or("staging texture")?;
        c.CopyResource(&s, t);
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        c.Map(&s, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
        let mut pixels = Vec::with_capacity((width * height) as usize);
        for y in 0..height as usize {
            let row = std::slice::from_raw_parts(
                (m.pData as *const u8).add(y * m.RowPitch as usize) as *const [f32; 4],
                width as usize,
            );
            pixels.extend_from_slice(row);
        }
        c.Unmap(&s, 0);
        Ok(Target {
            width,
            height,
            pixels,
        })
    }
}
