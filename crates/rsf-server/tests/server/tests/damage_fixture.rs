//! Damage-model content for tests without `out/`: the synthetic dump plus 26139947's player
//! skeleton subset, wood armor (items.json / protection.json values), Damage.Melee/Default and
//! the corpse prefab; two joined players and a melee swing helper.

use std::time::Duration;

use rsf_net::{Payload, RpcMessage, TickStream};
use rsf_proto::Message;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{Attack, PlayerAttack};
use serde_json::{Value, json};

use super::harness::*;
use crate::combat::data::CombatData;
use crate::entity::groups::SubscriberIndex;
use crate::entity::{NetId, NetIndex, Transform};
use crate::math::Vec3;
use crate::melee::PLAYER_ATTACK;
use crate::net::{ConnId, NetCommand};
use crate::sim::Content;
use crate::testing::synthetic_truth_files;
use crate::truth::StringPool;

pub const HEAD: u32 = 698_017_942;
pub const SPINE2: u32 = 1_547_307_668;
pub const L_KNEE: u32 = 3_892_428_003;
pub const HELMET: i32 = -2_094_954_543;
pub const JACKET: i32 = 418_081_930;
pub const CORPSE: u32 = 2_604_534_927;
pub const BACKPACK: u32 = 1_519_640_547;
/// Player A's rock (item uid A+4, held entity A+5); B's rock likewise.
pub const A_ROCK: u64 = A_ID + 4;
pub const A_ROCK_HELD: u64 = A_ID + 5;
pub const B_ROCK: u64 = B_ID + 4;

const POOL: &[(&str, u32)] = &[
    ("head", HEAD),
    ("spine2", SPINE2),
    ("spine3", 1_031_402_764),
    ("l_knee", L_KNEE),
    ("neck", 1_434_385_989),
    ("rustplayer", 3_812_450_422),
    ("updatemetabolism", 858_557_799),
    ("takedamagehit", 2_317_739_434),
    ("directionaldamage", 397_787_795),
    ("sethostilelength", 2_932_979_989),
    ("client_getwoundedinformation", 337_840_744),
    ("ondied", 1_710_591_064),
    ("flesh", 1_395_914_656),
    ("assets/bundled/prefabs/fx/impacts/blunt/flesh/fleshbloodimpact.prefab", 225_032_726),
    ("assets/bundled/prefabs/fx/headshot.prefab", 2_911_953_017),
    ("assets/prefabs/player/player_corpse.prefab", CORPSE),
    (crate::combat::drop_container::ITEM_DROP_BACKPACK, BACKPACK),
];

pub const COMBAT: &str = r#"{"skeletons":[{"name":"Skeleton.Player","bones":[
 {"bone":"RustPlayer","boneName":"body","area":4},{"bone":"l_knee","boneName":"left knee","area":32},
 {"bone":"spine2","boneName":"stomach","area":4},{"bone":"spine3","boneName":"chest","area":4},
 {"bone":"neck","boneName":"neck","area":2},{"bone":"head","boneName":"head","area":1}]}],
 "armor":[{"name":"Armor.Head","area":1},{"name":"Armor.Body","area":30}],
 "damageProperties":[{"name":"Damage.Default","fallback":"","bones":[{"area":1,"damage":2.0},
 {"area":2,"damage":1.0},{"area":4,"damage":1.0},{"area":8,"damage":1.0},{"area":16,"damage":1.0},
 {"area":32,"damage":0.75},{"area":64,"damage":0.75}]},
 {"name":"Damage.Melee","fallback":"Damage.Default","bones":[]}],"prefabs":[]}"#;

fn wearable(id: i32, name: &str, max: f32, armor: &str, prot: &str) -> Value {
    json!({"itemid": id, "shortname": name, "stackable": 1, "flags": "0", "itemType": "Generic",
           "category": "Attire", "condition": {"enabled": true, "max": max},
           "components": [{"$type": "ItemModWearable", "armorProperties": format!("ArmorProperties:{armor}"),
                           "protectionProperties": format!("ProtectionProperties:{prot}")}]})
}

