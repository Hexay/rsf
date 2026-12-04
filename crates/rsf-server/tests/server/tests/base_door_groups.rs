//! A door with collider groups (the bake's `.door` sidecar): the closed root only while neither
//! Open nor Busy, the busy root only while Busy, every other collider always.

use std::sync::Arc;

use rsf_physics::library::{BUSY_ROOT, CLOSED_ROOT, ColliderLibrary, DoorGroups, DoorPose, DoorState, DoorSweep, DoorSweeps, Part, PartBones, PartShape, TargetPoses, Trs};
use rsf_physics::{Geom, QueryFilter, quat, v3};

use super::base_harness::*;
use super::building::{foundation, h, id_of};
use super::building_fixture::{DOOR, content};
use super::building_harness::Builder;
use super::harness::Harness;
use super::privilege::entity;
use crate::base::door::{RPC_CLOSE_DOOR, RPC_OPEN_DOOR};
use crate::base::flags::{BUSY, OPEN};
use crate::entity::colliders::EntityColliders;
use crate::physics::Physics;

const LEAF_BONE: u32 = 0x7100_0101;
const SLAT_BONE: u32 = 0x7100_0102;

/// The busy root's slat: 0.2 m tall, told apart from the fixture's 2.2 m leaf (the closed root).
fn slat() -> Part {
    Part { layer: 21, exclude_layers: 0, chain: Vec::new(), shape: PartShape::Box { center: v3(0.0, 0.1, 0.0), size: v3(0.1, 0.2, 1.2) } }
}

/// The fixture door's leaf swung 90° about y on a hinge at its z = +0.6 edge (its open pose),
/// clear of the doorway's opening.
fn swung() -> DoorPose {
    let (s, c) = std::f32::consts::FRAC_PI_4.sin_cos();
    let chain = vec![Trs { position: v3(-0.6, 0.0, 0.6), rotation: quat(0.0, s, 0.0, c), scale: v3(1.0, 1.0, 1.0) }];
    DoorPose { part: 0, state: DoorState::Open, chain }
}

/// A builder on the fixture content with its collider library edited by `edit`.
fn builder_with(edit: impl FnOnce(&mut ColliderLibrary)) -> Builder {
    let mut c = content(&[]);
    let p = c.physics.take().unwrap();
    let mut lib = Arc::try_unwrap(p.library).ok().expect("the fixture's library has one owner");
    edit(&mut lib);
    c.physics = Some(Physics { world: p.world, library: Arc::new(lib), world_models: p.world_models });
    let spawn = [0.0, h(0.0), 0.0];
    Builder::new(Harness::with_content(|c| c.spawn_point = Some((spawn, Some(0.0))), c))
}

fn grouped_builder(slatted: bool) -> Builder {
    builder_with(|lib| {
        if slatted {
            let leaf = lib.prefab(DOOR).unwrap()[0].clone();
            lib.insert_prefab(DOOR, vec![leaf, slat()]);
            lib.set_door_groups(DOOR, DoorGroups { closed: vec![0], busy: vec![1], ..Default::default() });
            lib.set_bones(DOOR, PartBones { parts: vec![(0, LEAF_BONE), (1, SLAT_BONE)], roots: vec![(LEAF_BONE, CLOSED_ROOT), (SLAT_BONE, BUSY_ROOT)] });
        } else {
            lib.set_door_groups(DOOR, DoorGroups { poses: vec![swung()], ..Default::default() });
        }
    })
}

/// The heights (box size y, rounded to 0.1 m) of the door's colliders.
fn heights(b: &Builder, id: u64) -> Vec<i32> {
    let w = b.h.sim.world();
    let phys = w.resource::<Physics>();
    let Some(cs) = w.get::<EntityColliders>(entity(b, id).unwrap()) else { return Vec::new() };
    cs.0.iter()
        .filter_map(|&h| match phys.world.dynamic(h)?.geom {
            Geom::Box(o) => Some((o.half.y * 20.0).round() as i32),
            _ => None,
        })
        .collect()
}

/// A builder with the fixture door hung and the player stood outside it: (builder, door id).
fn hung(slatted: bool) -> (Builder, u64) {
    let mut b = grouped_builder(slatted);
    b.give_main("wood", 85);
    let f = foundation(&mut b);
    let (d, out) = door(&mut b, &f);
    stand(&mut b, 1, out);
    (b, id_of(&d))
}

/// The door's box colliders' world rotations.
fn rotations(b: &Builder, id: u64) -> Vec<rsf_physics::Quat> {
    let w = b.h.sim.world();
    let phys = w.resource::<Physics>();
    let Some(cs) = w.get::<EntityColliders>(entity(b, id).unwrap()) else { return Vec::new() };
    cs.0.iter().filter_map(|&h| match phys.world.dynamic(h)?.geom { Geom::Box(o) => Some(o.rotation), _ => None }).collect()
}

