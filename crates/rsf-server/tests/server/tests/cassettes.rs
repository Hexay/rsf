//! A tape recorded by one player, through the client's RPCs: into the recorder, the boom box and the telephone, for others
//! to hear, and after a restart.

use bevy_ecs::prelude::*;
use rsf_deploy::file_storage::{Kind, crc};
use rsf_net::Packet;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;
use serde_json::{Value, json};

use super::car_lift_car::{id, spawn};
use super::damage_fixture::{Fight, player};
use super::harness::packets;
use super::held_tools::{call, content_and_items};
use super::metabolism_fixture::{give, rpc};
use super::persist::restart;
use crate::base::flags::{ON, RESERVED1};
use crate::deployable::ctx;
use crate::entity::inventory::{PlayerInventory, UPDATED_ITEM_CONTAINER};
use crate::entity::rpc_inventory::MOVE_ITEM;
use crate::entity::save::{SaveInfo, save};
use crate::entity::{NetId, NetIndex};
use crate::loot::LootInventory;
use crate::loot::panel::RPC_OPEN_LOOT;
use crate::math::Vec3;
use crate::net::NetCommand;
use crate::sim::Content;

pub(super) const RECORDER_ITEM: i32 = 762_101;
pub(super) const TAPE_ITEM: i32 = 762_102;
const ROCK_ITEM: i32 = 762_103;
const RECORDER: u32 = 0x7621_0001;
const TAPE: u32 = 0x7621_0002;
pub(super) const BOX: u32 = 0x7621_0003;
const PHONE: u32 = 0x7621_0004;
const REQUEST_FILE: u32 = 7_100_002;
const RECEIVE_FILE: u32 = 7_100_003;
const HEARD: [&str; 4] = ["Client_OnCassetteInserted", "Client_OnCassetteRemoved", "ClientOnCassetteChanged", "ClientToggleVoicemail"];
const FIRST_RPC: u32 = 7_100_010;
const NEW_FILE: &str = "Cassette.Server_MakeNewFile";

fn content() -> Content {
    let (recorder, tape) = ("assets/test/recorder.weapon.prefab", "assets/test/tape.entity.prefab");
    let item = |itemid: i32, name: &str, components: Value| {
        json!({"itemid": itemid, "shortname": name, "stackable": 1, "flags": "0", "itemType": "Generic", "category": "Fun",
            "condition": {"enabled": false, "max": 0.0}, "components": components})
    };
    let holds_tape = json!({"$type": "ItemModCassetteContainer", "CassetteItems": ["item:test.tape"], "capacity": 1, "maxStackSize": 1,
        "containerFlags": "SingleType", "onlyAllowedContents": "Generic", "validItemWhitelist": [], "availableSlots": [], "defaultContents": []});
    let items = vec![
        item(RECORDER_ITEM, "test.recorder", json!([{"$type": "ItemModEntity", "entityPrefab": recorder, "playerOnlyEntity": false}, holds_tape])),
        item(TAPE_ITEM, "test.tape", json!([{"$type": "ItemModCassette", "entityPrefab": tape}])),
        item(ROCK_ITEM, "test.rock", json!([])),
    ];
    let mut content = content_and_items(
        |entities, components| {
            let deployed = json!({"startHealth": 100.0, "inventorySlots": 1, "numSlots": 1, "maxStackSize": 1, "ValidCassettes": ["item:test.tape"]});
            let storage = ["StorageContainer", "DecayEntity", "BaseCombatEntity", "BaseEntity"];
            let io = ["ContainerIOEntity", "IOEntity", "DecayEntity", "BaseCombatEntity", "BaseEntity"];
            for (prefab, path, class, bases, fields) in [
                (RECORDER, recorder, "RecorderTool", &["ThrownWeapon", "AttackEntity", "HeldEntity", "BaseEntity"][..], json!({"handBone": "r_prop"})),
                (TAPE, tape, "Cassette", &["BaseEntity"][..], json!({"MaxCassetteLength": 10.0, "MaximumVoicemailSlots": 1, "PreloadType": "Short"})),
                (BOX, "assets/test/box.deployed.prefab", "DeployableBoomBox", &storage[..], deployed.clone()),
                (PHONE, "assets/test/telephone.deployed.prefab", "Telephone", &io[..], deployed),
            ] {
                let chain = [&[class][..], bases].concat();
                entities.push(json!({"prefabID": prefab, "path": path, "type": class, "typeChain": chain, "fields": fields}));
                components.push(json!({"prefabID": prefab, "path": path, "components": [],
                    "bounds": {"center": {"x": 0.0, "y": 0.3, "z": 0.0}, "extents": {"x": 0.3, "y": 0.3, "z": 0.3}}}));
            }
        },
        items,
    );
    content.truth.pool.insert("SV_RequestFile", REQUEST_FILE);
    content.truth.pool.insert("CL_ReceiveFile", RECEIVE_FILE);
    for (i, name) in (0u32..).zip(HEARD) {
        content.truth.pool.insert(name, FIRST_RPC + i);
    }
    content
}

