//! Vines between trees' launch points (`vehicle::vine`): spawned by `RefreshVineState`, swung over by `SV_Swing`,
//! changed in the air with USE, gone with their tree.

use std::sync::Arc;
use std::time::Duration;

use bevy_ecs::entity::Entity;
use rsf_net::{Packet, Payload, RpcMessage};
use rsf_physics::{Collider, Geom, PhysicsWorld, Quat, v3};
use serde_json::{Value, json};

use super::ballista_fixture::content;
use super::damage_fixture::player;
use super::harness::{Harness, packets, tick_with};
use crate::base::flags::{self, ON, RESERVED1, RESERVED2, RESERVED3};
use crate::entity::{Networkable, Transform};
use crate::math::Vec3;
use crate::physics::Physics;
use crate::vehicle::vine::{SV_DESCEND, SV_SWING};

const VINE: u32 = 3_723_401_517;
const PATH: &str = "assets/prefabs/building/swinging.vine/vineswingmountable.prefab";
pub(super) const STUMP: u32 = 3_530_583_454;
const STUMP_PATH: &str = "assets/content/nature/treessource/kapok_tree/vineswingingtreestump.prefab";
pub(super) const TREE: u32 = 401_593_261;
const TREE_PATH: &str = "assets/bundled/prefabs/autospawn/resource/vine_swinging/vineswingingtree02.prefab";

fn hex(v: &[f32]) -> Value {
    v.iter().map(|f| json!(format!("{:08x}", f.to_bits()))).collect()
}

/// One launch point per tree, 1.5 m up, 2 m before it, facing out; an arrival point 1 m to its side.
fn launch_points() -> Value {
    let pose = |x: f32| json!({ "localPosition": hex(&[x, 1.5, 2.0]), "localRotation": hex(&[0.0, 0.0, 0.0, 1.0]), "lossyScale": hex(&[1.0; 3]) });
    let one = |f: f32| hex(&[f])[0].clone();
    json!({ "prefabs": [{ "prefabID": TREE, "launchPoints": [{
        "pose": pose(0.0), "arrivalPoints": [pose(1.0)], "maximumDestinationRange": one(45.0), "minimumDestinationRange": one(9.0),
        "maxDistanceHeight": one(-0.5), "minDistanceHeight": one(-0.5), "angle": one(0.0), "vineSpawnOffset": one(0.1),
        "useLevelDirection": true, "vineMountablePrefab": PATH,
    }] }] })
}

pub(super) struct Jungle {
    pub h: Harness,
    pub trees: Vec<Entity>,
    at: Vec3,
}

impl Jungle {
    /// Trees along +z, each (distance, yaw) from 2 m behind the player.
    pub fn new(trees: &[(f32, f32)]) -> Self {
        let mut c = content(|d| {
            d["pool"][PATH] = json!(VINE);
            d["pool"][TREE_PATH] = json!(TREE);
            let mut tree = d["entities"][0].clone();
            let e = &mut d["entities"][0];
            e["prefabID"] = json!(VINE);
            e["path"] = json!(PATH);
            e["type"] = json!("VineMountable");
            e["typeChain"] = json!(["VineMountable", "BaseMountable", "BaseCombatEntity", "BaseEntity"]);
            e["fields"] = json!({ "moveSpeed": 0.375, "descendSpeed": 5.0, "rotationSpeed": 0.4, "mountSyncType": "RepositionPerFrame" });
            let c = &mut d["components"][0];
            c["prefabID"] = json!(VINE);
            c["path"] = json!(PATH);
            c["components"].as_array_mut().unwrap().retain(|x| x["$type"] == "MountPoints");
            tree["prefabID"] = json!(TREE);
            tree["path"] = json!(TREE_PATH);
            tree["type"] = json!("VineSwingingTree");
            tree["typeChain"] = json!(["VineSwingingTree", "TreeEntity", "ResourceEntity", "BaseEntity"]);
            tree["fields"] = json!({ "VineSpawnHeight": 35.0, "VineSpawnRadius": 10.0, "StumpPrefab": STUMP_PATH });
            let mut stump = tree.clone();
            d["entities"].as_array_mut().unwrap().push(tree);
            d["pool"][STUMP_PATH] = json!(STUMP);
            stump["prefabID"] = json!(STUMP);
            stump["path"] = json!(STUMP_PATH);
            stump["type"] = json!("VineSwingingTreeStump");
            stump["typeChain"] = json!(["VineSwingingTreeStump", "BaseEntity"]);
            stump["fields"] = json!({ "MinTreeRespawnTime": 3.0, "MaxTreeRespawnTime": 3.0, "TreePrefabs": [PATH, TREE_PATH] });
            d["entities"].as_array_mut().unwrap().push(stump);
        });
        c.truth.prefabs.vines = crate::truth::vines::LaunchPoints::from_json(&launch_points().to_string()).unwrap().into();
        let mut h = Harness::with_content(|_| {}, c);
        h.join(1, 76_561_198_000_000_001);
        let at = h.sim.world().get::<Transform>(player(&h, 1)).unwrap().position;
        h.wake(1, at);
        let w = h.sim.world_mut();
        let trees = trees
            .iter()
            .map(|&(z, yaw)| {
                let pos = Vec3::new(at.x, at.y, at.z - 2.0 + z);
                let e = crate::entity::spawn::create_prefab(w, TREE, pos, Vec3::new(0.0, yaw, 0.0), Vec3::new(1.0, 1.0, 1.0)).unwrap();
                crate::lifecycle::server_init(w, e);
                e
            })
            .collect();
        let mut j = Self { h, trees, at };
        j.run(0.4);
        j
    }

