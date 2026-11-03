use super::super::args::{Ctx, Encoded, generate_with};
use super::super::rng::Rng;
use super::super::surface::Surface;
use super::super::templates::{ALL, Template};
use super::super::view::{Held, Near, View};
use super::edge::{self, IdKind, Pools};

fn empty() -> Encoded {
    Encoded { bytes: Vec::new(), json: Vec::new() }
}

fn view() -> View {
    let held = |uid| Held { uid, itemid: 1, amount: 1, slot: 0, container: 0, entity: 0 };
    let near = |id| Near { id, prefab: 1, pos: Default::default(), flags: 0, dist: 1.0, parent: 0, player: None };
    View { own_id: 10, items: vec![held(5001), held(5002)], near: vec![near(20), near(21)], main_uid: 6001, ..View::default() }
}

#[test]
fn edge_values_keep_each_fixed_reads_width() {
    let p = Pools::of(&view(), &[]);
    let widths = [
        ("Bool", 1),
        ("UInt8", 1),
        ("Int16", 2),
        ("Int32", 4),
        ("UInt64", 8),
        ("EntityID", 8),
        ("ItemID", 8),
        ("ItemContainerID", 8),
        ("Float", 4),
        ("Double", 8),
        ("Vector3", 12),
        ("Ray", 24),
        ("Color", 16),
    ];
    for (read, width) in widths {
        for seed in 0..20 {
            let mut e = empty();
            assert!(edge::arg(&mut e, read, &mut Rng::for_bot(seed, 0), &p), "{read}");
            assert_eq!((e.bytes.len(), e.json.len()), (width, 1), "{read} seed {seed}");
        }
    }
    assert!(!edge::arg(&mut empty(), "?", &mut Rng::for_bot(1, 0), &p));
}

#[test]
fn wrong_ids_are_never_ours_of_the_wanted_kind() {
    let v = view();
    let p = Pools::of(&v, &[77]);
    for seed in 0..200 {
        let (id, _) = edge::wrong_id(&mut Rng::for_bot(seed, 0), &p, IdKind::Item);
        assert!(!v.items.iter().any(|i| i.uid == id), "seed {seed}: {id}");
        let (id, _) = edge::wrong_id(&mut Rng::for_bot(seed, 0), &p, IdKind::Entity);
        assert!(!v.near.iter().any(|n| n.id == id) && id != v.own_id, "seed {seed}: {id}");
    }
}

#[test]
fn a_logged_seed_redraws_the_same_arguments() {
    let s: Surface = serde_json::from_str(
        r#"{"rpcs":[{"type":"X","name":"Y","id":1,"args":[{"read":"ItemID"},{"read":"String"},{"read":"Float"},{"read":"Int32"}]}]}"#,
    )
    .unwrap();
    let v = view();
    let p = Pools::of(&v, &[]);
    let cx = Ctx { view: &v, target: None, aim: None, aim_pose: None };
    let draw = |seed| {
        generate_with(&s.rpcs[0], &cx, &mut Rng::for_bot(seed, 0), |e, read, r| r.chance(0.5) && edge::arg(e, read, r, &p))
            .unwrap()
            .bytes
    };
    assert_eq!(draw(42), draw(42));
    assert!((0..20).any(|seed| draw(seed) != draw(42)));
}

#[test]
fn mutate_is_a_scenario_and_a_script_step_but_never_a_random_pick() {
    assert_eq!(Template::by_name("mutate"), Some(Template::Mutate));
    assert!(!ALL.contains(&Template::Mutate));
    assert_eq!(super::super::script::parse("template mutate\n").map(|s| s.len()), Ok(1));
}
