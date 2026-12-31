//! data/scenarios/train-yard.txt on ours. With `RSF_TRAIN_WORLD=<vanilla's server.log>` each car's `rsf.dumptrain` lines
//! are compared with vanilla's: per field the first frame that differs, and how far apart the car is by then and at the end.

use std::collections::BTreeMap;

use super::harness::Harness;
use super::train_space::boot_with;
use crate::base::flags::{BUSY, RESERVED5};
use crate::vehicle::engine::scenario::Dumps;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const FIRST_DUMP: u32 = 64;
const FRAMES: usize = 1701;
const FRAME: std::time::Duration = std::time::Duration::from_micros(31_250);
const FIELDS: [&str; 10] = ["set", "flags", "health", "speeds", "position", "rotation", "splineDist", "asleep", "statics", "front"];
const SPEEDS: usize = 3;
const POSITION: usize = 4;

/// The barricade's `Random.Range(-0.025, 0.025)` between two pushes in vanilla's train-tower run: `[p, 0, 0, 0]` draws what vanilla drew.
const PUSH_DRAWS: [u32; 24] = [
    0xfbc0c8f4, 0x01ae6569, 0xd968604d, 0x6843aa0b, 0x0b3e05e5, 0x42dd4e61, 0x18b55397, 0xc9c88eda, 0x32329add, 0x7af14eb5, 0x957bb600, 0x079da859,
    0x199a8031, 0xa1265608, 0x0f7b90b4, 0x257dbd1b, 0x09301568, 0xf21e2388, 0x9e533304, 0xf6b643c1, 0xc2fc75c0, 0x7124a368, 0x031b91fd, 0x14459f27,
];

/// A frame and the line's fields.
type Dump = (u32, Vec<String>);
type Lines = BTreeMap<String, Vec<Dump>>;

fn lines<'a>(dumps: impl Iterator<Item = (u32, Vec<&'a str>)>) -> Lines {
    let mut out = Lines::new();
    for (frame, block) in dumps {
        for l in block {
            let mut words = l.split_whitespace().map(str::to_owned);
            let Some(tag) = words.next() else { continue };
            out.entry(tag).or_default().push((frame, words.collect()));
        }
    }
    out
}

fn vanilla(log: &str) -> Lines {
    let (mut dumps, mut block) = (Vec::new(), Vec::new());
    for l in log.lines() {
        if let Some((_, r)) = l.split_once("[rsf-tap] train ") {
            block.push(r.trim());
        } else if let Some((_, r)) = l.split_once("[rsf-tap] scenario f").filter(|(_, r)| r.contains(": rsf.dumptrain")) {
            dumps.push((r.split(':').next().and_then(|f| f.parse().ok()).unwrap_or(0), std::mem::take(&mut block)));
        }
    }
    lines(dumps.into_iter())
}

fn floats(field: &str) -> Vec<f32> {
    field.split(':').map(|h| f32::from_bits(u32::from_str_radix(h.trim_start_matches("0x"), 16).unwrap_or(0))).collect()
}

fn apart(a: &[String], b: &[String]) -> f32 {
    floats(&a[POSITION]).iter().zip(floats(&b[POSITION])).map(|(x, y)| (x - y).powi(2)).sum::<f32>().sqrt()
}

fn show(tag: &str, seen: &[Dump]) {
    for (f, l) in seen.iter().step_by(160).chain(seen.last()) {
        // a gone car's or a tower's line
        if l.len() < FIELDS.len() {
            println!("measured {tag} f{f} {}", l.join(" "));
            continue;
        }
        let (v, p) = (floats(&l[SPEEDS]), floats(&l[POSITION]));
        println!("measured {tag} f{f} set {} flags {} hp {:.0} speed {:.2} at {:.1} {:.1} {}", l[0], l[1], floats(&l[2])[0], v[0], p[0], p[2], l[8..].join(" "));
    }
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn train_yard() {
    let ours = play("train-yard", FRAMES);
    compare(&ours);
    check(&ours);
}

/// data/scenarios/train-tower.txt: each tower gets its wagon under the point and empties it.
#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn train_tower() {
    let ours = play("train-tower", 1790);
    compare(&ours);
    let rolls = ours["h"].iter().find(|d| d.0 > 300 && floats(&d.1[SPEEDS])[0] != 0.0).expect("h stays where it hit the barricade").0;
    assert_eq!(rolls, 386, "vanilla's frame, with vanilla's intervals between the pushes");
    // vanilla's bits: the fuel wagon stands on a slope of -1e-7 degrees
    assert_eq!(floats(&ours["w3"][0].1[SPEEDS])[2].to_bits(), 0xb948_5e3d, "TotalForces of the wagon at rest");
    for (tower, wagon) in [("t1", "w1"), ("t2", "w2"), ("t3", "w3")] {
        let seen = &ours[tower];
        let first = |what: &str, is: &dyn Fn(&[String]) -> bool| seen.iter().find(|d| is(&d.1)).unwrap_or_else(|| panic!("{tower} never {what}")).0;
        let flag = |l: &[String], f: i32| l[1].parse::<i32>().unwrap_or(0) & f != 0;
        let (drawn, busy) = (first("lined up", &|l| flag(l, RESERVED5)), first("unloading", &|l| flag(l, BUSY)));
        println!("measured {tower} lined up f{drawn}, unloading f{busy}, at the end {}", seen.last().map_or(String::new(), |d| d.1.join(" ")));
        assert!(seen.iter().any(|d| d.1[4] == wagon), "{tower} has no {wagon}");
        assert!(tower == "t2" || first("filled", &|l| l[2] != "0:0") > busy);
    }
}

