//! The gun fixture: the synthetic truth plus 26139947's AK (ak47u.entity, rifle.ak) and rifle
//! ammo (ItemModProjectile + riflebullet), a joined awake player holding the AK past its deploy
//! delay, the RPC builders and a log capture for `rsf_server::validate`.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use rsf_net::{Payload, RpcMessage};
use rsf_proto::Message;
use rsf_proto::generated::protobuf::{
    Attack, PlayerAttack, PlayerProjectileAttack, PlayerProjectileUpdate, ProjectileShoot,
    ProjectileShootProjectile,
};
use rsf_proto::generated::unityengine::Vector3;

use super::harness::*;
use crate::entity::inventory::PlayerInventory;
use crate::entity::{NetId, NetIndex, Transform};
use crate::gather::give::{create, place};
use crate::guns::magazine::Magazine;
use crate::item::moves::BELT;
use crate::math::Vec3;
use crate::net::NetCommand;
use crate::sim::Content;
use crate::testing::synthetic_truth_files;

pub const AK: i32 = 1_545_779_598;
pub const RIFLE_AMMO: i32 = -1_211_166_256;

fn ak_entity() -> &'static str {
    r#"{"prefabID":1978739833,"path":"Assets/Prefabs/Weapons/ak47u/ak47u.entity.prefab","type":"BaseProjectile","typeChain":["BaseProjectile","AttackEntity","HeldEntity","BaseEntity"],"fields":{"handBone":"r_prop","attackFX":"assets/prefabs/weapons/ak47u/effects/attack.prefab","automatic":true,"deployDelay":1.0,"repeatDelay":0.1333,"animationDelay":0.0,"reloadTime":4.4,"maxAttackEffectDistance":500.0,"primaryMagazine":{"allowAmmoSwitching":true,"allowPlayerReloading":true,"ammoType":"item:ammo.rifle","capacity":0,"contents":4,"definition":{"ammoTypes":"RIFLE_556MM","builtInSize":30}}}}"#
}

fn gun_items() -> String {
    let ak = r#"{"itemid":1545779598,"shortname":"rifle.ak","stackable":1,"category":"Weapon","flags":"0","itemType":"Generic","condition":{"enabled":true,"max":150.0},"components":[{"$type":"ItemModEntity","entityPrefab":"assets/prefabs/weapons/ak47u/ak47u.entity.prefab"}]}"#;
    let ammo = r#"{"itemid":-1211166256,"shortname":"ammo.rifle","stackable":128,"category":"Ammunition","flags":"0","itemType":"Generic","condition":{"enabled":false,"max":0.0},"components":[{"$type":"ItemModProjectile","ammoType":"RIFLE_556MM","barrelConditionLoss":0.0,"category":"bullet","numProjectiles":1,"projectileObject":"assets/prefabs/ammo/rifle/riflebullet.prefab","projectileSpread":0.0,"projectileVelocity":375.0,"projectileVelocitySpread":0.0}],"projectile":{"$name":"riflebullet","damageDistances":{"x":20.0,"y":100.0},"damageMultipliers":{"x":1.0,"y":0.8},"damageTypes":[{"amount":50.0,"type":"Bullet"}],"doHitEffects":true,"drag":0.6,"gravityModifier":1.0,"initialDistance":15.0,"penetrationPower":2.0,"thickness":0.05,"waterIntegrityLoss":0.1,"remainInWorld":false,"playDefaultHitEffects":true,"clientEffectData":{"UseCustomEffect":false}}}"#;
    format!("{ak},{ammo}")
}

/// stringpool.json `byName` entries the gun code sends (26139947 ids).
const POOL: &str = r#""sethostilelength":2932979989,"assets/prefabs/ammo/rifle/riflebullet.prefab":1887514499,"assets/prefabs/weapons/ak47u/effects/attack.prefab":2797625986,"water":188178580,"#;

pub fn gun_content() -> Content {
    Content {
        truth: crate::truth::parse(&gun_files()).unwrap(),
        ..Default::default()
    }
}

