//! Wallpaper on the building fixture's wall: placing, pickup, the spray can, the save, and what takes it off again.

use std::sync::Arc;
use std::time::Duration;

use bevy_ecs::prelude::Entity;
use rsf_net::{Packet, Payload, RpcMessage};
use rsf_physics::v3 as pv3;
use rsf_proto::generated::protobuf::BuildingBlock as ProtoBlock;
use serde_json::{Value, json};

use super::building::{aim_socket, foundation, h, id_of, pose};
use super::building_fixture::*;
use super::building_harness::*;
use super::harness::{Harness, packets};
use crate::building::socket_def::{ModKind, SocketModDef};
use crate::building::skin::ConditionalDefs;
use crate::building::wallpaper::{Paper, loss, settings::WallpaperSettings};
use crate::building::{Block, Construction};
use crate::combat::hit::HitInfo;
use crate::entity::{NetId, NetIndex};
use crate::weapons::radius_damage::{RadiusDamage, radius_damage};

mod can;
mod decay;
mod reskin;

const PAPER: u32 = 2_402_782_496;
const TOOL: u32 = 1_111_222_333;
const HAMMER: u32 = 1_111_222_334;
const CAN: u32 = 1_111_222_335;
/// No prefab file's: what a test spawns to colour.
const SHELF: u32 = 1_111_222_336;
/// What a skin of the shelf's item deploys instead (`isRedirectOf`).
const RED_SHELF: u32 = 1_111_222_337;
const DECAL: u32 = 1_111_222_338;
const SHELF_ITEM: i32 = 200_773_294;
const CLOTH: i32 = -858_312_878;
const PICKUP: u32 = 526_349_102;
const PLACE_FX: &str = "assets/bundled/prefabs/fx/build/frame_place.prefab";

fn patch_truth(files: &mut [String]) {
    let mut add = |i: usize, rows: Vec<Value>| {
        let mut all: Vec<Value> = serde_json::from_str(&files[i]).unwrap();
        all.extend(rows);
        files[i] = Value::Array(all).to_string();
    };
    let held = |id: u32, class: &str, base: &str| {
        json!({"prefabID": id, "path": format!("assets/test/{class}.prefab"), "type": class,
               "typeChain": [class, base, "HeldEntity", "BaseEntity"], "fields": {"handBone": "r_prop"}})
    };
    let item = |id: i32, name: &str, class: &str| {
        json!({"itemid": id, "shortname": name, "stackable": 1, "flags": "0", "itemType": "Generic",
               "condition": {"enabled": false, "max": 0.0},
               "components": [{"$type": "ItemModEntity", "entityPrefab": format!("assets/test/{class}.prefab")}]})
    };
    add(1, vec![held(TOOL, "WallpaperPlanner", "Planner"), held(HAMMER, "Hammer", "BaseMelee"), held(CAN, "SprayCan", "HeldEntity")]);
    let shelf = |id: u32, name: &str| {
        json!({"prefabID": id, "path": format!("assets/test/{name}.prefab"), "type": "DecorDeployable",
               "typeChain": ["DecorDeployable", "DecayEntity", "BaseCombatEntity", "BaseEntity"],
               "fields": {"startHealth": 100.0, "pickup": {"enabled": true, "itemTarget": format!("item:test.{name}")}}})
    };
    add(1, vec![shelf(SHELF, "shelf"), shelf(RED_SHELF, "redshelf")]);
    add(1, vec![json!({"prefabID": DECAL, "path": "assets/prefabs/tools/spraycan/sprays/spray.decal.prefab", "type": "SprayCanSpray",
                       "typeChain": ["SprayCanSpray", "DecayEntity", "BaseCombatEntity", "BaseEntity"], "fields": {"startHealth": 100.0}})]);
    let mut red = item(200_773_295, "test.redshelf", "redshelf");
    red["isRedirectOf"] = json!("item:test.shelf");
    add(3, vec![item(SHELF_ITEM, "test.shelf", "shelf"), red]);
    let items = [(1_629_564_540, "test.wallpaper.tool", "WallpaperPlanner"), (200_773_292, "test.hammer", "Hammer"), (200_773_293, "test.spraycan", "SprayCan")];
    add(3, items.map(|(id, name, class)| item(id, name, class)).to_vec());
    let mut c: Value = serde_json::from_str(&files[2]).unwrap();
    let bounds = json!({"center": {"x": 0.0, "y": 0.1, "z": 0.0}, "extents": {"x": 0.035, "y": 0.1, "z": 0.035}});
    c["prefabs"].as_array_mut().unwrap().push(json!({"prefabID": CAN, "components": [], "bounds": bounds}));
    files[2] = c.to_string();
}