/// The synthetic truth files with the player's combat fields, the corpse and the wood armor.
pub fn truth_files() -> Vec<String> {
    let mut files = synthetic_truth_files();
    let mut p: Value = serde_json::from_str(&files[0]).unwrap();
    for (k, v) in POOL {
        p["byName"][k] = json!(v);
    }
    files[0] = p.to_string();
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    for r in &mut e {
        if r["type"] == "BasePlayer" {
            r["fields"] = json!({"skeletonProperties": "SkeletonProperties:Skeleton.Player",
                "sendsHitNotification": true, "sendsMeleeHitNotification": true,
                "markAttackerHostile": true, "startHealth": 69.0});
        }
        if r["type"] == "BaseMelee" {
            r["fields"]["damageProperties"] = json!("DamageProperties:Damage.Melee");
        }
    }
    e.push(
        json!({"prefabID": CORPSE, "path": "assets/prefabs/player/player_corpse.prefab",
        "type": "PlayerCorpse", "typeChain": ["PlayerCorpse", "LootableCorpse", "BaseCorpse",
        "BaseCombatEntity", "BaseEntity"], "fields": {"startHealth": 100.0,
        "baseProtection": "ProtectionProperties:corpse_protection"}}),
    );
    e.push(json!({"prefabID": BACKPACK, "path": crate::combat::drop_container::ITEM_DROP_BACKPACK,
        "type": "DroppedItemContainer", "typeChain": ["DroppedItemContainer", "BaseCombatEntity",
        "BaseEntity"], "fields": {"ItemBasedDespawn": true}}));
    files[1] = Value::Array(e).to_string();
    let mut comps: Value = serde_json::from_str(&files[2]).unwrap();
    comps["prefabs"].as_array_mut().unwrap().push(json!({"prefabID": BACKPACK, "$rootScale": {"x": 1.0, "y": 1.0, "z": 1.0},
        "bounds": {"center": {"x": 0.0, "y": 0.2569186, "z": 0.0}, "extents": {"x": 0.406, "y": 0.303942442, "z": 0.515}},
        "components": [{"$type": "Rigidbody", "$path": "", "drag": "3f800000", "angularDrag": "40400000", "mass": "3f800000"}]}));
    files[2] = comps.to_string();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    items.push(wearable(
        HELMET,
        "wood.armor.helmet",
        100.0,
        "Armor.Head",
        "wood_armor_helmet",
    ));
    items.push(wearable(
        JACKET,
        "wood.armor.jacket",
        75.0,
        "Armor.Body",
        "wood_armor",
    ));
    files[3] = Value::Array(items).to_string();
    let mut prot: Vec<Value> = serde_json::from_str(&files[4]).unwrap();
    prot.push(
        json!({"name": "wood_armor_helmet", "density": 1.0, "amounts": {"Arrow": 0.15,
        "Bite": 0.2, "Blunt": 0.25, "Bullet": 0.15, "Slash": 0.25, "Stab": 0.25}}),
    );
    prot.push(
        json!({"name": "wood_armor", "density": 1.0, "amounts": {"Arrow": 0.1,
        "Bite": 0.3, "Blunt": 0.4, "Bullet": 0.1, "Slash": 0.4, "Stab": 0.4, "Heat": -1.0}}),
    );
    files[4] = Value::Array(prot).to_string();
    files
}

pub fn content() -> Content {
    let mut lib = rsf_physics::library::ColliderLibrary::default();
    lib.insert_prefab(BACKPACK, vec![backpack_box()]);
    let physics = crate::physics::Physics { library: std::sync::Arc::new(lib), ..crate::physics::Physics::empty() };
    Content {
        truth: crate::truth::parse(&truth_files()).unwrap(),
        physics: Some(physics),
        ..Default::default()
    }
}

/// item_drop_backpack.prefab's root BoxCollider (baked library), which `drop_container::bag` reads.
fn backpack_box() -> rsf_physics::library::Part {
    use rsf_physics::library::{Part, PartShape};
    let shape = PartShape::Box { center: rsf_physics::v3(0.0, 0.125, 0.0), size: rsf_physics::v3(0.5, 0.25, 0.6) };
    Part { layer: 9, exclude_layers: 0, chain: Vec::new(), shape }
}

/// Two joined, awake players holding their rocks past the deploy cooldown; B stands 1 m east of A.
pub struct Fight {
    pub h: Harness,
    pub a: TickStream,
    pub b: TickStream,
    pub a_pos: Vec3,
    pub b_pos: Vec3,
    /// The item A's ticks hold (its rock unless a test hands it another).
    pub a_item: u64,
}

pub fn player(h: &Harness, conn: u64) -> bevy_ecs::entity::Entity {
    h.sim.world().resource::<SubscriberIndex>().0[&ConnId(conn)]
}

