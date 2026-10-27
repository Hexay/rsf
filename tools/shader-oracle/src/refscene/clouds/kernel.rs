//! Vanilla compute kernels from the client install: a ComputeShader's kernels with their DXBC,
//! constant-buffer layouts (names and offsets from the asset, Unity strips DXBC reflection) and
//! resource bind points, dispatched with globals looked up by name.

use crate::assets::Res;
use crate::d3d::compute::{self, ComputeBind};
use crate::d3d::device::Dx;
use crate::d3d::resources::{constant_buffer, texture_sampler};
use crate::values;
use rsf_assets::object::{self, Value};
use rsf_assets::shader::params::{CBuffer, Field, ParamType};
use rsf_assets::typed::TextureSettings;
use rsf_assets::{Resolver, dxbc};
use std::collections::HashMap;
use windows::Win32::Graphics::Direct3D11::{ID3D11ShaderResourceView, ID3D11UnorderedAccessView};

pub(crate) const CLASS_COMPUTE: i32 = 72;

/// A resource slot: name, register, and (textures) the paired sampler register.
pub struct Slot {
    pub name: String,
    pub reg: u32,
    pub sampler: i32,
}

pub struct Kernel {
    pub name: String,
    pub code: Vec<u8>,
    pub cbuffers: Vec<(u32, CBuffer)>,
    pub textures: Vec<Slot>,
    pub in_buffers: Vec<Slot>,
    pub out: Vec<Slot>,
    pub group: [u32; 3],
}

fn int(v: &Value<'_>, k: &str) -> i64 {
    v.get(k).and_then(Value::as_i64).unwrap_or(0)
}

fn name(v: &Value<'_>) -> String {
    v.get("name").and_then(Value::as_str).unwrap_or("").to_string()
}

fn ty(t: i64) -> ParamType {
    match t {
        1 => ParamType::Int,
        2 => ParamType::Bool,
        5 => ParamType::UInt,
        _ => ParamType::Float,
    }
}

pub(crate) fn cbuffer(v: &Value<'_>) -> CBuffer {
    let fields = v
        .get("params")
        .and_then(Value::as_array)
        .unwrap_or_default()
        .iter()
        .map(|p| Field {
            name: name(p),
            offset: int(p, "offset") as u32,
            rows: int(p, "rowCount").max(1) as u32,
            cols: int(p, "colCount").max(1) as u32,
            array: int(p, "arraySize") as u32,
            ty: ty(int(p, "type")),
        })
        .collect();
    CBuffer {
        name: name(v),
        slot: -1,
        size: int(v, "byteSize") as u32,
        fields,
    }
}

pub(crate) fn slots(v: Option<&Value<'_>>) -> Vec<Slot> {
    v.and_then(Value::as_array)
        .unwrap_or_default()
        .iter()
        .map(|s| Slot {
            name: name(s),
            reg: int(s, "bindPoint") as u32,
            sampler: int(s, "samplerBindPoint") as i32,
        })
        .collect()
}

/// Every kernel of the ComputeShader named `shader` (first D3D11 variant).
pub fn load(res: &Resolver<'_>, shader: &str) -> Res<Vec<Kernel>> {
    for id in res.ids() {
        let Ok(s) = res.section(id) else { continue };
        for o in s.sf.objects.iter().filter(|o| o.class_id == CLASS_COMPUTE) {
            let Ok(full) = object::read(&s.data, &s.sf, o) else {
                continue;
            };
            if full.get("m_Name").and_then(Value::as_str) != Some(shader) {
                continue;
            }
            let var = full
                .get("variants")
                .and_then(Value::as_array)
                .and_then(|a| a.first())
                .ok_or("compute shader without variants")?;
            let layouts: Vec<CBuffer> = var
                .get("constantBuffers")
                .and_then(Value::as_array)
                .unwrap_or_default()
                .iter()
                .map(cbuffer)
                .collect();
            let mut out = Vec::new();
            for k in var.get("kernels").and_then(Value::as_array).unwrap_or_default() {
                let uv = k
                    .get("uniqueVariants")
                    .and_then(Value::as_array)
                    .and_then(|a| a.first())
                    .ok_or("kernel without variants")?;
                let code = uv
                    .get("code")
                    .and_then(Value::as_bytes)
                    .and_then(dxbc::find_container)
                    .ok_or("kernel without DXBC")?;
                // Kernels share buffer names ("$Globals") with different layouts: cbVariantIndices
                // picks each bound buffer's layout.
                let picks: Vec<usize> = uv
                    .get("cbVariantIndices")
                    .and_then(Value::as_array)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|x| x.as_i64().map(|x| x as usize))
                    .collect();
                let cbuffers = slots(uv.get("cbs"))
                    .into_iter()
                    .enumerate()
                    .filter_map(|(i, s)| {
                        let l = match picks.get(i) {
                            Some(&p) => layouts.get(p)?,
                            None => layouts.iter().find(|c| c.name == s.name)?,
                        };
                        Some((s.reg, l.clone()))
                    })
                    .collect();
                let g: Vec<u32> = uv
                    .get("threadGroupSize")
                    .and_then(Value::as_array)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|x| x.as_i64().map(|x| x as u32))
                    .collect();
                out.push(Kernel {
                    name: name(k),
                    code: code.to_vec(),
                    cbuffers,
                    textures: slots(uv.get("textures")),
                    in_buffers: slots(uv.get("inBuffers")),
                    out: slots(uv.get("outBuffers")),
                    group: [0, 1, 2].map(|i| g.get(i).copied().unwrap_or(1).max(1)),
                });
            }
            return Ok(out);
        }
    }
    Err(format!("no ComputeShader {shader:?} in the client bundles").into())
}

/// What a dispatch reads and writes, by resource name.
pub struct Io<'a> {
    pub globals: values::Globals<'a>,
    pub srv: &'a HashMap<&'static str, (ID3D11ShaderResourceView, TextureSettings)>,
    pub uav: &'a HashMap<&'static str, ID3D11UnorderedAccessView>,
}

/// Runs `k` over `threads` (x, y, z) invocations.
pub fn run(dx: &Dx, k: &Kernel, io: &Io<'_>, threads: [u32; 3]) -> Res<()> {
    let cs = compute::program(dx, &k.code)?;
    let mut b = ComputeBind::default();
    for (reg, cb) in &k.cbuffers {
        let bytes = values::fill_globals(cb, io.globals);
        b.cb.push((*reg, constant_buffer(&dx.device, &bytes)?));
    }
    for s in k.textures.iter().chain(&k.in_buffers) {
        let (view, settings) =
            io.srv.get(s.name.as_str()).cloned().ok_or(format!("{}: no input {}", k.name, s.name))?;
        b.srv.push((s.reg, view));
        if s.sampler >= 0 {
            b.smp.push((s.sampler as u32, texture_sampler(&dx.device, &settings)?));
        }
    }
    for s in &k.out {
        let v = io.uav.get(s.name.as_str()).cloned().ok_or(format!("{}: no output {}", k.name, s.name))?;
        b.uav.push((s.reg, v));
    }
    let groups = [0, 1, 2].map(|i| threads[i].div_ceil(k.group[i]));
    compute::dispatch(dx, &cs, &b, groups);
    Ok(())
}
