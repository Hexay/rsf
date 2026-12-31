//! The trigger side lists beside the solid parts: Prevent_Building colliders (monument no-build
//! volumes; every query but `DeployVolume`'s, `QueryTriggerInteraction.Collide`, ignores
//! triggers) and `TerrainCollisionTrigger` volumes. The former's `ColliderInfo.flags` live in the
//! `.cinf` sidecar, their `IgnoreWireCheck` tags in `.iwck`.

use std::collections::HashMap;
use std::io;
use std::path::Path;

use super::codec::{Reader, bad, put_str, put_u32};
use super::{ColliderLibrary, Part, Trs, place};
use crate::math::unity::normalize_on_store;
use crate::math::{Quat, Vec3};
use crate::shape::Collider;

/// What `DeployVolume.CheckFlags` and `WireTool` read beside a Prevent_Building collider.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PreventTag {
    /// `PreventBuildingMonumentTag`'s monument display name ("" for none).
    pub monument: String,
    /// `ColliderInfo.flags` (0 without the component: no flag test then passes, as in vanilla).
    pub flags: i32,
    /// GameObject tag `IgnoreWireCheck` (`WireTool.CanPlayerUseWires` skips it).
    pub ignore_wire_check: bool,
    /// The placement it came with (`world::build::blocked_by_monument`).
    pub placement: u32,
}

/// What the sidecars hold of one Prevent_Building collider ([`PreventTag`]'s fields).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ColliderMarks {
    pub flags: i32,
    pub ignore_wire_check: bool,
}

impl ColliderLibrary {
    /// Prefab `id`'s `TerrainCollisionTrigger` volumes at a placement, as `instantiate` places
    /// colliders (owner 0).
    pub fn instantiate_ignores(&self, id: u32, position: Vec3, rotation: Quat, scale: Vec3, out: &mut Vec<Collider>) {
        let root = Trs { position, rotation: normalize_on_store(rotation), scale };
        for part in self.ignores.get(&id).into_iter().flatten() {
            if let Some(geom) = place::place(&self.meshes, part, &root, None, place::Form::Static) {
                out.push(Collider { geom, layer: part.layer, owner: 0, px: None });
            }
        }
    }

    /// Prefab `id`'s terrain-ignore volumes.
    pub fn ignores(&self, id: u32) -> &[Part] {
        self.ignores.get(&id).map_or(&[], Vec::as_slice)
    }

    pub fn ignore_count(&self) -> usize {
        self.ignores.values().map(Vec::len).sum()
    }

    /// Prefab `id`'s Prevent_Building colliders at a placement (owner 0), each with its tag, as
    /// `instantiate` places colliders.
    pub fn instantiate_prevent(
        &self,
        id: u32,
        position: Vec3,
        rotation: Quat,
        scale: Vec3,
        out: &mut Vec<(Collider, PreventTag)>,
    ) {
        let root = Trs {
            position,
            rotation: normalize_on_store(rotation),
            scale,
        };
        let marks = self.prevent_marks.get(&id).map_or(&[][..], Vec::as_slice);
        for (i, (part, monument)) in self.prevent(id).iter().enumerate() {
            if let Some(geom) = place::place(&self.meshes, part, &root, None, place::Form::Static) {
                let ColliderMarks { flags, ignore_wire_check } = marks.get(i).copied().unwrap_or_default();
                let tag = PreventTag { monument: monument.clone(), flags, ignore_wire_check, placement: 0 };
                out.push((Collider { geom, layer: part.layer, owner: 0, px: None }, tag));
            }
        }
    }

    /// Prefab `id`'s Prevent_Building colliders.
    pub fn prevent(&self, id: u32) -> &[(Part, String)] {
        self.prevent.get(&id).map_or(&[], Vec::as_slice)
    }

    pub fn set_prevent(&mut self, id: u32, parts: Vec<(Part, String)>) {
        self.prevent.insert(id, parts);
    }

    /// Prefab `id`'s marks, one per `prevent` part (fixtures).
    pub fn set_prevent_marks(&mut self, id: u32, marks: Vec<ColliderMarks>) {
        self.prevent_marks.insert(id, marks);
    }

    pub fn prevent_count(&self) -> usize {
        self.prevent.values().map(Vec::len).sum()
    }

    /// Reads the marks' sidecars beside `colliders`; a missing one marks no collider.
    pub(super) fn read_prevent_marks(&mut self, colliders: &Path) -> io::Result<()> {
        for s in &SIDECARS {
            let Ok(bytes) = std::fs::read(colliders.with_extension(s.extension)) else { continue };
            let (build, values) = decode(s.magic, &bytes)?;
            if build != self.build {
                return Err(bad(&format!(".{} sidecar is build {build}, colliders {}", s.extension, self.build)));
            }
            for (id, values) in values {
                if values.len() != self.prevent(id).len() {
                    return Err(bad(&format!(".{} sidecar is another bake's: its Prevent_Building counts differ", s.extension)));
                }
                let marks = self.prevent_marks.entry(id).or_insert_with(|| vec![ColliderMarks::default(); values.len()]);
                marks.iter_mut().zip(values).for_each(|(m, v)| (s.set)(m, v));
            }
        }
        Ok(())
    }

