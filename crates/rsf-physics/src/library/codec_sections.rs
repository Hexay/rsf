//! `colliders.bin`'s trailing sections after the stages: `IGNR` (terrain-ignore volumes), `PRVB`
//! (Prevent_Building colliders and their monument names), `WRLD` (world-generation colliders,
//! `scene`), `MATL` (PhysicMaterials and each part's), `DSTR` (destroying components, then
//! `World.Seed` per map key: `destroy`), `RERT` (each part's `reroot_level`). Each one is written, even empty, whenever a later one
//! follows, so a reader that predates a section stops cleanly right before it; a reader meeting
//! a section it does not know fails.

use std::collections::HashMap;
use std::io;

use super::actors::{PhysMaterial, WorldPart};
use super::codec::{Reader, bad, put_chain, put_parts, put_str, put_u32, read_chain, read_parts};
use super::destroy::{DestroyKind, Destroyer};
use super::{ColliderLibrary, Part, Trs};
use crate::math::{quat, v3};

const IGNORES: &[u8; 4] = b"IGNR";
const PREVENT: &[u8; 4] = b"PRVB";
const WORLD: &[u8; 4] = b"WRLD";
const MATERIALS: &[u8; 4] = b"MATL";
const DESTROY: &[u8; 4] = b"DSTR";
const REROOT: &[u8; 4] = b"RERT";

#[derive(Default)]
pub(super) struct Sections {
    pub ignores: HashMap<u32, Vec<Part>>,
    pub prevent: HashMap<u32, Vec<(Part, String)>>,
    pub world: Vec<WorldPart>,
    pub materials: Vec<PhysMaterial>,
    pub part_materials: HashMap<u32, Vec<u16>>,
    pub destroyers: HashMap<u32, Vec<Destroyer>>,
    pub seeds: HashMap<u64, u32>,
    pub reroots: HashMap<u32, Vec<u8>>,
}

fn sorted<V>(map: &HashMap<u32, V>) -> Vec<u32> {
    let mut ids: Vec<u32> = map.keys().copied().collect();
    ids.sort_unstable();
    ids
}

pub(super) fn put_list(w: &mut Vec<u8>, list: &[u32]) {
    put_u32(w, list.len() as u32);
    list.iter().for_each(|&i| put_u32(w, i));
}

pub(super) fn read_list(r: &mut Reader) -> io::Result<Vec<u32>> {
    (0..r.u32()?).map(|_| r.u32()).collect()
}

pub(super) fn put_destroy_kind(w: &mut Vec<u8>, kind: DestroyKind, chain: &[Trs]) {
    let (tag, seed, p) = match kind {
        DestroyKind::Random { seed, probability } => (0, seed, probability),
        DestroyKind::NoBuildZone => (1, 0, 0.0),
    };
    put_u32(w, tag);
    put_u32(w, seed);
    put_u32(w, f32::to_bits(p));
    put_chain(w, chain);
}

pub(super) fn read_destroy_kind(r: &mut Reader) -> io::Result<(DestroyKind, Vec<Trs>)> {
    let (tag, seed, p) = (r.u32()?, r.u32()?, f32::from_bits(r.u32()?));
    let kind = match tag {
        0 => DestroyKind::Random { seed, probability: p },
        1 => DestroyKind::NoBuildZone,
        _ => return Err(bad("unknown destroyer kind")),
    };
    Ok((kind, read_chain(r)?))
}

fn put_destroyers(w: &mut Vec<u8>, lib: &ColliderLibrary) {
    w.extend_from_slice(DESTROY);
    put_u32(w, lib.destroyers.len() as u32);
    for id in sorted(&lib.destroyers) {
        put_u32(w, id);
        put_u32(w, lib.destroyers[&id].len() as u32);
        for d in &lib.destroyers[&id] {
            put_destroy_kind(w, d.kind, &d.chain);
            [&d.solids, &d.ignores, &d.prevent].into_iter().for_each(|l| put_list(w, l));
        }
    }
    let mut seeds: Vec<(&u64, &u32)> = lib.seeds.iter().collect();
    seeds.sort_unstable();
    put_u32(w, seeds.len() as u32);
    for (&map, &seed) in seeds {
        put_u32(w, map as u32);
        put_u32(w, (map >> 32) as u32);
        put_u32(w, seed);
    }
}

fn read_destroyers(r: &mut Reader, s: &mut Sections) -> io::Result<()> {
    for _ in 0..r.u32()? {
        let id = r.u32()?;
        let list = (0..r.u32()?)
            .map(|_| {
                let (kind, chain) = read_destroy_kind(r)?;
                Ok(Destroyer { kind, chain, solids: read_list(r)?, ignores: read_list(r)?, prevent: read_list(r)? })
            })
            .collect::<io::Result<Vec<_>>>()?;
        s.destroyers.insert(id, list);
    }
    for _ in 0..r.u32()? {
        let map = u64::from(r.u32()?) | u64::from(r.u32()?) << 32;
        s.seeds.insert(map, r.u32()?);
    }
    Ok(())
}

