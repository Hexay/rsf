//! BasePlayer.OnReceivedVoice: a speaker's voice goes to every connection within 100 m (150 with
//! VoiceRangeBoost), the speaker's own included; over `maxpacketsize_voicedata` it is dropped.

use rsf_net::{Packet, Payload, VoiceDataC2S, VoiceDataS2C};

use super::damage_fixture::player;
use super::harness::{Harness, packets};
use crate::entity::player::Player;
use crate::entity::{Networkable, Transform};
use crate::math::Vec3;

fn voice(out: &[crate::net::NetCommand], conn: u64) -> Vec<VoiceDataS2C> {
    packets(out, conn)
        .into_iter()
        .filter_map(|p| match p {
            Packet::VoiceDataS2C(v) => Some(*v),
            _ => None,
        })
        .collect()
}

fn place(h: &mut Harness, conn: u64, x: f32) {
    let e = player(h, conn);
    h.sim.world_mut().get_mut::<Transform>(e).unwrap().position = Vec3::new(x, 10.0, 0.0);
}

#[test]
fn voice_reaches_connections_in_range() {
    let mut h = Harness::new();
    for (conn, user, x) in [(1, 7, 0.0), (2, 8, 99.0), (3, 9, 140.0)] {
        h.join(conn, user);
        place(&mut h, conn, x);
    }
    let speaker = player(&h, 1);
    let id = h.sim.world().get::<Networkable>(speaker).unwrap().id.0;
    let want = VoiceDataS2C { entity: id, data: vec![1, 2, 3] };

    let out = h.send(1, VoiceDataC2S(vec![1, 2, 3]).encode().unwrap());
    assert_eq!(voice(&out, 1), std::slice::from_ref(&want), "the speaker's own connection");
    assert_eq!(voice(&out, 2), std::slice::from_ref(&want));
    assert!(voice(&out, 3).is_empty(), "140 m is out of range");

    h.sim.world_mut().get_mut::<Player>(speaker).unwrap().flags |= 0x80_0000;
    let out = h.send(1, VoiceDataC2S(vec![1, 2, 3]).encode().unwrap());
    assert_eq!(voice(&out, 3), [want], "VoiceRangeBoost adds 50 m");

    let out = h.send(1, VoiceDataC2S(vec![0; 8097]).encode().unwrap());
    assert!((1..=3).all(|c| voice(&out, c).is_empty()), "over maxpacketsize_voicedata");
}
