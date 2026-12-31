//! Ziplines (`vehicle::zipline`): our search against the lines vanilla's boot of world 2000/2026 left, floating city 4's
//! three lines, and a ride down one.

use std::path::Path;
use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_net::{Payload, RpcMessage, TickStream};
use rsf_physics::{Quat, Vec3 as PVec3, quat, v3};
use serde_json::Value;

use super::damage_fixture::player;
use super::harness::{A_ID, Harness, tick_with};
use super::player_water::{OUT, boot_with};
use super::seats_saved::{boot, spawn};
use crate::base::flags::{self, BUSY, RESERVED2};
use crate::entity::player::buttons;
use crate::entity::save::{SaveInfo, save};
use crate::entity::{Networkable, bounds};
use crate::math::Vec3;
use crate::math::unity::{distance_v, rotate};
use crate::sim::Sim;
use crate::truth::Prefabs;
use crate::vehicle::zipline::{self, MOUNT_PLAYER, targets};

const CITY: &str = "assets/bundled/prefabs/deepsea/deepsea_floatingcity4.prefab";

fn bits(v: &Value) -> Vec<u32> {
    v.as_array().unwrap().iter().map(|x| u32::from_str_radix(x.as_str().unwrap(), 16).unwrap()).collect()
}

fn vec3(v: &Value) -> PVec3 {
    let b = bits(v);
    v3(f32::from_bits(b[0]), f32::from_bits(b[1]), f32::from_bits(b[2]))
}

fn quat_of(v: &Value) -> Quat {
    let b: Vec<f32> = v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap() as f32).collect();
    quat(b[0], b[1], b[2], b[3])
}

fn same(p: &PVec3) -> Vec<u32> {
    [p.x, p.y, p.z].iter().map(|x| x.to_bits()).collect()
}

fn read(name: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(Path::new(OUT).join("truth/26139947").join(name)).unwrap()).unwrap()
}

fn bigmap() -> Sim {
    boot_with(|c| {
        c.map = Path::new(OUT).join("m2-26139947-2000/proceduralmap.2000.2026.289.map");
        c.physx = false;
        if let Ok(t) = std::env::var("RSF_STAGED_TRUTH") {
            c.truth = t.into();
        }
    })
}

/// The map's records give the targets vanilla's loaded world holds, bit for bit.
#[test]
#[ignore = "needs out/m2-26139947-2000 and out/truth/26139947"]
fn a_maps_targets_are_vanillas() {
    let mut sim = bigmap();
    let mut ours: Vec<_> = targets::all(sim.world_mut()).iter().map(|t| (same(&t.position), same(&t.forward()), t.chain_point)).collect();
    let oracle = read("ziplines.2000.2026.json");
    let live = oracle["targets"].as_array().unwrap().iter().filter(|t| t["active"] == true);
    let mut vanilla: Vec<_> = live.map(|t| (bits(&t["position"]), bits(&t["forward"]), t["isChainPoint"] == true)).collect();
    ours.sort();
    vanilla.sort();
    assert_eq!((ours.len(), vanilla.len()), (74, 74));
    let off = ours.iter().zip(&vanilla).filter(|(a, b)| a != b).count();
    assert_eq!(off, 0, "{:?}", ours.iter().zip(&vanilla).find(|(a, b)| a != b));
}

/// The fifteen launch points of the map: twelve lead where vanilla's do, three nowhere (vanilla killed them).
#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947 and out/physics/26139947"]
fn a_maps_launch_points_lead_where_vanillas_do() {
    let mut sim = bigmap();
    let (spawned, oracle) = (read("mapspawn.2000.2026.json"), read("ziplines.2000.2026.json"));
    let live = oracle["launch"].as_array().unwrap();
    let mut wrong = Vec::new();
    let mut led = 0;
    let launches: Vec<&Value> = spawned["entities"].as_array().unwrap().iter().filter(|e| e["type"] == "ZiplineLaunchPoint").collect();
    assert_eq!(launches.len(), 15);
    for l in launches {
        let p: Vec<f32> = l["pos"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap() as f32).collect();
        let at = v3(p[0], p[1], p[2]);
        let forward = rotate(quat_of(&l["rot"]), v3(0.0, 0.0, 1.0));
        let found = targets::find_zipline_target(sim.world_mut(), at, forward, 2.0);
        let vanilla = live.iter().find(|v| distance_v(vec3(&v["position"]), at) < 0.001);
        let want: Vec<Vec<u32>> = vanilla.map_or_else(Vec::new, |v| v["targets"].as_array().unwrap().iter().map(bits).collect());
        let ours: Vec<Vec<u32>> = found.iter().map(same).collect();
        if ours != want {
            wrong.push(format!("{at:?}: ours {found:?}, vanilla {:?}", vanilla.map(|v| v["targets"].as_array().unwrap().iter().map(vec3).collect::<Vec<_>>())));
        } else if let Some(v) = vanilla {
            led += 1;
            let line: Vec<Vec<u32>> = targets::calculate_zipline_points(vec3(&v["position"]), &found, 2.0).iter().map(same).collect();
            let want: Vec<Vec<u32>> = v["line"].as_array().unwrap().iter().map(bits).collect();
            if line != want {
                wrong.push(format!("{at:?}: another line of {} points, vanilla {}", line.len(), want.len()));
            }
        }
    }
    assert!(wrong.is_empty() && led == 12, "{led} right\n{}", wrong.join("\n"));
}