    pub fn run(&mut self, seconds: f32) {
        for _ in 0..(seconds / 0.02).ceil() as u32 {
            self.h.advance(Duration::from_millis(20));
        }
    }

    pub fn vines(&mut self) -> Vec<Entity> {
        let w = self.h.sim.world_mut();
        let mut all: Vec<_> = w.query::<(Entity, &Networkable)>().iter(w).filter(|(_, n)| n.prefab_id == VINE).map(|(e, n)| (n.id.0, e)).collect();
        all.sort_unstable();
        all.into_iter().map(|(_, e)| e).collect()
    }

    fn z(&self, e: Entity) -> f32 {
        self.h.sim.world().get::<Transform>(e).unwrap().position.z - self.at.z
    }

    fn rpc(&mut self, vine: Entity, name_id: u32, args: Vec<u8>) {
        let entity = self.h.sim.world().get::<Networkable>(vine).unwrap().id.0;
        self.h.send(1, RpcMessage { entity, name_id, args }.encode().unwrap());
    }

    fn seat(&self) -> Option<Entity> {
        self.h.sim.world().get::<crate::vehicle::Mounted>(player(&self.h, 1)).map(|m| m.seat)
    }

    fn has(&self, e: Entity, flag: i32) -> bool {
        flags::has(self.h.sim.world(), e, flag)
    }
}

pub(super) const PAIR: [(f32, f32); 2] = [(0.0, 0.0), (24.0, 180.0)];

#[test]
fn trees_facing_each_other_hang_a_vine_each() {
    let mut j = Jungle::new(&PAIR);
    let vines = j.vines();
    assert_eq!(vines.len(), 2, "RefreshVineState 0.25 s after ServerInit");
    let near: Vec<f32> = vines.iter().map(|&v| j.z(v)).collect();
    assert!((near[0] - 0.1).abs() < 0.01 && (near[1] - 19.9).abs() < 0.01, "at the launch points' spawn offset: {near:?}");
    let saved = |j: &Jungle, e| {
        let w = j.h.sim.world();
        let now = w.resource::<crate::sim::SimTime>();
        crate::entity::save::save(w, e, crate::entity::save::SaveInfo::disk(now.seconds(), now.frame)).unwrap()
    };
    let vm = saved(&j, vines[0]).vine_mountable.unwrap();
    let ids = j.trees.iter().map(|&t| j.h.sim.world().get::<Networkable>(t).unwrap().id.0).collect::<Vec<_>>();
    assert_eq!(vm.origin_point.unwrap().target_tree.0, ids[0]);
    assert_eq!(vm.destinations.iter().map(|d| d.target_tree.0).collect::<Vec<_>>(), [ids[1]]);
    let spawned = saved(&j, j.trees[0]).vine_tree.unwrap().spawned_vines;
    assert_eq!(spawned[0].0, j.h.sim.world().get::<Networkable>(vines[0]).unwrap().id.0);
}