pub fn gun_files() -> Vec<String> {
    let mut files = synthetic_truth_files();
    files[0] = files[0].replacen(r#""byName":{"#, &format!(r#""byName":{{{POOL}"#), 1);
    let ents = files[1].trim_end().trim_end_matches(']').to_owned();
    files[1] = format!("{ents},{}]", ak_entity());
    let items = files[3].trim_end().trim_end_matches(']').to_owned();
    files[3] = format!("{items},{}]", gun_items());
    files
}

pub struct Gunner {
    pub h: Harness,
    pub s: rsf_net::TickStream,
    pub pos: Vec3,
    /// The AK item and its held entity.
    pub item: u64,
    pub gun: u64,
}

/// Joined, awake, the AK (4 rounds) in the belt and held past its 0.9 s deploy cooldown.
pub fn gunner() -> Gunner {
    gunner_with(gun_content())
}

pub fn gunner_with(content: Content) -> Gunner {
    let mut h = Harness::with_content(|_| {}, content);
    h.join(1, 7);
    let pos = {
        let w = h.sim.world();
        let e = w.resource::<NetIndex>().0[&NetId(A_ID)];
        w.get::<Transform>(e).unwrap().position
    };
    let (s, _) = h.wake(1, pos);
    let (item, gun) = {
        let w = h.sim.world_mut();
        let p = w.resource::<NetIndex>().0[&NetId(A_ID)];
        let it = create(w, AK, 1).unwrap();
        let ids = (it.uid, it.held_entity);
        place(w, p, it, |c, defs, i| c.give(defs, i, Some(BELT))).unwrap();
        ids
    };
    let mut g = Gunner {
        h,
        s,
        pos,
        item,
        gun,
    };
    g.wait(1.2);
    g
}

pub fn v3(x: f32, y: f32, z: f32) -> Vector3 {
    Vector3 { x, y, z }
}

impl Gunner {
    pub fn eyes(&self) -> Vector3 {
        v3(self.pos.x, self.pos.y + 1.5, self.pos.z)
    }

    fn tick(&mut self) -> Vec<NetCommand> {
        let t = tick_holding(&mut self.s, self.pos, Vec3::ZERO, 0, self.item);
        self.h.send(1, t)
    }

    /// A fresh tick, then `secs` of 50 ms loops (ticking as a live client does).
    pub fn wait(&mut self, secs: f32) -> Vec<NetCommand> {
        let mut out = Vec::new();
        for _ in 0..(secs / 0.05).round() as usize {
            out.extend(self.tick());
            out.extend(self.h.advance(Duration::from_millis(50)));
        }
        out
    }

    /// A tick, then `name` with `args` on `entity`.
    pub fn rpc(&mut self, entity: u64, name: u32, args: Vec<u8>) -> Vec<NetCommand> {
        let mut out = self.tick();
        let msg = RpcMessage {
            entity,
            name_id: name,
            args,
        };
        out.extend(self.h.send(1, msg.encode().unwrap()));
        out
    }

    /// `CLProject` of one rifle bullet `id` from the eyes along `dir` at 375 m/s.
    pub fn fire(&mut self, id: i32, dir: (f32, f32, f32)) -> Vec<NetCommand> {
        let shoot = ProjectileShoot {
            ammo_type: RIFLE_AMMO,
            projectiles: vec![ProjectileShootProjectile {
                projectile_id: id,
                start_pos: self.eyes(),
                start_vel: v3(dir.0 * 375.0, dir.1 * 375.0, dir.2 * 375.0),
                seed: 1234,
            }],
        };
        self.rpc(self.gun, crate::guns::CL_PROJECT, shoot.to_bytes().unwrap())
    }

    pub fn update(&mut self, id: i32, pos: Vector3, vel: Vector3, travel: f32) -> Vec<NetCommand> {
        let u = PlayerProjectileUpdate {
            projectile_id: id,
            cur_position: pos,
            cur_velocity: vel,
            travel_time: travel,
        };
        self.rpc(
            A_ID,
            crate::guns::ON_PROJECTILE_UPDATE,
            u.to_bytes().unwrap(),
        )
    }

    /// `OnProjectileAttack` of `id` on `target` at `hit` after `travel` s and `distance` m.
    pub fn hit(
        &mut self,
        id: i32,
        target: u64,
        hit: Vector3,
        travel: f32,
        distance: f32,
    ) -> Vec<NetCommand> {
        self.rpc(
            A_ID,
            crate::guns::ON_PROJECTILE_ATTACK,
            self.attack(id, target, hit, travel, distance),
        )
    }

    pub fn attack(
        &self,
        id: i32,
        target: u64,
        hit: Vector3,
        travel: f32,
        distance: f32,
    ) -> Vec<u8> {
        let a = PlayerProjectileAttack {
            player_attack: Some(Box::new(PlayerAttack {
                attack: Some(Box::new(Attack {
                    point_start: self.eyes(),
                    point_end: hit.clone(),
                    hit_id: rsf_proto::generated::global::NetworkableId(target),
                    hit_position_world: hit,
                    hit_normal_world: v3(-1.0, 0.0, 0.0),
                    hit_normal_local: v3(-1.0, 0.0, 0.0),
                    hit_material_id: 3_642_589_474,
                    ..Default::default()
                })),
                projectile_id: id,
            })),
            hit_velocity: v3(360.0, -1.0, 0.0),
            hit_distance: distance,
            travel_time: travel,
        };
        a.to_bytes().unwrap()
    }

    pub fn magazine(&self) -> Magazine {
        let w = self.h.sim.world();
        let e = w.resource::<NetIndex>().0[&NetId(self.gun)];
        *w.get::<Magazine>(e).unwrap()
    }

    pub fn amount(&self, itemid: i32) -> i32 {
        let w = self.h.sim.world();
        let e = w.resource::<NetIndex>().0[&NetId(A_ID)];
        let inv = w.get::<PlayerInventory>(e).unwrap();
        inv.containers
            .0
            .iter()
            .flat_map(|c| &c.items)
            .filter(|i| i.itemid == itemid)
            .map(|i| i.amount)
            .sum()
    }
}

/// Every `rsf_server::validate` line `f` logs (a thread-local subscriber: the sim runs here).
pub fn validate_logs<R>(f: impl FnOnce() -> R) -> (R, Vec<String>) {
    #[derive(Clone, Default)]
    struct Buf(Arc<Mutex<Vec<u8>>>);
    impl std::io::Write for Buf {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let buf = Buf::default();
    let sink = buf.clone();
    let sub = tracing_subscriber::fmt()
        .with_env_filter("rsf_server::validate=debug")
        .with_writer(move || sink.clone())
        .with_ansi(false)
        .finish();
    let r = tracing::subscriber::with_default(sub, f);
    let text = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
    (r, text.lines().map(str::to_owned).collect())
}
