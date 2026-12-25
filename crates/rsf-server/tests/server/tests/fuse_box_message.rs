//! A `PowergridFuseBox`'s network message: the one container that shows everybody what is in it.

use rsf_net::Packet;

use super::base_fixture::*;
use super::base_harness::*;
use super::building::id_of;
use super::building_harness::*;
use super::harness::packets;
use super::loot_refused::retype;
use super::privilege::entity;
use super::saved::{entities, uid};
use crate::entity::NetworkDirty;
use crate::io::grid;
use crate::io::grid_decay::deterioration_tick;
use crate::loot::LootInventory;
use crate::loot::panel::RPC_OPEN_LOOT;

const WOOD: i32 = -151_838_493;
const TORCH: i32 = 795_236_088;

/// The box's messages in `ps`: what each shows in its slots.
fn shown(ps: &[Packet], id: u64) -> Vec<Option<Vec<(i32, i32)>>> {
    let sent = entities(ps).into_iter().filter(|m| uid(m) == id);
    sent.map(|m| Some(m.storage_box?.contents?.contents.iter().map(|i| (i.slot, i.itemid)).collect())).collect()
}

fn opened(class: Option<&str>) -> (Builder, u64, u64) {
    let (mut b, f) = base(1.5, 0.0, 50);
    let (bx, _) = deploy(&mut b, &f, "box.wooden", WOODBOX, origin_offset());
    let id = id_of(&bx);
    if let Some(c) = class {
        retype(&mut b, &[c]);
    }
    let ps = rpc(&mut b, id, RPC_OPEN_LOOT, Vec::new());
    let c = last_loot(&ps, &b).unwrap().containers[0].uid.0;
    advance(&mut b, 300);
    (b, id, c)
}

#[test]
fn a_fuse_put_in_a_powergrid_box_is_sent_to_all() {
    let (mut b, id, c) = opened(Some("PowergridFuseBox"));
    let fuse = b.give_main("wood", 1);
    let mut ps = move_item(&mut b, 1, fuse, c, 2, 1);
    ps.extend(advance(&mut b, 100));
    assert_eq!(shown(&ps, id).last(), Some(&Some(vec![(2, WOOD)])));
    let joined = packets(&b.h.join(2, 8), 2);
    assert_eq!(shown(&joined, id), [Some(vec![(2, WOOD)])]);
}

#[test]
fn a_fuse_that_breaks_in_a_powergrid_box_is_sent_to_all() {
    let (mut b, id, c) = opened(Some("PowergridFuseBox"));
    let fuse = b.give_main("torch", 1);
    move_item(&mut b, 1, fuse, c, 2, 1);
    let e = entity(&b, id).unwrap();
    let w = b.h.sim.world_mut();
    w.get_mut::<LootInventory>(e).unwrap().0.allowed_items = vec![TORCH];
    grid::post_server_load(w);
    advance(&mut b, 100);
    let w = b.h.sim.world_mut();
    // any entity serves as the manager: the tick only asks whether there is one, and since when
    w.resource_mut::<grid::Grid>().adopt_manager(e, -1e9);
    deterioration_tick(w);
    assert!(w.get::<LootInventory>(e).unwrap().0.items.is_empty(), "broken and dropped");
    assert_eq!(shown(&packets(&b.h.advance_updates(), 1), id), [Some(Vec::new())]);
}

#[test]
fn a_plain_box_shows_nothing() {
    let (mut b, id, c) = opened(None);
    let wood = b.give_main("wood", 1);
    move_item(&mut b, 1, wood, c, 2, 1);
    let e = entity(&b, id).unwrap();
    b.h.sim.world_mut().entity_mut(e).insert(NetworkDirty);
    assert_eq!(shown(&packets(&b.h.advance_updates(), 1), id), [None]);
}
