//! A player's map markers: what each marker RPC keeps and sends back in `Client_ReceiveMarkers`.

use std::time::Duration;

use rsf_net::{NetReader, Packet, Payload, RpcMessage};
use rsf_proto::generated::protobuf::{MapNote, MapNoteList};
use rsf_proto::{Limits, Message};

use super::harness::*;
use crate::combat::map_markers::{find_unused_number_name, find_unused_point_of_interest_colour};
use crate::entity::rpc::CLIENT_RECEIVE_MARKERS;
use crate::entity::rpc_server::ids;

fn call(h: &mut Harness, name_id: u32, args: Vec<u8>) -> Option<Vec<MapNote>> {
    let out = h.send(1, RpcMessage { entity: A_ID, name_id, args }.encode().unwrap());
    h.advance(Duration::from_millis(2100));
    packets(&out, 1).into_iter().find_map(|p| match p {
        Packet::RpcMessage(r) if r.name_id == CLIENT_RECEIVE_MARKERS => {
            Some(NetReader::new(&r.args).proto::<MapNoteList>(Limits::rpc()).unwrap().notes)
        }
        _ => None,
    })
}

fn note(label: &str, colour_index: i32) -> MapNote {
    MapNote { note_type: 1, label: Some(label.into()), colour_index, ..Default::default() }
}

fn add(h: &mut Harness, label: &str) -> Option<Vec<MapNote>> {
    call(h, ids::SERVER_ADD_MARKER, note(label, -1).to_bytes().unwrap())
}

fn labels(notes: &[MapNote]) -> Vec<&str> {
    notes.iter().filter_map(|n| n.label.as_deref()).collect()
}

#[test]
fn markers_are_named_coloured_and_limited_to_five() {
    let mut h = Harness::new();
    h.join(1, 7);
    add(&mut h, "auto-name");
    add(&mut h, "a long label");
    let notes = add(&mut h, "auto-name").unwrap();
    assert_eq!(labels(&notes), ["1", "A LONG LAB", "2"]);
    assert_eq!(notes.iter().map(|n| n.colour_index).collect::<Vec<_>>(), [0, 1, 2]);
    add(&mut h, "x");
    assert_eq!(add(&mut h, "y").map(|n| n.len()), Some(5));
    assert_eq!(add(&mut h, "z"), None, "the sixth is refused with a toast");
}

#[test]
fn markers_are_updated_and_removed_by_index() {
    let mut h = Harness::new();
    h.join(1, 7);
    add(&mut h, "a");
    add(&mut h, "b");
    let update = |i: i32| [i.to_le_bytes().to_vec(), note("c", 4).to_bytes().unwrap()].concat();
    let notes = call(&mut h, ids::SERVER_UPDATE_MARKER, update(1)).unwrap();
    assert_eq!((labels(&notes), notes[1].colour_index), (vec!["A", "C"], 4));
    assert_eq!(call(&mut h, ids::SERVER_UPDATE_MARKER, update(2)), None);
    assert_eq!(call(&mut h, ids::SERVER_REMOVE_POINT_OF_INTEREST, (-1i32).to_le_bytes().to_vec()), None);
    let notes = call(&mut h, ids::SERVER_REMOVE_POINT_OF_INTEREST, 0i32.to_le_bytes().to_vec()).unwrap();
    assert_eq!(labels(&notes), ["C"]);
    call(&mut h, ids::SERVER_CLEAR_POINTS_OF_INTEREST, Vec::new());
    assert_eq!(call(&mut h, ids::SERVER_REQUEST_MARKERS, Vec::new()), Some(Vec::new()));
}

#[test]
fn markers_and_the_death_marker_are_still_there_after_a_restart() {
    let file = std::env::temp_dir().join(format!("rsf-markers-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let boot = || {
        let mut h = Harness::with(|c| c.player_states = Some(Some(file.clone())));
        h.join(1, 7);
        h
    };
    let mut h = boot();
    add(&mut h, "home");
    let me = h.sim.world().resource::<crate::entity::NetIndex>().0[&crate::entity::NetId(A_ID)];
    let at = rsf_physics::Vec3 { x: 5.0, y: 6.0, z: 7.0 };
    crate::combat::death_marker::log_death_marker(h.sim.world_mut(), me, at);
    let before = call(&mut h, ids::SERVER_REQUEST_MARKERS, Vec::new()).unwrap();
    assert_eq!(before.iter().map(|n| n.note_type).collect::<Vec<_>>(), [0, 1]);
    crate::persist::player_states::save_player_states(h.sim.world_mut());
    drop(h);
    let mut h = boot();
    assert_eq!(call(&mut h, ids::SERVER_REQUEST_MARKERS, Vec::new()), Some(before));
    call(&mut h, ids::SERVER_CLEAR_MAP_MARKERS, Vec::new());
    crate::persist::player_states::save_player_states(h.sim.world_mut());
    drop(h);
    assert_eq!(call(&mut boot(), ids::SERVER_REQUEST_MARKERS, Vec::new()), Some(Vec::new()));
    std::fs::remove_file(&file).unwrap();
}

/// The bodies are from vanilla's taps (combat2-eats-s18, clans-roles-s18).
#[test]
fn a_note_ends_at_a_zero_key_and_kicks_only_when_malformed() {
    let mut h = Harness::new();
    h.join(1, 7);
    let body = [0x00, 0xf8, 0x8c, 0x07, 0xf9, 0x4c, 0x96, 0xdf];
    assert_eq!(call(&mut h, ids::SERVER_ADD_MARKER, body.to_vec()).map(|n| n.len()), Some(1));
    let update = [&0i32.to_le_bytes()[..], &body[..]].concat();
    assert_eq!(call(&mut h, ids::SERVER_UPDATE_MARKER, update).map(|n| n.len()), Some(1));
    let out = h.send(1, RpcMessage { entity: A_ID, name_id: ids::SERVER_ADD_MARKER, args: vec![0xbe] }.encode().unwrap());
    assert_eq!(kicked(&out, 1).as_deref(), Some("RPC Error in Server_AddMarker"));
}

#[test]
fn unused_names_and_colours_run_out() {
    let all: Vec<MapNote> = (0..6).map(|i| note(&(i + 1).to_string(), i)).collect();
    assert_eq!(find_unused_number_name(&all, 100), Some(7));
    assert_eq!(find_unused_number_name(&all, 7), None);
    assert_eq!(find_unused_point_of_interest_colour(&all), 6);
}
