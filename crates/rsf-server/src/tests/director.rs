//! `+rsf.director`: the scene state machine, teleports, view angles, weather and signals.

use std::time::Duration;

use fidelity::scenes::SceneFile;
use fidelity::signal::{Event, SignalTail};
use rsf_net::Packet;

use super::harness::*;
use crate::entity::Transform;
use crate::entity::groups::SubscriberIndex;
use crate::entity::rpc::FORCE_VIEW_ANGLES_TO;
use crate::math::Vec3;
use crate::net::ConnId;

fn position_of(h: &Harness, conn: u64) -> Vec3 {
    let w = h.sim.world();
    let e = w.resource::<SubscriberIndex>().0[&ConnId(conn)];
    w.get::<Transform>(e).unwrap().position
}

fn scene_file(signals: &std::path::Path) -> SceneFile {
    let text = format!(
        "[run]\nmap='m'\npreset='tier1'\nfov=75\nwidth=64\nheight=32\nsignal_file='{}'\n\
         start_delay_ms=200\nhold_ms=200\n[defaults]\nsettle_ms=300\nweather={{ rain = 0.5 }}\n\
         [[scene]]\nname='a'\npos=[10, 20]\nyaw=90\n\
         [[scene]]\nname='b'\npos=[-5, 2, 7]\nyaw=0\npitch=10\n",
        signals.display().to_string().replace('\\', "/")
    );
    SceneFile::parse(&text).unwrap()
}

#[test]
fn walks_scenes_moves_players_and_signals() {
    let dir = std::env::temp_dir().join(format!("rsf-director-{}", std::process::id()));
    let signals = dir.join("signal.jsonl");
    let mut h = Harness::with(|c| c.director = Some(scene_file(&signals)));
    h.join(1, 11);
    h.advance(NET);
    let spawn = position_of(&h, 1);
    let mut out = h.wake(1, spawn).1;
    let mut seen_a = None;
    // This client never ticks new aim angles, so each scene re-sends its pose 3 times (1.5 s each).
    for _ in 0..260 {
        out.extend(h.advance(Duration::from_millis(50)));
        if seen_a.is_none() && position_of(&h, 1).x == 10.0 {
            seen_a = Some(position_of(&h, 1));
        }
    }
    let all = SignalTail::from_start(&signals).poll();
    let captured: Vec<_> = all.iter().filter(|s| s.event == Event::Capture).collect();
    assert!(
        captured
            .iter()
            .all(|s| s.poses.len() == 1 && s.poses[0].userid == 11),
        "capture signals carry the player's server-side pose"
    );
    let events: Vec<(Event, String)> = all.into_iter().map(|s| (s.event, s.scene)).collect();
    let want = [
        (Event::Start, ""),
        (Event::Scene, "a"),
        (Event::Capture, "a"),
        (Event::Scene, "b"),
        (Event::Capture, "b"),
        (Event::Done, ""),
    ];
    assert_eq!(events, want.map(|(e, s)| (e, s.to_string())));
    let a = seen_a.expect("scene a reached");
    assert_eq!(a.z, 20.0, "feet at scene a");
    assert_eq!(
        position_of(&h, 1),
        Vec3::new(-5.0, 2.0, 7.0),
        "scene b's explicit y"
    );
    let ps = packets(&out, 1);
    let views: Vec<Vec<u8>> = ps
        .iter()
        .filter_map(|p| match p {
            Packet::RpcMessage(m) if m.name_id == FORCE_VIEW_ANGLES_TO => Some(m.args.clone()),
            _ => None,
        })
        .collect();
    let f = fidelity::angles::forward(90.0, 0.0);
    let east: Vec<u8> = f.iter().flat_map(|v| v.to_le_bytes()).collect();
    assert!(
        views.contains(&east),
        "ForceViewAnglesTo faces +x for yaw 90"
    );
    assert_eq!(
        views.len(),
        2 * 4,
        "each scene: the first send plus 3 re-sends"
    );
    assert!(
        ps.iter()
            .any(|p| matches!(p, Packet::ConsoleReplicatedVars(v)
            if v.0.iter().any(|(k, val)| k == "weather.rain" && val == "0.5"))),
        "weather override broadcast"
    );
    std::fs::remove_dir_all(&dir).ok();
}
