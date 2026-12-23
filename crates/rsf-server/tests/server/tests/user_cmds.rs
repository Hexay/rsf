//! `ServerUserVar` commands answered with a client command or an RPC: `player.cinematic_*`, `cui.*`.

use rsf_net::{ConsoleCommandC2S, Packet, Payload};

use super::harness::*;
use crate::entity::{NetId, Networkable};
use crate::net::NetCommand;
use crate::plugins::COMMUNITY_PREFAB;

fn console(h: &mut Harness, line: &str) -> Vec<NetCommand> {
    h.send(1, ConsoleCommandC2S(line.into()).encode().unwrap())
}

fn lines(out: &[NetCommand]) -> Vec<String> {
    packets(out, 1).into_iter().filter_map(|p| if let Packet::ConsoleCommandS2C(m) = p { Some(m.0) } else { None }).collect()
}

fn rpc_args(out: &[NetCommand], entity: u64) -> Vec<Vec<u8>> {
    packets(out, 1)
        .into_iter()
        .filter_map(|p| match p {
            Packet::RpcMessage(r) if r.entity == entity => Some(r.args),
            _ => None,
        })
        .collect()
}

#[test]
fn an_admins_cinematic_command_comes_back_with_the_id() {
    let mut h = Harness::new();
    h.join(1, 7);
    let p = super::damage_fixture::player(&h, 1);
    crate::entity::sash::set_player_flag(h.sim.world_mut(), p, crate::entity::player::flags::IS_ADMIN, true);
    assert_eq!(lines(&console(&mut h, "player.cinematic_play wave 2")), ["player.cinematic_play wave 2 7"]);
    assert_eq!(lines(&console(&mut h, "player.cinematic_stop")), ["player.cinematic_stop  7"]);
    assert!(lines(&console(&mut h, "player.cinematic_play")).is_empty());
}

#[test]
fn a_player_gets_no_cinematic_command() {
    steam_clients();
    let mut h = Harness::new();
    h.join(1, 7);
    assert!(lines(&console(&mut h, "player.cinematic_play wave")).is_empty());
    assert!(lines(&console(&mut h, "player.cinematic_stop")).is_empty());
}

#[test]
fn the_ui_test_panel_is_sent_from_the_truth_file_only() {
    let dir = std::env::temp_dir().join(format!("rsf-cui-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut h = Harness::with(|c| c.truth = dir.clone());
    h.join(1, 7);
    let id = 900_000;
    h.sim.world_mut().spawn(Networkable { id: NetId(id), prefab_id: COMMUNITY_PREFAB, group: None, creation_frame: 0 });
    assert!(rpc_args(&console(&mut h, "cui.cui_test"), id).is_empty(), "no file, nothing sent");
    let text = r#"[{"Method":"cui::cui_test(ConsoleSystem/Arg)","Value":"[1]"},{"Method":"cui::endtest(ConsoleSystem/Arg)","Value":"P"}]"#;
    std::fs::write(dir.join("cui.json"), text).unwrap();
    assert_eq!(rpc_args(&console(&mut h, "cui.cui_test"), id), [b"\x03\0\0\0[1]".to_vec()]);
    assert_eq!(rpc_args(&console(&mut h, "cui.endtest"), id), [b"\x01\0\0\0P".to_vec()]);
    std::fs::remove_dir_all(&dir).unwrap();
}
