//! BallistaGun firing on the harness: the ballista's client bolt (`SERVER_FireClientProjectile`:
//! the fire checks, the muzzle check, the shot's resets), a Cannon's fuse, a Mortar's shot off a
//! completed reload with pinned draws. The mortar math alone: `ballista_mortar`.

use std::collections::HashMap;

use rsf_net::Packet;
use rsf_physics::{Vec3, v3};
use rsf_proto::Message;
use rsf_proto::generated::protobuf::{ProjectileShoot, ProjectileShootProjectile};
use serde_json::{Value, json};

use super::ballista_fixture::*;
use super::damage_fixture::player;
use super::harness::packets;
use crate::base::flags::{self, RESERVED4, RESERVED5, RESERVED6};
use crate::combat::data::CombatData;
use crate::combat::hurt::Combat;
use crate::entity::Networkable;
use crate::guns::fired::FiredProjectiles;
use crate::math::unity as u;
use crate::net::NetCommand;
use crate::rand::{Draws, UnityRandom};
use crate::truth::StringPool;
use crate::vehicle::ballista::mortar::calculate_desired_launch_velocity;
use crate::vehicle::ballista::{Gun, ammo, pose};
use crate::weapons::data::{BodyDef, ServerProjectileDef};
use crate::weapons::flight::Body;
use crate::world::height::{HeightMap, TERRAIN_HEIGHT, TERRAIN_Y};
use crate::world::layers::{BiomeMap, SplatMap, TerrainLayers, TopologyMap};

const MUZZLE: &str = "Yaw/siege_weapon_ballista_weapon_mount_rig/motion/Muzzle";
const SHELL: u32 = 3_093_831_259;
const SHELL_PATH: &str = "assets/prefabs/deployable/mortar/mortar_shell_basic.prefab";
const SHELL_FX: u32 = 0x7200_0010;
const BOLT_SPEED: f32 = 80.0;

/// `kind` with its muzzle as `FirePoint`, the shell prefab as `AmmoPrefab` and as the bolt's
/// projectile object, `fields` merged into the gun's; the shell flies as `shell`.
fn armed(kind: Option<&str>, fields: Value, shell: ServerProjectileDef) -> Bal {
    let mut b = gun_as(kind, |d| {
        let m = &mut d["items"][0]["components"][0];
        m["projectileObject"] = json!(SHELL_PATH);
        m["projectileVelocity"] = json!(BOLT_SPEED);
        d["components"][0]["components"][1]["transforms"]["FirePoint"] = json!(MUZZLE);
        d["entities"].as_array_mut().unwrap().push(json!({"prefabID": SHELL, "path": SHELL_PATH,
            "type": "TimedExplosive", "typeChain": ["TimedExplosive", "BaseEntity"],
            "fields": {"timerAmountMin": 30.0, "timerAmountMax": 30.0, "explosionRadius": 3.0}}));
        let f = d["entities"][0]["fields"].as_object_mut().unwrap();
        f.insert("AmmoPrefab".into(), json!(SHELL_PATH));
        f.extend(fields.as_object().unwrap().clone());
    });
    let w = b.h.sim.world_mut();
    w.resource_mut::<StringPool>().insert(SHELL_PATH, SHELL_FX);
    let body = BodyDef { server_projectile: Some(shell), ..Default::default() };
    w.get_resource_or_init::<CombatData>().explosives.insert(SHELL, body);
    b
}

const CANNONBALL: ServerProjectileDef = ServerProjectileDef {
    speed: 55.0,
    gravity_modifier: 2.0,
    drag: 0.0,
    radius: 0.0,
    scan_range: 0.0,
    initial_velocity: Vec3::ZERO,
    run_spawn_hit_checks: false,
    mortar: false,
    torpedo: None,
};

/// A mounted rider on a ballista loaded by `AdminReload`.
fn loaded_ballista() -> Bal {
    let mut b = armed(None, json!({}), CANNONBALL);
    b.mount();
    ammo::admin_reload(b.h.sim.world_mut(), b.gun, 0);
    b
}

fn muzzle(b: &Bal) -> (Vec3, Vec3) {
    let (w, g) = (b.h.sim.world(), b.state());
    let chain = pose::chain(w, b.gun, &g, g.def.nodes.muzzle.unwrap());
    (u::transform::world_position(&chain), pose::forward_of(&chain))
}

