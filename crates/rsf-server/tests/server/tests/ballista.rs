//! BallistaGun on the harness: the mount gate and the aim sent on mounting, the rider's mouse and
//! keys turning the aim within the prefab's clamps, SendAimDir's angle threshold, the gun turning
//! after its aim (and stopping at a blocker), the snapshot's `ballistaGun`, the NaN-input kick.

use rsf_net::Packet;
use rsf_physics::{Vec3 as PVec3, v3};
use serde_json::json;

use super::ballista_fixture::*;
use super::damage_fixture::{Fight, SPINE2, player};
use super::harness::{kicked, packets};
use crate::entity::player::buttons;
use crate::entity::save::{SaveInfo, save};
use crate::entity::Transform;
use crate::math::Vec3;
use crate::math::unity::{self as u, FORWARD};
use crate::net::{ConnId, NetCommand};

fn aim_rpcs(out: &[NetCommand], gun: u64) -> Vec<Vec<u8>> {
    packets(out, 1)
        .into_iter()
        .filter_map(|p| match p {
            Packet::RpcMessage(r) if r.name_id == RECEIVE_AIM_DIR && r.entity == gun => Some(r.args),
            _ => None,
        })
        .collect()
}

fn aim_args(v: PVec3, force: bool) -> Vec<u8> {
    let mut a = crate::entity::rpc::vector_arg(v.into());
    a.push(u8::from(force));
    a
}

/// `Quaternion.Euler(pitch, yaw, 0) * Vector3.forward`
fn dir(pitch: f32, yaw: f32) -> PVec3 {
    u::rotate(u::euler(v3(pitch, yaw, 0.0)), FORWARD)
}

fn close(a: PVec3, b: PVec3) {
    let d = (a - b).abs().max_element();
    assert!(d < 1e-5, "{a:?} vs {b:?}");
}

#[test]
fn mounting_needs_ground_under_both_wheels() {
    let mut b = Bal::with(|_| {}, false);
    b.mount();
    assert!(!b.mounted());
}

#[test]
fn mounting_sends_the_pitch_forward_at_once() {
    let mut b = Bal::new();
    let out = b.mount();
    assert!(b.mounted());
    assert_eq!(b.state().aim_dir, v3(0.0, 0.0, 1.0));
    assert_eq!(aim_rpcs(&out, b.gun_id), vec![aim_args(v3(0.0, 0.0, 1.0), false)]);
}

#[test]
fn mouse_pitch_stops_at_the_prefab_clamps() {
    let mut b = Bal::new();
    b.mount();
    b.tick(Vec3::new(0.0, -200.0, 0.0), 0);
    close(b.state().aim_dir, dir(30.0, 0.0));
    b.tick(Vec3::new(0.0, 400.0, 0.0), 0);
    close(b.state().aim_dir, dir(-40.0, 0.0));
}

#[test]
fn mouse_and_keys_turn_the_yaw() {
    let mut b = Bal::new();
    b.mount();
    b.tick(Vec3::new(20.0, 0.0, 0.0), 0);
    close(b.state().aim_dir, dir(0.0, 10.0));
    b.tick(Vec3::ZERO, buttons::RIGHT);
    close(b.state().aim_dir, dir(0.0, 11.25));
    b.tick(Vec3::ZERO, buttons::LEFT | buttons::FORWARD);
    close(b.state().aim_dir, dir(-1.25, 10.0));
}

#[test]
fn yaw_stops_at_the_prefab_clamp() {
    let mut b = Bal::with(|f| f["yawClamp"] = json!({"x": -30.0, "y": 30.0}), true);
    b.mount();
    b.tick(Vec3::new(100.0, 0.0, 0.0), 0);
    close(b.state().aim_dir, dir(0.0, 30.0));
}

#[test]
fn send_aim_dir_waits_for_a_turn_past_its_threshold() {
    let mut b = Bal::new();
    b.mount();
    b.set_aim(dir(0.0, 0.01));
    assert!(aim_rpcs(&b.run(100), b.gun_id).is_empty());
    let aim = dir(0.0, 0.1);
    b.set_aim(aim);
    assert_eq!(aim_rpcs(&b.run(20), b.gun_id), vec![aim_args(aim, false)]);
}

#[test]
fn the_gun_turns_after_its_aim_and_carries_the_rider() {
    let mut b = Bal::new();
    b.mount();
    b.set_aim(dir(0.0, 90.0));
    b.run(60);
    let w = b.h.sim.world();
    let rot = w.get::<Transform>(b.gun).unwrap().rotation;
    assert!((rot.y - 90.0).abs() < 1e-3, "{rot:?}");
    let rider = PVec3::from(w.get::<Transform>(player(&b.h, 1)).unwrap().position);
    let at = PVec3::from(b.at);
    let want = v3(at.x - 0.883, at.y + ANCHOR_Y, at.z);
    assert!((rider - want).abs().max_element() < 1e-3, "{rider:?} vs {want:?}");
    close(b.state().aim_dir, dir(0.0, 90.0));
}

