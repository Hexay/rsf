//! Identification results per captured bytecode, kept across decodes in
//! `out/state/<build>/gputap-ident.json`: a pass re-captures the same programs, so only bytecode
//! no earlier decode saw scans the install. Keyed by the install's build id (the scan's input);
//! a different install starts the cache over. A miss stays a miss (null) for that install.
//! Bump `VERSION` when `index::identify` or `Ident` change what they produce.

use super::decode::fnv64;
use super::index::Ident;
use crate::assets::Res;
use rsf_assets::shader::params::{CBuffer, Field, ParamType};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Serialize, Deserialize)]
struct CachedField {
    name: String,
    offset: u32,
    rows: u32,
    cols: u32,
    array: u32,
    ty: i64,
}

#[derive(Serialize, Deserialize)]
struct CachedCb {
    slot: u32,
    name: String,
    layout_slot: i32,
    size: u32,
    fields: Vec<CachedField>,
}

#[derive(Serialize, Deserialize)]
struct CachedIdent {
    shader: String,
    pass: String,
    keywords: Vec<String>,
    compute: bool,
    cbuffers: Vec<CachedCb>,
    textures: Vec<(u32, String)>,
    props: Vec<String>,
}

#[derive(Serialize, Deserialize, Default)]
struct File {
    install_build: String,
    idents: BTreeMap<String, Option<CachedIdent>>,
}

const VERSION: u32 = 1;

const TYPES: [(ParamType, i64); 6] = [
    (ParamType::Float, 0),
    (ParamType::Int, 1),
    (ParamType::Bool, 2),
    (ParamType::Half, 3),
    (ParamType::Short, 4),
    (ParamType::UInt, 5),
];

fn ty_code(t: ParamType) -> i64 {
    match t {
        ParamType::Other(n) => 1000 + n,
        t => TYPES.iter().find(|(k, _)| *k == t).map_or(-1, |(_, c)| *c),
    }
}

fn ty_of(c: i64) -> ParamType {
    TYPES.iter().find(|(_, k)| *k == c).map_or(ParamType::Other(c - 1000), |(t, _)| *t)
}

impl CachedIdent {
    fn of(i: &Ident) -> Self {
        let mut props: Vec<String> = i.props.iter().cloned().collect();
        props.sort();
        Self {
            shader: i.shader.clone(),
            pass: i.pass.clone(),
            keywords: i.keywords.clone(),
            compute: i.compute,
            cbuffers: i
                .cbuffers
                .iter()
                .map(|(slot, c)| CachedCb {
                    slot: *slot,
                    name: c.name.clone(),
                    layout_slot: c.slot,
                    size: c.size,
                    fields: c
                        .fields
                        .iter()
                        .map(|f| CachedField {
                            name: f.name.clone(),
                            offset: f.offset,
                            rows: f.rows,
                            cols: f.cols,
                            array: f.array,
                            ty: ty_code(f.ty),
                        })
                        .collect(),
                })
                .collect(),
            textures: i.textures.clone(),
            props,
        }
    }

    fn ident(&self) -> Ident {
        Ident {
            shader: self.shader.clone(),
            pass: self.pass.clone(),
            keywords: self.keywords.clone(),
            compute: self.compute,
            cbuffers: self
                .cbuffers
                .iter()
                .map(|c| {
                    let fields = c
                        .fields
                        .iter()
                        .map(|f| Field {
                            name: f.name.clone(),
                            offset: f.offset,
                            rows: f.rows,
                            cols: f.cols,
                            array: f.array,
                            ty: ty_of(f.ty),
                        })
                        .collect();
                    (c.slot, CBuffer { name: c.name.clone(), slot: c.layout_slot, size: c.size, fields })
                })
                .collect(),
            textures: self.textures.clone(),
            props: Arc::new(self.props.iter().cloned().collect::<HashSet<_>>()),
        }
    }
}

fn key(code: &[u8]) -> String {
    format!("{}-{}", fnv64(code), code.len())
}

/// `out/state/<build>/gputap-ident.json` for a raw capture dir `out/state/<build>/<label>/gputap-raw/<scene>`.
pub fn path_for(raw: &Path) -> Option<PathBuf> {
    Some(raw.parent()?.parent()?.parent()?.join("gputap-ident.json"))
}

/// Identifies `codes`, scanning the install only for bytecode the cache at `path` lacks.
pub fn identify(codes: &[Vec<u8>], path: Option<&Path>) -> Res<Vec<Option<Ident>>> {
    let install = format!("{}/v{VERSION}", rsf_assets::install::client_build().unwrap_or_default());
    let mut file: File = path
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .filter(|f: &File| f.install_build == install)
        .unwrap_or_else(|| File { install_build: install.clone(), ..File::default() });
    let keys: Vec<String> = codes.iter().map(|c| key(c)).collect();
    let missing: Vec<usize> = (0..codes.len()).filter(|&i| !file.idents.contains_key(&keys[i])).collect();
    println!("gputap: {} programs cached, {} to identify", codes.len() - missing.len(), missing.len());
    if !missing.is_empty() {
        let subset: Vec<Vec<u8>> = missing.iter().map(|&i| codes[i].clone()).collect();
        for (&i, id) in missing.iter().zip(super::index::identify(&subset)?) {
            file.idents.insert(keys[i].clone(), id.as_ref().map(CachedIdent::of));
        }
        if let Some(p) = path {
            let tmp = p.with_extension("json.tmp");
            std::fs::write(&tmp, serde_json::to_vec(&file)?)?;
            std::fs::rename(&tmp, p)?;
        }
    }
    Ok(keys.iter().map(|k| file.idents.get(k).and_then(|c| c.as_ref().map(CachedIdent::ident))).collect())
}
