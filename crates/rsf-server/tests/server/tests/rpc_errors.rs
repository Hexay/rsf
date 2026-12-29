//! Vanilla's failure modes of client messages: a handler that throws kicks "RPC Error in
//! <method>", a read in the generated conditionals or the header is "Invalid Packet: RPC
//! Message", async handlers and lenient reads do not kick; MoveItem's error toasts.

use rsf_net::{MessageType, Payload, RpcMessage};

use super::building_harness::commands;
use super::harness::*;
use crate::entity::rpc_inventory::MOVE_ITEM;

const START_CLIMB: u32 = 1_539_133_504;
const UPDATE_ACCESSORY: u32 = 2_137_592_151;
const UPDATE_STEAM_INVENTORY: u32 = 643_458_331;
const ROCK: u64 = A_ID + 4;

fn rpc(entity: u64, name_id: u32, args: Vec<u8>) -> Vec<u8> {
    RpcMessage { entity, name_id, args }.encode().unwrap()
}

fn climb_args(relative: bool, point: [f32; 3], entity: u64) -> Vec<u8> {
    let mut a = vec![u8::from(relative)];
    point.iter().for_each(|f| a.extend(f.to_le_bytes()));
    a.extend(entity.to_le_bytes());
    a
}

fn joined() -> Harness {
    let mut h = Harness::new();
    h.join(1, 7);
    h
}

#[test]
fn a_short_read_in_an_unported_handler_kicks_with_its_method() {
    let mut h = joined();
    let out = h.send(1, rpc(A_ID, UPDATE_ACCESSORY, vec![0, 0, 0]));
    assert_eq!(kicked(&out, 1).as_deref(), Some("RPC Error in UpdateAccessoryOnItem"));
    let mut h = joined();
    let out = h.send(1, rpc(A_ID, UPDATE_ACCESSORY, vec![0; 12]));
    assert_eq!(kicked(&out, 1), None);
}

#[test]
fn guards_run_before_the_reads_and_async_handlers_never_kick() {
    let mut h = joined();
    h.join(2, 8);
    let out = h.send(1, rpc(B_ID, UPDATE_ACCESSORY, vec![0]));
    assert_eq!(kicked(&out, 1), None, "FromOwner fails first");
    let out = h.send(1, rpc(A_ID, UPDATE_STEAM_INVENTORY, vec![1, 2]));
    assert_eq!(kicked(&out, 1), None, "async: the exception is only logged");
}

#[test]
fn a_ported_handler_short_read_is_named_after_the_rpc() {
    let mut h = joined();
    let landed = crate::entity::rpc_server::ids::ON_PLAYER_LANDED;
    let out = h.send(1, rpc(A_ID, landed, vec![1]));
    assert_eq!(kicked(&out, 1).as_deref(), Some("RPC Error in OnPlayerLanded"));
}

#[test]
fn start_climb_validates_input_then_throws_on_a_missing_parent() {
    let mut h = joined();
    let out = h.send(1, rpc(A_ID, START_CLIMB, vec![1, 0, 0]));
    assert_eq!(kicked(&out, 1).as_deref(), Some("Invalid Packet: RPC Message"), "InputValidation reads outside the try");
    let mut h = joined();
    let out = h.send(1, rpc(A_ID, START_CLIMB, climb_args(true, [f32::NAN, 0.0, 0.0], 5)));
    assert_eq!(kicked(&out, 1), None, "a non-finite point is dropped");
    let out = h.send(1, rpc(A_ID, START_CLIMB, climb_args(false, [1.0, 2.0, 3.0], 99_999)));
    assert_eq!(kicked(&out, 1), None, "world point: not mounted, nothing happens");
    let out = h.send(1, rpc(A_ID, START_CLIMB, climb_args(true, [1.0, 2.0, 3.0], 99_999)));
    assert_eq!(kicked(&out, 1).as_deref(), Some("RPC Error in RPC_StartClimb"));
}

/// The kick a fresh player's `method` on itself with `args` earns.
fn own_kick(key: &str, args: &[u8]) -> Option<String> {
    let decls = crate::rpc_surface::by_id();
    let id = *decls.iter().find(|(_, d)| d.iter().any(|d| d.key == key)).unwrap().0;
    let mut h = joined();
    kicked(&h.send(1, rpc(A_ID, id, args.to_vec())), 1)
}

#[test]
fn a_performance_report_that_is_no_report_throws() {
    let args = |proto: &[u8]| [&4u32.to_le_bytes()[..], b"none", proto].concat();
    let key = "BasePlayer.PerformanceReport";
    assert_eq!(own_kick(key, &args(&[0x08, 5, 0x12, 1, b'7'])), None);
    let backwards = args(&[0x12, 1, b'7', 0x08, 5]);
    assert_eq!(own_kick(key, &backwards).as_deref(), Some("RPC Error in PerformanceReport"));
}

#[test]
fn a_fog_image_is_read_only_when_it_is_new() {
    let args = |force: u8, index: u8, crc: u32, num: u32| [&[force, index][..], &crc.to_le_bytes(), &num.to_le_bytes()].concat();
    let key = "BasePlayer.FogImageUpdate";
    let kick = Some("RPC Error in FogImageUpdate".to_owned());
    assert_eq!(own_kick(key, &args(0, 3, 0, 0)), None, "the image it has");
    assert_eq!(own_kick(key, &args(4, 1, 2, 33)), None, "no such number");
    assert_eq!(own_kick(key, &args(0, 3, 9, 0)), kick, "another one, but no bytes");
    assert_eq!(own_kick(key, &args(4, 1, 0, 0)), kick, "forced, but no bytes");
    assert_eq!(own_kick(key, &args(0, 16, 0, 0)), kick, "there are 16");
}

#[test]
fn dropping_no_items_fails_split_items_assertion() {
    let mut args = ROCK.to_le_bytes().to_vec();
    args.extend(b"\x04\0\0\0drop\xff\xff\xff\xff");
    assert_eq!(own_kick("PlayerInventory.ItemCmd", &args).as_deref(), Some("RPC Error in ItemCmd"));
}

#[test]
fn a_world_request_reads_one_int() {
    let world = |body: &[u8]| {
        let mut p = vec![MessageType::World.wire()];
        p.extend(body);
        p
    };
    let mut h = joined();
    let mut junk = 32_767i32.to_le_bytes().to_vec();
    junk.extend([9; 74]);
    assert_eq!(kicked(&h.send(1, world(&junk)), 1), None);
    assert_eq!(kicked(&h.send(1, world(&[1, 0])), 1).as_deref(), Some("Invalid Packet: World"));
}

#[test]
fn move_item_toasts_an_unknown_item_or_container() {
    let toast = |token: &str, english: &str| format!("gametip.showtoast_translated \"5\" \"{token}\" \"{english}\" \"False\"");
    let move_args = |item: u64, container: u64| {
        let mut a = item.to_le_bytes().to_vec();
        a.extend(container.to_le_bytes());
        a.push(0);
        a.extend(0u32.to_le_bytes());
        a.extend(0i32.to_le_bytes());
        a
    };
    let mut h = joined();
    let out = h.send(1, rpc(A_ID, MOVE_ITEM, move_args(u64::MAX, 0)));
    assert!(commands(&packets(&out, 1)).contains(&toast("error_invaliditem", "Invalid item")));
    let out = h.send(1, rpc(A_ID, MOVE_ITEM, move_args(ROCK, 4_294_967_296)));
    assert!(commands(&packets(&out, 1)).contains(&toast("error_invalidcontainer", "Invalid container")));
}
