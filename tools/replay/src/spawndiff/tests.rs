use capdiff::names::Names;

use super::align::{Op, align, moved};
use super::lineage::ulps;
use super::report::render;
use super::stream::{Label, Stream, Take, load};

fn t(id: u64, label: Label) -> Take {
    Take { id, frame: -1, label, what: String::new(), site: String::new(), pos: None, parent: 0 }
}

const A: Label = Label::Entity(1);
const B: Label = Label::Entity(2);
const C: Label = Label::Entity(3);
const O: Label = Label::Other;

#[test]
fn a_take_ours_lacks_is_missing_and_the_rest_pairs() {
    let v = [t(10, A), t(11, B), t(12, C)];
    let o = [t(10, A), t(11, C)];
    assert_eq!(align(&v, &o), vec![Op::Pair(0, 0), Op::Missing(1), Op::Pair(2, 1)]);
}

#[test]
fn a_take_only_ours_makes_is_extra() {
    let v = [t(10, A), t(11, C)];
    let o = [t(10, A), t(11, O), t(12, C)];
    assert_eq!(align(&v, &o), vec![Op::Pair(0, 0), Op::Extra(1), Op::Pair(1, 2)]);
}

#[test]
fn a_take_ours_makes_later_is_moved() {
    let v = [t(10, A), t(11, B), t(12, C), t(13, C)];
    let o = [t(10, A), t(11, C), t(12, C), t(13, B)];
    let ops = align(&v, &o);
    assert_eq!(moved(&ops, &v, &o), vec![(1, 3)]);
}

#[test]
fn ours_frames_shift_by_the_offset_and_untaken_spawns_are_save_records() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("spawndiff-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let p = dir.join("det-spawns.jsonl");
    let lines = [
        r#"{"ev":"spawn","frame":0,"id":5,"prefab":7,"parent":0,"pos":[1.0,2.0,3.0]}"#,
        r#"{"ev":"uid","frame":3,"id":6,"site":"a.rs:1"}"#,
        r#"{"ev":"spawn","frame":3,"id":6,"prefab":8,"parent":5,"pos":null}"#,
        r#"{"ev":"uid","frame":9,"id":7,"site":"b.rs:2"}"#,
    ];
    std::fs::write(&p, lines.join("\n"))?;
    let s = load(&p, 1, 5)?;
    assert_eq!(s.loads.get(&5), Some(&7));
    assert_eq!(s.takes.len(), 1, "frame 9 - 1 is past --frames 5");
    assert_eq!((s.takes[0].frame, s.takes[0].label, s.takes[0].parent), (2, Label::Entity(8), 5));
    std::fs::remove_dir_all(dir).ok();
    Ok(())
}

