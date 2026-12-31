//! Guns on the harness: CLProject spends ammo and sends vanilla's responses (corpus
//! 2026-10-24-vanilla-build-realclient-2's four AK shots), refusals, reloading from the
//! inventory, and OnProjectileAttack's HitInfo and ProjectileHack rejections.

use rsf_net::Packet;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::UpdateItemContainer;

use super::guns_fixture::*;
use super::harness::*;
use crate::combat::damage::BULLET;
use crate::combat::health_port::{ActionVolume, last_noise};
use crate::combat::hurt::Combat;
use crate::entity::inventory::UPDATED_ITEM_CONTAINER;
use crate::entity::{NetId, NetIndex, Networkable, spawn::spawn_prefab};
use crate::guns::attack::register_hit;
use crate::math::Vec3;
use crate::net::NetCommand;
use crate::testing::synthetic::BARREL;

const SIGNAL_FROM_SERVER_EX: u32 = 2_406_343_387;
const SET_HOSTILE_LENGTH: u32 = 2_932_979_989;

fn rpcs(out: &[NetCommand], name: u32) -> Vec<rsf_net::RpcMessage> {
    packets(out, 1)
        .into_iter()
        .filter_map(|p| match p {
            Packet::RpcMessage(r) if r.name_id == name => Some(*r),
            _ => None,
        })
        .collect()
}