/// The paper's construction, its `SocketMod_Inside`, and a wall skin that shows a model on side 0's paper.
fn content() -> crate::sim::Content {
    let mut c = content_patched(&[], patch_truth);
    let mut socket = c.building.constructions[&WALL].sockets[0].clone();
    socket.mods = vec![SocketModDef {
        kind: ModKind::Inside { wants_inside: true },
        position: pv3(0.0, 0.0, 0.0),
        rotation: rsf_physics::Quat::IDENTITY,
        local_position: pv3(0.0, 0.0, 0.0),
        local_rotation: rsf_physics::Quat::IDENTITY,
        grouping: None,
        failed_phrase: None,
    }];
    let paper = Construction {
        prefab_id: PAPER,
        path: "assets/test/wallpaper.construction.prefab".into(),
        max_place_distance: 5.0,
        sockets: Arc::new(vec![socket]),
        deployable: Some(crate::building::defs::Deployable { place_effect: Some(PLACE_FX.into()), ..Default::default() }),
        ..Default::default()
    };
    c.building.constructions.insert(PAPER, Arc::new(paper));
    c.building.item_deployables.insert(SHELF_ITEM, SHELF);
    c.building.wallpaper = WallpaperSettings::from_json(
        &json!({"priceAmount": 5.0, "priceItemId": CLOTH, "settings": [{
            "block": "wall", "blockPrefabId": WALL, "category": "Wall", "constructionId": PAPER,
            "deployOffset": [-0.15, 0.5, 0.0], "side": -1}]})
        .to_string(),
    )
    .unwrap();
    let models: Vec<Value> = super::skin_fixture::GRADES
        .iter()
        .map(|g| {
            json!({"skin": super::skin_fixture::wall_skin(g), "models": [{
                "name": "paper", "prefab": super::skin_fixture::wall_full(g), "onServer": true,
                "position": {"x": 0.0, "y": 0.0, "z": 0.0}, "rotation": {"x": 0.0, "y": 0.0, "z": 0.0, "w": 1.0},
                "conditions": [{"$type": "ModelConditionTest_Wallpaper", "wantsWallpaper": false, "softSide": true}]}]})
        })
        .collect();
    c.building.conditional = ConditionalDefs::from_json(&Value::Array(models), &c.truth.pool);
    c
}

struct Scene {
    b: Builder,
    wall: u64,
    pos: rsf_physics::Vec3,
    q: rsf_physics::Quat,
    /// The side the player stands on, and the other.
    seen: usize,
    hidden: usize,
}

impl Scene {
    /// A lone wall 2.5 m before the player.
    fn new() -> Self {
        let mut b = Builder::new(Harness::with_content(|c| c.spawn_point = Some(([0.0, h(0.0), 0.0], Some(0.0))), content()));
        b.give_main("wood", 100);
        let f = foundation(&mut b);
        let (fp, fq) = pose(&f);
        let held = b.hold("building.planner");
        let m = aim_socket(&b, WALL, id_of(&f), "foundation/sockets/wall-female/1", fp, fq, pv3(0.0, 0.0, -1.5));
        let ps = b.place(held, &m);
        let w = snapshot(&ps, WALL).unwrap_or_else(|| panic!("no wall: {:?}", commands(&ps)));
        let (pos, q) = pose(&w);
        let seen = usize::from(q.conjugate().rotate(pv3(0.0, h(0.0), 0.0) - pos).x > 0.0);
        Self { b, wall: id_of(&w), pos, q, seen, hidden: 1 - seen }
    }

    fn entity(&self) -> Entity {
        self.b.h.sim.world().resource::<NetIndex>().0[&NetId(self.wall)]
    }

