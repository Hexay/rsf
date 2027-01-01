//! The mine shafts' `Lift` (`base::lift`): its button sends it up, its trigger child rides along, and it comes down alone.

use std::sync::Arc;
use std::time::Duration;

use bevy_ecs::entity::Entity;
use rsf_net::{Payload, RpcMessage};
use rsf_physics::library::{ColliderLibrary, Part, PartBones, PartShape, Trs};
use rsf_physics::{Geom, v3};
use serde_json::json;

use super::ballista_fixture::{content, ground};
use super::damage_fixture::player;
use super::harness::Harness;
use crate::base::flags::{self, BUSY, OPEN};
use crate::children::parenting::{set_parent, world_pose};
use crate::entity::colliders::EntityColliders;
use crate::entity::{Networkable, Transform};
use crate::math::Vec3;
use crate::physics::Physics;

const LIFT: u32 = 3_194_852_822;
const TRIGGER: u32 = 3_804_379_949;
const BONE: u32 = 399_556_546;
const USE_LIFT: u32 = 2_657_791_441;

fn hex(v: &[f32]) -> Vec<String> {
    v.iter().map(|f| format!("{:08x}", f.to_bits())).collect()
}

/// Up 10 m in 4 s and down again, with a frame half way.
fn clips() -> String {
    let at = |y: f32| hex(&[0.0, y, 0.0, 0.0, 0.0, 0.0, 1.0]);
    let clip = |from: f32, to: f32| json!({"length": 4.0, "frames": [[hex(&[0.0])[0], at(from)], [hex(&[0.5])[0], at(5.0)]], "end": at(to)});
    json!([{"prefabID": LIFT, "resetDelay": 5.0, "trigger": TRIGGER, "bone": BONE, "cabin": hex(&[0.0, 0.0, 0.0, 0.5, 2.0, 0.5]),
        "open": clip(0.0, 10.0), "close": clip(10.0, 0.0)}])
    .to_string()
}

/// The shaft's wall, and the bucket's floor on its bone 1.5 m under it.
fn shapes(lib: &mut ColliderLibrary) {
    let level = |y: f32| Trs { position: v3(0.0, y, 0.0), rotation: rsf_physics::Quat::IDENTITY, scale: rsf_physics::Vec3::ONE };
    let part = |chain: Vec<Trs>, y: f32, size| Part { layer: 16, exclude_layers: 0, chain, shape: PartShape::Box { center: v3(0.0, y, 0.0), size } };
    lib.insert_prefab(LIFT, vec![part(vec![level(3.0)], 0.0, v3(0.2, 6.0, 0.2)), part(vec![level(1.0), level(-1.0)], -1.5, v3(1.0, 0.1, 1.0))]);
    lib.set_bones(LIFT, PartBones { parts: vec![(1, BONE)], roots: vec![] });
}

struct Shaft {
    h: Harness,
    lift: Entity,
    cabin: Entity,
}

impl Shaft {
    fn new(beside: f32) -> Self {
        let c = content(|d| {
            let mut child = d["entities"][0].clone();
            let e = &mut d["entities"][0];
            e["prefabID"] = json!(LIFT);
            e["path"] = json!("assets/content/structures/lift_shaft/cave_lift.prefab");
            e["type"] = json!("Lift");
            e["typeChain"] = json!(["Lift", "AnimatedBuildingBlock", "StabilityEntity", "DecayEntity", "BaseCombatEntity", "BaseEntity"]);
            child["prefabID"] = json!(TRIGGER);
            child["path"] = json!("assets/content/structures/lift_shaft/cave_lift_trigger.prefab");
            child["type"] = json!("BaseEntity");
            child["typeChain"] = json!(["BaseEntity"]);
            d["entities"].as_array_mut().unwrap().push(child);
            let c = &mut d["components"][0];
            c["prefabID"] = json!(LIFT);
            c["path"] = json!("assets/content/structures/lift_shaft/cave_lift.prefab");
            c["components"] = json!([]);
        });
        let mut h = Harness::with_content(|_| {}, c);
        h.join(1, 7);
        let pos = h.sim.world().get::<Transform>(player(&h, 1)).unwrap().position;
        h.wake(1, pos);
        let mut library = ColliderLibrary::default();
        shapes(&mut library);
        let w = h.sim.world_mut();
        w.insert_resource(Physics { library: Arc::new(library), ..ground(pos, pos.y, &[]) });
        crate::truth::lift_clips::apply(&mut w.resource_mut::<crate::truth::Prefabs>(), &clips()).unwrap();
        let one = Vec3::new(1.0, 1.0, 1.0);
        let at = Vec3::new(pos.x + beside, pos.y, pos.z);
        let lift = crate::entity::spawn::create_prefab(w, LIFT, at, Vec3::ZERO, one).unwrap();
        crate::lifecycle::server_init(w, lift);
        let cabin = crate::entity::spawn::create_prefab(w, TRIGGER, Vec3::ZERO, Vec3::ZERO, one).unwrap();
        crate::lifecycle::server_init(w, cabin);
        set_parent(w, cabin, Some(lift), BONE, false, false);
        h.advance(Duration::from_millis(100));
        Self { h, lift, cabin }
    }