#[test]
fn a_swing_carries_the_player_over_and_lets_go_at_the_far_tree() {
    let mut j = Jungle::new(&PAIR);
    let vine = j.vines()[0];
    j.rpc(vine, SV_SWING, vec![1]);
    assert_eq!(j.seat(), Some(vine));
    assert!(j.has(vine, ON) && j.has(vine, RESERVED1));
    j.run(1.3);
    let half = j.z(vine);
    assert!(half > 5.0 && half < 15.0, "on its way: {half}");
    assert_eq!(j.seat(), Some(vine));
    j.run(1.6);
    assert_eq!(j.seat(), None, "1 / moveSpeed s later it has arrived");
    assert!(!j.has(vine, ON) && j.has(vine, RESERVED1) && j.has(vine, RESERVED3));
    assert!((j.z(vine) - 20.0).abs() < 0.01, "at the vacant arrival point: {}", j.z(vine));
    assert!(j.z(player(&j.h, 1)) > 15.0, "the player got off at the far tree");
    let life = j.h.sim.world().get::<crate::entity::player::Player>(player(&j.h, 1)).unwrap().life_story.clone().unwrap();
    let swung = life.generic_stats.iter().find(|s| s.key.as_deref() == Some("vine_distance")).map(|s| s.value);
    assert_eq!(swung, Some(20), "OnPlayerDismounted");
}

#[test]
fn a_swinging_vine_says_where_it_is_every_twentieth_second() {
    let mut j = Jungle::new(&PAIR);
    let vine = j.vines()[0];
    j.rpc(vine, SV_SWING, vec![1]);
    let id = j.h.sim.world().get::<Networkable>(vine).unwrap().id.0;
    let mut told = 0;
    for _ in 0..200 {
        let sent = j.h.advance(Duration::from_millis(10));
        told += packets(&sent, 1).iter().filter(|p| matches!(p, Packet::EntityPosition(p) if p.id == id)).count();
    }
    assert!((36..=42).contains(&told), "BaseMountable.PositionTickRate is 0.05: {told} in 2 s");
}

/// vines-swing-v2's `ProcessMovement` probes (float bits): rotation, position before and after, deltaTime, rotation after.
const TURNS: &str = "\
3c5881f3 bf3ac74c 3c671421 3f2f003a c2c8de29 41f5ed94 c4180017 c2cadcd0 41f59df7 c4180440 3b800130 3c58d907 bf3ac6b7 3c66b6b8 3f2f00da
3c58d907 bf3ac6b7 3c66b6b8 3f2f00da c2cadcd0 41f59df7 c4180440 c2cade03 41f5993a c4180443 3c16ca0b 3c68b8a6 bf3ac79c 3c7641dd 3f2efd4e
3cd65566 bf3ac178 3cd4c871 3f2ed730 c2cb5389 41f3cb79 c4180538 c2cb5ade 41f3aedc c4180547 3b800098 3cd9af36 bf3ac114 3cd7b13c 3f2ed5ad
3e51f217 3e20a766 bc6513d1 3f774bc0 c31e722b 419f1d60 c403e39c c31e6ef6 419f05e6 c403e112 3b8001aa 3e5224e0 3e20a6fa bc63f725 3f774923
3db8d4a1 3e184428 3cf753e0 3f7bfaa0 c31b26f7 41c23e0f c401483c c31b263c 41c2530a c40147a8 3b8000d5 3db77def 3e183c58 3cf87133 3f7bfe8e
bca0dfde 3f38ca78 3bed64a2 3f311623 c30c481d 41b7b9f7 c40128d8 c30c3d90 41b7f3c4 c40128f6 3b800089 bca34da3 3f38cb1e 3bf7159a 3f3114b3
3d1c8fd7 bf4967d2 bd48fd62 3f1d386e c0243b8e 42160434 c40114f2 c024b956 42160c13 c4011511 3b800130 3d1a7388 bf496833 bd4acc87 3f1d37b5";

#[test]
fn a_swinging_vine_turns_as_vanillas_does() {
    let rows = std::env::var("VINE_ROWS").map_or(TURNS.to_owned(), |f| std::fs::read_to_string(f).unwrap());
    let (mut all, mut same) = (0, 0);
    for row in rows.lines() {
        let v: Vec<f32> = row.split(' ').map(|w| f32::from_bits(u32::from_str_radix(w, 16).unwrap())).collect();
        let quat = |i: usize| Quat { x: v[i], y: v[i + 1], z: v[i + 2], w: v[i + 3] };
        let at = |i: usize| v3(v[i], v[i + 1], v[i + 2]);
        let q = crate::entity::bounds::StoredRotation::new(crate::vehicle::vine::swing::turned(quat(0), at(4), at(7), v[10], 0.4)).q;
        all += 1;
        if [q.x, q.y, q.z, q.w].map(f32::to_bits) == [v[11], v[12], v[13], v[14]].map(f32::to_bits) {
            same += 1;
        } else if all - same < 8 {
            println!("{row}: {q:?} for {:?}", quat(11));
        }
    }
    assert_eq!(same, all);
}

