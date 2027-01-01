//! A horse towing each siege weapon under PhysX: the RPCs a client sends, then the keys held in the ticks.

use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_net::Packet;

use super::harness::{Harness, packets};
use super::metabolism_fixture::rpc;
use super::physx_horse::Rider;
use super::physx_player_boat::one_scene;
use crate::base::flags::{self, RESERVED14};
use crate::deployable::ctx::{self, field_world_pose};
use crate::entity::{NetIndex, Networkable, Transform};
use crate::math::Vec3;
use crate::net::NetCommand;
use crate::vehicle::horse_tow::{SERVER_REQUEST_DETACH, SERVER_REQUEST_TOW};
use rsf_vehicle::input::button::{FORWARD, SPRINT};

const WEAPONS: [&str; 3] = [
    "assets/content/vehicles/siegeweapons/catapult/catapult.entity.prefab",
    "assets/content/vehicles/siegeweapons/ballista/ballista.entity.prefab",
    "assets/content/vehicles/siegeweapons/siegetower/siegetower.entity.prefab",
];

/// Metres behind the horse's towing point: in the trigger's reach, off the horse's own colliders.
const CLEAR: f32 = 0.4;

struct Team {
    r: Rider,
    weapon: Entity,
}

impl Team {
    /// The weapon behind the ridden horse, its anchor [`CLEAR`] of the horse's towing point, turned by `yaw` about it.
    fn new(prefab: &str, yaw: f32, rides: bool) -> (Team, Vec<NetCommand>) {
        let mut r = if rides { Rider::mounted() } else { Rider::unsimulated() };
        let w = r.h.sim.world_mut();
        // a live server's invokes run by method name (`entity::invoke_actions`)
        w.insert_resource(crate::entity::invoke_handler::InvokeHandler::default());
        let (hook, _) = field_world_pose(w, r.horse, "towingPoint").unwrap();
        let at = *w.get::<Transform>(r.horse).unwrap();
        let id = w.resource::<crate::truth::Prefabs>().id_of(prefab).expect(prefab);
        let back = |degrees: f32, far: f32| ((far * degrees.to_radians().sin()), (far * degrees.to_radians().cos()));
        let anchor = w.resource::<crate::truth::Prefabs>().field_poses.get(id, "towAnchor").unwrap().position;
        let ((hx, hz), (wx, wz)) = (back(at.rotation.y, CLEAR), back(at.rotation.y + yaw, anchor.z));
        let position = Vec3::new(hook.x - hx - wx, at.position.y + 0.05, hook.z - hz - wz);
        let turned = Vec3::new(0.0, at.rotation.y + yaw, 0.0);
        let weapon = crate::entity::spawn::create_entity(w, id, position, turned).unwrap();
        let mut t = Team { r, weapon };
        let out = t.r.hold(0, 4);
        (t, out)
    }

    /// CallsPerSecond(1) averages over the last two windows.
    fn ask(&mut self, name_id: u32) -> Vec<NetCommand> {
        self.r.hold(0, 34);
        let id = ctx::net_id(self.r.h.sim.world(), self.r.horse);
        let mut out = self.r.h.send(1, rpc(id, name_id, vec![]));
        out.extend(self.r.hold(0, 1));
        out
    }

    fn towing(&self) -> [bool; 2] {
        [self.r.horse, self.weapon].map(|e| flags::has(self.r.h.sim.world(), e, RESERVED14))
    }

    /// Metres between the two ends of the joint.
    fn gap(&self) -> f32 {
        let w = self.r.h.sim.world();
        let (a, b) = (field_world_pose(w, self.r.horse, "towingPoint").unwrap().0, field_world_pose(w, self.weapon, "towAnchor").unwrap().0);
        let d = a - b;
        d.dot(d).sqrt()
    }

    fn weapon_at(&self) -> Vec3 {
        self.r.h.sim.world().get::<Transform>(self.weapon).unwrap().position
    }

    /// The arguments of each `name` the horse sent.
    fn sent(&self, out: &[NetCommand], name: &str) -> Vec<Vec<u8>> {
        let w = self.r.h.sim.world();
        let (id, name_id) = (ctx::net_id(w, self.r.horse), ctx::pooled(w, name));
        let of = |p: Packet| if let Packet::RpcMessage(m) = p { Some(m) } else { None };
        packets(out, 1).into_iter().filter_map(of).filter(|m| m.entity == id && m.name_id == name_id).map(|m| m.args).collect()
    }
}

