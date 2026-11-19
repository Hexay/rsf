use std::collections::{BTreeMap, BTreeSet};

use crate::pin_sections::sections;
use crate::pins::{check, trailers, Mapping};

fn tree<'a>(files: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
    move |p: &str| files.iter().find(|(f, _)| format!("src/{f}") == p).map(|(_, t)| (*t).to_owned())
}

#[test]
fn sections_follow_flatten_and_pins_groups() {
    let files = [
        (
            "gather/pins.rs",
            "struct Full {
                #[serde(default)] spots: Vec<Pin>,
                #[serde(default, rename = \"gone_uids\")] gone: Vec<u64>,
                #[serde(skip)] cache: u32,
                #[serde(flatten)] stream: super::stream_pins::StreamPins,
                #[serde(flatten)] combat: crate::combat::pins::CombatPins,
                #[serde(default)] clock_ticks: crate::clocks::pins::ClockPins,
                #[serde(default)] standing: Standing,
            }",
        ),
        ("gather/stream_pins.rs", "pub struct StreamPins { lookups: Vec<u8>, #[serde(flatten)] ids: Ids }\nstruct Ids { spawn_ids: Vec<u8> }"),
        ("combat/pins/mod.rs", "pub struct CombatPins { start_health: HashMap<String, f32> }"),
        ("clocks/pins.rs", "pub struct ClockPins { turret: HashMap<String, u8>, #[serde(skip)] cached: u8 }"),
    ];
    let got = sections("src", &tree(&files)).unwrap_or_default();
    let want = ["clock_ticks.turret", "gone_uids", "lookups", "spawn_ids", "spots", "standing", "start_health"];
    assert_eq!(got.iter().map(String::as_str).collect::<Vec<_>>(), want);

    let broken = [("gather/pins.rs", "struct Full { #[serde(flatten)] x: crate::nowhere::XPins }")];
    assert!(sections("src", &tree(&broken)).is_err(), "an unresolvable flattened type fails loudly");
}

#[test]
fn mapping_rejects_empty_and_ambiguous_entries() {
    let ok = Mapping::parse("[pins]\n\"world\" = [\"SpawnGroup.Fill\", \"SpawnHandler.*Fill*\"]\n[none]\nhold_clock = \"replay control\"\n");
    assert_eq!(ok.as_ref().map(|m| m.methods().len()), Ok(2));
    assert!(Mapping::parse("[pins]\nworld = []\n").is_err());
    assert!(Mapping::parse("[none]\nworld = \" \"\n").is_err());
    assert!(Mapping::parse("[pins]\nworld = [\"A.B\"]\n[none]\nworld = \"x\"\n").is_err());
    assert!(Mapping::parse("[pin]\nworld = [\"A.B\"]\n").is_err());
}

#[test]
fn trailers_need_a_reason() {
    let t = trailers("Foo.Bar: seeded by a native call\nBaz.Qux:\n  Car`1.* : whole type puppeted \n");
    assert_eq!(t.keys().map(String::as_str).collect::<Vec<_>>(), ["Car`1.*", "Foo.Bar"]);
}

fn map(pins: &[(&str, &[&str])]) -> Mapping {
    let mut m = Mapping::default();
    for (s, ms) in pins {
        m.pins.insert((*s).to_owned(), ms.iter().map(|x| (*x).to_owned()).collect());
    }
    m
}

#[test]
fn ratchet_needs_a_trailer_per_added_method() {
    let base = map(&[("a", &["A.One", "A.Two"]), ("b", &["B.One"])]);
    let code: BTreeSet<String> = ["a", "b"].map(str::to_owned).into();
    let none = BTreeMap::new();

    let same = check(Some(&base), &base, &code, &none);
    assert!(same.ok() && same.added.is_empty() && same.count == 3);

    let moved = map(&[("a", &["A.One"]), ("b", &["B.One", "A.Two"])]);
    assert!(check(Some(&base), &moved, &code, &none).ok(), "moving a method between sections adds nothing");

    let fewer = map(&[("a", &["A.One"]), ("b", &["B.One"])]);
    let r = check(Some(&base), &fewer, &code, &none);
    assert!(r.ok() && r.removed == ["A.Two"]);

    let more = map(&[("a", &["A.One", "A.Two", "A.Three"]), ("b", &["B.One"])]);
    assert!(!check(Some(&base), &more, &code, &none).ok());
    let adds = trailers("A.Three: native navmesh query");
    assert!(check(Some(&base), &more, &code, &adds).ok());

    let swap = map(&[("a", &["A.One", "A.Three"]), ("b", &["B.One"])]);
    assert!(!check(Some(&base), &swap, &code, &none).ok(), "a swap is still a new pinned method");

    assert!(check(None, &more, &code, &none).ok(), "no base mapping: nothing to ratchet");
}

#[test]
fn ratchet_flags_unmapped_and_stale_sections() {
    let m = map(&[("a", &["A.One"]), ("gone", &["G.One"])]);
    let code: BTreeSet<String> = ["a", "new"].map(str::to_owned).into();
    let r = check(Some(&m), &m, &code, &BTreeMap::new());
    assert!(!r.ok());
    assert_eq!((r.unmapped, r.stale), (vec!["new".to_owned()], vec!["gone".to_owned()]));
}