/// The closed leaf's box (centre, thin axis), the line a shot through the doorway takes.
fn doorway_line(b: &Builder, id: u64) -> (rsf_physics::Vec3, rsf_physics::Vec3) {
    let w = b.h.sim.world();
    let phys = w.resource::<Physics>();
    let cs = w.get::<EntityColliders>(entity(b, id).unwrap()).expect("the door's colliders");
    let o = cs.0.iter().find_map(|&h| match phys.world.dynamic(h)?.geom { Geom::Box(o) => Some(o), _ => None }).expect("the leaf");
    (o.center, o.rotation.rotate(v3(1.0, 0.0, 0.0)))
}

/// What a deployed-layer ray along `line` from 2 m before the leaf hits first.
fn shoot(b: &Builder, (at, dir): (rsf_physics::Vec3, rsf_physics::Vec3)) -> Option<u64> {
    let phys = b.h.sim.world().resource::<Physics>();
    phys.world.raycast(at - dir * 2.0, dir, 4.0, &QueryFilter::mask(1 << 21)).map(|h| h.owner)
}

#[test]
fn a_shot_through_the_doorway_hits_the_shut_leaf_and_passes_the_open_one() {
    let (mut b, id) = hung(false);
    let line = doorway_line(&b, id);
    assert_eq!(shoot(&b, line), Some(id), "shut: the leaf");
    rpc(&mut b, id, RPC_OPEN_DOOR, Vec::new());
    advance(&mut b, 1300);
    assert_eq!(world_flags(&b, id) & (OPEN | BUSY), OPEN);
    assert_eq!(shoot(&b, line), None, "open: the leaf swung aside");
    rpc(&mut b, id, RPC_CLOSE_DOOR, Vec::new());
    advance(&mut b, 1300);
    assert_eq!(shoot(&b, line), Some(id), "shut again");
}

#[test]
fn a_door_restored_open_keeps_its_load_pose_until_it_animates() {
    let (mut b, id) = hung(false);
    let closed = rotations(&b, id);
    rpc(&mut b, id, RPC_OPEN_DOOR, Vec::new());
    advance(&mut b, 1300);
    let e = entity(&b, id).unwrap();
    // as a save load: Open restored, no LoadedFirst/Cached pose in the fixture → the rest chain
    crate::base::door_colliders::server_init(b.h.sim.world_mut(), e, true);
    assert_eq!(rotations(&b, id), closed, "restored open: the load pose");
    rpc(&mut b, id, RPC_CLOSE_DOOR, Vec::new());
    advance(&mut b, 1300);
    rpc(&mut b, id, RPC_OPEN_DOOR, Vec::new());
    advance(&mut b, 1300);
    assert_ne!(rotations(&b, id), closed, "opened live: swung");
}

