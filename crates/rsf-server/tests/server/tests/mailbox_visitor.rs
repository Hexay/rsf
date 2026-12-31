//! A mailbox in someone else's building privilege: a visitor's session is on the `InputContainer`,
//! `RPC_Submit` moves its items into the inventory, which only the owner sees.

use super::base_fixture::*;
use super::base_harness::*;
use super::building::id_of;
use super::building_harness::*;
use super::loot_refused::retype;
use super::privilege::{cupboard, entity};
use crate::base::flags::ON;
use crate::entity::inventory::PlayerInventory;
use crate::item::moves::MAIN;
use crate::loot::LootInventory;
use crate::loot::panel::RPC_OPEN_LOOT;
use crate::truth::mailbox::MailboxFields;
use crate::truth::{Prefabs, StringPool};

const SUBMIT: u32 = 131_727_457;
const MAIL_DROP: &str = "assets/test/maildrop.prefab";
const OWNER_PANEL: &str = "mailboxcontents";
const WOOD: i32 = -151_838_493;

/// Player 1's mailbox under their cupboard, and player 2 beside it: (its id, its storage's uid).
pub(super) fn mailbox() ->(Builder, u64, u64) {
    let (mut b, f) = base(1.5, 0.0, 50);
    cupboard(&mut b, &f);
    retype(&mut b, &["Mailbox"]);
    let w = b.h.sim.world_mut();
    let mut prefabs = w.resource_mut::<Prefabs>();
    prefabs.get_mut(WOODBOX).unwrap().fields.base.mailbox = Some(MailboxFields {
        owner_panel: OWNER_PANEL.into(),
        mail_drop_sound: Some(MAIL_DROP.into()),
        input_slot_count: 1,
        ..Default::default()
    });
    w.resource_mut::<StringPool>().insert(MAIL_DROP, 0x7100_0021);
    let (bx, _) = deploy(&mut b, &f, "box.wooden", WOODBOX, origin_offset());
    let id = id_of(&bx);
    let e = entity(&b, id).unwrap();
    let storage = b.h.sim.world().get::<LootInventory>(e).unwrap().0.uid;
    let at = b.h.sim.world().get::<crate::entity::Transform>(b.player()).unwrap().position;
    second_player(&mut b, at);
    (b, id, storage)
}

#[test]
fn a_visitor_gets_the_input_container_and_the_owner_the_storage() {
    let (mut b, id, storage) = mailbox();
    let ps = rpc_from(&mut b, 2, id, RPC_OPEN_LOOT, Vec::new());
    let shown = last_loot(&ps, &b).expect("a visitor may open it").containers;
    assert_eq!((shown.len(), shown[0].slots), (1, 1));
    assert_ne!(shown[0].uid.0, storage);

    let ps = rpc(&mut b, id, RPC_OPEN_LOOT, Vec::new());
    assert_eq!(last_loot(&ps, &b).unwrap().containers[0].uid.0, storage);
}

#[test]
fn a_submitted_letter_moves_from_the_input_into_the_storage() {
    let (mut b, id, _) = mailbox();
    let e = entity(&b, id).unwrap();
    rpc_from(&mut b, 2, id, RPC_OPEN_LOOT, Vec::new());
    let visitor = entity(&b, player_id(&b, 2)).unwrap();
    let w = b.h.sim.world_mut();
    let letter = crate::gather::give::create(w, WOOD, 3).unwrap();
    let uid = letter.uid;
    w.get_mut::<PlayerInventory>(visitor).unwrap().containers.0[MAIN].insert(letter).unwrap();
    crate::loot::deposit::move_to_loot(w, visitor, e, 0, uid, -1, 3);
    assert!(w.get::<LootInventory>(e).unwrap().0.items.is_empty(), "not submitted yet");

    let ps = rpc_from(&mut b, 2, id, SUBMIT, Vec::new());
    assert_eq!(effects(&ps, &b), [MAIL_DROP]);
    let w = b.h.sim.world();
    assert_eq!(w.get::<LootInventory>(e).unwrap().0.items.iter().map(|i| i.uid).collect::<Vec<_>>(), [uid]);
    assert_ne!(world_flags(&b, id) & ON, 0, "new mail");
}

/// `GameInfo.HasAchievements` is off on an unofficial server.
#[test]
fn a_submitted_note_sends_no_achievement() {
    let (mut b, id, _) = mailbox();
    let e = entity(&b, id).unwrap();
    let w = b.h.sim.world_mut();
    w.resource_mut::<StringPool>().insert("RecieveAchievement", 0x7100_0022);
    let mut note = crate::gather::give::create(w, WOOD, 1).unwrap();
    note.itemid = 1_414_245_162;
    w.get_mut::<crate::base::mailbox::MailboxInput>(e).unwrap().0.insert(note).unwrap();
    let ps = rpc_from(&mut b, 2, id, SUBMIT, Vec::new());
    assert_eq!(effects(&ps, &b), [MAIL_DROP], "submitted");
    assert!(rpcs(&ps, &b, "RecieveAchievement").is_empty());
}

#[test]
fn a_visitor_takes_back_only_what_is_still_in_the_input() {
    let (mut b, id, _) = mailbox();
    let e = entity(&b, id).unwrap();
    let visitor = entity(&b, player_id(&b, 2)).unwrap();
    let w = b.h.sim.world_mut();
    let kept = crate::gather::give::create(w, WOOD, 1).unwrap();
    let uid = kept.uid;
    w.get_mut::<LootInventory>(e).unwrap().0.insert(kept).unwrap();
    rpc_from(&mut b, 2, id, RPC_OPEN_LOOT, Vec::new());
    let args = [&uid.to_le_bytes()[..], &0u64.to_le_bytes(), &[0xff], &1u32.to_le_bytes(), &0i32.to_le_bytes()].concat();
    let w = b.h.sim.world_mut();
    assert!(!crate::loot::panel::move_from_loot(w, visitor, &args).unwrap(), "the storage's items are not loot");
    assert_eq!(w.get::<LootInventory>(e).unwrap().0.items.len(), 1);
}
