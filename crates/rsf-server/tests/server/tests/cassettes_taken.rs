//! A recorded tape on the ways out of its recorder: dropped, swapped, and wiped by an admin.

use rsf_deploy::file_storage::{Kind, crc};

use super::cassettes::{BOX, TAPE_ITEM, Tape, heard, ogg, saved};
use super::damage_fixture::player;
use super::metabolism_fixture::{give, rpc};
use crate::deployable::ctx;
use crate::entity::inventory::PlayerInventory;
use crate::entity::rpc_inventory::{ITEM_CMD, MOVE_ITEM};
use crate::entity::world_item::WorldItem;
use crate::entity::{NetId, NetIndex};
use crate::loot::LootInventory;

fn recorded() -> Tape {
    let mut t = Tape::new();
    t.insert();
    t.record(&ogg(5));
    t
}

#[test]
fn a_tape_dropped_out_of_the_recorder_leaves_it() {
    let mut t = recorded();
    let me = ctx::net_id(t.f.h.sim.world(), player(&t.f.h, 1));
    let args = [&t.uid.to_le_bytes()[..], &4u32.to_le_bytes(), b"drop"].concat();
    let mut out = t.f.h.send(1, rpc(me, ITEM_CMD, args));
    out.extend(t.f.wait(0.3));
    assert_eq!(heard(&out, 2), [("Client_OnCassetteRemoved", 0)]);
    assert_eq!(t.state(), (crc(&ogg(5), Kind::Ogg), 0));
    let w = t.f.h.sim.world();
    let tape = w.resource::<NetIndex>().0[&NetId(t.id)];
    let on = crate::children::parent_of(w, tape).unwrap();
    assert_eq!(w.get::<WorldItem>(on).map(|i| i.0.uid), Some(t.uid));
}

#[test]
fn a_tape_swapped_inside_a_recorder_in_an_opened_box_takes_the_others_place() {
    let mut t = recorded();
    let into = t.inside_recorder();
    let (e, _) = t.deployed(BOX);
    let a = player(&t.f.h, 1);
    let w = t.f.h.sim.world_mut();
    let recorder = w.get_mut::<PlayerInventory>(a).unwrap().containers.0.iter_mut().find_map(|c| c.remove(t.recorder.0)).unwrap();
    w.get_mut::<LootInventory>(e).unwrap().0.insert(recorder).unwrap();
    let (other, _) = give(&mut t.f.h, 1, TAPE_ITEM, 1);
    let inv = t.f.h.sim.world().get::<PlayerInventory>(a).unwrap();
    let other_id = inv.containers.item(other).unwrap().instance_data.as_ref().unwrap().sub_entity.0;
    let me = ctx::net_id(t.f.h.sim.world(), a);
    let args = [&other.to_le_bytes()[..], &into.to_le_bytes(), &[0], &1u32.to_le_bytes(), &0i32.to_le_bytes()].concat();
    t.f.h.send(1, rpc(me, MOVE_ITEM, args));
    t.f.wait(0.3);
    let holder = |id: u64| saved(t.f.h.sim.world(), id).cassette.unwrap().holder.0;
    assert_eq!((holder(t.id), holder(other_id)), (0, t.recorder.1));
}

#[test]
fn an_admin_clears_the_tapes_of_one_player_or_all() {
    let mut t = recorded();
    let user = saved(t.f.h.sim.world(), t.id).cassette.unwrap().creator_steam_id;
    let mut run = |line: String| crate::console::run_server(t.f.h.sim.world_mut(), &line).unwrap_or_default();
    assert_eq!(run(format!("cassette.clearcassettesbyuser {}", user + 1)), format!("Deleted 0 cassettes recorded by {}", user + 1));
    assert_eq!(run(format!("cassette.clearcassettesbyuser {user}")), format!("Deleted 1 cassettes recorded by {user}"));
    assert_eq!(run("cassette.clearcassettes".to_owned()), "Deleted the contents of 0 cassettes");
    assert_eq!(t.state().0, 0);
}
