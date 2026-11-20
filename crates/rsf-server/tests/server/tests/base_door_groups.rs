//! A door with collider groups (the bake's `.door` sidecar): the closed root only while neither
//! Open nor Busy, the busy root only while Busy, every other collider always.

use std::sync::Arc;

use rsf_physics::library::{BUSY_ROOT, CLOSED_ROOT, DoorGroups, DoorPose, DoorState, Part, PartBones, PartShape, Trs};
use rsf_physics::{Geom, quat, v3};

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

/// The fixture door's leaf swung 90° about y (its open pose).
fn swung() -> DoorPose {
    let (s, c) = std::f32::consts::FRAC_PI_4.sin_cos();
    let chain = vec![Trs { position: v3(0.0, 0.0, 0.0), rotation: quat(0.0, s, 0.0, c), scale: v3(1.0, 1.0, 1.0) }];
    DoorPose { part: 0, state: DoorState::Open, chain }
}

fn grouped_builder(slatted: bool) -> Builder {
    let mut c = content(&[]);
    let p = c.physics.take().unwrap();
    let mut lib = Arc::try_unwrap(p.library).ok().expect("the fixture's library has one owner");
    if slatted {
        let leaf = lib.prefab(DOOR).unwrap()[0].clone();
        lib.insert_prefab(DOOR, vec![leaf, slat()]);
        lib.set_door_groups(DOOR, DoorGroups { closed: vec![0], busy: vec![1], ..Default::default() });
        lib.set_bones(DOOR, PartBones { parts: vec![(0, LEAF_BONE), (1, SLAT_BONE)], roots: vec![(LEAF_BONE, CLOSED_ROOT), (SLAT_BONE, BUSY_ROOT)] });
    } else {
        lib.set_door_groups(DOOR, DoorGroups { poses: vec![swung()], ..Default::default() });
    }
    c.physics = Some(Physics { world: p.world, library: Arc::new(lib) });
    let spawn = [0.0, h(0.0), 0.0];
    Builder::new(Harness::with_content(|c| c.spawn_point = Some((spawn, Some(0.0))), c))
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
        crate::children::bone_id::find_bone_id(w, e, Some(rsf_physics::ColliderRef::Dynamic(h)))
    };
    assert_eq!(bone(&b), LEAF_BONE, "closed: the leaf");
    rpc(&mut b, id, RPC_OPEN_DOOR, Vec::new());
    assert_eq!(bone(&b), SLAT_BONE, "opening: the slat");
}
