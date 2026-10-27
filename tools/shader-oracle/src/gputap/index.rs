//! Which install program each captured bytecode is, for every stage: graphics programs matched
//! byte for byte against every Shader's pass stages (resources.assets' RRP shaders first, then the
//! bundles, first match wins as in `capture::identify`), compute kernels against every
//! ComputeShader's unique variants. The match carries the variant's constant-buffer layouts and
//! texture slots, the only name source (Unity strips DXBC reflection).

use crate::assets::{self, FullShader, Res};
use crate::refscene::clouds::kernel;
use rayon::prelude::*;
use rsf_assets::object::{self, Value};
use rsf_assets::shader::params::{self, CBuffer};
use rsf_assets::shader::program::{Blob, Stage, sub_programs};
use rsf_assets::{Resolver, dxbc};
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

#[derive(Clone)]
pub struct Ident {
    pub shader: String,
    pub pass: String,
    pub keywords: Vec<String>,
    pub compute: bool,
    pub cbuffers: Vec<(u32, CBuffer)>,
    /// `(t register, property name)`.
    pub textures: Vec<(u32, String)>,
    /// Properties the shader declares (material-owned names; the rest are globals or builtins).
    pub props: Arc<HashSet<String>>,
}

fn hash(b: &[u8]) -> u64 {
    let mut h = DefaultHasher::new();
    b.hash(&mut h);
    h.finish()
}

struct Codes<'c> {
    codes: &'c [Vec<u8>],
    by_hash: HashMap<u64, Vec<usize>>,
}

impl<'c> Codes<'c> {
    fn new(codes: &'c [Vec<u8>]) -> Self {
        let mut by_hash: HashMap<u64, Vec<usize>> = HashMap::new();
        for (i, c) in codes.iter().enumerate().filter(|(_, c)| !c.is_empty()) {
            by_hash.entry(hash(c)).or_default().push(i);
        }
        Self { codes, by_hash }
    }

    fn matches<'s>(&'s self, code: &'s [u8]) -> impl Iterator<Item = usize> + 's {
        self.by_hash
            .get(&hash(code))
            .into_iter()
            .flatten()
            .copied()
            .filter(move |&i| self.codes[i] == code)
    }
}

const STAGES: [Stage; 5] = [Stage::Vertex, Stage::Fragment, Stage::Hull, Stage::Domain, Stage::Geometry];

fn in_shader(sh: &FullShader<'_>, codes: &Codes<'_>) -> Vec<(usize, Ident)> {
    let full = &sh.full;
    let Ok(blob) = Blob::d3d11(full) else {
        return Vec::new();
    };
    let props: Arc<HashSet<String>> = Arc::new(sh.meta.props.iter().map(|p| p.name.clone()).collect());
    let subs = full
        .path("m_ParsedForm.m_SubShaders")
        .and_then(Value::as_array)
        .unwrap_or_default();
    let mut out: Vec<(usize, Ident)> = Vec::new();
    for (si, sub) in subs.iter().enumerate() {
        let passes = sub.get("m_Passes").and_then(Value::as_array).map_or(0, <[_]>::len);
        for pi in 0..passes {
            let pass = sh
                .meta
                .sub_shaders
                .get(si)
                .and_then(|s| s.passes.get(pi))
                .map(|p| p.name.clone())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| format!("sub{si}.pass{pi}"));
            for stage in STAGES {
                for sp in sub_programs(full, si, pi, stage) {
                    let Some(c) = blob.entry(sp.blob).and_then(dxbc::find_container) else {
                        continue;
                    };
                    for i in codes.matches(c) {
                        if out.iter().any(|(j, _)| *j == i) {
                            continue;
                        }
                        let Ok(l) = params::variant(full, si, pi, stage, &sp, &blob) else {
                            continue;
                        };
                        let cbuffers = l
                            .cbuffers
                            .iter()
                            .filter(|c| c.slot >= 0)
                            .map(|c| (c.slot as u32, c.clone()))
                            .collect();
                        let textures = l
                            .textures
                            .iter()
                            .filter(|t| t.slot >= 0)
                            .map(|t| (t.slot as u32, t.name.clone()))
                            .collect();
                        out.push((
                            i,
                            Ident {
                                shader: sh.meta.name.clone(),
                                pass: pass.clone(),
                                keywords: sp.keywords.clone(),
                                compute: false,
                                cbuffers,
                                textures,
                                props: props.clone(),
                            },
                        ));
                    }
                }
            }
        }
    }
    out
}

