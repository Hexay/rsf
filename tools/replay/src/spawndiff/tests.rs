use super::align::{Op, align, moved};
use super::stream::{Label, Take, load};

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
