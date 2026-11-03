use std::time::Duration;

use crate::campaign::{Stats, batch, replay};
use crate::case::{Op, hex, unhex};
use crate::generate::surface::Surface;
use crate::generate::{ADMINS, Gen};
use crate::minimize::ddmin;
use crate::rng::Rng;
use crate::seeds::Seed;
use crate::world::World0;

fn synthetic() -> (World0, Gen) {
    let w = World0::load("synthetic", &ADMINS).unwrap();
    let seed = |ty: &str, hex: &str| Seed { ty: ty.into(), hex: hex.into(), ..Seed::default() };
    let pool = vec![seed("Tick", "9b"), seed("ConsoleCommand", "980500000068656c6c6f")];
    let g = Gen::new(pool, Surface::default(), &Default::default(), w.item_ids(), w.shortnames());
    (w, g)
}

#[test]
fn hex_round_trips() {
    let b = [0u8, 1, 0xab, 0xff];
    assert_eq!(unhex(&hex(&b)).unwrap(), b);
    assert!(unhex("abc").is_err());
}

#[test]
fn ddmin_finds_the_one_needed_item() {
    let v: Vec<u32> = (0..50).collect();
    let min = ddmin(&v, Duration::from_secs(5), |s| s.contains(&37));
    assert_eq!(min, vec![37]);
}

#[test]
fn mutations_keep_the_rpc_header() {
    let mut rng = Rng::new(7);
    let orig: Vec<u8> = (0..40).collect();
    for _ in 0..500 {
        let mut p = orig.clone();
        crate::generate::mutate::mutate(&mut rng, &mut p, 13, None);
        assert_eq!(p[..13], orig[..13]);
    }
}

#[test]
fn a_seed_is_one_case_and_replays_to_the_same_outcome() {
    crate::failure::install_panic_hook();
    let (w, g) = synthetic();
    let mut stats = Stats::default();
    let a = batch(&w, &g, 3, 10_000, &mut stats, None);
    let ops = stats.ops;
    let mut again = Stats::default();
    let b = batch(&w, &g, 3, 10_000, &mut again, None);
    assert_eq!(ops, again.ops);
    assert_eq!(a.as_ref().map(|f| f.failure.signature()), b.as_ref().map(|f| f.failure.signature()));
    if let Some(f) = a {
        assert_eq!(replay(&w, &f.case, 10_000).map(|f| f.signature()), Some(f.failure.signature()));
    }
}

#[test]
fn a_kick_on_the_probe_is_a_failure() {
    crate::failure::install_panic_hook();
    let (w, _) = synthetic();
    let case = crate::case::Case {
        seed: 0,
        world: "synthetic".into(),
        moderators: ADMINS.to_vec(),
        ops: vec![
            Op::Join { conn: 1, userid: ADMINS[0] },
            // An RPC header cut short: vanilla kicks ("Invalid Packet: RPC Message"), so the
            // junk's kick is not the probe's.
            Op::send(1, &[149, 1, 2], "junk"),
            Op::Probe { conn: 1 },
        ],
    };
    assert_eq!(replay(&w, &case, 10_000), None);
}

#[test]
fn a_join_ends_awake() {
    let (w, _) = synthetic();
    let mut r = crate::runner::Runner::new(&w, crate::campaign::limits(10_000)).unwrap();
    r.exec(&Op::Join { conn: 1, userid: ADMINS[0] }).unwrap();
    assert!(crate::probe::loaded(r.sim.world(), 1), "snapshot not through");
    assert_eq!(r.awake, 1);
}

#[test]
fn raknet_lost_message_is_caught() {
    use crate::raknet::rig::{ROp, replay};
    let f = replay(&[ROp::Mark, ROp::Expect { from: 1 }], 10_000);
    assert!(matches!(f, Some(crate::failure::Failure::KickOnValid { .. })));
}
