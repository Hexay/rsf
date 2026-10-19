use crate::physics::DEFAULT_COLLIDERS;
use rsf_physics::layers::{in_mask, mask};
use rsf_physics::library::ColliderLibrary;

const PREFABS: [(u32, &str); 4] = [
    (4_124_824_587, "stone-ore"),
    (1_254_420_552, "pine_c"),
    (966_676_416, "loot-barrel-1"),
    (3_006_540_952, "hemp-collectable"),
];

/// The aim ray traces `Layers.Client.Melee`; every swing target needs a collider inside it.
#[test]
#[ignore = "needs `task physics:bake` output"]
fn melee_targets_have_colliders_in_the_melee_mask() -> std::io::Result<()> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let lib = ColliderLibrary::load(&root.join(DEFAULT_COLLIDERS))?;
    for (id, name) in PREFABS {
        let layers: Vec<u8> = lib.prefab(id).unwrap_or(&[]).iter().map(|p| p.layer).collect();
        println!("{name}: layers {layers:?}, stages {}", lib.stages(id).len());
        if name != "hemp-collectable" {
            assert!(
                layers.iter().any(|&l| in_mask(mask::CLIENT_MELEE, l)),
                "{name}: no collider in the melee mask ({layers:?})"
            );
        }
    }
    Ok(())
}
