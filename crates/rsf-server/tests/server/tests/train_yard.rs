//! data/scenarios/train-yard.txt on ours. With `RSF_TRAIN_WORLD=<vanilla's server.log>` each car's `rsf.dumptrain` lines
//! are compared with vanilla's: per field the first frame that differs, and how far apart the car is by then and at the end.

use std::collections::BTreeMap;

use super::harness::Harness;
use super::train_space::boot_with;
use crate::vehicle::engine::scenario::Dumps;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const FIRST_DUMP: u32 = 64;
const FRAMES: usize = 1701;
const FRAME: std::time::Duration = std::time::Duration::from_micros(31_250);
const FIELDS: [&str; 10] = ["set", "flags", "health", "speeds", "position", "rotation", "splineDist", "asleep", "statics", "front"];
const SPEEDS: usize = 3;
const POSITION: usize = 4;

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
        if l.len() <= POSITION {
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
    let sim = boot_with("m2-26139947/proceduralmap.1000.12345.289.map", |c| c.physx = false);
    let mut h = Harness::from_sim(sim);
    let w = h.sim.world_mut();
    w.insert_resource(Dumps::default());
    crate::scenario::load(w, std::path::Path::new(&format!("{ROOT}/data/scenarios/train-yard.txt"))).unwrap();
    for _ in 0..FRAMES + 2 {
        h.advance(FRAME);
    }
    let w = h.sim.world();
    for (f, cmd, reply) in w.resource::<crate::scenario::Scenario>().replies() {
        if reply.contains(": no") || reply.contains(": bad") {
            println!("measured failed f{f} {cmd} -> {reply}");
        }
    }
    let dumps = &w.resource::<Dumps>().0;
    let ours = lines((FIRST_DUMP..).zip(dumps).map(|(f, d)| (f, d.iter().map(String::as_str).collect())));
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
        let far = |(t, m): (&Dump, &Dump)| if t.1.len() > POSITION && m.1.len() > POSITION { apart(&t.1, &m.1) } else { f32::NAN };
        println!("measured {tag}: {same} of {frames} dumps equal, {} m apart at the end", pairs().next_back().map_or(f32::NAN, far));
        for (i, field) in FIELDS.iter().chain(&["rear"]).enumerate() {
            let Some((t, m)) = pairs().find(|(t, m)| t.1.get(i) != m.1.get(i)) else { continue };
            println!("measured {tag}   f{} {field}: vanilla {:?} ours {:?}, {} m apart", t.0, t.1.get(i), m.1.get(i), far((t, m)));
        }
    }
    println!("measured {wrong} of {} cars differ", want.len());
}
