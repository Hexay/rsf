use rsf_server::metabolism::tod_phase::*;
use crate::metabolism::tod::TimeCurves;
use rsf_server::metabolism::tod::{STEP, TodClock};

const NOON: i64 = 0x48D8_0000_0000_0000 | (638_000_000_000_000_000 + 432_000_000_000);

fn waited(frames: usize) -> TodClock {
    let mut c = TodClock::load(NOON, TimeCurves::new(&std::array::from_fn(|h| h as f32)), 80.0);
    c.waited = vec![1.0 / 240.0; frames];
    c
}

#[test]
fn a_head_start_reruns_the_waited_frames_from_the_load() {
    let (mut ahead, mut behind) = (waited(22), waited(22));
    apply(&mut ahead, Phase::HeadStart(f64::from(STEP), Vec::new()), Some(80.0));
    apply(&mut behind, Phase::HeadStart(-1.5 * f64::from(STEP), Vec::new()), Some(80.0));
    let mut plain = waited(0);
    (0..22).for_each(|_| _ = plain.frame(1.0 / 240.0, 80.0));
    let step = |c: &TodClock| ((c.binary() - plain.binary()) as f64 / 1e7 / 0.6).round() as i64;
    assert_eq!((step(&ahead), step(&behind)), (1, -1));
    assert!(ahead.phased && ahead.waited.is_empty() && behind.hold == 0.0);
}