    pub(super) fn write_prevent_marks(&self, colliders: &Path) -> io::Result<()> {
        for s in &SIDECARS {
            let column = |marks: &Vec<ColliderMarks>| marks.iter().map(s.get).collect::<Vec<i32>>();
            let mut values: HashMap<u32, Vec<i32>> = self.prevent_marks.iter().map(|(&id, m)| (id, column(m))).collect();
            values.retain(|_, v| v.iter().any(|&v| v != 0));
            if !values.is_empty() {
                std::fs::write(colliders.with_extension(s.extension), encode(s.magic, &self.build, &values))?;
            }
        }
        Ok(())
    }
}

/// One field of [`ColliderMarks`] in its own file, so that readers from before it still load a bake.
struct Sidecar {
    extension: &'static str,
    magic: &'static [u8; 8],
    get: fn(&ColliderMarks) -> i32,
    set: fn(&mut ColliderMarks, i32),
}

const SIDECARS: [Sidecar; 2] = [
    Sidecar { extension: "cinf", magic: b"RSFCNF01", get: |m| m.flags, set: |m, v| m.flags = v },
    Sidecar {
        extension: "iwck",
        magic: b"RSFIWC01",
        get: |m| i32::from(m.ignore_wire_check),
        set: |m, v| m.ignore_wire_check = v != 0,
    },
];

fn encode(magic: &[u8; 8], build: &str, values: &HashMap<u32, Vec<i32>>) -> Vec<u8> {
    let mut w = magic.to_vec();
    put_str(&mut w, build);
    let mut ids: Vec<u32> = values.keys().copied().collect();
    ids.sort_unstable();
    put_u32(&mut w, ids.len() as u32);
    for id in ids {
        put_u32(&mut w, id);
        put_u32(&mut w, values[&id].len() as u32);
        values[&id].iter().for_each(|&v| put_u32(&mut w, v as u32));
    }
    w
}

/// A sidecar's build and values, one per Prevent_Building collider of a prefab.
fn decode(magic: &[u8; 8], bytes: &[u8]) -> io::Result<(String, HashMap<u32, Vec<i32>>)> {
    let mut r = Reader { bytes, at: 0 };
    if r.take(8)? != magic {
        return Err(bad("not a Prevent_Building sidecar (bad magic)"));
    }
    let build = r.string()?;
    let mut out = HashMap::new();
    for _ in 0..r.u32()? {
        let id = r.u32()?;
        let n = r.u32()?;
        out.insert(id, (0..n).map(|_| Ok(r.u32()? as i32)).collect::<io::Result<Vec<_>>>()?);
    }
    if r.at != r.bytes.len() {
        return Err(bad("trailing bytes after a Prevent_Building sidecar"));
    }
    Ok((build, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidecar_round_trips() -> io::Result<()> {
        let magic = SIDECARS[0].magic;
        let flags = HashMap::from([(7, vec![0, 0x200, 0x20]), (3, vec![-1])]);
        let (build, back) = decode(magic, &encode(magic, "26139947", &flags))?;
        assert_eq!((build.as_str(), back), ("26139947", flags));
        assert!(decode(magic, b"RSFRSC01").is_err());
        Ok(())
    }

    #[test]
    fn each_mark_has_its_own_file() -> io::Result<()> {
        let shape = super::super::PartShape::Sphere { center: Vec3::ZERO, radius: 1.0 };
        let part = Part { layer: 29, exclude_layers: 0, chain: Vec::new(), shape };
        let fresh = || {
            let mut lib = ColliderLibrary::new("26139947".into(), HashMap::new(), Vec::new());
            for id in [3, 7] {
                lib.set_prevent(id, vec![(part.clone(), String::new()); 2]);
            }
            lib
        };
        let mark = |flags, ignore_wire_check| ColliderMarks { flags, ignore_wire_check };
        let mut lib = fresh();
        lib.set_prevent_marks(3, vec![mark(0, true), mark(0x200, false)]);
        lib.set_prevent_marks(7, vec![mark(0, false), mark(0, true)]);
        let dir = std::env::temp_dir().join(format!("rsf-prevent-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("colliders5.bin");
        lib.write_prevent_marks(&path)?;
        let mut back = fresh();
        back.read_prevent_marks(&path)?;
        assert_eq!(back.prevent_marks, lib.prevent_marks);
        std::fs::remove_file(path.with_extension("iwck"))?;
        let mut old = fresh();
        old.read_prevent_marks(&path)?;
        std::fs::remove_dir_all(&dir)?;
        assert_eq!(old.prevent_marks, HashMap::from([(3, vec![mark(0, false), mark(0x200, false)])]));
        Ok(())
    }
}
