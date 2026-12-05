//! The bake's dumped-pose attachments (door poses, bones, reactive targets, door sweeps, cranes),
//! paired to the baked parts by `RawPart::key`.

use std::collections::HashMap;
use std::io;

use super::bake_io::{BakeInput, BakeReport};
use super::walk::Level;
use super::{ColliderLibrary, DoorGroups, Part};

type Keys = HashMap<u32, Vec<(Vec<Level>, u8)>>;

/// Attaches every dump `input` names to `lib`'s parts (`doors` gain their poses).
pub(super) fn attach(input: &BakeInput, lib: &mut ColliderLibrary, mut doors: HashMap<u32, DoorGroups>, keys: &Keys, report: &mut BakeReport) -> io::Result<()> {
    let prefabs: &HashMap<u32, Vec<Part>> = &lib.prefabs;
    if let Some(text) = &input.door_poses {
        (report.door_poses, report.door_pairs) = super::door_poses::attach(&mut doors, prefabs, keys, text)?;
    }
    lib.doors = doors;
    if let Some(text) = &input.bones {
        let (bones, pairs) = super::part_bones::attach(prefabs, keys, text)?;
        (report.bones, report.bone_pairs) = (bones.len(), pairs);
        lib.bones = bones;
    }
    if let Some(text) = &input.target_poses {
        let (targets, pairs) = super::target_poses::attach(prefabs, keys, text)?;
        (report.targets, report.target_pairs) = (targets.len(), pairs);
        lib.targets = targets;
    }
    if let Some(text) = &input.door_sweeps {
        let (sweeps, pairs) = super::door_sweeps::attach(prefabs, keys, text)?;
        (report.sweeps, report.sweep_pairs) = (sweeps.len(), pairs);
        lib.sweeps = sweeps;
    }
    if let Some(text) = &input.crane_poses {
        let (cranes, pairs) = super::crane_poses::attach(prefabs, keys, text)?;
        (report.cranes, report.crane_pairs) = (cranes.len(), pairs);
        lib.cranes = cranes;
    }
    Ok(())
}
