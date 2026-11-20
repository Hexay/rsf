use rsf_server::clocks::queues::*;
use rsf_server::clocks::pins::Tick;

#[test]
fn a_need_decays_by_the_elapsed_period_when_its_countdown_runs_out() {
    let f = crate::truth::livestock::parse(&serde_json::json!({}), &["LivestockAnimal".into()]).unwrap();
    let mut needs = vec![(1.0, 0.5), (0.7, 3.0), (0.9, 0.2)];
    tick_needs(&mut needs, &f, &Tick::from(rsf_server::clocks::tick::TickData { flags: Some(DRINKING), ..Default::default() }), 1.0);
    assert_eq!(needs[0], (1.0 - (f64::from(0.001f32) * 5.5) as f32, 5.0));
    assert_eq!(needs[1], (0.7, 2.0));
    assert_eq!(needs[2], (1.0, 5.0));
}
