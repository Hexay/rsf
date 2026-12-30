//! The stone sculpture's block is solid as it is carved, on its pedestal: for rays and dropped items, with PhysX and in the
//! default mode, after a restart too; and its push trigger follows the carving (`signs::sculpture_mesh`).

use std::path::Path;
use std::sync::MutexGuard;
use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_deploy::sculpt::full_block;
use rsf_net::Packet;
use rsf_physics::{QueryFilter, v3};

use super::building_harness::Builder;
use super::damage_fixture::player;
use super::deck_drops::{boot, one_scene};
use super::harness::packets;
use super::sculpture_carved::block;
use super::signs_carried::send;
use crate::entity::world_item::drop_moving;
use crate::entity::{NetId, NetIndex, Networkable, Transform};
use crate::gather::give::create;
use crate::math::Vec3;
use crate::physics::Physics;
use crate::truth::{ItemDefinitions, Prefabs};
use crate::world::WorldInfo;

const STONE: &str = "assets/prefabs/deployable/sculptures/rocksculpture/sculpture.rock.deployed.prefab";
const GRID: [u16; 3] = [30, 36, 30];
const FIXED: Duration = Duration::from_micros(62_500);
/// The carving takes the layers from here up.
const CUT: usize = 18;

struct Yard {
    b: Builder,
    stone: Entity,
    at: Vec3,
    _lock: MutexGuard<'static, ()>,
}

fn half() -> Vec<u8> {
    let mut cells = full_block(GRID.map(usize::from));
    for (i, c) in cells.iter_mut().enumerate() {
        if i / 30 % 36 >= CUT {
            *c = 255;
        }
    }
    cells
}

fn dry_flat(w: &World) -> Vec3 {
    let h = &w.resource::<WorldInfo>().height;
    let spots = (-30..30i8).flat_map(|x| (-30..30i8).map(move |z| (f32::from(x) * 15.0, f32::from(z) * 15.0)));
    let flat = |x: f32, z: f32| (h.height(x, z) - h.height(x + 1.0, z)).abs() + (h.height(x, z) - h.height(x, z + 1.0)).abs() < 0.05;
    let (x, z) = spots.into_iter().find(|&(x, z)| h.height(x, z) > 5.0 && flat(x, z)).expect("dry flat land");
    Vec3::new(x, h.height(x, z), z)
}

/// `dir` keeps the uploaded files over a restart.
fn config(c: &mut crate::config::ServerConfig, physx: bool, dir: Option<&Path>) {
    c.physx = physx;
    if let Some(dir) = dir {
        c.cfg_dir = Some(dir.join("cfg"));
        c.blueprints.db = Some(None);
        c.clans.db = Some(None);
        c.player_states = Some(None);
    }
}

impl Yard {
    fn new(physx: bool) -> Yard {
        Self::with_files(physx, None)
    }

    fn with_files(physx: bool, dir: Option<&Path>) -> Yard {
        let lock = one_scene();
        let mut h = boot(|c| config(c, physx, dir));
        let w = h.sim.world_mut();
        let at = dry_flat(w);
        let prefab = w.resource::<Prefabs>().id_of(STONE).unwrap();
        let stone = crate::entity::spawn::create_entity(w, prefab, at, Vec3::ZERO).unwrap();
        let mut y = Yard { b: Builder { h }, stone, at, _lock: lock };
        y.run(4);
        y
    }

    fn w(&self) -> &World {
        self.b.h.sim.world()
    }

    fn run(&mut self, steps: u32) {
        for _ in 0..steps {
            self.b.h.advance(FIXED);
        }
    }

    fn net(&self) -> u64 {
        self.w().get::<Networkable>(self.stone).unwrap().id.0
    }

    /// Height over its foot at which a ray down its middle meets the sculpture.
    fn top(&self) -> f32 {
        let from = rsf_physics::Vec3::from(self.at) + v3(0.02, 4.0, 0.03);
        let phys = self.w().resource::<Physics>();
        let hit = phys.world.raycast(from, v3(0.0, -1.0, 0.0), 6.0, &QueryFilter::mask(1 << 8)).expect("a sculpture");
        4.0 - hit.distance
    }

    /// Height over its foot at which dropped stones lie on it.
    fn item_rests(&mut self) -> f32 {
        let at = Vec3::new(self.at.x + 0.02, self.at.y + 2.6, self.at.z + 0.03);
        let w = self.b.h.sim.world_mut();
        let id = w.resource::<ItemDefinitions>().by_name("stones").map(|d| d.itemid).unwrap();
        let stones = create(w, id, 100).unwrap();
        let item = drop_moving(w, stones, at, v3(0.0, -1.0, 0.0)).unwrap();
        self.run(48);
        let lies = self.w().get::<Transform>(item).unwrap().position.y - self.at.y;
        // the next stack would merge with it
        crate::entity::kill::kill(self.b.h.sim.world_mut(), item);
        lies
    }

    /// The client's carving, by an admin who stands beside it.
    fn carve(&mut self, cells: &[u8]) {
        let data = block(GRID, cells, 0);
        let args = [&u32::try_from(data.len()).unwrap().to_le_bytes()[..], &data].concat();
        let net = self.net();
        send(&mut self.b, net, "BaseSculpture.SV_SendSculptureUpdate", args);
    }

