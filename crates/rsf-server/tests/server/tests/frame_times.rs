//! The live loop's frame time line.

use std::time::Duration;

use rsf_server::sim::frame_times::{FrameTimes, Summary};

#[test]
fn a_minute_of_frames_is_summed_up_once() {
    let ms = Duration::from_millis;
    let mut times = FrameTimes::default();
    for k in 1..=100 {
        assert_eq!(times.add(ms(k * 100), ms(k)), None);
    }
    let want = Summary { frames: 101, median: ms(51), p99: ms(100), max: ms(500) };
    assert_eq!(times.add(ms(60_000), ms(500)), Some(want));
    assert_eq!(times.add(ms(60_050), ms(7)), None);
}
