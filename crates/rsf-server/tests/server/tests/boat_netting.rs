//! Which of a boat building station's colliders its `EntityFlag_Toggle` leaves active.

use rsf_physics::Vec3;
use rsf_physics::layers::layer;
use rsf_physics::library::{ColliderLibrary, Part, PartShape};

use crate::deployable::boat_netting::{active, umbrellas};

const STATION: u32 = 75_540_915;

/// accept-boats-v3 at 182.4 s: the open umbrella would clip a player put on the station once the boat is finished.
#[test]
fn a_station_opens_its_umbrella_and_netting_only_in_edit_mode() {
    let part = |layer: u8, shape: PartShape| Part { layer, exclude_layers: 0, chain: vec![], shape };
    let mesh = |mesh: u32| PartShape::Mesh { mesh, convex: false };
    let slab = PartShape::Box { center: Vec3::ZERO, size: Vec3::ONE };
    let parts = [
        part(layer::WORLD, mesh(4)),
        part(layer::DEFAULT, slab),
        part(layer::DEFAULT, mesh(5)),
        part(layer::DEFAULT, mesh(6)),
        part(layer::DEFAULT, mesh(7)),
        part(layer::TERRAIN, slab),
    ];
    let left = |editing: bool| {
        let keep = active(&parts, editing);
        parts.iter().map(keep).collect::<Vec<_>>()
    };
    assert_eq!(left(true), [true, true, true, true, false, true], "On: the netting and the open umbrella");
    assert_eq!(left(false), [true, true, true, false, true, false], "off: the closed one");
}

#[test]
#[ignore = "needs out/physics/26139947"]
fn the_library_has_the_open_umbrella_before_the_closed_one() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/physics/26139947/colliders5.bin");
    let library = ColliderLibrary::load(&path).unwrap();
    let [open, closed] = umbrellas(library.prefab(STATION).unwrap()).unwrap().map(|m| {
        let b = library.meshes()[m as usize].local_bounds();
        b.max - b.min
    });
    assert!(open.x > closed.x && open.z > closed.z, "the open canopy is the wider: {open:?} {closed:?}");
}
