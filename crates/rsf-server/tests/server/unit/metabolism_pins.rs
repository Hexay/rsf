use rsf_server::metabolism::pins::*;
use rsf_server::metabolism::Metabolism;

#[test]
fn a_tick_ahead_of_its_stamp_waits_with_the_admission_hour() {
    let mut m = Metabolism::default();
    assert_eq!(defer(&mut m, 10.0, 1.0625, (10.0, Some(12.5))), Some(1.0625));
    assert_eq!(m.deferred, None);
    assert_eq!(defer(&mut m, 10.004, 1.0625, (10.0, Some(12.5))), None);
    assert_eq!((m.deferred, m.frame_hour), (Some((10.004, 1.0625)), Some(12.5)));
}