fn shoot(b: &mut Bal, shots: &[(i32, Vec3)]) -> Vec<NetCommand> {
    let (_, fwd) = muzzle(b);
    let pv = |v: Vec3| rsf_proto::generated::unityengine::Vector3 { x: v.x, y: v.y, z: v.z };
    let projectiles = shots
        .iter()
        .map(|&(id, at)| ProjectileShootProjectile { projectile_id: id, start_pos: pv(at), start_vel: pv(fwd * BOLT_SPEED), seed: 7 })
        .collect();
    let bytes = ProjectileShoot { ammo_type: PITCHFORK, projectiles }.to_bytes().unwrap();
    rpc(b, FIRE_CLIENT_PROJECTILE, bytes)
}

/// `n` frames with a rider tick every 10: a client silent for 0.8 s is `stalled` (VerifyClientRPC).
fn wait(b: &mut Bal, n: usize) -> Vec<NetCommand> {
    let mut out = vec![];
    for i in 0..n {
        if i % 10 == 0 {
            out.extend(b.tick(crate::math::Vec3::ZERO, 0));
        }
        out.extend(b.run(1));
    }
    out
}

fn fired(b: &Bal, id: i32) -> bool {
    b.h.sim.world().get::<FiredProjectiles>(player(&b.h, 1)).is_some_and(|f| f.0.contains_key(&id))
}

fn effects(out: &[NetCommand], fx: u32) -> usize {
    packets(out, 1).iter().filter(|p| matches!(p, Packet::Effect(e) if e.0.pooledstringid == fx)).count()
}

fn forced_aim_syncs(out: &[NetCommand], b: &Bal) -> usize {
    rpcs(out, b.gun_id, RECEIVE_AIM_DIR).iter().filter(|a| a.last() == Some(&1)).count()
}

#[test]
fn a_bolt_from_the_muzzle_is_noted_and_spends_the_round() {
    let mut b = loaded_ballista();
    let (at, _) = muzzle(&b);
    let out = shoot(&mut b, &[(11, at)]);
    assert!(fired(&b, 11));
    let p = b.h.sim.world().get::<FiredProjectiles>(player(&b.h, 1)).unwrap().0[&11].clone();
    assert_eq!((p.ammo_itemid, p.weapon, p.modifier), (PITCHFORK, None, crate::guns::fired::Modifier::DEFAULT));
    assert_eq!(effects(&out, SHELL_FX), 1, "the bolt's Projectile effect");
    assert_eq!(forced_aim_syncs(&out, &b), 1, "syncAimDirOnFire");
    let g = b.state();
    assert_eq!((g.magazine.contents, g.reload_progress), (0, 0.0));
    assert!(!has(&b, RESERVED5));
    wait(&mut b, 70);
    let again = shoot(&mut b, &[(12, at)]);
    assert!(!fired(&b, 12) && effects(&again, SHELL_FX) == 0, "unloaded");
}

#[test]
fn a_bolt_off_the_muzzle_is_dropped_but_still_spends_the_round() {
    let mut b = loaded_ballista();
    let (at, _) = muzzle(&b);
    let out = shoot(&mut b, &[(11, at + v3(0.0, 0.5, 0.0))]);
    assert!(!fired(&b, 11));
    assert_eq!(effects(&out, SHELL_FX), 0);
    assert_eq!(b.state().magazine.contents, 0);
}

#[test]
fn refused_shots_change_nothing() {
    let mut b = loaded_ballista();
    b.h.ticking = false;
    let (at, _) = muzzle(&b);
    let out = shoot(&mut b, &[(1, at), (2, at)]);
    assert_eq!((fired(&b, 1), forced_aim_syncs(&out, &b), b.state().magazine.contents), (false, 0, 1), "count mismatch");
    wait(&mut b, 70);
    flags::set(b.h.sim.world_mut(), b.gun, RESERVED4, true);
    let out = shoot(&mut b, &[(3, at)]);
    assert_eq!((fired(&b, 3), forced_aim_syncs(&out, &b), b.state().magazine.contents), (false, 0, 1), "reloading");
    flags::set(b.h.sim.world_mut(), b.gun, RESERVED4, false);
    b.run(70);
    let out = shoot(&mut b, &[(4, at)]);
    assert_eq!((fired(&b, 4), forced_aim_syncs(&out, &b)), (false, 0), "stalled");
    wait(&mut b, 70);
    let p = player(&b.h, 1);
    crate::vehicle::dismount::dismount_player(b.h.sim.world_mut(), p, b.gun, None);
    shoot(&mut b, &[(5, at)]);
    assert_eq!((fired(&b, 5), b.state().magazine.contents), (false, 1), "not mounted");
}

