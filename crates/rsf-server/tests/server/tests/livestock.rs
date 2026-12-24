//! Milking and leading (`crate::livestock::{milk, lead}`) on the damage fixture: a trusted player
//! milks a ready cow (milk given, `MilkReady` off until the cooldown's timer fires, the timer
//! saved); a stranger, a bull or a cow not ready gets nothing. Leading sets the flag and the
//! `LeadingPlayer` sync var (sent as `PackedSyncVar`); the leader stops it, the lead breaks past
//! `leadBreakDistance`.

use bevy_ecs::prelude::{Entity, World};
use rsf_net::Packet;
use rsf_proto::generated::protobuf::{LivestockAcquaintance, LivestockAnimal};
use serde_json::{Value, json};

use super::damage_fixture::{Fight, player, truth_files};
use super::harness::packets;
use crate::base::flags;
use crate::entity::invoke::{Invoke, due_at};
use crate::entity::player::Player;
use crate::entity::saved::Restored;
use crate::entity::{Networkable, Transform};
use crate::livestock::{Timer, lead, milk, sync};
use crate::math::Vec3;
use crate::sim::{Content, SimTime};

/// Vanilla's cow.prefab id: the plugin host's proxy types come from the real entities.json.
const COW: u32 = 1_272_743_192;
pub const MILK: i32 = 325_350_919;
const MILK_READY: i32 = flags::RESERVED9;
const LEADING: i32 = flags::RESERVED7;

