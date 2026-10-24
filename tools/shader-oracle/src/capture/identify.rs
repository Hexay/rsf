//! Which Rust shader variant a captured draw ran: its VS/PS bytecode matched byte for byte
//! against the install's D3D11 programs. The variant's parameter layout then names the captured
//! constant-buffer bytes (Unity strips DXBC reflection, so this is the only name source).

use crate::assets::{self, FullShader, Res};
use rsf_assets::dxbc;
use rsf_assets::shader::params::{self, Layout};
use rsf_assets::shader::program::{Blob, Stage, sub_programs};
use rsf_assets::{Resolver, SectionId, Value};

pub struct Identified {
    pub shader: String,
    pub sub: usize,
    pub pass: usize,
    pub vs: Option<Layout>,
    pub ps: Option<Layout>,
}

fn in_shader(sh: &FullShader<'_>, vs: &[u8], ps: &[u8]) -> Res<Option<Identified>> {
    let full = &sh.full;
    let blob = Blob::d3d11(full)?;
    let subs = full
        .path("m_ParsedForm.m_SubShaders")
        .and_then(Value::as_array)
        .unwrap_or_default();
    for (si, sub) in subs.iter().enumerate() {
        let passes = sub
            .get("m_Passes")
            .and_then(Value::as_array)
            .map_or(0, <[_]>::len);
        for pi in 0..passes {
            let find = |stage: Stage, code: &[u8]| -> Option<Layout> {
                sub_programs(full, si, pi, stage).iter().find_map(|sp| {
                    let c = blob.entry(sp.blob).and_then(dxbc::find_container)?;
                    (c == code).then(|| params::variant(full, si, pi, stage, sp, &blob).ok())?
                })
            };
            let (v, p) = (find(Stage::Vertex, vs), find(Stage::Fragment, ps));
            if v.is_some() || p.is_some() {
                return Ok(Some(Identified {
                    shader: sh.meta.name.clone(),
                    sub: si,
                    pass: pi,
                    vs: v,
                    ps: p,
                }));
            }
        }
    }
    Ok(None)
}

/// Searches `only` (a material's shader) when given, else every shader whose name contains
/// `filter` (all when empty; slow: every shader's programs are read).
pub fn find<'a>(
    res: &'a Resolver<'a>,
    only: Option<FullShader<'a>>,
    filter: &str,
    vs: &[u8],
    ps: &[u8],
) -> Res<Option<Identified>> {
    if let Some(sh) = only {
        return in_shader(&sh, vs, ps);
    }
    let candidates: Vec<(SectionId, usize)> = assets::shaders(res)
        .into_iter()
        .filter(|(_, _, m)| m.name.contains(filter))
        .map(|(id, i, _)| (id, i))
        .collect();
    for (id, i) in candidates {
        let sh = assets::read_full(res, id, i)?;
        if let Some(hit) = in_shader(&sh, vs, ps)? {
            return Ok(Some(hit));
        }
    }
    Ok(None)
}

/// Every named field of a layout's constant buffers as 4-float values read from the captured
/// bytes (matrices/arrays: first row/element only, flagged by `[0]`); components beyond the
/// field's width are NaN, so the inputs diff ignores them.
pub fn named_values(layout: &Layout, cbuffers: &[(u32, Vec<u8>)]) -> Vec<(String, [f32; 4])> {
    let mut out = Vec::new();
    for cb in &layout.cbuffers {
        let Some((_, bytes)) = cbuffers.iter().find(|(s, _)| *s as i32 == cb.slot) else {
            continue;
        };
        for f in &cb.fields {
            let at = f.offset as usize;
            let n = f.cols.min(4) as usize;
            let mut v = [f32::NAN; 4];
            for (c, x) in v.iter_mut().enumerate().take(n) {
                if let Some(b) = bytes.get(at + 4 * c..at + 4 * c + 4) {
                    *x = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                }
            }
            let tag = if f.rows > 1 || f.array > 1 { "[0]" } else { "" };
            out.push((format!("{}{tag}", f.name), v));
        }
    }
    out
}