fn shells(b: &mut Bal) -> Vec<bevy_ecs::entity::Entity> {
    let w = b.h.sim.world_mut();
    w.query::<(bevy_ecs::entity::Entity, &Networkable)>().iter(w).filter(|(_, n)| n.prefab_id == SHELL).map(|(e, _)| e).collect()
}

#[test]
fn a_cannon_fires_its_ammo_prefab_when_the_fuse_burns_down() {
    let mut b = armed(Some("Cannon"), json!({"fuseLightTime": 1.0}), CANNONBALL);
    b.mount();
    ammo::admin_reload(b.h.sim.world_mut(), b.gun, 0);
    rpc(&mut b, REQUEST_LIGHT_FUSE, vec![]);
    assert!(has(&b, RESERVED6), "fuse lit");
    wait(&mut b, 60);
    assert!(shells(&mut b).is_empty() && b.state().magazine.contents == 1, "still burning");
    wait(&mut b, 10);
    let s = shells(&mut b);
    assert_eq!(s.len(), 1);
    let (_, fwd) = muzzle(&b);
    let v = b.h.sim.world().get::<Body>(s[0]).unwrap().velocity;
    assert!((u::dot_v(v, fwd) - 100.0).abs() < 1e-3, "raised to minSpeed 100: {v:?}");
    assert!(!has(&b, RESERVED6) && !has(&b, RESERVED5));
    assert_eq!(b.state().magazine.contents, 0);
}

/// The whole synthetic map's water at `level`.
fn flood(b: &mut Bal, level: f32) {
    let data = vec![((level - TERRAIN_Y) / TERRAIN_HEIGHT * 32766.0) as i16; 4];
    let layers = TerrainLayers {
        size: 1000.0,
        topology: TopologyMap::new(1, vec![0]).unwrap(),
        biome: BiomeMap::new(1, vec![0; 5]).unwrap(),
        splat: SplatMap::new(1, vec![0; 8]).unwrap(),
        water: HeightMap::new(1000, 2, data),
    };
    b.h.sim.world_mut().insert_resource(layers);
}

#[test]
fn a_cannon_wholly_under_water_cannot_be_lit() {
    // its bounds reach from 0.136 m below its origin to 1.864 m above
    for (above, lights) in [(1.5, true), (2.5, false)] {
        let mut b = armed(Some("Cannon"), json!({"fuseLightTime": 1.0}), CANNONBALL);
        b.mount();
        ammo::admin_reload(b.h.sim.world_mut(), b.gun, 0);
        let level = b.at.y + above;
        flood(&mut b, level);
        rpc(&mut b, REQUEST_LIGHT_FUSE, vec![]);
        assert_eq!(has(&b, RESERVED6), lights, "water {above} m over its origin");
    }
}

/// `site` pinned to one recorded call drawing `n` times from `seed`'s state; the draws it makes.
fn pin(sites: &mut HashMap<String, Vec<[u32; 8]>>, site: &str, seed: i32, n: usize) -> UnityRandom {
    let g = UnityRandom::init_state(seed);
    let mut end = g;
    (0..n).for_each(|_| _ = end.next_u32());
    let (s0, s1) = (g.s, end.s);
    sites.insert(site.into(), vec![[s0[0], s0[1], s0[2], s0[3], s1[0], s1[1], s1[2], s1[3]]]);
    g
}