/// A loot barrel (35 hp) `dx` m along +x, raised so the eye-level shot meets it.
fn barrel(g: &mut Gunner, dx: f32) -> u64 {
    let w = g.h.sim.world_mut();
    let at = Vec3::new(g.pos.x + dx, g.pos.y + 0.6, g.pos.z);
    let e = spawn_prefab(w, BARREL, at, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    crate::lifecycle::server_init(w, e);
    w.get::<Networkable>(e).unwrap().id.0
}

/// LootContainer.SpawnLoot runs ItemManager.DoRemoves, at the container's ServerInit and at a refresh.
#[test]
fn a_loot_containers_fill_carries_out_the_waiting_removals() {
    use crate::item::removes::{ItemRemoves, Removal};
    let mut g = gunner();
    let wait = |g: &mut Gunner| {
        let w = g.h.sim.world_mut();
        let storage = w.spawn_empty().id();
        w.get_resource_or_init::<ItemRemoves>().0.push(Removal::Loot(storage, 1));
    };
    let waiting = |g: &Gunner| g.h.sim.world().resource::<ItemRemoves>().0.len();
    wait(&mut g);
    let id = barrel(&mut g, 10.0);
    assert_eq!(waiting(&g), 0, "ServerInit");
    wait(&mut g);
    let w = g.h.sim.world_mut();
    let e = w.resource::<crate::entity::NetIndex>().0[&crate::entity::NetId(id)];
    crate::loot::refresh::spawn_loot(w, e);
    assert_eq!(waiting(&g), 0, "refresh");
}

/// The eye-level point `dx` m along +x (the barrel's near face at 9.617 m for `barrel(10)`).
fn ahead(g: &Gunner, dx: f32, dy: f32) -> rsf_proto::generated::unityengine::Vector3 {
    let e = g.eyes();
    v3(e.x + dx, e.y + dy, e.z)
}

#[test]
fn a_shot_spends_a_round_and_sends_the_signal_projectile_effect_and_hostility() {
    let mut g = gunner();
    assert_eq!((g.magazine().capacity, g.magazine().contents), (30, 4));
    let out = g.fire(1, (1.0, 0.0, 0.0));
    assert_eq!(g.magazine().contents, 3);
    let signal = rpcs(&out, SIGNAL_FROM_SERVER_EX);
    assert_eq!(signal.len(), 1, "{:?}", names(&packets(&out, 1)));
    assert_eq!(signal[0].entity, g.gun);
    assert_eq!(&signal[0].args[..8], &[0; 8], "Attack, empty arg");
    let fx: Vec<_> = packets(&out, 1)
        .into_iter()
        .filter_map(|p| match p {
            Packet::Effect(e) => Some(e.0),
            _ => None,
        })
        .collect();
    assert_eq!(fx.len(), 1);
    assert_eq!(
        (fx[0].r#type, fx[0].pooledstringid, fx[0].number),
        (1, 1_887_514_499, 1234)
    );
    assert_eq!(
        (fx[0].source_entity.0, fx[0].scale, fx[0].normal.x),
        (g.gun, 1.0, 375.0)
    );
    let hostile = rpcs(&out, SET_HOSTILE_LENGTH);
    assert_eq!(hostile.len(), 1);
    assert_eq!(hostile[0].args, 60.0f32.to_le_bytes());
    let w = g.h.sim.world();
    let noise = last_noise(w, w.resource::<NetIndex>().0[&NetId(A_ID)]);
    assert_eq!((noise.volume, Vec3::from(noise.position)), (ActionVolume::Loud, g.pos), "NPCs hear it");
    // The next InventoryUpdate carries the AK's ammoCount (contents + 1) and its condition.
    let out = g.wait(0.15);
    let belt: Vec<_> = rpcs(&out, UPDATED_ITEM_CONTAINER)
        .into_iter()
        .filter_map(|r| UpdateItemContainer::decode(&r.args, rsf_proto::Limits::NONE).ok())
        .filter(|u| u.r#type == 1)
        .collect();
    let ak = belt[0].container[0]
        .contents
        .iter()
        .find(|i| i.itemid == AK)
        .unwrap();
    assert_eq!(ak.ammo_count, 4);
    assert_eq!(ak.condition_data.as_ref().unwrap().condition, 149.75);
}

#[test]
fn shots_inside_the_cooldown_and_from_an_empty_magazine_are_refused() {
    let mut g = gunner();
    g.fire(1, (1.0, 0.0, 0.0));
    let (out, logs) = validate_logs(|| g.fire(2, (1.0, 0.0, 0.0)));
    assert!(rpcs(&out, SIGNAL_FROM_SERVER_EX).is_empty());
    assert!(logs.iter().any(|l| l.contains("CooldownHack")), "{logs:?}");
    assert_eq!(g.magazine().contents, 3);
    for id in 3..6 {
        g.wait(0.2);
        g.fire(id, (1.0, 0.0, 0.0));
    }
    assert_eq!(g.magazine().contents, 0);
    g.wait(0.2);
    let (out, logs) = validate_logs(|| g.fire(9, (1.0, 0.0, 0.0)));
    assert!(rpcs(&out, SIGNAL_FROM_SERVER_EX).is_empty());
    assert!(
        logs.iter()
            .any(|l| l.contains("Project magazine empty (ak47u.entity)")),
        "{logs:?}"
    );
}

#[test]
fn reload_fills_the_magazine_from_the_inventory_ammo() {
    let mut g = gunner();
    {
        let w = g.h.sim.world_mut();
        let p = w.resource::<NetIndex>().0[&NetId(A_ID)];
        let ammo = crate::gather::give::create(w, RIFLE_AMMO, 50).unwrap();
        crate::gather::give::place(w, p, ammo, |c, d, i| c.give(d, i, None)).unwrap();
    }
    g.rpc(g.gun, crate::guns::START_RELOAD, Vec::new());
    // Too early: the 4.4 s reload has more than a second left.
    let (_, logs) = validate_logs(|| g.rpc(g.gun, crate::guns::RELOAD, Vec::new()));
    assert!(
        logs.iter().any(|l| l.contains("ReloadHack: T-")),
        "{logs:?}"
    );
    assert_eq!(g.magazine().contents, 4);
    g.rpc(g.gun, crate::guns::START_RELOAD, Vec::new());
    g.wait(3.8);
    g.rpc(g.gun, crate::guns::RELOAD, Vec::new());
    assert_eq!(g.magazine().contents, 30);
    assert_eq!(g.amount(RIFLE_AMMO), 24);
}

#[test]
fn a_valid_hit_yields_the_projectile_hitinfo_and_hurts_through_on_attacked() {
    let mut g = gunner();
    let target = barrel(&mut g, 10.0);
    g.fire(1, (1.0, 0.0, 0.0));
    let args = g.attack(1, target, ahead(&g, 9.62, 0.0), 0.0257, 9.62);
    let w = g.h.sim.world_mut();
    let p = w.resource::<NetIndex>().0[&NetId(A_ID)];
    let s = register_hit(w, p, &args).unwrap().expect("a valid hit");
    let t = w.resource::<NetIndex>().0[&NetId(target)];
    assert_eq!((s.info.hit_entity, s.info.initiator), (Some(t), Some(p)));
    // 9.62 m is inside damageDistances.x (20 m): the full 50 Bullet.
    assert_eq!(s.info.damage_types.get(BULLET), 50.0);
    let hit = s.info.projectile.as_ref().unwrap();
    assert_eq!(
        (hit.id, hit.hits, hit.integrity, hit.distance),
        (1, 0, 1.0, 9.62)
    );
    assert_eq!(hit.prefab.name, "riflebullet");
    // The same hit again: the record says the bullet penetrated (density 1 / power 2).
    let rec = crate::guns::fired::get(w, p, 1).unwrap();
    assert_eq!((rec.hits, rec.integrity), (1, 0.5));
    let mut g2 = gunner();
    let target = barrel(&mut g2, 10.0);
    g2.fire(1, (1.0, 0.0, 0.0));
    let out = g2.hit(1, target, ahead(&g2, 9.62, 0.0), 0.0257, 9.62);
    let w = g2.h.sim.world();
    let gone = !w.resource::<NetIndex>().0.contains_key(&NetId(target))
        || w.get::<Combat>(w.resource::<NetIndex>().0[&NetId(target)])
            .is_some_and(|c| c.dead);
    assert!(
        gone,
        "50 bullet on a 35 hp barrel: {:?}",
        names(&packets(&out, 1))
    );
}

/// Fires bullet 1 along +x, then reports `args`; the hit must be refused with `reason` logged.
fn refused(g: &mut Gunner, args: Vec<u8>, reason: &str) {
    let w = g.h.sim.world_mut();
    let p = w.resource::<NetIndex>().0[&NetId(A_ID)];
    let (r, logs) = validate_logs(|| register_hit(w, p, &args).unwrap());
    assert!(r.is_none(), "{reason}: accepted");
    assert!(
        logs.iter().any(|l| l.contains(reason)),
        "{reason}: {logs:?}"
    );
}

#[test]
fn hits_too_far_off_trajectory_through_a_wall_or_too_old_are_refused() {
    // 150 m in no time: farther than initialDistance + (desync + frames) × 1.5 × 375 m/s.
    let mut g = gunner();
    g.fire(1, (1.0, 0.0, 0.0));
    let args = g.attack(1, 0, ahead(&g, 150.0, 0.0), 0.4, 150.0);
    refused(&mut g, args, "Projectile too fast");
    // The client says it flew 2 m but hit 9.6 m away.
    let mut g = gunner();
    let target = barrel(&mut g, 10.0);
    g.fire(1, (1.0, 0.0, 0.0));
    let args = g.attack(1, target, ahead(&g, 9.62, 0.0), 0.0257, 2.0);
    refused(&mut g, args, "Projectile too far away");
    // 3 m above the straight flight line.
    let mut g = gunner();
    g.fire(1, (1.0, 0.0, 0.0));
    let args = g.attack(1, 0, ahead(&g, 9.62, 3.0), 0.0257, 10.1);
    refused(&mut g, args, "End position trajectory");
    // A wall between the muzzle and the barrel.
    let mut g = gunner();
    let target = barrel(&mut g, 10.0);
    {
        let e = g.eyes();
        let obb = rsf_physics::Obb {
            center: rsf_physics::v3(e.x + 5.0, e.y, e.z),
            rotation: rsf_physics::Quat::IDENTITY,
            half: rsf_physics::v3(0.1, 1.5, 1.5),
        };
        let w = g.h.sim.world();
        w.resource::<crate::physics::Physics>()
            .world
            .add_dynamic(rsf_physics::Collider {
                geom: rsf_physics::Geom::Box(obb),
                layer: 0,
                owner: 0,
                px: None,
            });
    }
    g.fire(1, (1.0, 0.0, 0.0));
    let args = g.attack(1, target, ahead(&g, 9.62, 0.0), 0.0257, 9.62);
    refused(&mut g, args, "Line of sight projectile_los");
    // Reported after the 8 s projectile lifetime.
    let mut g = gunner();
    g.fire(1, (1.0, 0.0, 0.0));
    g.wait(8.2);
    let args = g.attack(1, 0, ahead(&g, 9.62, 0.0), 0.0257, 9.62);
    refused(&mut g, args, "Lifetime is zero");
}

#[test]
fn a_mid_flight_update_on_the_simulated_path_keeps_the_record_clean() {
    let mut g = gunner();
    g.fire(1, (1.0, 0.0, 0.0));
    // Four 1/32 s steps of the server's integrator (gravity, drag 0.6).
    let (mut p, mut v, mut part) = (
        rsf_physics::v3(g.eyes().x, g.eyes().y, g.eyes().z),
        rsf_physics::v3(375.0, 0.0, 0.0),
        0.0,
    );
    crate::guns::math::simulate(
        &mut p,
        &mut v,
        &mut part,
        0.125,
        crate::guns::math::GRAVITY,
        0.6,
    );
    let (_, logs) = validate_logs(|| g.update(1, v3(p.x, p.y, p.z), v3(v.x, v.y, v.z), 0.125));
    assert!(
        logs.iter().all(|l| !l.contains("ProjectileHack")),
        "{logs:?}"
    );
    let w = g.h.sim.world();
    let pl = w.resource::<NetIndex>().0[&NetId(A_ID)];
    let rec = crate::guns::fired::get(w, pl, 1).unwrap();
    assert!(
        rec.trajectory_mismatch < 1e-3 && rec.travel_time == 0.125,
        "{rec:?}"
    );
}
