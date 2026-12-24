//! `Time.smoothDeltaTime` against vanilla's recorded one (data/ai-lives/clock.jsonl, det's fixed
//! `deltaTime` of 1/32 from a cleared clock).
#![allow(clippy::unwrap_used)]

use rsf_unity::time::SmoothDelta;

const DT: f32 = 0.03125;

fn recorded() -> Vec<(u64, u32)> {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/ai-lives/clock.jsonl")).unwrap();
    let field = |l: &str, k: &str| Some(l.split_once(k)?.1.trim_start_matches([':', '"']).split([',', '"', '}']).next()?.to_owned());
    text.lines()
        .map(|l| {
            let sdt = field(l, "\"sdt\"").unwrap();
            (field(l, "\"frame\"").unwrap().parse().unwrap(), u32::from_str_radix(&sdt[2..], 16).unwrap())
        })
        .collect()
}

#[test]
fn matches_vanillas_recorded_frames() {
    let rec = recorded();
    assert!(rec.len() > 3000, "{} frames", rec.len());
    let mut s = SmoothDelta::steady(0.0);
    let mut frame = rec[0].0;
    assert_eq!(rec[0].1, 0);
    for &(f, want) in &rec[1..] {
        while frame < f {
            s.advance(DT);
            frame += 1;
        }
        assert_eq!(s.seconds().to_bits(), want, "frame {f}");
    }
}

/// A booting server's first frame has no history to weigh in.
#[test]
fn the_first_frame_is_its_own_delta() {
    let mut s = SmoothDelta::default();
    s.advance(DT);
    assert_eq!(s.seconds(), DT);
    assert_eq!(SmoothDelta::steady(DT).seconds(), DT);
}
