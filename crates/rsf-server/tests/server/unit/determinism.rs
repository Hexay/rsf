use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_server::determinism::*;

#[test]
fn parses_and_reverses_the_first_spawns() {
    let c = Canary::parse("archetypes=5, entities=4,uidbase=1000").unwrap();
    assert_eq!(c, Canary { archetypes: 5, resources: 0, entities: 4, uidbase: 1000 });
    assert!(Canary::parse("bogus=1").is_err());
    let mut w = World::new();
    pad(&mut w, Canary { entities: 300, resources: 2, ..c });
    let ids: Vec<u32> = (0..3).map(|_| w.spawn_empty().id().index_u32()).collect();
    assert!(ids.windows(2).all(|p| p[0] > p[1]), "{ids:?}");
}

#[test]
fn lockstep_sets_det_clocks() {
    let mut cfg = crate::ServerConfig::new("x.map");
    assert!(lockstep_defaults(&mut cfg).is_none());
    cfg.determ.set("rsf.lockstep", "0.03125").unwrap();
    let l = lockstep_defaults(&mut cfg).unwrap();
    assert_eq!(l.0, Duration::from_millis(31) + Duration::from_micros(250));
    assert_eq!((cfg.clock.time, cfg.clock.real), (0.0, 3600.0));
    assert_eq!(cfg.epoch, Some(1_767_229_200.0));
}
