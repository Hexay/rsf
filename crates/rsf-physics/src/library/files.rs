//! A library on disk: `colliders5.bin` (`codec`) and its sidecars, `.bv4` (`mesh::bv4`),
//! `.trig` and `.wvis` (`codec_triggers`), `.biom` (`codec_biome`), `.root` (`roots`), `.door` and `.dorl` (`door_groups`), `.bone`
//! (`part_bones`), `.targ` (`target_poses`), `.dswp` (`door_sweeps`), `.crn` (`crane_poses`) and `.cinf` (`prevent`).

use std::io;
use std::path::{Path, PathBuf};

use super::{ColliderLibrary, codec, codec_biome, codec_triggers, crane_poses, creation_order, door_groups, door_sweeps, part_bones, prevent, roots, target_poses};

impl ColliderLibrary {
    /// Also attaches PhysX's cooked mesh trees from the `.bv4` sidecar beside it when present
    /// (without it mesh sweeps keep the index-order fallback), and the `.trig` sidecar's
    /// triggers (none without it).
    pub fn load(path: &Path) -> io::Result<ColliderLibrary> {
        let mut lib = codec::decode(&std::fs::read(path)?)?;
        // before the .bv4: its trees index the variant meshes too
        if let Ok(bytes) = std::fs::read(Self::biomes_path(path)) {
            let (build, biomes, meshes) = codec_biome::decode(&bytes)?;
            if build != lib.build {
                return Err(codec::bad(&format!("biome sidecar is build {build}, colliders {}", lib.build)));
            }
            lib.adopt_biomes(biomes, meshes);
        }
        let bv4 = Self::bv4_path(path);
        if let Ok(mapped) = crate::mesh::bv4_map::Mapped::open(&bv4) {
            let (attached, cooked) = mapped.attach(&lib.meshes).map_err(io::Error::other)?;
            if attached < cooked {
                eprintln!(
                    "warning: {}: {attached} of {cooked} cooked mesh trees match their mesh ({} meshes): stale sidecar? rebake with `task physics:bv4`",
                    bv4.display(),
                    lib.meshes.len()
                );
            }
        }
        if let Ok(bytes) = std::fs::read(Self::triggers_path(path)) {
            let (build, triggers) = codec_triggers::decode(&bytes)?;
            if build != lib.build {
                return Err(codec::bad(&format!("triggers sidecar is build {build}, colliders {}", lib.build)));
            }
            lib.triggers = triggers;
        }
        if let Ok(bytes) = std::fs::read(Self::water_ignores_path(path)) {
            let (build, water) = codec_triggers::decode(&bytes)?;
            if build != lib.build {
                return Err(codec::bad(&format!("water-ignore sidecar is build {build}, colliders {}", lib.build)));
            }
            lib.water = water;
        }
        if let Ok(bytes) = std::fs::read(Self::creation_path(path)) {
            let (build, creation) = creation_order::decode(&bytes)?;
            if build != lib.build {
                return Err(codec::bad(&format!("creation-order sidecar is build {build}, colliders {}", lib.build)));
            }
            lib.creation = creation;
        }
        if let Ok(bytes) = std::fs::read(Self::roots_path(path)) {
            let (build, scales) = roots::decode(&bytes)?;
            if build != lib.build {
                return Err(codec::bad(&format!("root-scale sidecar is build {build}, colliders {}", lib.build)));
            }
            lib.root_scales = scales;
        }
        if let Ok(bytes) = std::fs::read(Self::prevent_flags_path(path)) {
            let (build, flags) = prevent::decode(&bytes)?;
            if build != lib.build {
                return Err(codec::bad(&format!("ColliderInfo sidecar is build {build}, colliders {}", lib.build)));
            }
            if flags.iter().any(|(id, f)| f.len() != lib.prevent(*id).len()) {
                return Err(codec::bad("ColliderInfo sidecar is another bake's: its Prevent_Building counts differ"));
            }
            lib.prevent_flags = flags;
        }
        for (sidecar, loaded) in [(Self::doors_path(path), false), (Self::doors_loaded_path(path), true)] {
            let Ok(bytes) = std::fs::read(&sidecar) else { continue };
            let (build, doors, unknown) = door_groups::decode(&bytes)?;
            if build != lib.build {
                return Err(codec::bad(&format!("door-group sidecar is build {build}, colliders {}", lib.build)));
            }
            if unknown > 0 {
                eprintln!("warning: {}: skipped {unknown} door poses of states this binary doesn't know (merge master)", sidecar.display());
            }
            if loaded {
                door_groups::merge_loaded(&mut lib.doors, doors);
            } else {
                lib.doors = doors;
            }
        }
        if let Ok(bytes) = std::fs::read(Self::bones_path(path)) {
            let (build, bones) = part_bones::decode(&bytes)?;
            if build != lib.build {
                return Err(codec::bad(&format!("bone sidecar is build {build}, colliders {}", lib.build)));
            }
            lib.bones = bones;
        }
        if let Ok(bytes) = std::fs::read(Self::targets_path(path)) {
            let (build, targets) = target_poses::decode(&bytes)?;
            if build != lib.build {
                return Err(codec::bad(&format!("target sidecar is build {build}, colliders {}", lib.build)));
            }
            lib.targets = targets;
        }
        if let Ok(bytes) = std::fs::read(Self::sweeps_path(path)) {
            let (build, sweeps) = door_sweeps::decode(&bytes)?;
            if build != lib.build {
                return Err(codec::bad(&format!("door sweep sidecar is build {build}, colliders {}", lib.build)));
            }
            lib.sweeps = sweeps;
        }
        if let Ok(bytes) = std::fs::read(Self::cranes_path(path)) {
            let (build, cranes) = crane_poses::decode(&bytes)?;
            if build != lib.build {
                return Err(codec::bad(&format!("crane sidecar is build {build}, colliders {}", lib.build)));
            }
            lib.cranes = cranes;
        }
        Ok(lib)
    }