    fn paper(&self) -> [Paper; 2] {
        self.b.h.sim.world().get::<Block>(self.entity()).unwrap().paper
    }

    fn put(&mut self, side: usize) {
        let e = self.entity();
        self.b.h.sim.world_mut().get_mut::<Block>(e).unwrap().paper[side] = Paper { id: 0, health: 100.0, rotation: 0.0 };
    }

    fn place(&mut self, tool: u64, side: usize) -> Vec<Packet> {
        let socket = format!("wall/sockets/wallpaper/{}", side + 1);
        let m = aim_socket(&self.b, PAPER, self.wall, &socket, self.pos, self.q, pv3(0.0, 1.5, 0.0));
        self.b.place(tool, &m)
    }

    fn pickup(&mut self, side: usize) -> Vec<Packet> {
        self.rpc(self.wall, PICKUP, vec![u8::from(side == 0)])
    }

    fn rpc(&mut self, entity: u64, name_id: u32, args: Vec<u8>) -> Vec<Packet> {
        let mut out = self.b.h.send(1, RpcMessage { entity, name_id, args }.encode().unwrap());
        out.extend(self.b.h.advance(Duration::from_millis(200)));
        packets(&out, 1)
    }

    fn update(&self, ps: &[Packet]) -> Option<ProtoBlock> {
        ps.iter().rev().find_map(|p| match p {
            Packet::Entities(e) if id_of(&e.entity) == self.wall => e.entity.building_block.as_deref().cloned(),
            _ => None,
        })
    }

    fn rpcs(&self, ps: &[Packet], name: &str) -> usize {
        let id = pooled(name);
        ps.iter().filter(|p| matches!(p, Packet::RpcMessage(r) if r.name_id == id)).count()
    }
}

#[test]
fn the_face_in_sight_takes_the_paper_for_its_price() {
    let mut s = Scene::new();
    s.b.give_main("cloth", 12);
    let tool = s.b.hold("test.wallpaper.tool");
    let ps = s.place(tool, s.seen);
    assert!(commands(&ps).contains(&format!("note.inv \"{CLOTH}\" \"-5\"")), "{:?}", commands(&ps));
    assert_eq!(s.b.amount(CLOTH), 7);
    assert_eq!(s.rpcs(&ps, "refreshskin"), 1);
    let block = s.update(&ps).expect("an update");
    let health = [block.wallpaper_health, block.wallpaper_health2];
    assert_eq!((health[s.seen], health[s.hidden]), (100.0, -1.0));
    assert!(ps.iter().any(|p| matches!(p, Packet::Effect(_))), "the place effect");
}

#[test]
fn the_far_face_and_the_same_paper_again_are_silent() {
    let mut s = Scene::new();
    s.b.give_main("cloth", 12);
    let tool = s.b.hold("test.wallpaper.tool");
    let far = s.place(tool, s.hidden);
    assert_eq!((commands(&far).len(), s.b.amount(CLOTH), s.paper()[s.hidden].health), (0, 12, -1.0));
    s.place(tool, s.seen);
    let again = s.place(tool, s.seen);
    assert_eq!((commands(&again).len(), s.rpcs(&again, "refreshskin"), s.b.amount(CLOTH)), (0, 0, 7));
}

#[test]
fn without_cloth_the_client_hears_what_is_missing() {
    let mut s = Scene::new();
    s.b.give_main("cloth", 4);
    let tool = s.b.hold("test.wallpaper.tool");
    let ps = s.place(tool, s.seen);
    assert_eq!(s.rpcs(&ps, "client_onrepairfailedresources"), 1);
    assert_eq!((s.b.amount(CLOTH), s.paper()), (4, [Paper::NONE; 2]));
}

#[test]
fn a_hammer_takes_the_paper_back_for_its_price() {
    let mut s = Scene::new();
    s.put(s.seen);
    s.pickup(s.seen);
    assert_eq!(s.paper()[s.seen].health, 100.0, "no hammer in hand");
    s.b.hold("test.hammer");
    let ps = s.pickup(s.seen);
    assert_eq!((s.b.amount(CLOTH), s.paper()), (5, [Paper::NONE; 2]));
    assert_eq!(s.rpcs(&ps, "refreshskin"), 1);
    assert_eq!(s.pickup(s.seen).iter().filter(|p| matches!(p, Packet::Entities(_))).count(), 0, "nothing left to take");
}

