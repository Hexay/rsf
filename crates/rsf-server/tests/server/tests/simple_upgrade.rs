//! `Door.DoSimpleUpgrade` by RPC on the fixture's wooden door, whose `UpgradeItems` is the door's own item: what the old
//! door may not block, what the new one keeps, where its sockets are checked; and a deployable pulled onto its neighbour.

use std::sync::Arc;

use rsf_net::Packet;
use rsf_physics::library::{Part, PartShape};
use rsf_physics::{Quat, Vec3, v3 as pv3};
use rsf_proto::generated::protobuf::CodeLock;
use serde_json::json;

use super::base_fixture::CODE_LOCK;
use super::base_harness::*;
use super::base_lock::{code_args, deploy_lock};
use super::building::{aim, foundation, h, id_of, pose};
use super::building_fixture::*;
use super::building_harness::*;
use super::harness::Harness;
use super::privilege::entity;
use crate::base::code_lock::{RPC_CHANGE_CODE, UNLOCK_WITH_CODE};
use crate::base::door::RPC_OPEN_DOOR;
use crate::base::flags::OPEN;
use crate::building::BuildingDefs;
use crate::building::defs::{Construction, DeployVolume, VolumeShape};
use crate::building::geom::rot;
use crate::building::simple_upgrade::DO_SIMPLE_UPGRADE;
use crate::building::socket_def::{ModKind, SocketModDef};
use crate::building::socket_mod_attraction::Attraction;
use crate::entity::save::{SaveInfo, save};
use crate::sim::Content;
use crate::truth::Prefabs;
use crate::truth::prefab_attributes::PrefabAttributes;

const DEPLOYED: u8 = 8;
const PREVENT_BUILDING: u8 = 29;
const PLACE_EFFECT: &str = "assets/bundled/prefabs/fx/build/frame_place.prefab";
const DOOR_ITEM: &str = "door.hinged.wood";

fn ball(layer: u8, radius: f32) -> Part {
    Part { layer, exclude_layers: 0, chain: Vec::new(), shape: PartShape::Sphere { center: Vec3::ZERO, radius } }
}

/// A player outside a door it can upgrade, the item in its inventory: (builder, the door's id, the standing point).
fn upgradable(c: Content) -> (Builder, u64, crate::math::Vec3) {
    let spawn = [0.0, h(0.0), 0.0];
    let mut b = Builder::new(Harness::with_content(|c| c.spawn_point = Some((spawn, Some(0.0))), c));
    b.give_main("wood", 1000);
    let f = foundation(&mut b);
    let (d, out) = door(&mut b, &f);
    stand(&mut b, 1, out);
    b.give_main(DOOR_ITEM, 1);
    let mut prefabs = b.h.sim.world_mut().resource_mut::<Prefabs>();
    prefabs.get_mut(DOOR).unwrap().fields.base.upgrade_items = vec![DOOR_ITEM.into()];
    (b, id_of(&d), out)
}

fn edit(b: &mut Builder, prefab: u32, change: impl FnOnce(&mut Construction)) {
    let mut defs = b.h.sim.world_mut().resource_mut::<BuildingDefs>();
    change(Arc::make_mut(defs.constructions.get_mut(&prefab).unwrap()));
}

fn add_mods(c: &mut Construction, mods: Vec<SocketModDef>) {
    let socket = Arc::make_mut(&mut c.sockets).iter_mut().find(|s| s.male).unwrap();
    socket.mods.splice(0..0, mods);
}

fn socket_mod(kind: ModKind, position: Vec3) -> SocketModDef {
    let rotation = Quat::IDENTITY;
    SocketModDef { kind, position, rotation, local_position: position, local_rotation: rotation, grouping: None, failed_phrase: None }
}

fn attraction(lock_rotation: bool) -> ModKind {
    ModKind::Attraction(Attraction {
        outer_radius: 2.0,
        inner_radius: 0.5,
        group_name: "test".into(),
        lock_rotation,
        bypass_player_rotation: lock_rotation,
        ignore_rotation_for_radius_check: false,
        shift_disable_snap: true,
        shift_enable_snap: false,
        apply_post_rotation_snapping: false,
    })
}

fn set_attraction_point(b: &mut Builder, prefab: u32, at: Vec3) {
    let point = json!({"$type": "AttractionPoint", "groupName": "test", "$worldPosition": {"x": at.x, "y": at.y, "z": at.z}});
    let text = json!({"prefabs": [{"prefabID": prefab, "attributes": {"AttractionPoint": [point]}}]}).to_string();
    b.h.sim.world_mut().resource_mut::<Prefabs>().attributes = PrefabAttributes::from_json(&text).unwrap().into();
}

fn upgrade(b: &mut Builder, id: u64) -> Vec<Packet> {
    rpc(b, id, DO_SIMPLE_UPGRADE, 0i32.to_le_bytes().to_vec())
}

/// The door now standing, when it is no longer `old`.
fn replaced(b: &Builder, old: u64) -> Option<u64> {
    let doors = b.spawned(DOOR);
    assert_eq!(doors.len(), 1);
    Some(doors[0].0).filter(|&id| id != old)
}

/// The lock's `CodeLock` record as the save file holds it.
fn code_lock(b: &Builder, lock: u64) -> CodeLock {
    let e = entity(b, lock).expect("the lock is alive");
    *save(b.h.sim.world(), e, SaveInfo::disk(0.0, 0)).unwrap().code_lock.unwrap()
}

