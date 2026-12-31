//! Each solid's `sharedMaterial` name as `AssetNameCache.GetNameLower` answers it, in the `.surf` sidecar (older readers
//! ignore it; without it every name is ""). `PhysMaterial`s are interned by value, so they can't name it.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

use super::actors::PhysMaterial;
use super::codec::{Reader, bad, put_str, put_u32};
use super::codec_sections::{put_list, read_list};
use super::{ColliderLibrary, Part, PartShape};

const MAGIC: &[u8; 8] = b"RSFSRF01";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Surfaces {
    /// The first is "", a collider without a PhysicMaterial.
    names: Vec<String>,
    /// Per prefab the name of each part (`ColliderLibrary::prefab`); prefabs with none are left out.
    parts: HashMap<u32, Vec<u32>>,
    /// The same for the solids of each inactive `BiomeVisuals` variant: (prefab, switch, variant).
    variants: HashMap<(u32, u16, u8), Vec<u32>>,
}

impl Surfaces {
    fn intern(&mut self, name: &str) -> u32 {
        if self.names.is_empty() {
            self.names.push(String::new());
        }
        let at = self.names.iter().position(|n| n == name).unwrap_or_else(|| {
            self.names.push(name.to_owned());
            self.names.len() - 1
        });
        at as u32
    }

    fn list(&mut self, names: &[String]) -> Option<Vec<u32>> {
        let any = names.iter().any(|n| !n.is_empty());
        any.then(|| names.iter().map(|n| self.intern(n)).collect())
    }

    pub fn insert(&mut self, id: u32, names: &[String]) {
        if let Some(list) = self.list(names) {
            self.parts.insert(id, list);
        }
    }

    pub(super) fn insert_variant(&mut self, id: u32, switch: u16, variant: u8, names: &[String]) {
        if let Some(list) = self.list(names) {
            self.variants.insert((id, switch, variant), list);
        }
    }

    pub(super) fn remove_part(&mut self, id: u32, part: usize) {
        if let Some(v) = self.parts.get_mut(&id).filter(|v| part < v.len()) {
            v.remove(part);
        }
    }

    pub fn name(&self, index: u32) -> &str {
        self.names.get(index as usize).map_or("", String::as_str)
    }

    pub fn names(&self) -> &[String] {
        &self.names
    }

    pub(super) fn is_empty(&self) -> bool {
        self.parts.is_empty() && self.variants.is_empty()
    }
}

impl ColliderLibrary {
    pub fn surfaces(&self) -> &Surfaces {
        &self.surfaces
    }

    pub fn surfaces_mut(&mut self) -> &mut Surfaces {
        &mut self.surfaces
    }

    /// The name index of each of prefab `id`'s parts.
    pub fn part_surfaces(&self, id: u32) -> Vec<u32> {
        let parts = self.prefab(id).map_or(0, <[_]>::len);
        padded(self.surfaces.parts.get(&id), parts)
    }

    /// The name index of each of `variant_parts(id, added)`.
    pub fn variant_surfaces(&self, id: u32, added: &[(u16, u8)]) -> Vec<u32> {
        let of = |&(s, v): &(u16, u8)| padded(self.surfaces.variants.get(&(id, s, v)), self.variant_parts(id, &[(s, v)]).len());
        added.iter().flat_map(of).collect()
    }

    pub fn surfaces_path(colliders: &Path) -> PathBuf {
        colliders.with_extension("surf")
    }

    /// FNV-1a over every prefab's and every biome variant's parts in order (layer, excludes, chain, shape, material
    /// values), a mesh by kind only: which part lists the names index.
    pub fn parts_hash(&self) -> u64 {
        let mut h = Fnv(0xcbf2_9ce4_8422_2325);
        for (&id, parts) in sorted(&self.prefabs) {
            h.eat([id, parts.len() as u32]);
            parts.iter().enumerate().for_each(|(i, p)| h.part(p, self.part_material(id, i)));
        }
        for (&id, switches) in sorted(&self.biomes.switches) {
            for v in switches.iter().flat_map(|s| &s.variants) {
                h.eat([id, v.parts.len() as u32]);
                v.parts.iter().zip(&v.materials).for_each(|(p, m)| h.part(p, *m));
            }
        }
        h.0
    }

