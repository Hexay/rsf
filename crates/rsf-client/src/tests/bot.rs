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
fn groups_get_spots_far_apart() {
    use super::rally::{GROUP_SEPARATION, assign};
    let spots = [(0.0, 0.0), (40.0, 0.0), (400.0, 0.0), (0.0, 400.0), (380.0, 380.0)];
    let g = assign(&spots, 3);
    assert_eq!(g.len(), 3);
    for (i, a) in g.iter().enumerate() {
        for b in &g[i + 1..] {
            assert!((a.0 - b.0).hypot(a.1 - b.1) >= GROUP_SEPARATION, "{a:?} {b:?}");
        }
    }
}

fn near(id: u64, prefab: u32, parent: u64) -> super::view::Near {
    super::view::Near { id, prefab, pos: rsf_net::Vector3::default(), flags: 0, dist: 1.0, parent, player: None }
}

#[test]
fn guards_pick_owned_and_mountable_targets() {
    use super::precond::{fits, needs_mount};
    use super::truth::{Prefab, Truth};
    let s: Surface = serde_json::from_str(
        r#"{"rpcs":[{"type":"A","name":"Own","id":1,"guards":[["FromOwner"]]},
                    {"type":"A","name":"Seat","id":2,"guards":[["FromMounted"]]},
                    {"type":"A","name":"Either","id":3,"guards":[["FromOwnerOrMounted"]]}]}"#,
    )
    .unwrap();
    let mut truth = Truth::default();
    let chain = |c: &[&str]| Prefab { chain: c.iter().map(|s| (*s).to_owned()).collect(), ..Prefab::default() };
    truth.prefabs.insert(10, chain(&["Piano", "BaseMountable"]));
    truth.prefabs.insert(11, chain(&["Box"]));
    let (held, mod_on_held, seat, box_, child_of_seat) = (near(2, 11, 1), near(3, 11, 2), near(4, 10, 0), near(5, 11, 0), near(6, 11, 4));
    let view = View { own_id: 1, near: vec![held.clone(), mod_on_held.clone(), seat.clone(), box_.clone()], ..View::default() };
    let (own, sit, either) = (&s.rpcs[0], &s.rpcs[1], &s.rpcs[2]);
    assert!(fits(own, &truth, &view, &held) && fits(own, &truth, &view, &mod_on_held));
    assert!(!fits(own, &truth, &view, &box_) && !fits(sit, &truth, &view, &box_));
    assert!(fits(sit, &truth, &view, &seat) && fits(sit, &truth, &view, &child_of_seat));
    assert!(fits(either, &truth, &view, &held) && !needs_mount(either, &view, &held));
    assert!(fits(either, &truth, &view, &seat) && needs_mount(either, &view, &seat));
}

#[test]
fn protos_go_out_empty_and_byte_blobs_never_empty() {
    let s: Surface = serde_json::from_str(
        r#"{"rpcs":[{"type":"X","name":"Y","id":1,"proto":"ProtoBuf.MapNote","args":[{"read":"Proto"},{"read":"BytesWithSize"}]}]}"#,
    )
    .unwrap();
    assert!(s.rpcs[0].generic());
    let view = View::default();
    let cx = Ctx { view: &view, target: None, aim: None, aim_pose: None };
    let e = generate(&s.rpcs[0], &cx, &mut Rng::for_bot(1, 0)).unwrap();
    assert_eq!(e.bytes, [0, 4, 0, 0, 0, 0, 0, 0, 0]);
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

#[test]
fn joined_takes_an_optional_timeout() {
    use super::script::{Step, parse};
    let s = parse("joined\njoined 5000\n").unwrap();
    assert!(matches!(s[..], [Step::Joined(60_000), Step::Joined(5000)]), "{s:?}");
    assert!(parse("joined x").is_err());
}