/// A mortar shell flying at 15 m/s under half gravity; pinned spread `[2, 1, 3]` curves; a
/// `baseProtection` its condition loss skips.
fn mortar() -> Bal {
    let fields = json!({"minMaxDistance": {"x": 35.0, "y": 200.0}, "conditionLossPerShot": 15.0,
        "shotPitchRecoilMinMax": {"x": 5.0, "y": 15.0}, "baseProtection": "ProtectionProperties:Half",
        "distanceRandomnessCurve": [[0.0, 2.0, 0.0, 0.0], [1.0, 2.0, 0.0, 0.0]],
        "distanceRandomnessXCurve": [[0.0, 1.0, 0.0, 0.0], [1.0, 1.0, 0.0, 0.0]],
        "distanceRandomnessZCurve": [[0.0, 3.0, 0.0, 0.0], [1.0, 3.0, 0.0, 0.0]]});
    let shell = ServerProjectileDef { speed: 15.0, gravity_modifier: 0.5, mortar: true, ..CANNONBALL };
    let mut b = armed(Some("Mortar"), fields, shell);
    let half = crate::truth::protection::Protection([0.5; crate::truth::fields::DAMAGE_TYPES]);
    b.h.sim.world_mut().resource_mut::<crate::truth::Protections>().insert("Half", half);
    b
}

#[test]
fn a_mortar_fires_the_round_it_loads_then_recoils() {
    let mut b = mortar();
    let mut sites = HashMap::new();
    let mut recoil = pin(&mut sites, "Mortar.ApplyServerPitchRecoil", 9, 1);
    b.h.sim.world_mut().insert_resource(Draws::new(sites));
    give(&mut b, PITCHFORK, 1);
    b.mount();
    rpc(&mut b, RELOAD_START, vec![]);
    let before = b.state().aim_dir;
    b.run(250);
    assert!(shells(&mut b).is_empty(), "not loaded yet");
    let out = b.run(30);
    assert_eq!(shells(&mut b).len(), 1, "fired at the end of its reload");
    let g = b.state();
    assert_eq!((g.magazine.contents, g.reload_progress), (0, 0.0));
    assert!(!has(&b, RESERVED5) && !has(&b, RESERVED4));
    assert_eq!(b.h.sim.world().get::<Combat>(b.gun).unwrap().health, 235.0, "conditionLossPerShot, no protection");
    let r = recoil.range(5.0, 15.0);
    assert!((u::angle_v(before, g.aim_dir) - r).abs() < 1e-3, "pitched up by the recoil draw");
    assert!(g.aim_dir.y > before.y);
    assert!(forced_aim_syncs(&out, &b) >= 1);
}

#[test]
fn a_mortar_shot_lands_its_spread_at_the_pitchs_distance() {
    let mut b = mortar();
    let mut sites = HashMap::new();
    let mut spread = pin(&mut sites, "Mortar.GetRandomFireOffset", 5, 2);
    b.mount();
    let p = player(&b.h, 1);
    let w = b.h.sim.world_mut();
    w.insert_resource(Draws::new(sites));
    ammo::admin_reload(w, b.gun, 0);
    let (fp, fwd) = muzzle(&b);
    let w = b.h.sim.world_mut();
    let g = w.get::<Gun>(b.gun).unwrap().clone();
    let me = pose::self_chain(w, b.gun, &g);
    crate::vehicle::ballista::fire::fire(w, b.gun, p);
    let s = shells(&mut b);
    assert_eq!(s.len(), 1);

    let (x, y) = (spread.range(-2.0, 2.0), spread.range(-2.0, 2.0) * 3.0);
    let w = b.h.sim.world();
    let dist = 35.0 + 165.0 * (40.0 / 70.0);
    let dest = u::transform::world_position(&me) + pose::forward_of(&me) * (dist + y);
    let speed = calculate_desired_launch_velocity(w, fp, dest, fwd, Vec3::ZERO, 0.5);
    let body = *w.get::<Body>(s[0]).unwrap();
    assert!((u::magnitude(body.velocity) - speed).abs() < 1e-3, "{} vs {speed}", u::magnitude(body.velocity));
    let (accel, t) = body.lateral.expect("a lateral curve");
    let flat = v3(fwd.x, 0.0, fwd.z);
    assert!(accel.y == 0.0 && u::dot_v(accel, flat).abs() < 1e-4, "across the flat forward: {accel:?}");
    assert!((t - dist / (speed * u::magnitude(flat))).abs() < 1e-3);
    assert!((u::magnitude(accel) * t * t / 2.0 - x.abs()).abs() < 1e-3, "reaches the sideways offset");
}