    /// The names in `bytes`, unless they were baked for other parts.
    pub(super) fn adopt_surfaces(&mut self, bytes: &[u8]) -> Result<(), String> {
        let (build, hash, surfaces) = decode(bytes).map_err(|e| e.to_string())?;
        let own = self.parts_hash();
        if build != self.build || hash != own {
            return Err(format!("made for build {build}, parts {hash:016x}; the colliders are build {}, parts {own:016x}", self.build));
        }
        self.surfaces = surfaces;
        Ok(())
    }

    /// How many colliders have a name and how many have none, the biome variants' included.
    pub fn surface_counts(&self) -> (usize, usize) {
        let s = &self.surfaces;
        let named = s.parts.values().chain(s.variants.values()).flatten().filter(|&&n| n != 0).count();
        let variants = self.biomes.switches.values().flatten().flat_map(|s| &s.variants).map(|v| v.parts.len());
        (named, self.prefabs.values().map(Vec::len).chain(variants).sum::<usize>() - named)
    }
}

struct Fnv(u64);

impl Fnv {
    fn eat(&mut self, words: impl IntoIterator<Item = u32>) {
        words.into_iter().flat_map(u32::to_le_bytes).for_each(|b| self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    }

    fn part(&mut self, p: &Part, material: Option<PhysMaterial>) {
        self.eat([u32::from(p.layer), p.exclude_layers as u32, p.chain.len() as u32]);
        for t in &p.chain {
            let (a, q, s) = (t.position, t.rotation, t.scale);
            self.eat([a.x, a.y, a.z, q.x, q.y, q.z, q.w, s.x, s.y, s.z].map(f32::to_bits));
        }
        match &p.shape {
            PartShape::Mesh { convex, .. } => self.eat([u32::from(*convex)]),
            other => self.eat(format!("{other:?}").bytes().map(u32::from)),
        }
        self.eat(material.into_iter().flat_map(|m| m.key()));
    }
}

fn padded(names: Option<&Vec<u32>>, len: usize) -> Vec<u32> {
    (0..len).map(|i| names.and_then(|v| v.get(i)).copied().unwrap_or(0)).collect()
}

fn sorted<K: Ord, V>(map: &HashMap<K, V>) -> Vec<(&K, &V)> {
    let mut list: Vec<_> = map.iter().collect();
    list.sort_unstable_by(|a, b| a.0.cmp(b.0));
    list
}

pub(super) fn encode(lib: &ColliderLibrary) -> Vec<u8> {
    let (mut w, s, hash) = (MAGIC.to_vec(), &lib.surfaces, lib.parts_hash());
    put_str(&mut w, &lib.build);
    put_u32(&mut w, hash as u32);
    put_u32(&mut w, (hash >> 32) as u32);
    put_u32(&mut w, s.names.len() as u32);
    s.names.iter().for_each(|n| put_str(&mut w, n));
    put_u32(&mut w, s.parts.len() as u32);
    for (&id, list) in sorted(&s.parts) {
        put_u32(&mut w, id);
        put_list(&mut w, list);
    }
    put_u32(&mut w, s.variants.len() as u32);
    for (&(id, switch, variant), list) in sorted(&s.variants) {
        [id, u32::from(switch), u32::from(variant)].into_iter().for_each(|x| put_u32(&mut w, x));
        put_list(&mut w, list);
    }
    w
}

fn decode(bytes: &[u8]) -> io::Result<(String, u64, Surfaces)> {
    let mut r = Reader { bytes, at: 0 };
    if r.take(8)? != MAGIC {
        return Err(bad("not a surface-name sidecar (bad magic)"));
    }
    let build = r.string()?;
    let hash = u64::from(r.u32()?) | u64::from(r.u32()?) << 32;
    let names = (0..r.u32()?).map(|_| r.string()).collect::<io::Result<_>>()?;
    let parts = (0..r.u32()?).map(|_| Ok((r.u32()?, read_list(&mut r)?))).collect::<io::Result<_>>()?;
    let variants = (0..r.u32()?).map(|_| Ok(((r.u32()?, r.u32()? as u16, r.u32()? as u8), read_list(&mut r)?))).collect::<io::Result<_>>()?;
    if r.at != r.bytes.len() {
        return Err(bad("trailing bytes after the surface names"));
    }
    Ok((build, hash, Surfaces { names, parts, variants }))
}

#[cfg(test)]
mod tests {
    use super::super::biome_visuals::{BiomeSet, BiomeSwitch, BiomeVariant};
    use super::*;

