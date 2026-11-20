//! The A2S_INFO responder: challenge first, then the info reply with `ptrak` in the keywords.

use std::net::SocketAddr;

use crate::net::query::{QueryInfo, Responder};

const REQUEST: &[u8] = b"\xFF\xFF\xFF\xFFTSource Engine Query\0";

#[test]
fn a2s_info_answers_after_the_challenge() {
    let r = Responder::new(QueryInfo {
        name: "rsf test".into(),
        map: "Procedural Map".into(),
        game_port: 28015,
        max_players: 500,
        born: 1_700_000_000,
    });
    let from: SocketAddr = "127.0.0.1:50000".parse().unwrap();
    let challenge = r.respond(from, REQUEST, 0).unwrap();
    assert_eq!(&challenge[..5], b"\xFF\xFF\xFF\xFFA");
    let mut again = REQUEST.to_vec();
    again.extend_from_slice(&challenge[5..9]);
    let info = r.respond(from, &again, 2).unwrap();
    assert_eq!(&info[..6], b"\xFF\xFF\xFF\xFFI\x11");
    let text = String::from_utf8_lossy(&info);
    for part in [
        "rsf test\0Procedural Map\0rust\0Rust\0",
        "2635\0",
        "ptrak",
        "cp2,",
    ] {
        assert!(text.contains(part), "{part} in {text:?}");
    }
    assert_eq!(
        &info[info.len() - 8..],
        &252_490u64.to_le_bytes(),
        "EDF game id last"
    );
    assert!(
        r.respond(from, b"\xFF\xFF\xFF\xFFU\xFF\xFF\xFF\xFF", 0)
            .is_none()
    );
}