fn of_type(w: &mut World, ty: &str) -> Vec<Entity> {
    let all: Vec<(Entity, u32)> = w.query::<(Entity, &Networkable)>().iter(w).map(|(e, n)| (e, n.prefab_id)).collect();
    all.into_iter().filter(|&(_, p)| w.resource::<Prefabs>().get(p).is_some_and(|i| i.is(ty))).map(|(e, _)| e).collect()
}

/// City 4 under way: its launch points, and the harness.
fn city() -> (Harness, Vec<Entity>) {
    let mut sim = boot(None);
    spawn(sim.world_mut(), CITY, 0.0);
    let launches = of_type(sim.world_mut(), "ZiplineLaunchPoint");
    (Harness::from_sim(sim), launches)
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_citys_lines_stay_in_the_city() {
    let (mut h, launches) = city();
    let w = h.sim.world_mut();
    let own: Vec<PVec3> = targets::all(w).iter().map(|t| t.position).collect();
    assert_eq!(launches.len(), 3);
    for &l in &launches {
        let (from, to) = (bounds::position(w, l).unwrap(), zipline::targets_of(w, l));
        assert!(to.len() == 1 && own.contains(&to[0]) && distance_v(from, to[0]) < 100.0, "{from:?} to {to:?}");
    }
    // no line of it is over 100 m
    assert_eq!(of_type(w, "ZiplineArrivalPoint").len(), 0);
}

/// Puts a player at the first launch point, looking along its line, and sends `MountPlayer`.
fn take(h: &mut Harness, launch: Entity, turn: f32) -> (Entity, TickStream, Vec3) {
    let w = h.sim.world();
    let (from, to) = (bounds::position(w, launch).unwrap(), zipline::targets_of(w, launch)[0]);
    let spot = Vec3::new(from.x, from.y - 2.0, from.z);
    let yaw = (to.x - from.x).atan2(to.z - from.z).to_degrees() + turn;
    h.join(1, A_ID);
    let me = player(h, 1);
    let mut s = h.wake(1, spot).0;
    crate::entity::antihack::teleport(h.sim.world_mut(), me, spot);
    h.send(1, tick_with(&mut s, spot, Vec3::new(0.0, yaw, 0.0), 0));
    h.advance(Duration::from_millis(100));
    let entity = h.sim.world().get::<Networkable>(launch).unwrap().id.0;
    h.send(1, RpcMessage { entity, name_id: MOUNT_PLAYER, args: Vec::new() }.encode().unwrap());
    (me, s, Vec3::new(0.0, yaw, 0.0))
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_rider_reaches_the_end_of_the_line() {
    let (mut h, launches) = city();
    let to = zipline::targets_of(h.sim.world(), launches[0])[0];
    let (me, mut ticks, aim) = take(&mut h, launches[0], 0.0);
    let seat = h.sim.world().get::<crate::vehicle::Mounted>(me).expect("not mounted").seat;
    assert!(flags::has(h.sim.world(), launches[0], BUSY));
    h.advance(Duration::from_millis(50));
    let sent = save(h.sim.world(), seat, SaveInfo { for_disk: false, ..SaveInfo::disk(0.0, 0) }).unwrap();
    assert_eq!(sent.zipline_mountable.as_deref().unwrap().line_points.len(), 27);
    let (mut rode, mut top) = (0, 0.0f32);
    let mut last = bounds::position(h.sim.world(), seat).unwrap();
    while h.sim.world().get::<crate::vehicle::Mounted>(me).is_some() {
        h.advance(Duration::from_millis(50));
        h.send(1, tick_with(&mut ticks, Vec3::ZERO, aim, buttons::FORWARD));
        rode += 1;
        assert!(rode < 1200, "still riding at {last:?}, bound for {to:?}");
        if let Some(p) = bounds::position(h.sim.world(), seat) {
            top = top.max(distance_v(p, last) * 20.0);
            last = p;
            assert!(rode < 20 || flags::has(h.sim.world(), seat, RESERVED2), "handle not shown");
        }
    }
    println!("rode {rode} frames of 50 ms, at most {top:.1} m/s, left at {last:?}, target {to:?}");
    let w = h.sim.world();
    assert!(w.get_entity(seat).is_err(), "the mountable stays");
    assert!(!crate::combat::state::is_dead(w, me), "killed by the dismount");
    assert!(distance_v(bounds::position(w, me).unwrap(), to) < 6.0, "got off at {:?}, target {to:?}", bounds::position(w, me));
    h.advance(Duration::from_millis(2100));
    assert!(!flags::has(h.sim.world(), launches[0], BUSY));
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn nobody_mounts_with_their_back_to_the_line() {
    let (mut h, launches) = city();
    let (me, ..) = take(&mut h, launches[0], 180.0);
    assert!(h.sim.world().get::<crate::vehicle::Mounted>(me).is_none());
    assert!(!flags::has(h.sim.world(), launches[0], BUSY));
}