    fn part(layer: u8) -> Part {
        Part { layer, exclude_layers: 0, chain: Vec::new(), shape: PartShape::Mesh { mesh: 0, convex: false } }
    }

    fn library(layer: u8, prefabs: &[(u32, usize)]) -> ColliderLibrary {
        ColliderLibrary::new("b".into(), prefabs.iter().map(|&(id, n)| (id, vec![part(layer); n])).collect(), Vec::new())
    }

    /// Prefab 7 with one part and an inactive variant (0, 1) of `n` solids.
    fn with_variant(n: usize) -> ColliderLibrary {
        let mut lib = library(0, &[(7, 1)]);
        let inactive = BiomeVariant { parts: vec![part(0); n], materials: vec![None; n], ..Default::default() };
        let switch = BiomeSwitch { variants: vec![BiomeVariant::default(), inactive], ..Default::default() };
        lib.adopt_biomes(BiomeSet { switches: [(7, vec![switch])].into(), ..Default::default() }, Vec::new());
        lib
    }

    #[test]
    fn names_go_only_to_the_parts_they_were_baked_for() {
        let mut lib = library(0, &[(7, 2), (8, 1), (9, 2)]);
        lib.surfaces.insert(7, &["".into(), "rock".into()]);
        lib.surfaces.insert(8, &["".into()]);
        lib.surfaces.insert(9, &["rock".into(), "wood".into()]);
        let bytes = encode(&lib);
        let mut same = library(0, &[(7, 2), (8, 1), (9, 2)]);
        assert_eq!(same.adopt_surfaces(&bytes), Ok(()));
        assert_eq!(same.part_surfaces(9).into_iter().map(|i| same.surfaces.name(i)).collect::<Vec<_>>(), ["rock", "wood"]);
        assert_eq!((same.part_surfaces(8), same.surface_counts()), (vec![0], (3, 2)));
        for mut other in [library(1, &[(7, 2), (8, 1), (9, 2)]), library(0, &[(7, 2), (8, 2), (9, 2)])] {
            assert!(other.adopt_surfaces(&bytes).is_err());
            assert!(other.surfaces.is_empty());
        }
    }

    #[test]
    fn a_woken_biome_variants_solids_have_names() {
        let mut lib = with_variant(2);
        lib.surfaces.insert_variant(7, 0, 1, &["".into(), "rock".into()]);
        let bytes = encode(&lib);
        let mut same = with_variant(2);
        assert_eq!(same.adopt_surfaces(&bytes), Ok(()));
        assert_eq!(same.variant_surfaces(7, &[(0, 1)]).into_iter().map(|i| same.surfaces.name(i)).collect::<Vec<_>>(), ["", "rock"]);
        assert_eq!((same.part_surfaces(7), same.surface_counts()), (vec![0], (1, 2)));
        assert!(with_variant(3).adopt_surfaces(&bytes).is_err());
    }
}