impl Fight {
    pub fn new() -> Self {
        Self::with(content())
    }

    pub fn with(content: Content) -> Self {
        Self::with_combat(content, COMBAT)
    }

    /// The fight on other content and combat data (weapons tests).
    pub fn with_combat(content: Content, combat: &str) -> Self {
        let mut h = Harness::with_content(|_| {}, content);
        let pool = h.sim.world().resource::<StringPool>().clone();
        let combat = CombatData::from_json(combat, &pool).unwrap();
        h.sim.world_mut().insert_resource(combat);
        Self::joined(h)
    }

    /// Both players joined on `h`, 1 m apart.
    pub fn joined(mut h: Harness) -> Self {
        h.join(1, 7);
        h.join(2, 8);
        // StartHealth's roll, fixed for the numbers the tests pin.
        for conn in [1, 2] {
            let p = player(&h, conn);
            h.sim.world_mut().get_mut::<crate::entity::player::Player>(p).unwrap().health = 55.0;
        }
        let a_pos = h
            .sim
            .world()
            .get::<Transform>(player(&h, 1))
            .unwrap()
            .position;
        let b_pos = Vec3::new(a_pos.x + 1.0, a_pos.y, a_pos.z);
        let (mut a, _) = h.wake(1, a_pos);
        let (mut b, _) = h.wake(2, a_pos);
        let pb = player(&h, 2);
        crate::entity::antihack::teleport(h.sim.world_mut(), pb, b_pos);
        h.send(1, tick_holding(&mut a, a_pos, Vec3::ZERO, 0, A_ROCK));
        h.send(2, tick_holding(&mut b, b_pos, Vec3::ZERO, 0, B_ROCK));
        h.advance(Duration::from_secs(2));
        Self {
            h,
            a,
            b,
            a_pos,
            b_pos,
            a_item: A_ROCK,
        }
    }

    /// Both clients tick (a stale tick is a stalled player), then `dt` passes.
    pub fn wait(&mut self, dt: f32) -> Vec<NetCommand> {
        let mut out = self.ticks();
        out.extend(self.h.advance(Duration::from_secs_f32(dt)));
        out
    }

    fn ticks(&mut self) -> Vec<NetCommand> {
        let (a, b) = (self.a_pos, self.b_pos);
        let mut out = self
            .h
            .send(1, tick_holding(&mut self.a, a, Vec3::ZERO, 0, self.a_item));
        out.extend(
            self.h
                .send(2, tick_holding(&mut self.b, b, Vec3::ZERO, 0, B_ROCK)),
        );
        out
    }

    /// A's rock hits B on `bone`, `height` m above B's feet on its west side.
    pub fn swing(&mut self, bone: u32, height: f32) -> Vec<NetCommand> {
        self.swing_beside(bone, height, 0.3)
    }

    /// [`swing`](Self::swing), the hit `out` m west of B's axis.
    pub fn swing_beside(&mut self, bone: u32, height: f32, out: f32) -> Vec<NetCommand> {
        let v =|x: f32, y: f32, z: f32| rsf_proto::generated::unityengine::Vector3 { x, y, z };
        let (a, b) = (self.a_pos, self.b_pos);
        let hit = v(b.x - out, b.y + height, b.z);
        let attack = PlayerAttack {
            attack: Some(Box::new(Attack {
                point_start: v(a.x, a.y + 1.5, a.z),
                point_end: hit.clone(),
                hit_id: NetworkableId(B_ID),
                hit_bone: bone,
                hit_position_world: hit.clone(),
                hit_position_local: v(-out, height, 0.0),
                hit_normal_world: v(-1.0, 0.0, 0.0),
                hit_normal_local: v(-1.0, 0.0, 0.0),
                ..Default::default()
            })),
            projectile_id: 0,
        };
        let msg = RpcMessage {
            entity: A_ROCK_HELD,
            name_id: PLAYER_ATTACK,
            args: attack.to_bytes().unwrap(),
        };
        let mut out = self.ticks();
        out.extend(self.h.send(1, msg.encode().unwrap()));
        out
    }

    pub fn b(&self) -> bevy_ecs::entity::Entity {
        self.h.sim.world().resource::<NetIndex>().0[&NetId(B_ID)]
    }

    pub fn b_health(&self) -> f32 {
        let w = self.h.sim.world();
        w.get::<crate::entity::player::Player>(self.b())
            .unwrap()
            .health
    }
}