fn apart(a: Vec3, b: Vec3) -> f32 {
    (a.x - b.x).hypot(a.z - b.z)
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_horse_tows_each_siege_weapon() {
    let _lock = one_scene();
    for prefab in WEAPONS {
        let name = prefab.rsplit('/').next().unwrap();
        let (mut t, out) = Team::new(prefab, 0.0, true);
        assert_eq!(t.sent(&out, "CLIENT_CanTow"), [[1]], "{name} in reach");
        let out = t.ask(SERVER_REQUEST_TOW);
        assert_eq!(t.towing(), [true, true], "{name}");
        let id = ctx::net_id(t.r.h.sim.world(), t.weapon);
        assert_eq!(t.sent(&out, "CLIENT_SetTowId"), [id.to_le_bytes()], "{name}");

        let start = t.weapon_at();
        let mut widest = 0.0f32;
        // longer, the ground gets rough and may break the joint
        for _ in 0..40 {
            t.r.hold(FORWARD | SPRINT, 1);
            widest = widest.max(t.gap());
        }
        let (gone, speed) = (apart(start, t.weapon_at()), t.r.speed());
        println!("tow: {name} {gone:.2} m in 2.5 s, {speed:.2} m/s at the end, joint {widest:.3} m at most");
        assert!(gone > 4.0, "{name} moved {gone} m");
        assert!(widest < 0.6, "{name} is {widest} m off its hook");
        assert_eq!(t.towing(), [true, true], "{name} broke loose");

        let out = t.ask(SERVER_REQUEST_DETACH);
        assert_eq!(t.towing(), [false, false], "{name}");
        assert_eq!(t.sent(&out, "CLIENT_SetTowId"), [[0u8; 8]], "{name}");
        t.r.hold(FORWARD | SPRINT, 80);
        println!("tow: {name} let go, {:.2} m behind 5 s later", t.gap());
        assert!(t.gap() > 3.0, "{name} still follows");
    }
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_weapon_standing_across_is_refused() {
    let _lock = one_scene();
    let (mut t, _) = Team::new(WEAPONS[1], 75.0, true);
    let out = t.ask(SERVER_REQUEST_TOW);
    assert_eq!(t.towing(), [false, false]);
    assert!(t.sent(&out, "CLIENT_SetTowId").is_empty());
    let told = packets(&out, 1).iter().any(|p| format!("{p:?}").contains("horse_tow_error"));
    assert!(told, "no toast");
}

/// The horse's record comes first in the file, so it takes the weapon up again.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_towing_horse_still_tows_after_a_restart() {
    let _lock = one_scene();
    let (mut t, _) = Team::new(WEAPONS[1], 0.0, true);
    t.ask(SERVER_REQUEST_TOW);
    assert_eq!(t.towing(), [true, true]);
    let w = t.r.h.sim.world();
    let ids = [t.r.horse, t.weapon].map(|e| w.get::<Networkable>(e).unwrap().id);
    let file = std::env::temp_dir().join(format!("rsf-tow-{}.sav", std::process::id()));
    std::fs::write(&file, crate::persist::write::to_bytes(w).0).unwrap();
    drop(t);
    let mut h = Harness::from_sim(super::player_water::boot_with(|c| {
        (c.physx, c.physx_rides, c.save) = (true, true, Some(file.clone()));
    }));
    std::fs::remove_file(&file).unwrap();
    for _ in 0..32 {
        h.advance(Duration::from_micros(62_500));
    }
    let w = h.sim.world();
    let [horse, weapon] = ids.map(|id| w.resource::<NetIndex>().0[&id]);
    assert_eq!([horse, weapon].map(|e| flags::has(w, e, RESERVED14)), [true, true]);
    assert_eq!(w.get::<crate::vehicle::Vehicle>(horse).unwrap().tow.id, ids[1].0);
}

/// Without `rsf.physx.rides` no body could pull: the horse finds nothing in reach.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn without_rides_a_horse_ignores_the_command() {
    let _lock = one_scene();
    let (mut t, before) = Team::new(WEAPONS[1], 0.0, false);
    assert!(t.sent(&before, "CLIENT_CanTow").is_empty());
    let out = t.ask(SERVER_REQUEST_TOW);
    assert_eq!(t.towing(), [false, false]);
    assert!(t.sent(&out, "CLIENT_SetTowId").is_empty());
}
