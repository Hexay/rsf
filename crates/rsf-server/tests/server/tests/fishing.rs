//! A fishing rod cast with bait, through the client's RPCs: the bobber, the wait, the bite, the ways to lose the line.

use std::sync::Arc;
use std::time::Duration;

use rsf_net::Packet;
use rsf_physics::{Collider, Geom, PhysicsWorld, Quat, v3};
use serde_json::{Value, json};

use super::damage_fixture::{Fight, player, truth_files};
use super::harness::*;
use super::metabolism_fixture::{give, hold_a, rpc};
use crate::deployable::ctx;
use crate::entity::inventory::PlayerInventory;
use crate::entity::{NetId, NetIndex};
use crate::math::Vec3;
use crate::net::NetCommand;
use crate::physics::Physics;
use crate::sim::Content;
use crate::world::layers::{BIOME_PLANES, BiomeMap, SPLAT_PLANES, SplatMap, TerrainLayers, TopologyMap};
use crate::world::{HeightMap, WorldInfo};

const ROD: i32 = 9003;
const BAIT_ROD: i32 = 9004;
const WORM: i32 = 9010;
pub const SARDINE: i32 = 9011;
const SHARK: i32 = 9012;
pub const HERRING: i32 = 9013;
pub const SKULL: i32 = 9014;
pub const OVERFISHED_PREFAB: u32 = 2_009_005;
const ROD_PREFAB: u32 = 2_009_003;
const BOBBER_PREFAB: u32 = 2_009_004;
const CLIENT_RPCS: [&str; 5] =
    ["Client_ResetLine", "Client_ReceiveCastPoint", "Client_HookedSomething", "Client_UpdateFishState", "Client_OnCaughtFish"];
const FIRST_RPC: u32 = 7_100_001;
pub const BUSY: i32 = 0x2000;
const HOOKED: i32 = 0x80;