fn content() -> Content {
    let mut files = truth_files();
    patch_truth(&mut files);
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

/// The cow prefab and the milk item over a fixture's truth files.
pub fn patch_truth(files: &mut [String]) {
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    e.push(json!({"prefabID": COW, "path": "assets/rust.ai/agents/cow/cow.prefab", "type": "Cow",
        "typeChain": ["Cow", "LivestockAnimal", "BaseNPC2", "BaseCombatEntity", "BaseEntity"],
        "fields": {"startHealth": 300.0, "Age": "Adult", "MilkDef": "item:milk", "MilkAmount": 10,
            "MilkCooldown": 300.0}}));
    files[1] = Value::Array(e).to_string();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    items.push(json!({"itemid": MILK, "shortname": "milk", "stackable": 10, "flags": "0",
        "itemType": "Generic", "category": "Food"}));
    files[3] = Value::Array(items).to_string();
}

/// `WriteAutoSaveSyncVars` with no name, partner, leader or home.
pub(super) fn sync_vars(male: bool, genes: i32) -> Vec<u8> {
    let mut b = vec![u8::from(male)];
    b.extend([0u8; 8]);
    b.extend(0u32.to_le_bytes());
    b.extend([0u8; 16]);
    b.extend(genes.to_le_bytes());
    b.extend(0i32.to_le_bytes());
    b
}

/// A ready cow 2 m from A, trusting `userid` for `seconds`.
fn cow(f: &mut Fight, userid: u64, seconds: f32, male: bool) -> Entity {
    let at = Vec3::new(f.a_pos.x + 2.0, f.a_pos.y, f.a_pos.z);
    spawn_cow(f.h.sim.world_mut(), at, userid, seconds, male)
}

/// A ready cow at `at`, trusting `userid` for `seconds`.
pub fn spawn_cow(w: &mut World, at: Vec3, userid: u64, seconds: f32, male: bool) -> Entity {
    let e = crate::entity::spawn::spawn_prefab(w, COW, at, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    crate::lifecycle::server_init(w, e);
    let mut r = w.get_mut::<Restored>(e).unwrap();
    let b = r.0.base_entity.get_or_insert_with(Default::default);
    b.flags |= MILK_READY;
    b.sync_vars = Some(sync_vars(male, 0));
    let acquaintances = vec![LivestockAcquaintance { user_id: userid, seconds }];
    r.0.livestock_animal = Some(Box::new(LivestockAnimal { acquaintances, ..Default::default() }));
    e
}

fn userid(w: &World, p: Entity) -> u64 {
    w.get::<Player>(p).unwrap().userid
}

fn milk_of(w: &World, p: Entity) -> i32 {
    crate::building::pay::get_amount(w, p, MILK)
}

#[test]
fn a_trusted_player_milks_a_ready_cow_until_the_cooldown() {
    let mut f = Fight::with(content());
    let a = player(&f.h, 1);
    let id = userid(f.h.sim.world(), a);
    let c = cow(&mut f, id, 300.0, false);
    let w = f.h.sim.world_mut();
    assert!(milk::try_milk(w, a, c));
    assert_eq!(milk_of(w, a), 10, "MilkAmount × Yield 1 (unrolled genes)");
    assert!(!flags::has(w, c, MILK_READY));
    let now = w.resource::<SimTime>().seconds();
    let due = due_at(w, c, Invoke::Livestock(Timer::EnableMilking)).unwrap();
    assert_eq!(due, now + 300.0, "MilkCooldown / Yield");
    assert!(!milk::try_milk(w, a, c), "not ready again before the timer");
    let uid = w.get::<Networkable>(c).unwrap().id.0;
    let mut timers = Vec::new();
    milk::save(w, uid, now + 100.0, &mut timers);
    assert_eq!((timers[0].id, timers[0].remaining), (5, 200.0));
    milk::enable_milking(w, c);
    assert!(flags::has(w, c, MILK_READY));
}

#[test]
fn strangers_bulls_and_unready_cows_give_no_milk() {
    let mut f = Fight::with(content());
    let a = player(&f.h, 1);
    let id = userid(f.h.sim.world(), a);
    let stranger = cow(&mut f, id, 299.0, false);
    let bull = cow(&mut f, id, 900.0, true);
    let w = f.h.sim.world_mut();
    assert!(!milk::try_milk(w, a, stranger));
    assert!(!milk::try_milk(w, a, bull));
    assert!(flags::has(w, stranger, MILK_READY), "a refusal starts no timer");
    assert_eq!(milk_of(w, a), 0);
}

#[test]
fn an_adopted_cupboard_is_sent_and_saved() {
    let mut f = Fight::with(content());
    let a = player(&f.h, 1);
    let id = userid(f.h.sim.world(), a);
    let c = cow(&mut f, id, 300.0, false);
    let w = f.h.sim.world_mut();
    let uid = w.get::<Networkable>(c).unwrap().id.0;
    let tc = 0x1122_3344_5566u64;
    sync::set_home_tc(w, c, tc);
    let home = |s: &rsf_net::PackedSyncVar| s.mask & 16 != 0 && s.values.windows(8).any(|v| v == tc.to_le_bytes());
    let sent = |out: Vec<Packet>| out.iter().filter(|p| matches!(p, Packet::PackedSyncVar(s) if home(s))).count();
    assert_eq!(sent(packets(&f.wait(0.1), 1)), 1, "HomeTc (weaver id 4) to the group");
    sync::set_home_tc(f.h.sim.world_mut(), c, tc);
    assert_eq!(sent(packets(&f.wait(0.1), 1)), 0, "unchanged");
    let save = crate::world::sav::from_bytes(&crate::persist::write::to_bytes(f.h.sim.world()).0).unwrap();
    let h = super::harness::Harness::with_content(|_| (), crate::sim::Content { save: Some(save), ..content() });
    let c = h.sim.world().resource::<crate::entity::NetIndex>().0[&crate::entity::NetId(uid)];
    assert_eq!(sync::of(h.sim.world(), c).home_tc, tc, "over a save and a load");
}

#[test]
fn leading_sets_the_flag_and_sync_var_until_stopped_or_broken() {
    let mut f = Fight::with(content());
    let a = player(&f.h, 1);
    let id = userid(f.h.sim.world(), a);
    let c = cow(&mut f, id, 300.0, false);
    let w = f.h.sim.world_mut();
    let net = w.get::<Networkable>(a).unwrap().id.0;
    assert!(!lead::try_lead(w, a, c, false), "only the leader stops a lead");
    assert!(lead::try_lead(w, a, c, true));
    assert!(flags::has(w, c, LEADING));
    assert_eq!(sync::of(w, c).leading, net);
    let out = packets(&f.wait(0.1), 1);
    // ServerInit's AnimalName + Genes may share the flush: match the Leading bit and its value
    let leading = |s: &rsf_net::PackedSyncVar| s.mask & 8 != 0 && s.values.windows(8).any(|v| v == net.to_le_bytes());
    let sent = out.iter().filter(|p| matches!(p, Packet::PackedSyncVar(s) if leading(s))).count();
    assert_eq!(sent, 1, "LeadingPlayer (weaver id 3) to the group");
    let w = f.h.sim.world_mut();
    assert!(lead::try_lead(w, a, c, false));
    assert!(!flags::has(w, c, LEADING));
    assert_eq!(sync::of(w, c).leading, 0);
    assert!(lead::try_lead(w, a, c, true));
    w.get_mut::<Transform>(c).unwrap().position.x += 8.0;
    lead::tick_lead(w, c);
    assert!(!flags::has(w, c, LEADING), "past leadBreakDistance 7");
}

#[test]
fn a_stranger_cannot_lead() {
    let mut f = Fight::with(content());
    let a = player(&f.h, 1);
    let c = cow(&mut f, 1, 900.0, false);
    let w = f.h.sim.world_mut();
    assert!(!lead::try_lead(w, a, c, true));
    assert!(!flags::has(w, c, LEADING));
}