    fn press(&mut self) {
        let entity = self.h.sim.world().get::<Networkable>(self.lift).unwrap().id.0;
        self.h.send(1, RpcMessage { entity, name_id: USE_LIFT, args: Vec::new() }.encode().unwrap());
    }

    fn wait(&mut self, ms: u64) {
        self.h.advance(Duration::from_millis(ms));
    }

    fn state(&self) -> (bool, bool) {
        let w = self.h.sim.world();
        (flags::has(w, self.lift, OPEN), flags::has(w, self.lift, BUSY))
    }

    /// The heights over the lift of its wall's and its bucket's colliders.
    fn solids(&self) -> Vec<f32> {
        let w = self.h.sim.world();
        let (phys, y) = (w.resource::<Physics>(), w.get::<Transform>(self.lift).unwrap().position.y);
        let of = |&h: &rsf_physics::DynamicHandle| match phys.world.dynamic(h).unwrap().geom {
            Geom::Box(o) => o.center.y - y,
            _ => panic!("a box"),
        };
        w.get::<EntityColliders>(self.lift).unwrap().0.iter().map(of).collect()
    }

    fn height(&self) -> f32 {
        let w = self.h.sim.world();
        world_pose(w, self.cabin).unwrap().0.y - w.get::<Transform>(self.lift).unwrap().position.y
    }
}

#[test]
fn it_goes_up_waits_and_comes_down_with_its_cabin() {
    let mut s = Shaft::new(1.0);
    assert_eq!((s.state(), s.height()), ((false, false), 0.0));
    s.press();
    s.wait(2000);
    assert_eq!(s.state(), (true, true));
    assert!((4.0..=6.0).contains(&s.height()), "half way: {}", s.height());
    s.wait(2300);
    assert_eq!((s.state(), s.height()), ((true, false), 10.0));
    s.press();
    s.wait(4400);
    assert_eq!(s.state(), (true, false), "a press up there does nothing");
    s.wait(1000);
    assert_eq!(s.state(), (false, true));
    s.wait(4000);
    assert_eq!((s.state(), s.height()), ((false, false), 0.0));
}

#[test]
fn the_buckets_floor_goes_with_it() {
    let mut s = Shaft::new(1.0);
    let near = |s: &Shaft, want: f32| {
        let at = s.solids();
        assert!((at[0] - 3.0).abs() < 0.01 && (at[1] - want).abs() < 0.01, "wall, floor {at:?}, want 3, {want}");
    };
    near(&s, -1.5);
    s.press();
    s.wait(2000);
    let half = s.height();
    near(&s, half - 1.5);
    s.wait(2300);
    near(&s, 8.5);
    let (w, lift) = (s.h.sim.world_mut(), s.lift);
    crate::entity::colliders::rebuild_colliders(w, lift);
    near(&s, 8.5);
    s.wait(5400);
    assert_eq!(s.state(), (false, true));
    let down = s.height();
    near(&s, down - 1.5);
    s.wait(4100);
    assert_eq!((s.state(), s.height()), ((false, false), 0.0));
    near(&s, -1.5);
}

#[test]
fn nobody_calls_it_from_afar() {
    let mut s = Shaft::new(30.0);
    s.press();
    s.wait(500);
    assert_eq!(s.state(), (false, false));
}