#[test]
fn a_posed_leaf_stays_solid_swung_open_and_swings_back() {
    let (mut b, id) = hung(false);
    let closed = rotations(&b, id);
    assert_eq!(closed.len(), 1, "closed: the leaf");
    rpc(&mut b, id, RPC_OPEN_DOOR, Vec::new());
    advance(&mut b, 1300);
    assert_eq!(world_flags(&b, id) & (OPEN | BUSY), OPEN);
    let open = rotations(&b, id);
    assert_eq!(open.len(), 1, "open: the leaf is still there");
    let dot = (closed[0].x * open[0].x + closed[0].y * open[0].y + closed[0].z * open[0].z + closed[0].w * open[0].w).abs();
    assert!((dot - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-3, "open: swung 90°, dot {dot}");
    rpc(&mut b, id, RPC_CLOSE_DOOR, Vec::new());
    advance(&mut b, 1300);
    assert_eq!(rotations(&b, id), closed, "closed again: the baked pose");
}

#[test]
fn a_grouped_door_swaps_its_closed_leaf_for_its_busy_slat_while_it_swings() {
    let (mut b, id) = hung(true);
    assert_eq!(heights(&b, id), vec![22], "closed: the leaf");

    rpc(&mut b, id, RPC_OPEN_DOOR, Vec::new());
    assert_eq!(world_flags(&b, id) & (OPEN | BUSY), OPEN | BUSY);
    assert_eq!(heights(&b, id), vec![2], "opening: the slat");
    advance(&mut b, 1300);
    assert_eq!(world_flags(&b, id) & (OPEN | BUSY), OPEN);
    assert_eq!(heights(&b, id), Vec::<i32>::new(), "open: neither");

    rpc(&mut b, id, RPC_CLOSE_DOOR, Vec::new());
    assert_eq!(heights(&b, id), vec![2], "closing: the slat");
    advance(&mut b, 600);
    assert_eq!(world_flags(&b, id) & (OPEN | BUSY), 0);
    assert_eq!(heights(&b, id), vec![22], "closed again");
}

/// FindBoneID: the hit collider's part's bone (`.bone` sidecar), the leaf's shut, the slat's busy.
#[test]
fn a_hit_collider_names_its_bone() {
    let (mut b, id) = hung(true);
    let bone = |b: &Builder| {
        let w = b.h.sim.world();
        let e = entity(b, id).unwrap();
        let h = w.get::<EntityColliders>(e).unwrap().0[0];
        let c = crate::children::bone_id::HitCollider::of(w, rsf_physics::ColliderRef::Dynamic(h));
        crate::children::bone_id::find_bone_id(w, e, c)
    };
    assert_eq!(bone(&b), LEAF_BONE, "closed: the leaf");
    rpc(&mut b, id, RPC_OPEN_DOOR, Vec::new());
    assert_eq!(bone(&b), SLAT_BONE, "opening: the slat");
}

/// The leaf's bone sits where the animator left the leaf: its rest pose shut, the open chain open.
#[test]
fn a_leaf_bone_follows_the_open_pose() {
    let mut b = builder_with(|lib| {
        lib.set_door_groups(DOOR, DoorGroups { poses: vec![swung()], ..Default::default() });
        lib.set_bones(DOOR, PartBones { parts: vec![(0, LEAF_BONE)], roots: vec![] });
    });
    b.give_main("wood", 85);
    let f = foundation(&mut b);
    let (d, out) = door(&mut b, &f);
    stand(&mut b, 1, out);
    let id = id_of(&d);
    let e = entity(&b, id).unwrap();
    let pose = |b: &mut Builder| crate::children::parenting::bone_pose(b.h.sim.world_mut(), e, LEAF_BONE).1;
    assert_eq!(pose(&mut b).pos, v3(0.0, 0.0, 0.0), "shut: no truth bones, the root");
    rpc(&mut b, id, RPC_OPEN_DOOR, Vec::new());
    advance(&mut b, 1300);
    let open = pose(&mut b);
    assert_eq!(open.pos, v3(-0.6, 0.0, 0.6), "open: the swung chain");
    assert_eq!(open.rot, swung().chain[0].rotation);
}

/// While Busy the leaf sweeps (`.dswp` samples, every frame), then rests at the open pose.
#[test]
fn a_swinging_leaf_is_part_way_while_busy() {
    let mut b = builder_with(|lib| {
        lib.set_door_groups(DOOR, DoorGroups { poses: vec![swung()], ..Default::default() });
        // the fixture leaf's baked chain is empty (identity): the sweep's start, one level like swung()'s
        let rest = vec![Trs { position: v3(0.0, 0.0, 0.0), rotation: rsf_physics::Quat::IDENTITY, scale: v3(1.0, 1.0, 1.0) }];
        lib.set_door_sweeps(DOOR, DoorSweeps { dt: 1.0, sweeps: vec![DoorSweep { to: DoorState::Open, part: 0, chains: vec![rest, swung().chain] }] });
    });
    b.give_main("wood", 85);
    let f = foundation(&mut b);
    let (d, out) = door(&mut b, &f);
    stand(&mut b, 1, out);
    let id = id_of(&d);
    let closed = rotations(&b, id);
    let dot = |a: rsf_physics::Quat, b: rsf_physics::Quat| (a.x * b.x + a.y * b.y + a.z * b.z + a.w * b.w).abs();
    rpc(&mut b, id, RPC_OPEN_DOOR, Vec::new());
    advance(&mut b, 300);
    assert_eq!(world_flags(&b, id) & BUSY, BUSY);
    let mid = dot(closed[0], rotations(&b, id)[0]);
    assert!(mid < 0.9999 && mid > std::f32::consts::FRAC_1_SQRT_2 + 1e-3, "busy: part way, dot {mid}");
    advance(&mut b, 1300);
    assert_eq!(world_flags(&b, id) & (OPEN | BUSY), OPEN);
    let open = dot(closed[0], rotations(&b, id)[0]);
    assert!((open - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-3, "open: the end pose, dot {open}");
}

/// ReactiveTarget.OnFlagsChanged on the fixture door's prefab given `.targ` poses: the knocked
/// chain while On is unset, the upright (baked) one once On is set, knocked again when cleared.
#[test]
fn a_target_posed_part_follows_its_on_flag() {
    let mut b = builder_with(|lib| lib.set_target_poses(DOOR, TargetPoses { upright: vec![], knocked: vec![(0, swung().chain)] }));
    b.give_main("wood", 85);
    let f = foundation(&mut b);
    let (d, out) = door(&mut b, &f);
    stand(&mut b, 1, out);
    let id = id_of(&d);
    let e = entity(&b, id).unwrap();
    let knocked = rotations(&b, id);
    assert_eq!(knocked.len(), 1);
    crate::base::flags::set_local(b.h.sim.world_mut(), e, crate::base::flags::ON, true);
    let upright = rotations(&b, id);
    let dot = (knocked[0].x * upright[0].x + knocked[0].y * upright[0].y + knocked[0].z * upright[0].z + knocked[0].w * upright[0].w).abs();
    assert!((dot - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-3, "on: upright, 90° from knocked, dot {dot}");
    crate::base::flags::set_local(b.h.sim.world_mut(), e, crate::base::flags::ON, false);
    assert_eq!(rotations(&b, id), knocked, "off: knocked again");
}
