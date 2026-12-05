//! The `.biom` sidecar (`biome_visuals`): magic, the build, the variant meshes, then per prefab
//! its `BiomeVisuals` switches. Every value is a little-endian u32 (f32 by bits, −1 for none).

use std::collections::HashMap;
use std::io;
use std::sync::Arc;

use crate::mesh::TriMesh;
use super::actors::PhysMaterial;
use super::biome_visuals::{BiomeSet, BiomeSwitch, BiomeVariant};
use super::codec::{Reader, bad, put_chain, put_meshes, put_parts, put_str, put_u32, read_chain, read_meshes, read_parts};
use super::codec_sections::{put_list, read_list};

const MAGIC: &[u8; 8] = b"RSFBIO01";
const NONE: u32 = u32::MAX;

fn put_material(w: &mut Vec<u8>, m: Option<PhysMaterial>) {
    put_u32(w, u32::from(m.is_some()));
    if let Some(m) = m {
        m.key().iter().for_each(|&k| put_u32(w, k));
    }
}

fn read_material(r: &mut Reader) -> io::Result<Option<PhysMaterial>> {
    if r.u32()? == 0 {
        return Ok(None);
    }
    let k = [r.u32()?, r.u32()?, r.u32()?, r.u32()?, r.u32()?];
    let combine = |v: u32| u8::try_from(v).map_err(|_| bad("material combine mode out of range"));
    let (friction_combine, bounce_combine) = (combine(k[3])?, combine(k[4])?);
    Ok(Some(PhysMaterial { static_friction: f32::from_bits(k[0]), dynamic_friction: f32::from_bits(k[1]), bounciness: f32::from_bits(k[2]), friction_combine, bounce_combine }))
}

fn put_switch(w: &mut Vec<u8>, s: &BiomeSwitch) {
    put_chain(w, &s.chain);
    put_u32(w, s.fixed.map_or(NONE, |f| f as u32));
    put_u32(w, s.env.len() as u32);
    s.env.iter().for_each(|&(e, b)| [e, b as u32].iter().for_each(|&x| put_u32(w, x)));
    s.by_biome.iter().for_each(|v| put_u32(w, v.map_or(NONE, u32::from)));
    put_u32(w, s.variants.len() as u32);
    for v in &s.variants {
        put_u32(w, u32::from(v.active));
        [&v.solids, &v.ignores, &v.prevent, &v.triggers].iter().for_each(|l| put_list(w, l));
        put_parts(w, &v.parts);
        v.materials.iter().for_each(|&m| put_material(w, m));
    }
}

fn read_switch(r: &mut Reader, meshes: usize) -> io::Result<BiomeSwitch> {
    let chain = read_chain(r)?;
    let fixed = Some(r.u32()?).filter(|&f| f != NONE).map(|f| f as i32);
    let env = (0..r.u32()?).map(|_| Ok((r.u32()?, r.u32()? as i32))).collect::<io::Result<_>>()?;
    let mut by_biome = [None; 4];
    for b in &mut by_biome {
        *b = Some(r.u32()?).filter(|&v| v != NONE).map(|v| v as u8);
    }
    let n = r.u32()? as usize;
    let mut variants = Vec::with_capacity(n);
    for _ in 0..n {
        let active = r.u32()? != 0;
        let (solids, ignores, prevent, triggers) = (read_list(r)?, read_list(r)?, read_list(r)?, read_list(r)?);
        let parts = read_parts(r, true, meshes)?;
        let materials = (0..parts.len()).map(|_| read_material(r)).collect::<io::Result<_>>()?;
        variants.push(BiomeVariant { active, solids, ignores, prevent, triggers, parts, materials });
    }
    if by_biome.iter().flatten().any(|&v| usize::from(v) >= n) {
        return Err(bad("biome variant index out of range"));
    }
    Ok(BiomeSwitch { chain, fixed, env, by_biome, variants })
}

/// `meshes` are the variant meshes, which `set`'s parts index from `set.mesh_base`.
pub(super) fn encode(build: &str, set: &BiomeSet, meshes: &[Arc<TriMesh>]) -> Vec<u8> {
    let mut w = Vec::new();
    w.extend_from_slice(MAGIC);
    put_str(&mut w, build);
    put_meshes(&mut w, meshes);
    let mut ids: Vec<u32> = set.switches.keys().copied().collect();
    ids.sort_unstable();
    put_u32(&mut w, ids.len() as u32);
    let base = set.mesh_base.unwrap_or(0) as i64;
    for id in ids {
        put_u32(&mut w, id);
        let mut switches = BiomeSet { switches: HashMap::from([(id, set.switches[&id].clone())]), ..BiomeSet::default() };
        switches.rebase(-base);
        put_u32(&mut w, switches.switches[&id].len() as u32);
        switches.switches[&id].iter().for_each(|s| put_switch(&mut w, s));
    }
    w
}

/// The sidecar's build, switches and variant meshes (which the switches index from 0).
pub(super) fn decode(bytes: &[u8]) -> io::Result<(String, BiomeSet, Vec<Arc<TriMesh>>)> {
    let mut r = Reader { bytes, at: 0 };
    if r.take(8)? != MAGIC {
        return Err(bad("not a biome sidecar (bad magic)"));
    }
    let build = r.string()?;
    let meshes = read_meshes(&mut r)?;
    let mut set = BiomeSet::default();
    for _ in 0..r.u32()? {
        let id = r.u32()?;
        let switches = (0..r.u32()?).map(|_| read_switch(&mut r, meshes.len())).collect::<io::Result<_>>()?;
        set.switches.insert(id, switches);
    }
    if r.at != r.bytes.len() {
        return Err(bad("trailing bytes after the biome switches"));
    }
    Ok((build, set, meshes))
}