    /// The speeds the player is told to take over the next half second.
    fn pushed(&mut self) -> Vec<f32> {
        let name = self.w().resource::<crate::truth::StringPool>().get("SetInheritedVelocity");
        let sent: Vec<_> = (0..8).flat_map(|_| self.b.h.advance(FIXED)).collect();
        let speed = |p: Packet| match p {
            Packet::RpcMessage(r) if r.name_id == name => {
                let [x, y, z] = [0, 4, 8].map(|i| f32::from_le_bytes(r.args[i..i + 4].try_into().unwrap()));
                Some(v3(x, y, z).length())
            }
            _ => None,
        };
        packets(&sent, 1).into_iter().filter_map(speed).collect()
    }

    fn join(&mut self) -> Entity {
        self.b.h.join(1, 7);
        let me = player(&self.b.h, 1);
        let from = self.w().get::<Transform>(me).unwrap().position;
        self.b.h.wake(1, from);
        let to = Vec3::new(self.at.x + 1.5, self.at.y + 0.1, self.at.z);
        crate::entity::antihack::teleport(self.b.h.sim.world_mut(), me, to);
        self.run(4);
        me
    }
}

/// The pedestal's height, the block's own foot on it and `layers` of its cells.
fn height_of(layers: usize) -> f32 {
    0.738 + (0.2 + layers as f32) * 0.03125
}

fn solid_as_carved(physx: bool) {
    let mut y = Yard::new(physx);
    let whole = y.top();
    assert!((whole - height_of(34)).abs() < 0.05, "a whole block: {whole}");
    let lies = y.item_rests();
    assert!(lies > height_of(33) && lies < height_of(34) + 0.3, "dropped stones lie on it: {lies}");
    y.join();
    y.carve(&half());
    let cut = y.top();
    assert!((cut - height_of(CUT - 1)).abs() < 0.05, "carved: {cut}");
    let lies = y.item_rests();
    assert!(lies > height_of(CUT - 2) && lies < height_of(CUT) + 0.3, "dropped stones lie on the carved block: {lies}");
}

#[test]
fn a_block_is_solid_as_carved() {
    solid_as_carved(false);
}

#[test]
#[cfg(feature = "physx")]
fn a_block_is_solid_as_carved_physx() {
    solid_as_carved(true);
}

fn after_a_restart(physx: bool) {
    let dir = std::env::temp_dir().join(format!("rsf-sculpture-solid-{physx}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("cfg")).unwrap();
    let mut y = Yard::with_files(physx, Some(&dir));
    y.join();
    y.carve(&half());
    let (id, cut) = (NetId(y.net()), y.top());
    let sav = dir.join("a.sav");
    std::fs::write(&sav, crate::persist::write::to_bytes(y.w()).0).unwrap();
    let Yard { b, at, _lock, .. } = y;
    drop(b);
    let h = boot(|c| {
        config(c, physx, Some(&dir));
        c.save = Some(sav.clone());
    });
    let stone = h.sim.world().resource::<NetIndex>().0[&id];
    let mut y = Yard { b: Builder { h }, stone, at, _lock };
    y.run(4);
    assert!((cut - height_of(CUT - 1)).abs() < 0.05, "carved: {cut}");
    assert!((y.top() - cut).abs() < 1e-4, "{} against {cut}", y.top());
    let lies = y.item_rests();
    assert!(lies > height_of(CUT - 2) && lies < height_of(CUT) + 0.3, "dropped stones lie on the carved block: {lies}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_carved_block_is_solid_after_a_restart() {
    after_a_restart(false);
}

#[test]
#[cfg(feature = "physx")]
fn a_carved_block_is_solid_after_a_restart_physx() {
    after_a_restart(true);
}

/// `pushVelocity` 5 for 3 s after a carving, then 0.25; the capsule as high as the block.
#[test]
fn the_push_trigger_follows_the_carving() {
    let mut y = Yard::new(false);
    let me = y.join();
    y.run(56);
    let push = |y: &Yard| crate::deployable::signs::sculpture_mesh::push(y.w(), y.stone).unwrap();
    assert_eq!((push(&y).velocity, push(&y).scale_y), (0.25, 34.0 / 36.0));
    y.carve(&half());
    assert_eq!((push(&y).velocity, push(&y).scale_y), (5.0, 17.0 / 36.0));
    let inside = Vec3::new(y.at.x + 0.1, y.at.y + 0.8, y.at.z);
    crate::entity::antihack::teleport(y.b.h.sim.world_mut(), me, inside);
    let hard = y.pushed();
    assert!(hard.iter().any(|v| (v - 5.0).abs() < 1e-3), "{hard:?}");
    y.run(56);
    assert_eq!(push(&y).velocity, 0.25);
    crate::entity::antihack::teleport(y.b.h.sim.world_mut(), me, inside);
    let soft = y.pushed();
    assert!(soft.iter().any(|v| (v - 0.25).abs() < 1e-3) && soft.iter().all(|v| *v < 0.3), "{soft:?}");
}