    /// The `BiomeVisuals` sidecar beside a `colliders5.bin`.
    pub fn biomes_path(colliders: &Path) -> PathBuf {
        colliders.with_extension("biom")
    }

    pub fn bv4_path(colliders: &Path) -> PathBuf {
        colliders.with_extension("bv4")
    }

    /// The trigger sidecar beside a `colliders5.bin`.
    pub fn triggers_path(colliders: &Path) -> PathBuf {
        colliders.with_extension("trig")
    }

    /// Writes the `.trig` sidecar too when the library has triggers.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, codec::encode(self))?;
        if self.trigger_count() > 0 {
            std::fs::write(Self::triggers_path(path), codec_triggers::encode(&self.build, &self.triggers))?;
        }
        if self.water_ignore_count() > 0 {
            std::fs::write(Self::water_ignores_path(path), codec_triggers::encode(&self.build, &self.water))?;
        }
        if !self.creation.is_empty() {
            std::fs::write(Self::creation_path(path), creation_order::encode(&self.build, &self.creation))?;
        }
        if !self.biomes.switches.is_empty() {
            let meshes = if self.biomes.mesh_base.is_some() { &self.meshes[self.own_mesh_count()..] } else { &self.biomes.pending[..] };
            std::fs::write(Self::biomes_path(path), codec_biome::encode(&self.build, &self.biomes, meshes))?;
        }
        if !self.root_scales.is_empty() {
            std::fs::write(Self::roots_path(path), roots::encode(&self.build, &self.root_scales))?;
        }
        if !self.prevent_flags.is_empty() {
            std::fs::write(Self::prevent_flags_path(path), prevent::encode(&self.build, &self.prevent_flags))?;
        }
        if !self.doors.is_empty() {
            std::fs::write(Self::doors_path(path), door_groups::encode(&self.build, &self.doors))?;
        }
        match door_groups::encode_loaded(&self.build, &self.doors) {
            Some(bytes) => std::fs::write(Self::doors_loaded_path(path), bytes)?,
            None => drop(std::fs::remove_file(Self::doors_loaded_path(path))),
        }
        if !self.bones.is_empty() {
            std::fs::write(Self::bones_path(path), part_bones::encode(&self.build, &self.bones))?;
        }
        if !self.targets.is_empty() {
            std::fs::write(Self::targets_path(path), target_poses::encode(&self.build, &self.targets))?;
        }
        if !self.sweeps.is_empty() {
            std::fs::write(Self::sweeps_path(path), door_sweeps::encode(&self.build, &self.sweeps))?;
        }
        if !self.cranes.is_empty() {
            std::fs::write(Self::cranes_path(path), crane_poses::encode(&self.build, &self.cranes))?;
        }
        Ok(())
    }
}