/// The old gate's own Prevent_Building collider lies in the new gate's deploy volume.
#[test]
fn a_gate_does_not_block_its_own_upgrade() {
    let mut c = content(&[]);
    let library = Arc::get_mut(&mut c.physics.as_mut().unwrap().library).unwrap();
    library.set_prevent(DOOR, vec![(ball(PREVENT_BUILDING, 1.0), String::new())]);
    let (mut b, id, _) = upgradable(c);
    edit(&mut b, DOOR, |c| {
        c.volumes = vec![DeployVolume {
            shape: VolumeShape::Obb { center: Vec3::ZERO, size: Vec3::ONE },
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            layers: 1 << PREVENT_BUILDING,
            ignore: 0,
            include_list: false,
            entity_list: Vec::new(),
            entity_groups: Vec::new(),
        }];
    });
    upgrade(&mut b, id);
    assert!(replaced(&b, id).is_some(), "refused");
}

#[test]
fn an_upgraded_gate_keeps_its_lock_code_and_players() {
    let (mut b, id, out) = upgradable(content(&[]));
    let lock = id_of(&deploy_lock(&mut b, "lock.code", CODE_LOCK, id));
    rpc(&mut b, lock, RPC_CHANGE_CODE, code_args("1234", false));
    second_player(&mut b, out);
    rpc_from(&mut b, 2, lock, UNLOCK_WITH_CODE, string_arg("1234"));
    let before = code_lock(&b, lock);
    let private = before.pv.as_deref().unwrap();
    assert_eq!((private.code.as_deref(), private.users.len()), (Some("1234"), 2));

    upgrade(&mut b, id);
    let new = replaced(&b, id).expect("refused");
    assert_eq!(code_lock(&b, lock), before);
    rpc_from(&mut b, 2, new, RPC_OPEN_DOOR, Vec::new());
    assert_eq!(world_flags(&b, new) & OPEN, OPEN, "a listed player opens the new gate");
}

/// `DoUpgrade` asks the prefab for a `Deployable`, which `PrefabAttribute.PreProcess` removed from it.
#[test]
fn an_upgrade_plays_no_place_effect() {
    let (mut b, id, _) = upgradable(content(&[]));
    edit(&mut b, DOOR, |c| c.deployable.get_or_insert_default().place_effect = Some(PLACE_EFFECT.into()));
    let ps = upgrade(&mut b, id);
    assert!(replaced(&b, id).is_some(), "refused");
    assert_eq!(effects(&ps, &b), Vec::<String>::new());
}

/// The door stands above the terrain; pulled 1.5 m down onto the doorway's point it is in it.
#[test]
fn an_upgrade_is_checked_where_its_neighbour_pulls_it() {
    let (mut b, id, _) = upgradable(content(&[]));
    let in_terrain = ModKind::TerrainCheck { wants_in_terrain: true, prevent_world_layer_in_monuments: false };
    edit(&mut b, DOOR, |c| add_mods(c, vec![socket_mod(in_terrain, Vec3::ZERO)]));
    upgrade(&mut b, id);
    assert_eq!(replaced(&b, id), None, "the door is not in the terrain");

    let place = |b: &Builder, prefab: u32| {
        let e = b.spawned(prefab)[0].1;
        let w = b.h.sim.world();
        (crate::entity::bounds::position(w, e).unwrap(), crate::entity::bounds::rotation_of(w, e))
    };
    let ((at, _), (frame, q)) = (place(&b, DOOR), place(&b, DOORWAY));
    set_attraction_point(&mut b, DOORWAY, rot(q.conjugate(), at - pv3(0.0, 1.5, 0.0) - frame));
    edit(&mut b, DOOR, |c| add_mods(c, vec![socket_mod(attraction(true), Vec3::ZERO)]));
    upgrade(&mut b, id);
    assert!(replaced(&b, id).is_some(), "refused");
}

#[test]
fn a_deployable_is_pulled_onto_its_neighbours_point() {
    let mut c = content(&[]);
    let library = Arc::get_mut(&mut c.physics.as_mut().unwrap().library).unwrap();
    library.insert_prefab(WORKBENCH, vec![ball(DEPLOYED, 0.2)]);
    let spawn = [0.0, h(0.0), 0.0];
    let mut b = Builder::new(Harness::with_content(|c| c.spawn_point = Some((spawn, Some(0.0))), c));
    let bench = |b: &mut Builder, x: f32| {
        let held = b.hold("workbench1");
        let m = aim(b, WORKBENCH, pv3(x, h(x), 2.0), Vec3::UP, 0.0);
        let ps = b.place(held, &m);
        pose(&snapshot(&ps, WORKBENCH).unwrap_or_else(|| panic!("no workbench: {:?}", commands(&ps))))
    };
    let (first, q) = bench(&mut b, -1.0);
    // Gotcha: 5 cm past the bench's own end, nearly in its direction: a larger turn fails its other socket mods.
    let point = pv3(1.45, h(1.45), 2.2);
    let end = pv3(0.0, 0.0, -0.2);
    set_attraction_point(&mut b, WORKBENCH, rot(q.conjugate(), point - first));
    edit(&mut b, WORKBENCH, |c| add_mods(c, vec![socket_mod(attraction(false), end)]));
    let (second, q) = bench(&mut b, 1.3);
    let gap = second + rot(q, end) - point;
    assert!(gap.length() < 1e-3, "{gap:?} apart");
}