#[test]
fn a_vine_moves_in_the_frame_it_is_swung() {
    let mut j = Jungle::new(&PAIR);
    let vine = j.vines()[0];
    let from = j.z(vine);
    j.h.now += Duration::from_millis(500);
    j.rpc(vine, SV_SWING, vec![1]);
    assert!(j.z(vine) > from + 0.5, "InvokeHandler.LateUpdate follows the RPC: {from} to {}", j.z(vine));
}

/// The capsule's edge meets the pole by half a millimetre.
#[test]
fn a_pole_its_capsule_only_grazes_stops_a_swing() {
    let mut j = Jungle::new(&PAIR);
    let (vine, at) = (j.vines()[0], j.at);
    let pole = Collider {
        geom: Geom::Box(rsf_physics::Obb { center: v3(at.x + 1.4995, at.y, at.z + 10.0), rotation: Quat::IDENTITY, half: v3(1.0, 90.0, 0.001) }),
        layer: 21,
        owner: 0,
        px: None,
    };
    let mut library = rsf_physics::library::ColliderLibrary::default();
    let shape = rsf_physics::library::PartShape::Capsule { center: v3(0.0, 0.0, 0.0), radius: 0.5, height: 2.0, direction: 1 };
    library.insert_prefab(VINE, vec![rsf_physics::library::Part { layer: 27, exclude_layers: 0, chain: Vec::new(), shape }]);
    let world = Arc::new(PhysicsWorld::new(None, vec![pole]));
    j.h.sim.world_mut().insert_resource(Physics { world, library: Arc::new(library), ..Physics::empty() });
    j.rpc(vine, SV_SWING, vec![1]);
    j.run(1.5);
    assert_eq!(j.seat(), None, "let go at {}", j.z(vine));
    assert!(j.z(player(&j.h, 1)) < 10.0);
}

#[test]
fn a_rider_holding_use_changes_to_the_next_vine() {
    // the middle tree's vine, which hangs beside the far launch point, goes on to the third tree
    let mut j = Jungle::new(&[(0.0, 0.0), (24.0, 180.0), (20.0, 0.0), (44.0, 180.0)]);
    let vines = j.vines();
    let first = vines.iter().copied().find(|&v| j.z(v).abs() < 1.0).unwrap();
    j.rpc(first, SV_SWING, vec![1]);
    let mut stream = rsf_net::TickStream::default();
    let at = j.at;
    for _ in 0..30 {
        j.h.send(1, tick_with(&mut stream, at, Vec3::ZERO, crate::entity::player::buttons::USE));
        j.run(0.1);
    }
    let next = j.seat();
    assert!(next.is_some_and(|v| v != first), "on another vine: {next:?}, first at {}", j.z(first));
}

#[test]
fn descending_lets_go_near_the_ground_and_the_vine_returns() {
    let mut j = Jungle::new(&PAIR);
    let vine = j.vines()[0];
    let at = j.at;
    let floor = Collider {
        geom: Geom::Box(rsf_physics::Obb { center: v3(at.x, at.y - 1.0, at.z), rotation: Quat::IDENTITY, half: v3(20.0, 0.5, 20.0) }),
        layer: 16,
        owner: 0,
        px: None,
    };
    j.h.sim.world_mut().insert_resource(Physics { world: Arc::new(PhysicsWorld::new(None, vec![floor])), ..Physics::empty() });
    j.rpc(vine, SV_DESCEND, vec![]);
    assert_eq!(j.seat(), Some(vine));
    assert!(j.has(vine, RESERVED2));
    j.run(0.5);
    assert_eq!(j.seat(), None);
    assert!(!j.has(vine, ON) && !j.has(vine, RESERVED2) && j.has(vine, RESERVED3));
    assert!(j.z(vine).abs() < 0.01, "back at its launch point");
}

#[test]
fn a_felled_trees_vines_go() {
    let mut j = Jungle::new(&PAIR);
    let far = j.trees[1];
    crate::entity::kill::kill(j.h.sim.world_mut(), far);
    assert_eq!(j.vines(), [], "its own, and the other left without a destination");
}