/// An ogg of `seconds`, as far as `GetOggLength` reads one.
pub(super) fn ogg(seconds: i64) -> Vec<u8> {
    [b"OggS\0\0", &(seconds * 48_000).to_le_bytes()[..], b"vorbis\0\0\0\0\0", &48_000i32.to_le_bytes(), &[0; 32]].concat()
}

fn sized(data: &[u8]) -> Vec<u8> {
    [&u32::try_from(data.len()).unwrap().to_le_bytes(), data].concat()
}

pub(super) struct Tape {
    pub f: Fight,
    pub uid: u64,
    pub id: u64,
    /// The recorder's item and entity.
    pub recorder: (u64, u64),
}

impl Tape {
    /// A carries a recorder and, beside it, a tape.
    pub fn new() -> Self {
        let mut f = Fight::with(content());
        let recorder = give(&mut f.h, 1, RECORDER_ITEM, 1);
        let (uid, _) = give(&mut f.h, 1, TAPE_ITEM, 1);
        let me = player(&f.h, 1);
        let inv = f.h.sim.world().get::<PlayerInventory>(me).unwrap();
        let id = inv.containers.item(uid).unwrap().instance_data.as_ref().unwrap().sub_entity.0;
        f.wait(0.6);
        Self { f, uid, id, recorder }
    }

    pub fn inside_recorder(&self) -> u64 {
        let inv = self.f.h.sim.world().get::<PlayerInventory>(player(&self.f.h, 1)).unwrap();
        inv.containers.item(self.recorder.0).unwrap().contents.as_ref().unwrap().uid
    }

    /// Moves `item` and what the clients hear of it.
    fn move_item(&mut self, item: u64, container: u64) -> Vec<NetCommand> {
        let me = ctx::net_id(self.f.h.sim.world(), player(&self.f.h, 1));
        let args = [&item.to_le_bytes()[..], &container.to_le_bytes(), &[u8::MAX], &1u32.to_le_bytes(), &0i32.to_le_bytes()].concat();
        let mut out = self.f.h.send(1, rpc(me, MOVE_ITEM, args));
        out.extend(self.f.wait(0.3));
        out
    }

    pub fn insert(&mut self) -> Vec<NetCommand> {
        let into = self.inside_recorder();
        self.move_item(self.uid, into)
    }

    /// A deployed thing 1.5 m from A, opened: its entity and container.
    pub fn deployed(&mut self, prefab: u32) -> (Entity, u64) {
        let at = Vec3::new(self.f.a_pos.x, self.f.a_pos.y, self.f.a_pos.z + 1.5);
        let w = self.f.h.sim.world_mut();
        let e = spawn(w, prefab, at, None);
        let id = id(w, e);
        self.f.h.send(1, rpc(id, RPC_OPEN_LOOT, vec![]));
        self.f.wait(0.6);
        (e, self.f.h.sim.world().get::<LootInventory>(e).unwrap().0.uid)
    }

    pub fn record(&mut self, data: &[u8]) -> Vec<NetCommand> {
        let mut out = call(&mut self.f, self.id, NEW_FILE, sized(data));
        out.extend(self.f.wait(1.1));
        out
    }

    pub fn state(&self) -> (u32, u64) {
        let c = saved(self.f.h.sim.world(), self.id).cassette.unwrap();
        (c.audio_id, c.holder.0)
    }
}

