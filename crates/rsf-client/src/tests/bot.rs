use std::io::Write;

use super::args::{Ctx, generate};
use super::rng::Rng;
use super::surface::{Coverage, Surface};
use super::view::{Held, View};

fn coverage_of(json: &str) -> Coverage {
    let p = std::env::temp_dir().join(format!("rsf-bot-cov-{}.json", json.len()));
    std::fs::File::create(&p).unwrap().write_all(json.as_bytes()).unwrap();
    let c = Coverage::load(Some(&p)).unwrap();
    _ = std::fs::remove_file(&p);
    c
}

#[test]
fn coverage_accepts_lists_counts_and_nested_kinds() {
    assert_eq!(coverage_of(r#"["A.x","A.x","b"]"#).count("A.x"), 2);
    let c = coverage_of(r#"{"rpc": {"A.x": 3, "B.y": {"count": 2}}, "console": {"craft.add": 1}}"#);
    assert_eq!((c.count("A.x"), c.count("B.y"), c.count("craft.add"), c.count("Z")), (3, 2, 1, 0));
}

#[test]
fn the_fallback_surface_parses_and_reaches_inside_its_guards() {
    let s = Surface::load(None).unwrap();
    let open = s.rpcs.iter().find(|r| r.key() == "StorageContainer.RPC_OpenLoot").unwrap();
    assert_eq!((open.id, open.reach()), (331_989_034, 3.0));
    assert!(s.rpcs.iter().all(|r| r.id != 0));
}

#[test]
fn a_seed_replays_its_choices() {
    let (mut a, mut b) = (Rng::for_bot(7, 1), Rng::for_bot(7, 1));
    let xs: Vec<usize> = (0..20).map(|_| a.below(100)).collect();
    assert_eq!(xs, (0..20).map(|_| b.below(100)).collect::<Vec<_>>());
    assert_ne!(xs, (0..20).map(|_| Rng::for_bot(7, 2).below(100)).collect::<Vec<_>>());
    assert_eq!(Rng::for_bot(1, 0).weighted(&[0.0, 0.0]), None);
}

#[test]
fn move_item_args_take_our_item_and_container_in_netwrite_layout() {
    let s = Surface::load(None).unwrap();
    let mv = s.rpcs.iter().find(|r| r.name == "MoveItem").unwrap();
    let view = View {
        main_uid: 77,
        items: vec![Held { uid: 5, itemid: 1, amount: 1, slot: 0, container: 0, entity: 0 }],
        ..View::default()
    };
    let cx = Ctx { view: &view, target: None, aim: None, aim_pose: None };
    let e = generate(mv, &cx, &mut Rng::for_bot(1, 0)).unwrap();
    // ItemID u64, ItemContainerID u64, Int8, UInt32, Int32.
    assert_eq!(e.bytes.len(), 8 + 8 + 1 + 4 + 4);
    assert_eq!(u64::from_le_bytes(e.bytes[..8].try_into().unwrap()), 5);
    assert_eq!(u64::from_le_bytes(e.bytes[8..16].try_into().unwrap()), 77);
}

#[test]
fn groups_get_spots_far_apart_and_relocation_avoids_them() {
    use super::rally::{GROUP_SEPARATION, assign, next_free};
    let spots = [(0.0, 0.0), (40.0, 0.0), (400.0, 0.0), (0.0, 400.0), (380.0, 380.0)];
    let g = assign(&spots, 3);
    assert_eq!(g.len(), 3);
    for (i, a) in g.iter().enumerate() {
        for b in &g[i + 1..] {
            assert!((a.0 - b.0).hypot(a.1 - b.1) >= GROUP_SEPARATION, "{a:?} {b:?}");
        }
    }
    let n = next_free(&spots, &g[1..], &g).unwrap();
    assert!(!g.contains(&n));
}

#[test]
fn an_unenterable_read_skips_the_entry() {
    let s: Surface = serde_json::from_str(
        r#"{"rpcs":[{"type":"X","name":"Y","id":1,"args":[{"read":"?","via":"Helper"}]}]}"#,
    )
    .unwrap();
    let view = View::default();
    let cx = Ctx { view: &view, target: None, aim: None, aim_pose: None };
    assert!(generate(&s.rpcs[0], &cx, &mut Rng::for_bot(1, 0)).is_none());
}