/// The scene on ours: each car's lines, by tag.
fn play(scene: &str, frames: usize) -> Lines {
    let sim = boot_with("m2-26139947/proceduralmap.1000.12345.289.map", |c| c.physx = false);
    let mut h = Harness::from_sim(sim);
    // vanilla's fixed steps are on the scene's even frames
    h.advance(FRAME);
    let w = h.sim.world_mut();
    w.insert_resource(Dumps::default());
    let hits = crate::truth::train_hits::load(std::path::Path::new(&format!("{ROOT}/out/truth/26139947")));
    assert!(!hits.is_empty(), "no traincars.json: install it, or RSF_TRAINCARS_JSON=<staged file>");
    w.resource_mut::<crate::truth::trains::TrainTracks>().hittable = hits;
    if scene == "train-tower" {
        let state = |p: &u32| [*p, 0, 0, 0, 0, 0, 0, crate::rand::UnityRandom::from_state([*p, 0, 0, 0]).next_u32()];
        let pushes = PUSH_DRAWS.iter().map(state).collect();
        w.insert_resource(crate::rand::Draws::new([(crate::vehicle::engine::train_barricade::PUSH_FORCE_TICK.to_owned(), pushes)].into()));
    }
    crate::scenario::load(w, std::path::Path::new(&format!("{ROOT}/data/scenarios/{scene}.txt"))).unwrap();
    for _ in 0..frames + 2 {
        h.advance(FRAME);
    }
    let w = h.sim.world();
    for (f, cmd, reply) in w.resource::<crate::scenario::Scenario>().replies() {
        if reply.contains(": no") || reply.contains(": bad") {
            println!("measured failed f{f} {cmd} -> {reply}");
        }
    }
    let dumps = &w.resource::<Dumps>().0;
    lines((FIRST_DUMP..).zip(dumps).map(|(f, d)| (f, d.iter().map(String::as_str).collect())))
}

/// Prints `ours`, or where it differs from the server.log `RSF_TRAIN_WORLD` names.
fn compare(ours: &Lines) {
    let Ok(path) = std::env::var("RSF_TRAIN_WORLD") else {
        ours.iter().for_each(|(tag, seen)| show(tag, seen));
        return;
    };
    let want = vanilla(&std::fs::read_to_string(path).expect("vanilla's server.log"));
    assert!(!want.is_empty(), "no train lines in vanilla's log");
    let mut wrong = 0;
    for (tag, theirs) in &want {
        let Some(mine) = ours.get(tag) else { panic!("{tag}: ours has none") };
        let pairs = || theirs.iter().zip(mine).filter(|((f, _), (g, _))| f == g);
        let (frames, same) = (pairs().count(), pairs().filter(|(t, m)| t.1 == m.1).count());
        if same == frames && theirs.len() == mine.len() {
            continue;
        }
        wrong += 1;
        let far = |(t, m): (&Dump, &Dump)| if t.1.len().min(m.1.len()) >= FIELDS.len() { apart(&t.1, &m.1) } else { f32::NAN };
        println!("measured {tag}: {same} of {frames} dumps equal, {} m apart at the end", pairs().next_back().map_or(f32::NAN, far));
        for (i, field) in FIELDS.iter().chain(&["rear"]).enumerate() {
            let Some((t, m)) = pairs().find(|(t, m)| t.1.get(i) != m.1.get(i)) else { continue };
            println!("measured {tag}   f{} {field}: vanilla {:?} ours {:?}, {} m apart", t.0, t.1.get(i), m.1.get(i), far((t, m)));
        }
    }
    println!("measured {wrong} of {} cars differ", want.len());
}

/// Car, frame, field, what vanilla's recording has there: a rammed wagon destroyed at 23 m/s and pushed off damaged at 12,
/// a heavy barricade that throws the train back, a light one it runs through.
const RECORDED: [(&str, u32, usize, &str); 9] = [
    ("a", 141, POSITION, "0x42b70a56:0xc232d70a:0x4318fffb"),
    ("a", 142, POSITION, "0x42b70dbc:0xc232d70a:0x4318fffb"),
    ("e1", 186, 0, "gone"),
    ("e", 190, POSITION, "0xc1cf89ee:0xc232d70a:0xc2d7d5b6"),
    ("b1", 204, 2, "0x442bb04a"),
    ("b1", 204, SPEEDS, "0x41266660:0x00000000:0x00000000:0x44dac000"),
    ("b", 210, POSITION, "0x431b1442:0xc232d70a:0xc2e0fff2"),
    ("h", 204, SPEEDS, "0xc0a00000:0x4086666d:0x00000000:0x461c4000"),
    ("d", 212, POSITION, "0x431dc19b:0xc232d70a:0x42e1000e"),
];

fn check(ours: &Lines) {
    let at = |tag: &str, frame: u32, i: usize| ours.get(tag)?.iter().find(|d| d.0 == frame)?.1.get(i).cloned();
    let wrong: Vec<String> = RECORDED
        .iter()
        .filter_map(|&(tag, frame, i, want)| Some((tag, frame, want, at(tag, frame, i))).filter(|(.., got)| got.as_deref() != Some(want)))
        .map(|(tag, frame, want, got)| format!("{tag} f{frame}: vanilla {want}, ours {got:?}"))
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
