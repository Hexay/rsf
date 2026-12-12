//! Which Rust shader variant a captured draw ran: its VS/PS bytecode matched byte for byte
//! against the install's D3D11 programs. The variant's parameter layout then names the captured
//! constant-buffer bytes (Unity strips DXBC reflection, so this is the only name source).

use crate::assets::{self, FullShader, Res};
use rayon::prelude::*;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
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

fn hash(b: &[u8]) -> u64 {
    let mut h = DefaultHasher::new();
    b.hash(&mut h);
    h.finish()
}

/// `draws` (vs, ps bytecode) identified in one pass over every install shader: `loose` first
/// (resources.assets' RRP pass shaders), then the bundles. A PS match decides; the VS layout
/// comes from the same pass when it matches too. Shared programs go to the first shader in
/// that order, as `find` does.
pub fn find_all<'a>(
    res: &'a Resolver<'a>,
    loose: &[FullShader<'_>],
    draws: &[(Vec<u8>, Vec<u8>)],
) -> Vec<Option<Identified>> {
    let mut by_ps: HashMap<u64, Vec<usize>> = HashMap::new();
    for (i, (_, ps)) in draws.iter().enumerate().filter(|(_, d)| !d.1.is_empty()) {
        by_ps.entry(hash(ps)).or_default().push(i);
    }
    let mut ranked: Vec<(usize, Vec<(usize, Identified)>)> = loose
        .iter()
        .enumerate()
        .map(|(r, sh)| (r, in_shader_all(sh, &by_ps, draws).unwrap_or_default()))
        .collect();
    let list = assets::shaders(res);
    ranked.extend(
        list.par_iter()
            .enumerate()
            .map(|(r, (id, index, _))| {
                let hits = assets::read_full(res, *id, *index)
                    .ok()
                    .and_then(|sh| in_shader_all(&sh, &by_ps, draws).ok())
                    .unwrap_or_default();
                (loose.len() + r, hits)
            })
            .collect::<Vec<_>>(),
    );
    ranked.sort_by_key(|(r, _)| *r);
    let mut found: Vec<Option<Identified>> = draws.iter().map(|_| None).collect();
    for (i, id) in ranked.into_iter().flat_map(|(_, hits)| hits) {
        found[i].get_or_insert(id);
    }
    found
}

fn in_shader_all(
    sh: &FullShader<'_>,
    by_ps: &HashMap<u64, Vec<usize>>,
    draws: &[(Vec<u8>, Vec<u8>)],
) -> Res<Vec<(usize, Identified)>> {
    let full = &sh.full;
    let blob = Blob::d3d11(full)?;
    let subs = full
        .path("m_ParsedForm.m_SubShaders")
        .and_then(Value::as_array)
        .unwrap_or_default();
    let mut out: Vec<(usize, Identified)> = Vec::new();
    for (si, sub) in subs.iter().enumerate() {
        let passes = sub
            .get("m_Passes")
            .and_then(Value::as_array)
            .map_or(0, <[_]>::len);
        for pi in 0..passes {
            for sp in sub_programs(full, si, pi, Stage::Fragment) {
                let Some(c) = blob.entry(sp.blob).and_then(dxbc::find_container) else {
                    continue;
                };
                for &i in by_ps.get(&hash(c)).into_iter().flatten() {
                    if draws[i].1 != c || out.iter().any(|(j, _)| *j == i) {
                        continue;
                    }
                    let vs = sub_programs(full, si, pi, Stage::Vertex)
                        .iter()
                        .find_map(|v| {
                            let vc = blob.entry(v.blob).and_then(dxbc::find_container)?;
                            (vc == draws[i].0.as_slice())
                                .then(|| params::variant(full, si, pi, Stage::Vertex, v, &blob).ok())?
                        });
                    let ps = params::variant(full, si, pi, Stage::Fragment, &sp, &blob).ok();
                    out.push((
                        i,
                        Identified {
                            shader: sh.meta.name.clone(),
                            sub: si,
                            pass: pi,
                            vs,
                            ps,
                        },
                    ));
                }
            }
        }
    }
    Ok(out)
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

/// Every register of the layout's matrices and arrays (at most `max` each), in buffer order:
/// a float4x4's four registers are its columns (Unity's D3D11 programs are column-major).
pub fn named_registers(
    layout: &Layout,
    cbuffers: &[(u32, Vec<u8>)],
    max: usize,
) -> Vec<(String, Vec<[f32; 4]>)> {
    let mut out = Vec::new();
    for cb in &layout.cbuffers {
        let Some((_, bytes)) = cbuffers.iter().find(|(s, _)| *s as i32 == cb.slot) else {
            continue;
        };
        for f in cb.fields.iter().filter(|f| f.rows > 1 || f.array > 1) {
            let n = (f.rows.max(1) * f.array.max(1)) as usize;
            let regs = (0..n.min(max))
                .map_while(|r| {
                    let b = bytes.get(f.offset as usize + 16 * r..f.offset as usize + 16 * r + 16)?;
                    Some([0, 1, 2, 3].map(|i| f32::from_le_bytes([b[4 * i], b[4 * i + 1], b[4 * i + 2], b[4 * i + 3]])))
                })
                .collect();
            out.push((f.name.clone(), regs));
        }
    }
    out
}