#[test]
fn an_exposed_hard_side_loses_its_paper_half_a_second_after_a_stability_check() {
    let mut s = Scene::new();
    s.put(0);
    s.put(1);
    let e = s.entity();
    let w = s.b.h.sim.world_mut();
    let center = crate::entity::bounds::world_bounds(w, e).unwrap().position;
    crate::stability::queue::notify_neighbours(w, rsf_physics::vanilla::Bounds { center, extents: pv3(1.0, 1.0, 1.0) });
    assert_eq!(s.paper()[1].health, 100.0, "not at once");
    s.b.h.advance(Duration::from_millis(700));
    assert_eq!(s.paper().map(|p| p.health), [100.0, -1.0]);
    s.put(1);
    assert_eq!(s.b.h.sim.console("stability.refresh_stability").as_deref(), Some(""));
    s.b.h.advance(Duration::from_millis(400));
    assert_eq!(s.paper()[1].health, 100.0, "not at once");
    s.b.h.advance(Duration::from_millis(600));
    assert_eq!(s.paper().map(|p| p.health), [100.0, -1.0], "refresh_stability queues the same check");
}

#[test]
fn decay_reaches_both_sides_and_other_damage_one() {
    let mut s = Scene::new();
    s.put(0);
    s.put(1);
    let e = s.entity();
    let hurt = |s: &mut Scene, kind: &str, amount: f32| {
        let t = crate::truth::fields::damage_type(kind).unwrap();
        let zero = pv3(0.0, 0.0, 0.0);
        let mut info = HitInfo::new_damage(None, e, t, amount, zero, zero);
        info.use_protection = false;
        crate::combat::structure::hurt(s.b.h.sim.world_mut(), e, &mut info);
    };
    hurt(&mut s, "Decay", 1.0);
    assert_eq!(s.paper().map(|p| p.health), [99.0, 99.0]);
    hurt(&mut s, "Blunt", 1.0);
    assert_eq!(s.paper().map(|p| p.health), [99.0, 98.0], "no weak spot hit: the hard side");
}

#[test]
fn an_explosion_through_walls_strips_both_sides() {
    let mut s = Scene::new();
    s.put(0);
    s.put(1);
    let e = s.entity();
    let at = crate::entity::bounds::world_bounds(s.b.h.sim.world(), e).unwrap().position;
    let blast = RadiusDamage { pos: at, radius: 1.0, layers: 1 << 21, remove_wallpaper: true, ..Default::default() };
    radius_damage(s.b.h.sim.world_mut(), &blast);
    assert_eq!(s.paper(), [Paper::NONE; 2]);
}

#[test]
fn a_skin_model_follows_the_paper() {
    let mut s = Scene::new();
    let e = s.entity();
    let state = |s: &Scene| s.b.h.sim.world().get::<Block>(e).unwrap().model_state;
    assert_eq!(state(&s), 1, "the bare wall's model");
    crate::building::wallpaper::set(s.b.h.sim.world_mut(), e, 0, 0, 0.0);
    assert_eq!(state(&s), 0);
    loss::check(s.b.h.sim.world_mut(), e);
    assert_eq!(s.paper()[0].health, 100.0, "the soft side need not be inside");
}

#[test]
fn a_save_keeps_the_paper() {
    let mut s = Scene::new();
    let e = s.entity();
    let paper = [Paper { id: 10_242, health: 60.0, rotation: 90.0 }, Paper { id: 7, health: 100.0, rotation: 0.0 }];
    s.b.h.sim.world_mut().get_mut::<Block>(e).unwrap().paper = paper;
    let again = super::persist::restart(s.b.h.sim.world_mut(), content());
    let w = again.sim.world();
    let e = w.resource::<NetIndex>().0[&NetId(s.wall)];
    assert_eq!(w.get::<Block>(e).unwrap().paper, paper);
}
