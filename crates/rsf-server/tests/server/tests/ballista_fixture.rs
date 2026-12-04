//! A static ballista on a ground slab: data/ballista_fixture.json holds build 26139947's
//! ballistagun.static.entity records (entities.json fields trimmed to the read ones,
//! components.json `BallistaNodes` + `MountPoints`) and the pitchfork bolt item, filtered from
//! out/truth/26139947 by prefab id and shortname; the player's damage fixture around it.

use std::sync::Arc;
use std::time::Duration;

use bevy_ecs::entity::Entity;
use rsf_net::{Packet, Payload, RpcMessage, TickStream};
use rsf_physics::{Collider, Geom, PhysicsWorld, v3};
use rsf_proto::generated::global::{InputMessage, ModelState, PlayerTick};
use serde_json::{Value, json};

use super::damage_fixture::{player, truth_files};
use super::harness::{Harness, packets};
use crate::base::flags;
use crate::entity::{Networkable, Transform};
use crate::guns::ammo::{amount_of, find_items_by_itemid, give_to_inventory};
use crate::truth::StringPool;
use crate::math::Vec3;
use crate::net::NetCommand;
use crate::physics::Physics;
use crate::sim::Content;
use crate::vehicle::ballista::Gun;

pub const STATIC_GUN: u32 = 1_853_547_378;
pub const PITCHFORK: i32 = -357_442_017;
pub const HAMMERHEAD: i32 = 1_000_001;
pub const RECEIVE_AIM_DIR: u32 = 0x7200_0001;
pub const START_RELOADING: u32 = 0x7200_0002;
pub const RELOAD_START: u32 = 2_817_383_917;
pub const CANCEL_RELOAD: u32 = 1_188_838_966;
pub const SWITCH_AMMO: u32 = 4_118_009_042;
pub const FIRE_CLIENT_PROJECTILE: u32 = 296_086_248;
pub const REQUEST_LIGHT_FUSE: u32 = 2_658_947_749;
const WANTS_MOUNT: u32 = crate::vehicle::mount::RPC_WANTS_MOUNT;
/// `Yaw/MountAnchor`'s local height: the slab's top, so the anchor's ground snap is a no-op.
pub const ANCHOR_Y: f32 = -0.089;

const DATA: &str = include_str!("data/ballista_fixture.json");