#[test]
fn a_blocked_turn_stops_and_resets_the_aim() {
    let mut b = Bal::new();
    let at = PVec3::from(b.at);
    // Clear of the area checks at yaw 0, in the arc the front sweeps turning east.
    let post = ([at.x + 1.0, at.y + 1.2, at.z + 0.3], [0.2, 0.2, 0.2]);
    b.h.sim.world_mut().insert_resource(ground(b.at, at.y + ANCHOR_Y, &[post]));
    b.mount();
    b.set_aim(dir(0.0, 90.0));
    b.run(60);
    let w = b.h.sim.world();
    let yaw = w.get::<Transform>(b.gun).unwrap().rotation.y;
    assert!(yaw > 1.0 && yaw < 80.0, "stopped at {yaw}");
    let g = b.state();
    close(g.aim_dir, u::rotate(g.pose.root, FORWARD));
}

#[test]
fn the_snapshot_carries_the_ballista_gun() {
    let mut b = Bal::new();
    let snap = |b: &Bal| {
        let info = SaveInfo { for_connection: ConnId(1), time: 0.0, frame: 0, for_disk: false, real: None };
        save(b.h.sim.world(), b.gun, info).unwrap().ballista_gun
    };
    let g = snap(&b).expect("ballistaGun");
    let m = g.magazine.as_ref().unwrap();
    assert_eq!((m.capacity, m.contents, m.ammo_type), (1, 0, PITCHFORK));
    assert_eq!((g.reload_progress, g.aim_dir.z), (0.0, 0.0));
    b.mount();
    assert_eq!(snap(&b).unwrap().aim_dir.z, 1.0);
    let off_vehicle = Bal::with(|f| f["isMountedOnVehicle"] = json!(true), true);
    assert!(snap(&off_vehicle).is_none());
}

/// clocks5-hunt-s2-tt: a stab at a mortar's gunner counts within the bounds as the gun's yaw turned them.
#[test]
fn a_gunner_turns_with_the_mount_anchor() {
    let mut b = Bal::new();
    let me = player(&b.h, 1);
    b.mount();
    assert!(b.mounted());
    let w = b.h.sim.world_mut();
    w.get_mut::<crate::vehicle::ballista::Gun>(b.gun).unwrap().pose.root = crate::math::unity::builtins::euler3(0.0, 45.0, 0.0);
    let q = crate::entity::bounds::rotation_of(w, me);
    let fwd = u::rotate(q, FORWARD);
    close(fwd, v3(std::f32::consts::FRAC_1_SQRT_2, 0.0, std::f32::consts::FRAC_1_SQRT_2));
    let at = crate::entity::bounds::position(w, me).unwrap();
    let beside = crate::entity::bounds::distance(w, me, at + v3(0.69, 0.9, 0.0));
    assert!(beside < 0.1, "the corner of the turned box reaches it: {beside}");
}

/// The same stab as the client sends it: the gun turned 45° under its gunner, the corner of their box takes it; beyond
/// `AntiHackPadding` of it nothing does.
#[test]
fn a_stab_at_a_turned_gunner_lands() {
    for (out, lands) in [(0.69, true), (0.95, false)] {
        let mut f = Fight::with(content(|_| {}));
        let b = f.b_pos;
        let at = Vec3::new(b.x, b.y - ANCHOR_Y, b.z + 2.0);
        let w = f.h.sim.world_mut();
        w.insert_resource(ground(at, b.y, &[]));
        let gun = crate::entity::spawn::create_prefab(w, STATIC_GUN, at, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
        crate::lifecycle::server_init(w, gun);
        let id = w.get::<crate::entity::Networkable>(gun).unwrap().id.0;
        let mount = rsf_net::RpcMessage { entity: id, name_id: crate::vehicle::mount::RPC_WANTS_MOUNT, args: vec![] };
        f.h.send(2, rsf_net::Payload::encode(&mount).unwrap());
        let (me, gunner) = (player(&f.h, 1), f.b());
        let w = f.h.sim.world_mut();
        assert!(w.get::<crate::vehicle::Mounted>(gunner).is_some_and(|m| m.seat == gun));
        let mut g = w.get_mut::<crate::vehicle::ballista::Gun>(gun).unwrap();
        g.pose.root = crate::math::unity::builtins::euler3(0.0, 45.0, 0.0);
        g.aim_dir = dir(0.0, 45.0);
        f.wait(0.1);
        f.b_pos = f.h.sim.world().get::<Transform>(gunner).unwrap().position;
        f.a_pos = Vec3::new(f.b_pos.x - 1.5, f.b_pos.y, f.b_pos.z);
        crate::entity::antihack::teleport(f.h.sim.world_mut(), me, f.a_pos);
        f.wait(1.5);
        let full = f.b_health();
        f.swing_beside(SPINE2, 0.9, out);
        assert_eq!(f.b_health() < full, lands, "{out} m from the gunner's axis");
    }
}

/// The tick decoder's `ValidateFiniteValue` rejects it before `UpdateManualAim` could see it.
#[test]
fn a_nan_mouse_delta_kicks_before_it_aims() {
    let mut b = Bal::new();
    b.mount();
    let out = b.tick(Vec3::new(f32::NAN, 0.0, 0.0), 0);
    assert_eq!(kicked(&out, 1).as_deref(), Some("Invalid Packet: Player Tick"));
    assert_eq!(b.state().aim_dir, v3(0.0, 0.0, 1.0));
}