pub(super) fn saved(w: &World, id: u64) -> ProtoEntity {
    let e = w.resource::<NetIndex>().0[&NetId(id)];
    save(w, e, SaveInfo { for_connection: SaveInfo::NO_CONNECTION, time: 0.0, frame: 0, for_disk: false, real: None }).unwrap()
}

/// The RPCs about tapes that `conn` got, with their first eight bytes.
pub(super) fn heard(out: &[NetCommand], conn: u64) -> Vec<(&'static str, u64)> {
    let ours = |p| match p {
        Packet::RpcMessage(r) => {
            let name = *HEARD.get(r.name_id.checked_sub(FIRST_RPC)? as usize)?;
            Some((name, r.args.get(..8).map_or(0, |b| u64::from_le_bytes(b.try_into().unwrap()))))
        }
        _ => None,
    };
    packets(out, conn).into_iter().filter_map(ours).collect()
}

fn asked_for(f: &mut Fight, conn: u64, entity: u64, file: u32) -> Vec<Vec<u8>> {
    let ask = [&file.to_le_bytes()[..], &[Kind::Ogg as u8], &RECEIVE_FILE.to_le_bytes()].concat();
    let mut out = f.h.send(conn, rpc(entity, REQUEST_FILE, ask));
    out.extend(f.wait(0.3));
    let file = |p| match p {
        Packet::RpcMessage(r) if r.name_id == RECEIVE_FILE => Some(r.args),
        _ => None,
    };
    packets(&out, conn).into_iter().filter_map(file).collect()
}

#[test]
fn a_tape_recorded_by_one_player_is_heard_by_another() {
    let mut t = Tape::new();
    let song = ogg(5);
    t.record(&song);
    assert_eq!(t.state(), (0, 0), "not in the recorder yet");

    let out = t.insert();
    assert_eq!(heard(&out, 1), [("Client_OnCassetteInserted", t.id)]);
    let audio = crc(&song, Kind::Ogg);
    let out = t.record(&song);
    assert_eq!(t.state(), (audio, t.recorder.1));
    let me = ctx::userid(t.f.h.sim.world(), player(&t.f.h, 1));
    let seen = |p| match p {
        Packet::Entities(e) if super::building::id_of(&e.entity) == t.id => e.entity.cassette.map(|c| (c.audio_id, c.creator_steam_id)),
        _ => None,
    };
    assert_eq!(packets(&out, 1).into_iter().filter_map(seen).next_back(), Some((audio, me)));
    let files = asked_for(&mut t.f, 2, t.id, audio);
    assert_eq!(files.len(), 1);
    assert_eq!(files[0][8..8 + song.len()], *song);

    let out = t.move_item(t.uid, 0);
    assert_eq!(heard(&out, 1), [("Client_OnCassetteRemoved", 0)]);
    assert_eq!(t.state(), (audio, 0), "the tape keeps its recording");
}

#[test]
fn only_the_recorders_owner_records_and_not_longer_than_the_tape() {
    let mut t = Tape::new();
    t.insert();
    t.record(&ogg(13));
    assert_eq!(t.state().0, 0, "12 s at most");
    let decls = crate::rpc_surface::by_id();
    let name = *decls.iter().find(|(_, d)| d.iter().any(|d| d.key == NEW_FILE)).unwrap().0;
    t.f.h.send(2, rpc(t.id, name, sized(&ogg(5))));
    t.f.wait(1.1);
    assert_eq!(t.state().0, 0, "another player's");
    t.record(&ogg(12));
    assert_eq!(t.state().0, crc(&ogg(12), Kind::Ogg));
}

#[test]
fn a_finished_recording_names_its_maker_and_shows_the_owner() {
    let mut t = Tape::new();
    t.insert();
    t.f.wait(0.6);
    let me = player(&t.f.h, 1);
    let (held, uid) = (t.recorder.1, t.uid);
    let mut inv = t.f.h.sim.world_mut().get_mut::<PlayerInventory>(me).unwrap();
    crate::loot::nested::item_mut(&mut inv.containers, uid).unwrap().ownership = Some(vec![]);
    let mut out = call(&mut t.f, held, "RecorderTool.OnCassetteRecordingEnded", vec![]);
    out.extend(t.f.wait(0.3));
    let tape = crate::loot::nested::item(&t.f.h.sim.world().get::<PlayerInventory>(me).unwrap().containers, uid).unwrap().clone();
    assert_eq!(tape.ownership.unwrap()[0].reason.as_deref(), Some("ownership.recorded"));
    let updates = packets(&out, 1).iter().filter(|p| matches!(p, Packet::RpcMessage(r) if r.name_id == UPDATED_ITEM_CONTAINER)).count();
    assert_eq!(updates, 1, "AddItemOwnership's MarkDirty");
}

