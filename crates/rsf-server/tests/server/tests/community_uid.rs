//! `ServerMgr.CreateImportantEntities` on a save without its `CommunityEntity`, with plugins on: the entity takes the
//! counter's next id, and so do the restarts after it.

use std::path::PathBuf;

use super::deck_drops::{boot, one_scene};
use super::harness::Harness;
use crate::entity::{NetIds, NetIndex, Networkable};
use crate::math::Vec3;

const BOX: &str = "assets/prefabs/deployable/woodenbox/woodbox_deployed.prefab";

fn community(h: &mut Harness) -> Option<u64> {
    crate::plugins::find_community(h.sim.world_mut()).map(|id| id.0)
}

/// Saved, and loaded by a server with plugins on. Its host fails to start: the ids don't depend on it.
fn restart(h: Harness, n: u32) -> Harness {
    let tmp = |what: &str| -> PathBuf { std::env::temp_dir().join(format!("rsf-community-{n}-{}.{what}", std::process::id())) };
    let (file, dir) = (tmp("sav"), tmp("plugins"));
    std::fs::write(&file, crate::persist::write::to_bytes(h.sim.world()).0).unwrap();
    drop(h);
    let mut h = boot(|c| {
        c.save = Some(file.clone());
        c.plugins.host = dir.join("no-host");
        c.plugins.dir = Some(dir);
    });
    std::fs::remove_file(&file).unwrap();
    crate::determinism::start::install_free(h.sim.world_mut());
    h
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_community_entity_made_again_takes_the_next_uid() {
    let _lock = one_scene();
    let mut h = boot(|_| {});
    let w = h.sim.world_mut();
    let prefab = w.resource::<crate::truth::Prefabs>().id_of(BOX).unwrap();
    crate::entity::spawn::create_entity(w, prefab, Vec3::new(0.0, 50.0, 0.0), Vec3::ZERO).unwrap();
    let saved = w.resource::<NetIndex>().0.keys().map(|id| id.0).max().unwrap();
    let mut h = restart(h, 0);
    let made = community(&mut h).expect("CreateImportantEntities");
    assert!(made > saved && made < NetIds::ASIDE, "{made}, the save's highest {saved}");
    for n in 1..3 {
        h = restart(h, n);
        assert_eq!(community(&mut h), Some(made), "the save's");
        let w = h.sim.world_mut();
        let held: std::collections::HashSet<u64> = w.query::<&Networkable>().iter(w).map(|n| n.id.0).collect();
        let next = w.resource_mut::<NetIds>().take().0;
        assert!(next > made && next < NetIds::ASIDE && !held.contains(&next), "{next} after {made}");
    }
}
