//! A `TriggerLadder` on an entity host drives `onLadderCount` (`player_triggers::in_ladder`, what
//! `OnLadder` and antihack's `IsOnLadder` read): enter and leave, the wounded enter-only filter,
//! and `RemovePlayerRigidbody`'s leave.

use std::time::Duration;

use serde_json::{Value, json};

use super::damage_fixture::{player, truth_files};
use super::harness::Harness;
use crate::entity::Transform;
use crate::entity::player::Player;
use crate::entity::player_triggers::in_ladder;
use crate::math::Vec3;
use crate::sim::Content;

const LADDER: u32 = 0x7400_0001;

fn content() -> Content {
    let mut files = truth_files();
    let mut list: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    list.push(json!({"prefabID": LADDER, "path": "assets/test/ladder.prefab", "type": "BaseLadder",
        "typeChain": ["BaseLadder", "BaseCombatEntity", "BaseEntity"], "fields": {"startHealth": 100.0}, "flags": 0}));
    files[1] = Value::Array(list).to_string();
    let mut comps: Value = serde_json::from_str(&files[2]).unwrap();
    let one = json!({"x": 1.0, "y": 1.0, "z": 1.0});
    comps["prefabs"].as_array_mut().unwrap().push(json!({"prefabID": LADDER, "$rootScale": one, "components": [
        {"$type": "TriggerLadder", "$path": "ladder_volume", "$interestLayers": 131072, "$enabled": true, "$inactiveSelf": [],
         "$colliders": [{"$type": "BoxCollider", "center": {"x": 0.0, "y": 1.0, "z": 0.0}, "size": {"x": 3.0, "y": 4.0, "z": 3.0},
                         "enabled": true, "isTrigger": true, "lossyScale": one, "rotation": {"w": 1.0, "x": 0.0, "y": 0.0, "z": 0.0}}]}]}));
    files[2] = comps.to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

struct Climb {
    h: Harness,
    p: bevy_ecs::entity::Entity,
    ladder: bevy_ecs::entity::Entity,
    at: Vec3,
}

impl Climb {
    /// A woken player with a ladder spawned on it, not yet stepped.
    fn new() -> Self {
        let mut h = Harness::with_content(|_| {}, content());
        h.join(1, 7);
        let p = player(&h, 1);
        let at = h.sim.world().get::<Transform>(p).unwrap().position;
        h.wake(1, at);
        let w = h.sim.world_mut();
        let ladder = crate::entity::spawn::create_prefab(w, LADDER, at, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
        crate::lifecycle::server_init(w, ladder);
        Self { h, p, ladder, at }
    }

    fn step(&mut self) -> bool {
        self.h.advance(Duration::from_millis(100));
        in_ladder(self.h.sim.world(), self.p)
    }

    fn place(&mut self, dz: f32) {
        let at = Vec3::new(self.at.x, self.at.y, self.at.z + dz);
        self.h.sim.world_mut().get_mut::<Transform>(self.ladder).unwrap().position = at;
    }

    fn wound(&mut self, on: bool) {
        self.h.sim.world_mut().get_mut::<Player>(self.p).unwrap().set(crate::combat::wounded::WOUNDED, on);
    }
}

#[test]
fn a_ladder_counts_its_player_in_and_out() {
    let mut c = Climb::new();
    assert!(c.step(), "inside the ladder volume");
    c.place(50.0);
    assert!(!c.step(), "left");
    c.place(0.0);
    assert!(c.step(), "back on");
    crate::vehicle::hurt::remove_from_triggers(c.h.sim.world_mut(), c.p);
    assert!(!in_ladder(c.h.sim.world(), c.p), "RemovePlayerRigidbody leaves the ladder");
}

#[test]
fn a_wounded_player_stays_on_but_cannot_climb_on() {
    let mut c = Climb::new();
    assert!(c.step());
    c.wound(true);
    assert!(c.step(), "InterestedInObjectEnterOnly: already inside stays");
    c.place(50.0);
    assert!(!c.step());
    c.place(0.0);
    assert!(!c.step(), "a wounded player can't enter");
    c.wound(false);
    assert!(c.step());
}