#[test]
fn a_boom_box_shows_its_tape_and_takes_nothing_else() {
    let mut t = Tape::new();
    let (e, inside) = t.deployed(BOX);
    let (rock, _) = give(&mut t.f.h, 1, ROCK_ITEM, 1);
    t.move_item(rock, inside);
    assert!(t.f.h.sim.world().get::<LootInventory>(e).unwrap().0.items.is_empty());

    ctx::set(t.f.h.sim.world_mut(), e, ON, true);
    let out = t.move_item(t.uid, inside);
    let box_id = ctx::net_id(t.f.h.sim.world(), e);
    assert_eq!((heard(&out, 1), heard(&out, 2)), (vec![("Client_OnCassetteInserted", t.id)], vec![("Client_OnCassetteInserted", t.id)]));
    let has = |t: &Tape, flag| ctx::has(t.f.h.sim.world(), e, flag);
    assert_eq!((t.state().1, has(&t, RESERVED1), has(&t, ON)), (box_id, true, false));

    let out = t.move_item(t.uid, 0);
    assert_eq!(heard(&out, 2), [("Client_OnCassetteRemoved", 0)]);
    assert_eq!((t.state().1, has(&t, RESERVED1)), (0, false));
}

#[test]
fn a_recorded_tape_is_still_there_after_a_restart() {
    let mut t = Tape::new();
    t.insert();
    t.record(&ogg(5));
    let before = t.state();
    let mut h = restart(t.f.h.sim.world(), content());
    let of = |w: &World| saved(w, t.id).cassette.map(|c| (c.audio_id, c.holder.0));
    assert_eq!(of(h.sim.world()), Some(before));
    h.advance(std::time::Duration::from_millis(300));
    let w = h.sim.world();
    let find = |id: u64| w.resource::<NetIndex>().0[&NetId(id)];
    assert_eq!(crate::deployable::media::cassette_player::cached_cassette(w, find(t.recorder.1)), Some(find(t.id)));
}

#[test]
fn a_telephone_with_a_tape_keeps_a_voicemail_until_the_tape_goes() {
    let mut t = Tape::new();
    let (e, inside) = t.deployed(PHONE);
    let phone = ctx::net_id(t.f.h.sim.world(), e);
    let number = saved(t.f.h.sim.world(), phone).telephone.unwrap().phone_number;
    let kept = |t: &Tape| saved(t.f.h.sim.world(), phone).telephone.unwrap().voicemail.iter().map(|v| v.audio_id).collect::<Vec<_>>();
    let say =|t: &mut Tape, data: &[u8]| {
        call(&mut t.f, phone, "Telephone.ServerSendVoicemail", [sized(data), number.to_le_bytes().to_vec()].concat());
        t.f.wait(0.6);
    };
    say(&mut t, &ogg(3));
    assert!(kept(&t).is_empty(), "no tape in it");

    let out = t.move_item(t.uid, inside);
    assert_eq!(heard(&out, 2), [("ClientOnCassetteChanged", t.id)]);
    say(&mut t, &ogg(3));
    say(&mut t, &ogg(4));
    let last = crc(&ogg(4), Kind::Ogg);
    assert_eq!(kept(&t), [last], "one slot: the older one made room");
    assert_eq!(asked_for(&mut t.f, 2, phone, last).len(), 1);
    let out = call(&mut t.f, phone, "Telephone.ServerPlayVoicemail", last.to_le_bytes().to_vec());
    assert_eq!(heard(&out, 2), [("ClientToggleVoicemail", 1 | u64::from(last) << 32)]);

    let out = t.move_item(t.uid, 0);
    assert_eq!(heard(&out, 2), [("ClientOnCassetteChanged", 0)]);
    assert!(kept(&t).is_empty());
}