#[test]
fn boot_progress_counts_the_boot_takes_paired_before_the_first_unpaired() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("spawndiff-boot-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let side = |name: &str, frame: i64, prefabs: [u32; 3]| -> Result<std::path::PathBuf, String> {
        let lines: Vec<String> = prefabs.iter().enumerate().flat_map(|(k, p)| {
            let id = 10 + k;
            [format!(r#"{{"ev":"uid","frame":{frame},"id":{id},"site":"s"}}"#), format!(r#"{{"ev":"spawn","frame":{frame},"id":{id},"prefab":{p},"parent":0,"pos":null}}"#)]
        }).collect();
        let p = dir.join(name);
        std::fs::write(&p, lines.join("\n")).map_err(|e| e.to_string())?;
        Ok(p)
    };
    let van = side("v.jsonl", -1, [1, 2, 3])?;
    let diverged = crate::spawndiff::first::boot(&van, &side("o.jsonl", 0, [1, 2, 4])?, 1);
    let matched = crate::spawndiff::first::boot(&van, &side("m.jsonl", 0, [1, 2, 3])?, 1);
    std::fs::remove_dir_all(dir).ok();
    assert_eq!(diverged?, (2, Some(12)));
    assert_eq!(matched?, (3, None));
    Ok(())
}

fn stream(tag: &str, lines: &[String], offset: i64) -> Result<Stream, String> {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("spawndiff-{tag}{n}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let p = dir.join("det-spawns.jsonl");
    std::fs::write(&p, lines.join("\n")).map_err(|e| e.to_string())?;
    let s = load(&p, offset, i64::MAX);
    std::fs::remove_dir_all(dir).ok();
    s
}

/// A ship (prefab 1) and a scientist (prefab 2) on it, NPCSpawner.attachToParent style: vanilla
/// parents it after Spawn in the same frame; `sci_parent` is ours' parent at the end of the frame.
fn ghost_ship(parent_events: bool, sci_parent: u64, sci_x: f32) -> Result<(String, serde_json::Value, bool), String> {
    let line = |ev: &str, k: &str, f: i64, rest: String| format!(r#"{{"ev":"{ev}","{k}":{f},{rest}}}"#);
    let mut v = vec![
        line("uid", "f", 5, r#""id":100,"what":"entity""#.into()),
        line("spawn", "f", 5, r#""id":100,"prefab":1,"name":"ghostship","parent":0,"pos":[0,0,0]"#.into()),
        line("uid", "f", 7, r#""id":101,"what":"entity""#.into()),
        line("spawn", "f", 7, r#""id":101,"prefab":2,"name":"scientist2","parent":0,"pos":[1.5,2,3]"#.into()),
    ];
    if parent_events {
        v.push(line("parent", "f", 7, r#""id":101,"parent":100"#.into()));
    }
    let o = [
        line("uid", "frame", 6, r#""id":200"#.into()),
        line("spawn", "frame", 6, r#""id":200,"prefab":1,"parent":0,"pos":[0,0,0]"#.into()),
        line("uid", "frame", 8, r#""id":201"#.into()),
        line("spawn", "frame", 8, format!(r#""id":201,"prefab":2,"parent":{sci_parent},"pos":[{sci_x},2,3]"#)),
    ];
    let (a, b) = (stream("v", &v, 0)?, stream("o", &o, 1)?);
    Ok(render(&a, &b, &Names::default(), 0.01))
}

#[test]
fn an_unparented_ghost_ship_scientist_is_named() -> Result<(), String> {
    let (text, json, clean) = ghost_ship(true, 0, 1.5)?;
    assert!(!clean);
    assert!(text.contains("unparented in ours: f7 scientist2 vanilla 101 on 100 ghostship / ours 201 on 0"), "{text}");
    assert_eq!(json["lineage"]["parent"]["count"], 1);
    let (_, _, clean) = ghost_ship(true, 200, 1.5)?;
    assert!(clean, "ours on the ship through the id map");
    Ok(())
}

#[test]
fn without_vanilla_parent_events_ours_only_parents_are_unconfirmed() -> Result<(), String> {
    let (text, json, clean) = ghost_ship(false, 200, 1.5)?;
    assert!(clean, "{text}");
    assert_eq!(json["lineage"]["parent_unconfirmed"]["count"], 1);
    Ok(())
}

#[test]
fn positions_compare_beyond_the_tolerance() -> Result<(), String> {
    // roots on both sides (a child's position follows its parent: not compared)
    let (text, _, clean) = ghost_ship(false, 0, 1.6)?;
    assert!(!clean && text.contains("positions beyond 0.01 m: 1; first f7 scientist2"), "{text}");
    let (text, _, clean) = ghost_ship(false, 0, f32::from_bits(1.5f32.to_bits() + 2))?;
    assert!(clean && !ghost_ship(true, 200, 1.6)?.0.contains("positions beyond"), "{text}");
    assert!(clean && text.contains("not bit-equal: 1 (max 2 ulps)"), "{text}");
    assert_eq!(ulps(-0.0, 0.0), 0);
    Ok(())
}