/// The fixture's truth, patched first (the whole fixture: `entities`, `components`, `items`).
pub fn content(patch: impl FnOnce(&mut Value)) -> Content {
    let mut d: Value = serde_json::from_str(DATA).unwrap();
    patch(&mut d);
    let mut files = truth_files();
    let mut pool: Value = serde_json::from_str(&files[0]).unwrap();
    pool["byName"]["client_receiveaimdir"] = json!(RECEIVE_AIM_DIR);
    files[0] = pool.to_string();
    super::base_fixture::pool_names(&mut files, &d["pool"]);
    for (i, key) in [(1, "entities"), (3, "items")] {
        let mut list: Vec<Value> = serde_json::from_str(&files[i]).unwrap();
        list.extend(d[key].as_array().unwrap().iter().cloned());
        files[i] = Value::Array(list).to_string();
    }
    let mut c: Value = serde_json::from_str(&files[2]).unwrap();
    c["prefabs"].as_array_mut().unwrap().extend(d["components"].as_array().unwrap().iter().cloned());
    files[2] = c.to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

/// A 10 m World-layer slab whose top is at `top`, centred under `at`, plus `extra` boxes
/// `(center, size)`.
pub fn ground(at: Vec3, top: f32, extra: &[([f32; 3], [f32; 3])]) -> Physics {
    let bx = |c: [f32; 3], s: [f32; 3]| Collider {
        geom: Geom::Box(rsf_physics::Obb {
            center: v3(c[0], c[1], c[2]),
            rotation: rsf_physics::Quat::IDENTITY,
            half: v3(s[0] * 0.5, s[1] * 0.5, s[2] * 0.5),
        }),
        layer: 16,
        owner: 0,
        px: None,
    };
    let mut statics = vec![bx([at.x, top - 0.5, at.z], [10.0, 1.0, 10.0])];
    statics.extend(extra.iter().map(|&(c, s)| bx(c, s)));
    Physics {
        world: Arc::new(PhysicsWorld::new(None, statics)),
        library: Arc::new(Default::default()),
        world_models: Arc::default(),
    }
}

/// One joined, awake player 2 m south of a static ballista facing north (+z).
pub struct Bal {
    pub h: Harness,
    pub s: TickStream,
    pub gun: Entity,
    pub gun_id: u64,
    /// The gun's root position.
    pub at: Vec3,
}

impl Bal {
    pub fn new() -> Self {
        Self::with(|_| {}, true)
    }

    /// `patch` edits the gun's fields; `grounded` lays the slab under it.
    pub fn with(patch: impl FnOnce(&mut Value), grounded: bool) -> Self {
        Self::with_fixture(|d| patch(&mut d["entities"][0]["fields"]), grounded)
    }

    /// `patch` edits the whole fixture (`content`).
    pub fn with_fixture(patch: impl FnOnce(&mut Value), grounded: bool) -> Self {
        let mut h = Harness::with_content(|_| {}, content(patch));
        h.join(1, 7);
        let pos = h.sim.world().get::<Transform>(player(&h, 1)).unwrap().position;
        let (s, _) = h.wake(1, pos);
        let at = Vec3::new(pos.x, pos.y - ANCHOR_Y, pos.z + 2.0);
        let w = h.sim.world_mut();
        if grounded {
            w.insert_resource(ground(at, pos.y, &[]));
        }
        let gun = crate::entity::spawn::create_prefab(w, STATIC_GUN, at, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
        crate::lifecycle::server_init(w, gun);
        crate::entity::network::send_network_update_immediate(w, gun);
        let gun_id = w.get::<Networkable>(gun).unwrap().id.0;
        h.advance(Duration::from_millis(100));
        Self { h, s, gun, gun_id, at }
    }

    pub fn state(&self) -> Gun {
        self.h.sim.world().get::<Gun>(self.gun).unwrap().clone()
    }

    pub fn mounted(&self) -> bool {
        self.h.sim.world().get::<crate::vehicle::Mounted>(player(&self.h, 1)).is_some_and(|m| m.seat == self.gun)
    }

    pub fn mount(&mut self) -> Vec<NetCommand> {
        let msg = RpcMessage { entity: self.gun_id, name_id: WANTS_MOUNT, args: vec![] };
        self.h.send(1, msg.encode().unwrap())
    }

    /// A tick from where the rider is, with `mouse` as `mouseDelta` and `buttons` held.
    pub fn tick(&mut self, mouse: Vec3, buttons: i32) -> Vec<NetCommand> {
        let pos = self.h.sim.world().get::<Transform>(player(&self.h, 1)).unwrap().position;
        let t = PlayerTick {
            input_state: Some(Box::new(InputMessage { buttons, mouse_delta: mouse.proto(), ..Default::default() })),
            position: pos.proto(),
            model_state: Some(Box::new(ModelState::default())),
            eye_pos: pos.proto(),
            delta_ms: 100,
            ..Default::default()
        };
        let packet = self.s.encode(&t).unwrap();
        self.h.send(1, packet)
    }

    pub fn set_aim(&mut self, aim: rsf_physics::Vec3) {
        self.h.sim.world_mut().get_mut::<Gun>(self.gun).unwrap().aim_dir = aim;
    }

    /// `n` ServerTick-sized frames.
    pub fn run(&mut self, n: usize) -> Vec<NetCommand> {
        (0..n).flat_map(|_| self.h.advance(Duration::from_millis(15))).collect()
    }
}

/// The static ballista as `kind` (`None`, "Cannon", "Mortar"), its bolt an `ItemModProjectile`
/// ammo, a second bolt type, `ammoPrefabs` = [pitchfork, hammerhead]; `fields` patched last.
pub fn gun(kind: Option<&str>, fields: impl FnOnce(&mut Value)) -> Bal {
    gun_as(kind, |d| fields(&mut d["entities"][0]["fields"]))
}

/// [`gun`], with `patch` editing the whole fixture last.
pub fn gun_as(kind: Option<&str>, patch: impl FnOnce(&mut Value)) -> Bal {
    let mut b = Bal::with_fixture(
        |d| {
            as_kind(kind, d);
            patch(d);
        },
        true,
    );
    let mut pool = b.h.sim.world_mut().resource_mut::<StringPool>();
    for (n, id) in [
        ("CLIENT_StartReloading", START_RELOADING),
        ("SERVER_ReloadStart", RELOAD_START),
        ("SERVER_CancelReload", CANCEL_RELOAD),
        ("SERVER_SwitchAmmoTo", SWITCH_AMMO),
        ("SERVER_FireClientProjectile", FIRE_CLIENT_PROJECTILE),
        ("RequestLightFuse", REQUEST_LIGHT_FUSE),
    ] {
        pool.insert(n, id);
    }
    b
}

/// [`gun`]'s fixture patch: the gun as `kind`, its ammo items and `ammoPrefabs`.
pub fn as_kind(kind: Option<&str>, d: &mut Value) {
    d["items"][0]["components"] = json!([{"$type": "ItemModProjectile", "ammoType": "BALLISTA_ARROW"}]);
    let mut other = d["items"][0].clone();
    other["itemid"] = json!(HAMMERHEAD);
    other["shortname"] = json!("ballista.bolt.hammerhead");
    d["items"].as_array_mut().unwrap().push(other);
    let e = &mut d["entities"][0];
    e["fields"]["ammoPrefabs"] = json!([{"item": "item:ballista.bolt.pitchfork"}, {"item": "item:ballista.bolt.hammerhead"}]);
    let chain = e["typeChain"].as_array_mut().unwrap();
    match kind {
        Some("Mortar") => chain.splice(0..0, [json!("Mortar"), json!("Cannon")]).for_each(drop),
        Some(k) => chain.insert(0, json!(k)),
        None => {}
    }
}

pub fn rpc(b: &mut Bal, name_id: u32, args: Vec<u8>) -> Vec<NetCommand> {
    let msg = RpcMessage { entity: b.gun_id, name_id, args };
    b.h.send(1, msg.encode().unwrap())
}

pub fn give(b: &mut Bal, itemid: i32, n: i32) {
    let p = player(&b.h, 1);
    give_to_inventory(b.h.sim.world_mut(), p, itemid, n);
}

pub fn count(b: &Bal, itemid: i32) -> i32 {
    let (w, p) = (b.h.sim.world(), player(&b.h, 1));
    find_items_by_itemid(w, p, itemid).iter().map(|&u| amount_of(w, p, u)).sum()
}

pub fn has(b: &Bal, flag: i32) -> bool {
    flags::has(b.h.sim.world(), b.gun, flag)
}

/// The args of every `name_id` RPC on `gun` to player 1.
pub fn rpcs(out: &[NetCommand], gun: u64, name_id: u32) -> Vec<Vec<u8>> {
    let f = |p| match p {
        Packet::RpcMessage(r) if r.name_id == name_id && r.entity == gun => Some(r.args),
        _ => None,
    };
    packets(out, 1).into_iter().filter_map(f).collect()
}

/// Snapshots of `gun` to player 1.
pub fn snapshots(out: &[NetCommand], gun: u64) -> usize {
    let of_gun = |p: &Packet| matches!(p, Packet::Entities(e) if super::building::id_of(&e.entity) == gun);
    packets(out, 1).iter().filter(|p| of_gun(p)).count()
}