pub(super) fn encode(w: &mut Vec<u8>, lib: &ColliderLibrary) {
    let reroot = !lib.reroots.is_empty();
    let destroy = !lib.destroyers.is_empty() || !lib.seeds.is_empty() || reroot;
    let materials = !lib.materials.is_empty() || !lib.part_materials.is_empty() || destroy;
    let world = !lib.world.is_empty() || materials;
    let prevent = !lib.prevent.is_empty() || world;
    if !lib.ignores.is_empty() || prevent {
        w.extend_from_slice(IGNORES);
        put_u32(w, lib.ignores.len() as u32);
        for id in sorted(&lib.ignores) {
            put_u32(w, id);
            put_parts(w, &lib.ignores[&id]);
        }
    }
    if prevent {
        w.extend_from_slice(PREVENT);
        put_u32(w, lib.prevent.len() as u32);
        for id in sorted(&lib.prevent) {
            let (parts, names): (Vec<Part>, Vec<&String>) = lib.prevent[&id].iter().map(|(p, n)| (p.clone(), n)).unzip();
            put_u32(w, id);
            put_parts(w, &parts);
            names.into_iter().for_each(|n| put_str(w, n));
        }
    }
    if world {
        w.extend_from_slice(WORLD);
        put_u32(w, lib.world.len() as u32);
        for x in &lib.world {
            put_u32(w, x.map as u32);
            put_u32(w, (x.map >> 32) as u32);
            put_str(w, &x.name);
            let r = &x.root;
            for f in [r.position.x, r.position.y, r.position.z, r.rotation.x, r.rotation.y, r.rotation.z, r.rotation.w, r.scale.x, r.scale.y, r.scale.z] {
                put_u32(w, f.to_bits());
            }
            put_parts(w, std::slice::from_ref(&x.part));
            put_u32(w, u32::from(x.material));
        }
    }
    if materials {
        w.extend_from_slice(MATERIALS);
        put_u32(w, lib.materials.len() as u32);
        for m in &lib.materials {
            m.key().into_iter().for_each(|v| put_u32(w, v));
        }
        put_u32(w, lib.part_materials.len() as u32);
        for id in sorted(&lib.part_materials) {
            put_u32(w, id);
            put_u32(w, lib.part_materials[&id].len() as u32);
            lib.part_materials[&id].iter().for_each(|&m| put_u32(w, u32::from(m)));
        }
    }
    if destroy {
        put_destroyers(w, lib);
    }
    if reroot {
        w.extend_from_slice(REROOT);
        put_u32(w, lib.reroots.len() as u32);
        for id in sorted(&lib.reroots) {
            put_u32(w, id);
            put_u32(w, lib.reroots[&id].len() as u32);
            lib.reroots[&id].iter().for_each(|&l| put_u32(w, u32::from(l)));
        }
    }
}

pub(super) fn decode(r: &mut Reader, meshes: usize) -> io::Result<Sections> {
    let mut s = Sections::default();
    while r.at < r.bytes.len() {
        match r.take(4)? {
            t if t == IGNORES => {
                for _ in 0..r.u32()? {
                    let id = r.u32()?;
                    s.ignores.insert(id, read_parts(r, true, meshes)?);
                }
            }
            t if t == PREVENT => {
                for _ in 0..r.u32()? {
                    let id = r.u32()?;
                    let parts = read_parts(r, true, meshes)?;
                    let named = parts.into_iter().map(|p| Ok((p, r.string()?))).collect::<io::Result<Vec<_>>>()?;
                    s.prevent.insert(id, named);
                }
            }
            t if t == WORLD => {
                for _ in 0..r.u32()? {
                    let map = u64::from(r.u32()?) | u64::from(r.u32()?) << 32;
                    let name = r.string()?;
                    let mut f = [0f32; 10];
                    for v in &mut f {
                        *v = f32::from_bits(r.u32()?);
                    }
                    let root = Trs { position: v3(f[0], f[1], f[2]), rotation: quat(f[3], f[4], f[5], f[6]), scale: v3(f[7], f[8], f[9]) };
                    let part = read_parts(r, true, meshes)?.pop().ok_or_else(|| bad("world entry without a part"))?;
                    s.world.push(WorldPart { map, name, root, part, material: r.u32()? as u16 });
                }
            }
            t if t == MATERIALS => {
                for _ in 0..r.u32()? {
                    let k = [r.u32()?, r.u32()?, r.u32()?, r.u32()?, r.u32()?];
                    s.materials.push(PhysMaterial {
                        static_friction: f32::from_bits(k[0]),
                        dynamic_friction: f32::from_bits(k[1]),
                        bounciness: f32::from_bits(k[2]),
                        friction_combine: k[3] as u8,
                        bounce_combine: k[4] as u8,
                    });
                }
                for _ in 0..r.u32()? {
                    let id = r.u32()?;
                    let list = (0..r.u32()?).map(|_| Ok(r.u32()? as u16)).collect::<io::Result<Vec<_>>>()?;
                    s.part_materials.insert(id, list);
                }
            }
            t if t == DESTROY => read_destroyers(r, &mut s)?,
            t if t == REROOT => {
                for _ in 0..r.u32()? {
                    let id = r.u32()?;
                    let list = (0..r.u32()?).map(|_| Ok(r.u32()? as u8)).collect::<io::Result<Vec<_>>>()?;
                    s.reroots.insert(id, list);
                }
            }
            _ => return Err(bad("unknown trailing section")),
        }
    }
    Ok(s)
}
