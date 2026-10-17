use std::time::Duration;

use rsf_proto::generated::global::{InputMessage, ModelState};

use super::*;

fn v(x: f32, y: f32, z: f32) -> Vector3 {
    Vector3 { x, y, z }
}

/// A reused sleeper keeps the server's old baseline; the first tick must still land exactly.
#[test]
fn first_tick_overrides_a_stale_server_baseline() {
    let mut m = Mover::new(v(10.0, 5.0, -3.0), 90.0);
    let dt = Duration::from_millis(50);
    let first = m.tick(0, dt).unwrap();

    let stale = PlayerTick {
        input_state: Some(Box::new(InputMessage::default())),
        position: v(10.0, 7.0, -3.0),
        model_state: Some(Box::new(ModelState::default())),
        eye_pos: v(10.0, 5.0 + EYE_HEIGHT, 99.0),
        delta_ms: 50,
        ..PlayerTick::default()
    };
    let mut server = TickStream {
        baseline: stale.clone(),
    };
    let got = server.decode(&first).unwrap();
    assert_eq!(got.position, m.pos);
    assert_eq!(got.eye_pos, v(10.0, 5.0 + EYE_HEIGHT, -3.0));
    assert_eq!(got.delta_ms, 50);

    // A fresh server baseline (`new PlayerTick()`) decodes it identically, and capcheck's
    // re-encode against that baseline reproduces the same bytes.
    let fresh = Tick::decode(&first, &PlayerTick::default()).unwrap();
    assert_eq!(fresh, m.build(0, dt));
    assert_eq!(Tick::encode(&fresh, &PlayerTick::default()).unwrap(), first);

    m.step(0.125);
    let second = m.tick(buttons::FORWARD, dt).unwrap();
    let got = server.decode(&second).unwrap();
    assert!((got.position.x - 10.125).abs() < 1e-5);
    assert_eq!(got.input_state.unwrap().buttons, buttons::FORWARD);
    assert!(second.len() < first.len(), "later ticks are deltas");
}

#[test]
fn facing_and_stepping() {
    let mut m = Mover::new(v(0.0, 0.0, 0.0), 0.0);
    m.face(v(1.0, 0.0, 0.0));
    assert!((m.yaw - 90.0).abs() < 1e-4);
    m.step(2.0);
    assert!((m.pos.x - 2.0).abs() < 1e-5 && m.pos.z.abs() < 1e-5);
}