fn string(v: Option<&Value<'_>>) -> String {
    v.and_then(Value::as_str).unwrap_or_default().to_string()
}

fn array<'v, 'a>(v: Option<&'v Value<'a>>) -> &'v [Value<'a>] {
    v.and_then(Value::as_array).unwrap_or_default()
}

/// Every kernel variant of one ComputeShader whose code was captured.
fn in_compute(full: &Value<'_>, codes: &Codes<'_>) -> Vec<(usize, Ident)> {
    let name = string(full.get("m_Name"));
    let mut out = Vec::new();
    for var in array(full.get("variants")) {
        let layouts: Vec<CBuffer> = array(var.get("constantBuffers")).iter().map(kernel::cbuffer).collect();
        for k in array(var.get("kernels")) {
            let kname = string(k.get("name"));
            for (ui, uv) in array(k.get("uniqueVariants")).iter().enumerate() {
                let Some(code) = uv.get("code").and_then(Value::as_bytes).and_then(dxbc::find_container) else {
                    continue;
                };
                let hits: Vec<usize> = codes.matches(code).collect();
                if hits.is_empty() {
                    continue;
                }
                let picks: Vec<usize> = array(uv.get("cbVariantIndices"))
                    .iter()
                    .filter_map(|x| x.as_i64().map(|x| x as usize))
                    .collect();
                let cbuffers = kernel::slots(uv.get("cbs"))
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
                let textures = kernel::slots(uv.get("textures"))
                    .into_iter()
                    .chain(kernel::slots(uv.get("inBuffers")))
                    .map(|s| (s.reg, s.name))
                    .collect();
                let keywords = array(k.get("variantIndices"))
                    .iter()
                    .filter(|e| e.get("second").and_then(Value::as_i64) == Some(ui as i64))
                    .flat_map(|e| string(e.get("first")).split_whitespace().map(str::to_string).collect::<Vec<_>>())
                    .collect();
                let id = Ident {
                    shader: name.clone(),
                    pass: kname.clone(),
                    keywords,
                    compute: true,
                    cbuffers,
                    textures,
                    props: Arc::default(),
                };
                out.extend(hits.into_iter().map(|i| (i, id.clone())));
            }
        }
    }
    out
}

/// Identifies every captured bytecode in one pass over the install.
pub fn identify(codes: &[Vec<u8>]) -> Res<Vec<Option<Ident>>> {
    let codes = Codes::new(codes);
    let lib = assets::open()?;
    let res = Resolver::new(&lib);
    let data = assets::resources_assets()?;
    let loose = assets::loose_all(&res, &data)?;
    let mut ranked: Vec<(usize, Vec<(usize, Ident)>)> =
        loose.iter().enumerate().map(|(r, sh)| (r, in_shader(sh, &codes))).collect();
    let list = assets::shaders(&res);
    ranked.extend(
        list.par_iter()
            .enumerate()
            .map(|(r, (id, index, _))| {
                let hits = assets::read_full(&res, *id, *index)
                    .map(|sh| in_shader(&sh, &codes))
                    .unwrap_or_default();
                (loose.len() + r, hits)
            })
            .collect::<Vec<_>>(),
    );
    let ids: Vec<_> = res.ids().collect();
    let base = loose.len() + list.len();
    ranked.extend(
        ids.par_iter()
            .enumerate()
            .map(|(r, id)| {
                let mut hits = Vec::new();
                if let Ok(s) = res.section(*id) {
                    for o in s.sf.objects.iter().filter(|o| o.class_id == kernel::CLASS_COMPUTE) {
                        if let Ok(full) = object::read(&s.data, &s.sf, o) {
                            hits.extend(in_compute(&full, &codes));
                        }
                    }
                }
                (base + r, hits)
            })
            .collect::<Vec<_>>(),
    );
    ranked.sort_by_key(|(r, _)| *r);
    let mut found: Vec<Option<Ident>> = codes.codes.iter().map(|_| None).collect();
    for (i, id) in ranked.into_iter().flat_map(|(_, hits)| hits) {
        found[i].get_or_insert(id);
    }
    Ok(found)
}