fn content() -> Content {
    let mut files = truth_files();
    let mut entities: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let rod = "assets/test/fishing_rod.entity.prefab";
    entities.push(json!({"prefabID": ROD_PREFAB, "path": rod, "type": "BaseFishingRod",
        "typeChain": ["BaseFishingRod", "HeldEntity", "BaseEntity"], "fields": {"handBone": "r_prop"}}));
    entities.push(json!({"prefabID": BOBBER_PREFAB, "path": "assets/prefabs/tools/fishing rod/bobber/bobber.entity.prefab",
        "type": "FishingBobber", "typeChain": ["FishingBobber", "BaseCombatEntity", "BaseEntity"], "fields": {"startHealth": 1000.0}}));
    entities.push(json!({"prefabID": OVERFISHED_PREFAB, "path": "assets/prefabs/tools/fishing rod/overfishedarea.prefab",
        "type": "OverfishedArea", "typeChain": ["OverfishedArea", "DepletedArea", "BaseEntity"], "fields": {}}));
    files[1] = Value::Array(entities).to_string();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    let mut item = |id: i32, name: &str, stack: i32, max: f32, component: Value| {
        items.push(json!({"itemid": id, "shortname": name, "stackable": stack, "flags": "0", "itemType": "Generic",
            "category": "Tool", "condition": {"enabled": max > 0.0, "max": max}, "components": [component]}));
    };
    item(ROD, "fishingrod.handmade", 1, 100.0, json!({"$type": "ItemModEntity", "entityPrefab": rod, "playerOnlyEntity": false}));
    item(BAIT_ROD, "fishingrod.baited", 1, 0.0, json!({"$type": "ItemModBaitContainer", "capacity": 1, "maxStackSize": 20,
        "containerFlags": "SingleType", "onlyAllowedContents": "Generic", "validItemWhitelist": ["item:fish.sardine"]}));
    item(WORM, "worm", 20, 0.0, json!({"$type": "ItemModCompostable", "BaitValue": 2.5, "MaxBaitStack": 3}));
    item(SKULL, "skull.human", 1, 0.0, json!({"$type": "ItemModFishable", "CanBeFished": true, "IsJunk": true, "Chance": 0.2,
        "RequiredTag": "-1", "CatchWaitTimeMultiplier": 0.3, "MaximumBaitLevel": 2.5, "StrainModifier": 0.0,
        "MoveMultiplier": 0.0, "ReelInSpeedMultiplier": 4.0}));
    let fish = |min_bait: f32| {
        json!({"$type": "ItemModFishable", "CanBeFished": true, "Chance": 1.0, "RequiredTag": "-1",
            "CatchWaitTimeMultiplier": 1.0, "MinimumBaitLevel": min_bait,
            "StrainModifier": 0.8, "MoveMultiplier": 0.8, "ReelInSpeedMultiplier": 1.2, "SteamStatName": "caught_sardine"})
    };
    item(SARDINE, "fish.sardine", 10, 0.0, fish(0.0));
    item(HERRING, "fish.herring", 10, 0.0, fish(0.0));
    item(SHARK, "fish.smallshark", 10, 0.0, fish(20.0));
    files[3] = Value::Array(items).to_string();
    let mut truth = crate::truth::parse(&files).unwrap();
    truth.usernames = crate::truth::usernames::RandomUsernames::from_json(r#"{"RandomUsernames": ["Yorick"]}"#).unwrap();
    for (name, id) in CLIENT_RPCS.iter().zip(FIRST_RPC..) {
        truth.pool.insert(name, id);
    }
    Content { truth, ..Default::default() }
}

/// What a client hears of its rod: the RPC and its arguments.
pub type Heard = Vec<(&'static str, Vec<u8>)>;

pub struct Angler {
    pub f: Fight,
    pub rod: u64,
    pub rod_item: u64,
}

impl Angler {
    /// A holding a rod with five worms, facing +z where water 5 m deep starts 3 m away.
    pub fn new() -> Self {
        let mut f = Fight::with(content());
        let (rod_item, rod) = give(&mut f.h, 1, ROD, 1);
        let me = player(&f.h, 1);
        let at = f.a_pos;
        let w = f.h.sim.world_mut();
        let mut worms = crate::gather::give::create(w, WORM, 5).unwrap();
        worms.position = 0;
        let mut inv = w.get_mut::<PlayerInventory>(me).unwrap();
        let mut c = crate::item::ItemContainer::server_initialize(1, 1, 0, 0, crate::item::container::Accept::Any);
        c.items.push(worms);
        crate::loot::nested::item_mut(&mut inv.containers, rod_item).unwrap().contents = Some(Box::new(c));
        w.resource_mut::<WorldInfo>().height = HeightMap::new(1000, 2, vec![16_219; 4]).unwrap();
        w.insert_resource(TerrainLayers {
            size: 1000.0,
            topology: TopologyMap::new(2, vec![128; 4]).unwrap(),
            biome: BiomeMap::new(2, vec![0; 4 * BIOME_PLANES]).unwrap(),
            splat: SplatMap::new(2, vec![0; 4 * SPLAT_PLANES]).unwrap(),
            water: None,
        });
        let water = Collider {
            geom: Geom::Box(rsf_physics::Obb { center: v3(at.x, at.y - 1.5, at.z + 13.0), rotation: Quat::IDENTITY, half: v3(20.0, 1.0, 10.0) }),
            layer: 4,
            owner: 0,
            px: None,
        };
        w.insert_resource(Physics { world: Arc::new(PhysicsWorld::new(None, vec![water])), ..Physics::empty() });
        // only a changed view turns the body
        let aim = tick_holding(&mut f.a, at, Vec3::new(5.0, 0.0, 0.0), 0, rod_item);
        f.h.send(1, aim);
        f.h.advance(Duration::from_millis(500));
        Self { f, rod, rod_item }
    }

    pub fn call(&mut self, key: &str, args: Vec<u8>) -> Vec<NetCommand> {
        let decls = crate::rpc_surface::by_id();
        let id = *decls.iter().find(|(_, d)| d.iter().any(|d| d.key == key)).unwrap().0;
        self.f.h.send(1, rpc(self.rod, id, args))
    }

    /// `Server_RequestCast` at `z` metres ahead, on the water.
    pub fn cast(&mut self, z: f32) -> Heard {
        let p = self.f.a_pos;
        let args = [p.x, p.y - 0.5, p.z + z].iter().flat_map(|v| v.to_le_bytes()).collect();
        heard(&self.call("BaseFishingRod.Server_RequestCast", args))
    }

    /// What A hears in `n` frames of 50 ms.
    pub fn wait(&mut self, n: usize) -> Heard {
        (0..n).flat_map(|_| heard(&self.f.h.advance(Duration::from_millis(50)))).collect()
    }

    pub fn flags(&self, id: u64) -> i32 {
        let w = self.f.h.sim.world();
        ctx::flags(w, w.resource::<NetIndex>().0[&NetId(id)])
    }

    pub fn position(&self, id: u64) -> Option<Vec3> {
        let w = self.f.h.sim.world();
        let e = w.resource::<NetIndex>().0.get(&NetId(id)).copied()?;
        w.get::<crate::entity::Transform>(e).map(|t| t.position)
    }

    /// The rod's condition and the worms left on it.
    pub fn rod_state(&self) -> (f32, i32) {
        let w = self.f.h.sim.world();
        let inv = w.get::<PlayerInventory>(player(&self.f.h, 1)).unwrap();
        let rod = inv.containers.item(self.rod_item).unwrap();
        (rod.condition.unwrap().0, rod.contents.as_ref().unwrap().items[0].amount)
    }
}

pub fn heard(out: &[NetCommand]) -> Heard {
    packets(out, 1)
        .into_iter()
        .filter_map(|p| match p {
            Packet::RpcMessage(r) => Some((*CLIENT_RPCS.get(r.name_id.checked_sub(FIRST_RPC)? as usize)?, r.args)),
            _ => None,
        })
        .collect()
}

pub fn reset(reason: i32) -> (&'static str, Vec<u8>) {
    ("Client_ResetLine", reason.to_le_bytes().to_vec())
}

/// The bobber's id in a cast's answer.
pub fn bobber(out: &[(&'static str, Vec<u8>)]) -> u64 {
    let [("Client_ReceiveCastPoint", args)] = out else { panic!("{out:?}") };
    u64::from_le_bytes(args.as_slice().try_into().unwrap())
}

#[test]
fn a_cast_with_bait_flies_waits_and_hooks_something() {
    let mut a = Angler::new();
    let id = bobber(&a.cast(8.0));
    assert_eq!(a.rod_state(), (100.0, 2), "MaxBaitStack worms used");
    assert_ne!(a.flags(a.rod) & BUSY, 0);
    let early = a.wait(50);
    let p = a.position(id).unwrap();
    let at = a.f.a_pos;
    assert_eq!((p.x, p.y, p.z), (at.x, at.y - 0.5, at.z + 8.0), "landed");
    assert_eq!(early, [], "at least 3 s");
    let mut frames = 50;
    let hooked = loop {
        let out = a.wait(1);
        frames += 1;
        assert!(frames <= 401, "at most 20 s");
        if !out.is_empty() {
            break out;
        }
    };
    assert_eq!(hooked, [("Client_HookedSomething", vec![])]);
    assert!(frames >= 60);
    assert_ne!(a.flags(id) & HOOKED, 0);
}

/// One recorded call of `words` draws, and its generator after them.
pub fn recorded_call(words: usize) -> ([u32; 8], crate::rand::UnityRandom) {
    let mut g = crate::rand::UnityRandom::init_state(6);
    let s0 = g.s;
    for _ in 0..words {
        g.value();
    }
    (std::array::from_fn(|i| if i < 4 { s0[i] } else { g.s[i - 4] }), g)
}

/// The fish's index, its chance and the wait are one recorded call of `Server_RequestCast`.
#[test]
fn a_replayed_cast_draws_all_from_its_recorded_call() {
    const CAST: &str = "BaseFishingRod.Server_RequestCast";
    let mut a = Angler::new();
    let (call, g) = recorded_call(3);
    a.f.h.sim.world_mut().insert_resource(crate::rand::Draws::new([(CAST.to_owned(), vec![call])].into()));
    bobber(&a.cast(8.0));
    let draws = a.f.h.sim.world().resource::<crate::rand::Draws>();
    assert!(draws.sites[CAST].live.as_ref().is_none_or(|l| l.0.s == g.s), "all three words used");
}

/// The recorded bobber of the same cast names its net id, which keys its position ticks' recorded jitter.
#[test]
fn a_replayed_bobber_takes_vanillas_id_and_ticks() {
    const TICK: &str = "DoTick/BaseEntity.NetworkPositionTick";
    let mut a = Angler::new();
    let id = bobber(&a.cast(8.0));
    let at = a.position(id).unwrap();
    let mut b = Angler::new();
    let pin = json!({"uid": 77_777, "prefab": BOBBER_PREFAB, "path": "bobber", "pos": [at.x, at.y, at.z], "rot": [0, 0, 0], "at": 1.0});
    b.f.h.sim.world_mut().insert_resource(super::pins::load(&json!({"world": [pin]}).to_string()));
    let (call, _) = recorded_call(1);
    let draws = crate::rand::Draws::tagged([(TICK.to_owned(), vec![call])].into(), &[(TICK.to_owned(), vec![77_777])].into());
    let w = b.f.h.sim.world_mut();
    w.insert_resource(draws);
    // components.json's, which the fixture has not
    w.resource_mut::<crate::truth::Prefabs>().get_mut(BOBBER_PREFAB).unwrap().position_tick = Some((0.1, false));
    assert_eq!(bobber(&b.cast(8.0)), 77_777);
    b.f.h.advance(Duration::from_millis(150));
    assert!(!b.f.h.sim.world().resource::<crate::rand::Draws>().tag_open(77_777), "the tick ran without its recorded jitter");
}

/// `fish` after a `LoadFish` whose seed is `call`'s draw.
fn shuffled(fish: &[i32], call: &[u32; 8]) -> Vec<i32> {
    let seed = crate::rand::UnityRandom::from_state([call[0], call[1], call[2], call[3]]).range_int(0, 10_000);
    let mut out = fish.to_vec();
    crate::combat::drop_container::shuffle(&mut out, seed.cast_unsigned());
    assert_ne!(out, fish, "a seed that moves nothing proves nothing");
    out
}

/// `ItemModBaitContainer.SetAllowedItems` runs `LoadFish`: the first loads the fish, a later one shuffles them.
#[test]
fn a_rods_creation_shuffles_the_fish() {
    const CREATE: &str = "ItemModBaitContainer.SetAllowedItems";
    let mut a = Angler::new();
    a.f.h.advance(Duration::from_secs(6));
    let (call, _) = recorded_call(1);
    a.f.h.sim.world_mut().insert_resource(crate::rand::Draws::new([(CREATE.to_owned(), vec![call])].into()));
    let order = |a: &Angler| crate::weapons::fishing::fish_order(a.f.h.sim.world()).to_vec();
    give(&mut a.f.h, 1, BAIT_ROD, 1);
    let fish = [SKULL, SARDINE, HERRING, SHARK];
    assert_eq!(order(&a), fish);
    give(&mut a.f.h, 1, BAIT_ROD, 1);
    assert_eq!(order(&a), shuffled(&fish, &call));
}

/// A replay takes the order vanilla held at the window's start: ours' creations before it neither shuffle it nor draw.
#[test]
fn a_replay_starts_from_the_recorded_fish_order() {
    let mut a = Angler::new();
    a.f.h.advance(Duration::from_secs(6));
    let fish = vec![HERRING, SHARK, SKULL, SARDINE];
    let w = a.f.h.sim.world_mut();
    w.insert_resource(super::pins::load(&json!({"clock_ticks": {"fish_order": fish}}).to_string()));
    let (call, _) = recorded_call(1);
    w.insert_resource(crate::rand::Draws::new([("ItemModBaitContainer.SetAllowedItems".to_owned(), vec![call])].into()));
    w.insert_resource(crate::populate::pinned::Delayed::default());
    give(&mut a.f.h, 1, BAIT_ROD, 1);
    crate::populate::pinned::start_clock(a.f.h.sim.world_mut());
    assert_eq!(crate::weapons::fishing::fish_order(a.f.h.sim.world()), fish);
    give(&mut a.f.h, 1, BAIT_ROD, 1);
    assert_eq!(crate::weapons::fishing::fish_order(a.f.h.sim.world()), shuffled(&fish, &call));
}

#[test]
fn casts_too_close_or_on_land_are_refused() {
    let mut a = Angler::new();
    assert_eq!(a.cast(4.0), [reset(10)]);
    assert_eq!(a.cast(-8.0), [reset(6)]);
    assert_eq!(a.rod_state(), (100.0, 5));
}

/// `CatchProcess` queued the rod in the last LateUpdate; the RPC runs before this Update's queue, whose
/// `CatchProcessBudgeted` then finds no bobber and cancels (and wears) once more.
#[test]
fn a_cancel_takes_the_bobber_back() {
    let mut a = Angler::new();
    let id = bobber(&a.cast(8.0));
    assert_eq!(a.wait(20), []);
    let out = a.call("BaseFishingRod.Server_Cancel", vec![]);
    assert_eq!(heard(&out), [reset(0), reset(0)]);
    assert_eq!(a.position(id), None);
    assert_eq!(a.flags(a.rod) & BUSY, 0);
    assert_eq!(a.rod_state(), (96.0, 2));
    assert_eq!(a.wait(420), [], "no bite after a cancel");
}

#[test]
fn turning_away_loses_the_line() {
    let mut a = Angler::new();
    let id = bobber(&a.cast(8.0));
    a.wait(20);
    let t = tick_holding(&mut a.f.a, a.f.a_pos, Vec3::new(0.0, 120.0, 0.0), 0, a.rod_item);
    let mut out = heard(&a.f.h.send(1, t));
    out.extend(a.wait(4));
    assert_eq!(out, [reset(1)]);
    assert_eq!(a.position(id), None);
}

#[test]
fn a_rod_takes_bait_whatever_its_whitelist_names() {
    let mut f = Fight::with(content());
    let (rod, _) = give(&mut f.h, 1, BAIT_ROD, 1);
    let (worms, _) = give(&mut f.h, 1, WORM, 5);
    let (sardine, _) = give(&mut f.h, 1, SARDINE, 1);
    let me = player(&f.h, 1);
    let contents = |f: &mut Fight| {
        let inv = f.h.sim.world_mut().get::<PlayerInventory>(me).unwrap();
        let c = inv.containers.item(rod).unwrap().contents.clone().unwrap();
        (c.uid, c.items.iter().map(|i| (i.itemid, i.amount)).collect::<Vec<_>>())
    };
    let (uid, _) = contents(&mut f);
    super::gun_mods::move_item(&mut f.h, sardine, uid, -1);
    assert_eq!(contents(&mut f).1, []);
    super::gun_mods::move_item(&mut f.h, worms, uid, -1);
    assert_eq!(contents(&mut f).1, [(WORM, 5)]);
}

#[test]
fn putting_the_rod_away_loses_the_line() {
    let mut a = Angler::new();
    let id = bobber(&a.cast(8.0));
    a.wait(20);
    let mut out = heard(&hold_a(&mut a.f, 0));
    out.extend(a.wait(4));
    assert_eq!(out, [reset(3), reset(0)], "the queued rod cancels again, as after a cancel");
    assert_eq!(a.position(id), None);
    assert_eq!(a.rod_state().0, 96.0);
}
