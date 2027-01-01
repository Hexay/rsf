//! Secrets vanilla's `Save` overrides write for the disk or for an entitled viewer only, once a save held them: what a
//! stranger and an entitled player get (snapshot and update), and that the next save keeps them.

use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{self as pb, Entity as ProtoEntity};

use super::base_fixture::WOODBOX;
use super::base_harness::{base, deploy};
use super::harness::*;
use super::lock_code_secrets::{FRIEND, STRANGER, find, loaded, updates};
use super::loot_refused::retype;
use super::privilege::cupboard;
use super::saved::{entities, uid};
use crate::entity::save::{SaveInfo, save};
use crate::entity::saved::Restored;

struct Case {
    class: &'static str,
    record: fn(&mut ProtoEntity),
    /// Which of its secrets a message holds.
    held: fn(&ProtoEntity) -> Vec<&'static str>,
    /// Which of its secrets a message holds as the record does.
    kept: fn(&ProtoEntity) -> Vec<&'static str>,
}

const MATE: u64 = 9;
const SCRAP: i32 = -932_201_673;

fn text() -> Option<String> {
    Some("7391".into())
}

fn names(rows: &[(bool, &'static str)]) -> Vec<&'static str> {
    rows.iter().filter(|r| r.0).map(|r| r.1).collect()
}

/// A case whose whole message is the disk's.
macro_rules! whole {
    ($class:literal, $field:ident, $record:expr) => {
        Case {
            class: $class,
            record: |e| e.$field = Some(Box::new($record)),
            held: |m| names(&[(m.$field.is_some(), stringify!($field))]),
            kept: |m| names(&[(m.$field.as_deref() == Some(&$record), stringify!($field))]),
        }
    };
}

/// A case whose message goes to a stranger without `$f`.
macro_rules! part {
    ($class:literal, $field:ident, $ty:ident { $($f:ident: $v:expr),+ }) => {
        Case {
            class: $class,
            record: |e| e.$field = Some(Box::new(pb::$ty { $($f: $v,)+ ..Default::default() })),
            held: |m| m.$field.as_deref().map_or_else(Vec::new, |m| {
                let none = pb::$ty::default();
                names(&[$((m.$f != none.$f, concat!(stringify!($field), ".", stringify!($f)))),+])
            }),
            kept: |m| m.$field.as_deref().map_or_else(Vec::new, |m| {
                names(&[$((m.$f == $v, concat!(stringify!($field), ".", stringify!($f)))),+])
            }),
        }
    };
}

fn private() -> pb::CodeLockPrivate {
    pb::CodeLockPrivate { code: text(), users: vec![FRIEND], guest_code: text(), guest_users: vec![MATE] }
}

fn team() -> pb::PlayerTeam {
    let members = [FRIEND, MATE].map(|user_id| pb::PlayerTeamTeamMember { user_id, display_name: Some(format!("player{user_id}")), ..Default::default() });
    pb::PlayerTeam { team_id: 3, team_leader: FRIEND, members: members.into(), ..Default::default() }
}

fn items() -> pb::ItemContainer {
    pb::ItemContainer { contents: vec![pb::Item { itemid: SCRAP, amount: 5, ..Default::default() }], ..Default::default() }
}

/// An NPC wearing something with an insert in it.
fn dressed() -> pb::BasePlayer {
    let mut wear = items();
    wear.contents[0].contents = Some(Box::new(items()));
    let inventory = pb::PlayerInventory { inv_wear: Some(Box::new(wear)), ..Default::default() };
    pb::BasePlayer { inventory: Some(Box::new(inventory)), ..Default::default() }
}

/// What a victim's reclaim entry holds.
fn reclaim() -> pb::ReclaimManagerReclaimInfo {
    let full = || Some(Box::new(items()));
    pb::ReclaimManagerReclaimInfo {
        victim_id: FRIEND,
        main_inventory: full(),
        wear_inventory: full(),
        belt_inventory: full(),
        backpack_inventory: full(),
        reclaim_id: 1,
    }
}

fn inserts(m: &ProtoEntity) -> Vec<&'static str> {
    let wear = m.base_player.as_deref().and_then(|p| p.inventory.as_deref()?.inv_wear.as_deref());
    names(&[(wear.is_some_and(|c| c.contents.iter().any(|i| i.contents.is_some())), "inserts in what it wears")])
}

const CASES: &[Case] = &[
    // a 0 reads as Generic (ItemContainer.Load), so no save holds one
    part!("HorseCorpse", lootable_corpse, LootableCorpse {
        private_data: Some(Box::new(pb::LootableCorpsePrivate { container: vec![pb::ItemContainer { allowed_contents: 1, ..items() }] }))
    }),
    whole!("ComputerStation", computer_station, pb::ComputerStation { bookmarks: Some("OUTDOOR2057;MYBASE1".into()) }),
    whole!("StaticComputerStation", computer_station, pb::ComputerStation { bookmarks: Some("OUTDOOR2057;MYBASE1".into()) }),
    whole!("MountedWeapon", mounted_weapon, pb::MountedWeapon { ammo_item_id: -1_211_166_256, ammo_stack_size: 30 }),
    whole!("ReclaimManager", reclaim_manager, pb::ReclaimManager { reclaim_entries: vec![reclaim()], last_reclaim_id: 1 }),
    Case {
        class: "IndustrialCrafter",
        record: |e| e.industrial_crafter = Some(Box::new(pb::IndustrialCrafter { currently_crafting: SCRAP, currently_crafting_amount: 5 })),
        held: |m| names(&[(m.industrial_crafter.is_some(), "industrial_crafter")]),
        // `Load` completes the craft: the next save has none
        kept: |m| names(&[(m.industrial_crafter.is_none(), "industrial_crafter")]),
    },
    Case { class: "ScientistNPC", record: |e| e.base_player = Some(Box::new(dressed())), held: inserts, kept: inserts },
    whole!("ContainerCorpse", container_corpse, pb::ContainerCorpseData { lock_owner_id: FRIEND, ..Default::default() }),
    whole!("StaticRespawnArea", static_respawn, pb::StaticRespawnAreaData { authorized_users: vec![FRIEND] }),
    part!("ApartmentRoom", apartment_room, ApartmentRoom { owners: vec![FRIEND] }),
    part!("RentableShop", rentable_shop, RentableShop {
        stored_item_ids: vec![FRIEND], stored_items: vec![pb::ItemContainer { allowed_contents: 1, ..Default::default() }], stored_item_timestamp: vec![9]
    }),
    whole!("CommandBlock", command_block, pb::CommandBlock { current_command: text(), last_player_id: FRIEND }),
    whole!("KeyLock", key_lock, pb::KeyLock { code: 1234 }),
    part!("CodeLock", code_lock, CodeLock { pv: Some(Box::new(private())) }),
    whole!("SmartAlarm", smart_alarm, pb::SmartAlarm { subscriptions: vec![FRIEND], ..Default::default() }),
    whole!("WhitelistLootContainer", whitelist, pb::Whitelist { users: vec![FRIEND] }),
    part!("RelationshipManager", relationship_manager, RelationshipManager { team_list: vec![team()], relationships: vec![Default::default()] }),
    part!("DeepSeaManager", deep_sea_manager, DeepSeaManager { food_paid: vec![FRIEND] }),
    part!("DieselEngine", diesel_engine, DieselEngine { started_by_player: FRIEND }),
    whole!("VendingMachine", vending_machine_stats, pb::VendingMachineStats {
        customers: vec![FRIEND], customers_visits: vec![2], ..Default::default()
    }),
    part!("RFTimedExplosive", explosive, TimedExplosive { freq: 4321 }),
    part!("RFBroadcaster", io_entity, IOEntity { generic_int1: 4321 }),
    part!("RFReceiver", io_entity, IOEntity { generic_int1: 4321 }),
    part!("SleepingBag", sleeping_bag, SleepingBag { deployer_id: FRIEND, favourite: true }),
];

const FIRST: u64 = 6000;

fn server() -> (Harness, Vec<u64>) {
    let types: Vec<_> = CASES.iter().enumerate().map(|(i, c)| (FIRST + i as u64, 100 + i as u32, c.class)).collect();
    (loaded(&types, |i, e| (CASES[i].record)(e)), types.iter().map(|t| t.0).collect())
}

/// The secrets of `CASES` in `sent`, by class; a class never sent counts too.
fn found(sent: &[ProtoEntity], to: &str, out: &mut Vec<String>) {
    for (i, Case { class, held, .. }) in CASES.iter().enumerate() {
        let msgs: Vec<_> = sent.iter().filter(|m| uid(m) == FIRST + i as u64).collect();
        if msgs.is_empty() {
            out.push(format!("{class}: not sent, {to}"));
        }
        let mut names: Vec<_> = msgs.into_iter().flat_map(held).collect();
        names.dedup();
        out.extend(names.into_iter().map(|f| format!("{class}: {f}, {to}")));
    }
}

#[test]
fn a_stranger_gets_no_secret_of_a_save() {
    let (mut h, ids) = server();
    let mut leaks = Vec::new();
    h.join(1, FRIEND);
    found(&entities(&packets(&h.join(2, STRANGER), 2)), "snapshot", &mut leaks);
    found(&updates(&mut h, &ids)[1], "update", &mut leaks);
    assert!(leaks.is_empty(), "{} secrets sent: {leaks:#?}", leaks.len());
}

/// Load, send to a player, save: every value as loaded.
#[test]
fn the_next_save_keeps_every_secret() {
    let (mut h, ids) = server();
    h.join(1, FRIEND);
    h.join(2, STRANGER);
    updates(&mut h, &ids);
    let mut lost = Vec::new();
    for (case, &id) in CASES.iter().zip(&ids) {
        let mut record = ProtoEntity::default();
        (case.record)(&mut record);
        let e = find(&mut h, id).unwrap();
        let disk = save(h.sim.world(), e, SaveInfo::disk(1.0, 1)).unwrap();
        let kept = (case.kept)(&disk);
        lost.extend((case.held)(&record).into_iter().filter(|f| !kept.contains(f)).map(|f| format!("{}: {f}", case.class)));
    }
    assert!(lost.is_empty(), "lost on disk: {lost:#?}");
}

/// A cupboard that no longer stands: a box without a lock names it to everybody.
const PRIVILEGE: u64 = 6103;
const ENTITLED: [(u64, u32, &str); 5] = [
    (6100, 200, "ApartmentRoom"),
    (6101, 201, "RentableShop"),
    (6102, 202, "DeepSeaManager"),
    (6104, 204, "DisplayingBoxStorage"),
    (6105, 205, "RelationshipManager"),
];

fn box_of(privilege: u64) -> Box<pb::DisplayingBoxStorage> {
    Box::new(pb::DisplayingBoxStorage { privelege_entity_id: NetworkableId(privilege), ..Default::default() })
}

/// What a viewer gets: the room's owners, whether the shop stores its items, whether it paid the toll, the box's privilege.
type Seen = (Vec<u64>, bool, bool, u64);

fn seen(sent: &[ProtoEntity]) -> Seen {
    let of = |i: usize| sent.iter().rev().find(|m| uid(m) == ENTITLED[i].0).unwrap_or_else(|| panic!("{} not sent", ENTITLED[i].2));
    (
        of(0).apartment_room.as_ref().unwrap().owners.clone(),
        of(1).rentable_shop.as_ref().unwrap().has_stored_items,
        of(2).deep_sea_manager.as_ref().unwrap().local_player_paid_food_toll,
        of(3).displaying_box_storage.as_ref().unwrap().privelege_entity_id.0,
    )
}

/// The first joiner's message fills the shared cache, so each entitled player also joins before the stranger and after.
#[test]
fn an_entitled_player_gets_what_vanilla_sends() {
    let expected = |user| match user {
        FRIEND => (vec![FRIEND], true, true, PRIVILEGE),
        MATE => (vec![FRIEND], false, false, PRIVILEGE),
        _ => (vec![], false, false, PRIVILEGE),
    };
    for users in [[FRIEND, STRANGER], [STRANGER, FRIEND], [MATE, STRANGER], [STRANGER, MATE]] {
        let mut h = loaded(&ENTITLED, |i, e| match i {
            0 => e.apartment_room = Some(Box::new(pb::ApartmentRoom { owners: vec![FRIEND], ..Default::default() })),
            1 => {
                let stored_items = vec![pb::ItemContainer::default()];
                e.rentable_shop = Some(Box::new(pb::RentableShop { stored_item_ids: vec![FRIEND], stored_items, ..Default::default() }));
            }
            2 => e.deep_sea_manager = Some(Box::new(pb::DeepSeaManager { food_paid: vec![FRIEND], ..Default::default() })),
            3 => e.displaying_box_storage = Some(box_of(PRIVILEGE)),
            _ => e.relationship_manager = Some(Box::new(pb::RelationshipManager { team_list: vec![team()], ..Default::default() })),
        });
        for (conn, user) in [(1, users[0]), (2, users[1])] {
            let sent = entities(&packets(&h.join(conn, user), conn));
            assert_eq!(seen(&sent), expected(user), "snapshot, {user} of {users:?}");
        }
        for (sent, user) in updates(&mut h, &ENTITLED.map(|t| t.0)).iter().zip(users) {
            assert_eq!(seen(sent), expected(user), "update, {user} of {users:?}");
        }
    }
}

#[test]
fn a_box_names_its_standing_cupboard_to_the_authorized_only() {
    let (mut b, f) = base(1.5, 0.0, 50);
    let (tc, _) = cupboard(&mut b, &f);
    retype(&mut b, &["DisplayingBoxStorage", "BoxStorage"]);
    let (placed, _) = deploy(&mut b, &f, "box.wooden", WOODBOX, rsf_physics::v3(-1.0, 0.0, 1.0));
    let id = uid(&placed);
    let bx = find(&mut b.h, id).unwrap();
    let record = ProtoEntity { displaying_box_storage: Some(box_of(tc)), ..placed };
    b.h.sim.world_mut().entity_mut(bx).insert(Restored(record));
    let named = |sent: &[ProtoEntity]| {
        let m = sent.iter().rev().find(|m| uid(m) == id).expect("no box sent");
        m.displaying_box_storage.as_ref().unwrap().privelege_entity_id.0
    };
    let snapshot = entities(&packets(&b.h.join(2, STRANGER), 2));
    assert_eq!(named(&snapshot), 0, "a stranger's snapshot");
    let sent = updates(&mut b.h, &[id]);
    assert_eq!(sent.each_ref().map(|s| named(s)), [tc, 0], "the update of its owner and of a stranger");

    let cupboard = find(&mut b.h, tc).expect("no cupboard");
    crate::privilege::cupboard::add_player(b.h.sim.world_mut(), cupboard, STRANGER);
    assert_eq!(updates(&mut b.h, &[id]).each_ref().map(|s| named(s)), [tc, tc], "both authorized");
}
