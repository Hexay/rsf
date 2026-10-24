//! Captured fixed-function state (RenderDoc's enum names, see rdc_draw.py) -> D3D11 descriptors.

use super::model::{Depth, Raster};
use crate::assets::Res;
use serde_json::Value;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;

pub fn compare(name: &str) -> D3D11_COMPARISON_FUNC {
    match name {
        "Never" | "AlwaysFalse" => D3D11_COMPARISON_NEVER,
        "Less" => D3D11_COMPARISON_LESS,
        "Equal" => D3D11_COMPARISON_EQUAL,
        "LessEqual" => D3D11_COMPARISON_LESS_EQUAL,
        "Greater" => D3D11_COMPARISON_GREATER,
        "NotEqual" => D3D11_COMPARISON_NOT_EQUAL,
        "GreaterEqual" => D3D11_COMPARISON_GREATER_EQUAL,
        _ => D3D11_COMPARISON_ALWAYS,
    }
}

pub fn topology(name: &str) -> Res<D3D_PRIMITIVE_TOPOLOGY> {
    Ok(match name {
        "TriangleList" => D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
        "TriangleStrip" => D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
        "LineList" => D3D11_PRIMITIVE_TOPOLOGY_LINELIST,
        "PointList" => D3D11_PRIMITIVE_TOPOLOGY_POINTLIST,
        other => return Err(format!("topology {other} not supported").into()),
    })
}

pub fn raster(r: &Raster) -> D3D11_RASTERIZER_DESC {
    D3D11_RASTERIZER_DESC {
        FillMode: if r.fill == "Wireframe" {
            D3D11_FILL_WIREFRAME
        } else {
            D3D11_FILL_SOLID
        },
        CullMode: match r.cull.as_str() {
            "Front" => D3D11_CULL_FRONT,
            "Back" => D3D11_CULL_BACK,
            _ => D3D11_CULL_NONE,
        },
        FrontCounterClockwise: r.front_ccw.into(),
        DepthClipEnable: true.into(),
        ..Default::default()
    }
}

pub fn depth(d: &Depth) -> D3D11_DEPTH_STENCIL_DESC {
    D3D11_DEPTH_STENCIL_DESC {
        DepthEnable: d.enable.into(),
        DepthWriteMask: if d.write {
            D3D11_DEPTH_WRITE_MASK_ALL
        } else {
            D3D11_DEPTH_WRITE_MASK_ZERO
        },
        DepthFunc: compare(&d.func),
        ..Default::default()
    }
}

fn str_at<'a>(v: &'a Value, path: &[&str]) -> &'a str {
    path.iter().fold(v, |v, k| &v[*k]).as_str().unwrap_or("")
}

fn factor(name: &str) -> D3D11_BLEND {
    match name {
        "Zero" => D3D11_BLEND_ZERO,
        "SrcCol" => D3D11_BLEND_SRC_COLOR,
        "InvSrcCol" => D3D11_BLEND_INV_SRC_COLOR,
        "DstCol" => D3D11_BLEND_DEST_COLOR,
        "InvDstCol" => D3D11_BLEND_INV_DEST_COLOR,
        "SrcAlpha" => D3D11_BLEND_SRC_ALPHA,
        "InvSrcAlpha" => D3D11_BLEND_INV_SRC_ALPHA,
        "DstAlpha" => D3D11_BLEND_DEST_ALPHA,
        "InvDstAlpha" => D3D11_BLEND_INV_DEST_ALPHA,
        "FactorRGB" | "FactorAlpha" => D3D11_BLEND_BLEND_FACTOR,
        "InvFactorRGB" | "InvFactorAlpha" => D3D11_BLEND_INV_BLEND_FACTOR,
        "SrcAlphaSat" => D3D11_BLEND_SRC_ALPHA_SAT,
        _ => D3D11_BLEND_ONE,
    }
}

fn op(name: &str) -> D3D11_BLEND_OP {
    match name {
        "Subtract" => D3D11_BLEND_OP_SUBTRACT,
        "ReversedSubtract" => D3D11_BLEND_OP_REV_SUBTRACT,
        "Minimum" => D3D11_BLEND_OP_MIN,
        "Maximum" => D3D11_BLEND_OP_MAX,
        _ => D3D11_BLEND_OP_ADD,
    }
}

pub fn blend(targets: &[Value]) -> D3D11_BLEND_DESC {
    let mut desc = D3D11_BLEND_DESC {
        IndependentBlendEnable: true.into(),
        ..Default::default()
    };
    for (i, b) in targets.iter().take(8).enumerate() {
        desc.RenderTarget[i] = D3D11_RENDER_TARGET_BLEND_DESC {
            BlendEnable: b["enabled"].as_bool().unwrap_or(false).into(),
            SrcBlend: factor(str_at(b, &["colorBlend", "source"])),
            DestBlend: factor(str_at(b, &["colorBlend", "destination"])),
            BlendOp: op(str_at(b, &["colorBlend", "operation"])),
            SrcBlendAlpha: factor(str_at(b, &["alphaBlend", "source"])),
            DestBlendAlpha: factor(str_at(b, &["alphaBlend", "destination"])),
            BlendOpAlpha: op(str_at(b, &["alphaBlend", "operation"])),
            RenderTargetWriteMask: b["writeMask"].as_u64().unwrap_or(15) as u8,
        };
    }
    desc
}

fn address(name: &str) -> D3D11_TEXTURE_ADDRESS_MODE {
    match name {
        "Mirror" => D3D11_TEXTURE_ADDRESS_MIRROR,
        "MirrorOnce" => D3D11_TEXTURE_ADDRESS_MIRROR_ONCE,
        "ClampEdge" => D3D11_TEXTURE_ADDRESS_CLAMP,
        "ClampBorder" => D3D11_TEXTURE_ADDRESS_BORDER,
        _ => D3D11_TEXTURE_ADDRESS_WRAP,
    }
}

/// RenderDoc's SamplerDescriptor (as rdcutil.todict wrote it).
pub fn sampler(s: &Value) -> D3D11_SAMPLER_DESC {
    let f = &s["filter"];
    let linear = |k: &str| u32::from(f[k].as_str() == Some("Linear"));
    let aniso = ["minify", "magnify", "mip"]
        .iter()
        .any(|k| f[*k].as_str() == Some("Anisotropic"));
    let cmp = if f["filter"].as_str() == Some("Comparison") {
        0x80
    } else {
        0
    };
    let bits = if aniso {
        0x55
    } else {
        (linear("minify") << 4) | (linear("magnify") << 2) | linear("mip")
    };
    let num = |k: &str, d: f64| s[k].as_f64().unwrap_or(d) as f32;
    let border = s["borderColorValue"]["floatValue"]
        .as_array()
        .map_or([0.0; 4], |a| {
            [0, 1, 2, 3].map(|i| a.get(i).and_then(Value::as_f64).unwrap_or(0.0) as f32)
        });
    D3D11_SAMPLER_DESC {
        Filter: D3D11_FILTER((bits | cmp) as i32),
        AddressU: address(str_at(s, &["addressU"])),
        AddressV: address(str_at(s, &["addressV"])),
        AddressW: address(str_at(s, &["addressW"])),
        MipLODBias: num("mipBias", 0.0),
        MaxAnisotropy: (num("maxAnisotropy", 1.0) as u32).clamp(1, 16),
        ComparisonFunc: compare(str_at(s, &["compareFunction"])),
        BorderColor: border,
        MinLOD: num("minLOD", 0.0),
        MaxLOD: num("maxLOD", f64::from(f32::MAX)),
    }
}
