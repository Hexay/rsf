//! A hand-copied subset of the truth dump for tests without `out/`: the square foundation, wall
//! and floor (build 25675327), with only the sockets that carry stability between them. Checked
//! against the real dump by `tests::stability_vanilla` (ignored).
#![allow(clippy::excessive_precision, clippy::approx_constant)]

use std::sync::Arc;

use rsf_physics::vanilla::Bounds;
use rsf_physics::{Quat, Vec3, quat, v3};

use super::defs::{BlockDef, BlockDefs};
use crate::building::socket_def::{ConstructionSocketDef, Socket, SocketKind, socket_type};
use crate::truth::PrefabInfo;

pub const FOUNDATION: u32 = 72_949_757;
pub const WALL: u32 = 2_194_854_973;
pub const FLOOR: u32 = 916_411_076;

#[derive(Clone, Copy)]
enum K {
    C,
    S,
}
use K::{C, S};

#[allow(clippy::too_many_arguments)]
fn s(
    name: &str,
    k: K,
    male: bool,
    female: bool,
    monogamous: bool,
    female_no_stability: bool,
    p: [f32; 3],
    r: [f32; 4],
    sel_center: [f32; 3],
    sel_size: [f32; 3],
    kind_name: &str,
    support: f32,
) -> Socket {
    let kind = match k {
        C => SocketKind::Construction(ConstructionSocketDef {
            socket_type: socket_type::NAMES
                .iter()
                .position(|n| *n == kind_name)
                .map_or(-1, |i| i as i32),
            support,
            ..Default::default()
        }),
        S => SocketKind::Stability { support },
    };
    Socket {
        name: name.into(),
        kind,
        male,
        male_dummy: false,
        female,
        female_dummy: false,
        female_no_stability,
        monogamous,
        position: v3(p[0], p[1], p[2]),
        rotation: quat(r[0], r[1], r[2], r[3]),
        local_position: Vec3::ZERO,
        local_rotation: Quat::IDENTITY,
        select_center: v3(sel_center[0], sel_center[1], sel_center[2]),
        select_size: v3(sel_size[0], sel_size[1], sel_size[2]),
        mods: Vec::new(),
    }
}

/// What `CanConnect` and the support model read of a socket (fixture vs dump comparisons).
pub fn link_fields(s: &Socket) -> impl PartialEq + std::fmt::Debug {
    let c = s.kind.construction().map(|c| (c.socket_type, c.block_type));
    (
        (
            s.name.clone(),
            s.kind.type_tag(),
            s.male,
            s.female,
            s.monogamous,
        ),
        (s.female_no_stability, s.position, s.rotation, s.select()),
        (c, s.support()),
    )
}

#[rustfmt::skip]
fn foundation() -> Vec<Socket> {
    vec![
        s("foundation/sockets/wall-female/1", C, false, true, true, false, [0.0, 0.0, -1.5], [0.7071068, 0.0, 0.0, 0.7071068], [0.0, 0.0, -1.0], [2.0, 0.2, 2.0], "Wall", 1.0),
        s("foundation/sockets/wall-female/2", C, false, true, true, false, [-1.5, 0.0, 0.0], [0.5, 0.5, -0.5, 0.5], [0.0, 0.0, -1.0], [2.0, 0.2, 2.0], "Wall", 1.0),
        s("foundation/sockets/wall-female/3", C, false, true, true, false, [0.0, 0.0, 1.5], [1.98612355e-07, -0.7071068, 0.7071068, 1.98612355e-07], [0.0, 0.0, -1.0], [2.0, 0.2, 2.0], "Wall", 1.0),
        s("foundation/sockets/wall-female/4", C, false, true, true, false, [1.5, 0.0, 0.0], [0.5, -0.5, 0.5, 0.5], [0.0, 0.0, -1.0], [2.0, 0.2, 2.0], "Wall", 1.0),
    ]
}

#[rustfmt::skip]
fn wall() -> Vec<Socket> {
    vec![
        s("wall/sockets/wall-male", C, true, false, false, false, [0.0, 0.0, 0.0], [0.5, 0.5, -0.5, 0.5], [0.0, 0.0, 1.0], [2.0, 0.1, 2.0], "Wall", 0.7),
        s("wall/sockets/wall-female", C, false, true, true, false, [0.0, 3.0, 0.0], [0.5, 0.5, -0.5, 0.5], [0.0, 0.0, 1.0], [2.0, 0.1, 2.0], "Wall", 1.0),
        s("wall/sockets/floor-female/1", C, false, true, true, false, [0.0, 3.0, 0.0], [0.0, 0.7071068, 0.0, 0.7071068], [0.0, 0.0, -0.5], [2.0, 0.1, 1.0], "Floor", 1.0),
        s("wall/sockets/floor-female/2", C, false, true, true, false, [0.0, 3.0, 0.0], [0.0, -0.7071068, 0.0, 0.7071068], [0.0, 0.0, -0.5], [2.0, 0.1, 1.0], "Floor", 1.0),
        s("wall/sockets/floor-female/3", C, false, true, true, false, [0.0, 1.5, 0.0], [0.0, 0.7071068, 0.0, 0.7071068], [0.0, 0.0, -0.5], [2.0, 0.1, 1.0], "Floor", 1.0),
        s("wall/sockets/floor-female/4", C, false, true, true, false, [0.0, 1.5, 0.0], [0.0, -0.7071068, 0.0, 0.7071068], [0.0, 0.0, -0.5], [2.0, 0.1, 1.0], "Floor", 1.0),
        s("wall/sockets/stability/1", S, true, true, false, false, [0.0, 1.5, 1.5], [0.0, 0.0, 0.0, 1.0], [0.0, 0.0, 0.0], [0.1, 2.5, 0.1], "", 0.1),
        s("wall/sockets/stability/2", S, true, true, false, false, [0.0, 1.5, -1.5], [0.0, 1.0, 0.0, -1.62920685e-07], [0.0, 0.0, 0.0], [0.1, 2.5, 0.1], "", 0.1),
    ]
}

#[rustfmt::skip]
fn floor() -> Vec<Socket> {
    vec![
        s("floor/sockets/wall-female/1", C, false, true, true, false, [0.0, 0.0, -1.5], [0.7071068, 0.0, 0.0, 0.7071067], [0.0, 0.0, -1.0], [2.0, 0.2, 2.0], "Wall", 1.0),
        s("floor/sockets/wall-female/2", C, false, true, true, false, [-1.5, 0.0, 0.0], [0.5, 0.5, -0.5000001, 0.49999994], [0.0, 0.0, -1.0], [2.0, 0.2, 2.0], "Wall", 1.0),
        s("floor/sockets/wall-female/3", C, false, true, true, false, [0.0, 0.0, 1.5], [-1.15202326e-07, -0.7071067, 0.7071068, -1.15202312e-07], [0.0, 0.0, -1.0], [2.0, 0.2, 2.0], "Wall", 1.0),
        s("floor/sockets/wall-female/4", C, false, true, true, false, [1.5, 0.0, 0.0], [0.5, -0.5, 0.5000001, 0.49999994], [0.0, 0.0, -1.0], [2.0, 0.2, 2.0], "Wall", 1.0),
        s("floor/sockets/floor-male/1", C, true, false, false, false, [0.0, 0.0, -1.5], [0.0, 1.0, 0.0, 0.0], [0.0, -1.5, 0.75], [3.0, 3.0, 1.5], "Floor", 0.25),
        s("floor/sockets/floor-male/2", C, true, false, false, false, [0.0, 0.0, 1.5], [0.0, 0.0, 0.0, 1.0], [0.0, -1.5, 0.75], [3.0, 3.0, 1.5], "Floor", 0.25),
        s("floor/sockets/floor-male/3", C, true, false, false, false, [-1.5, 0.0, 0.0], [0.0, -0.7071068, 0.0, 0.7071067], [0.0, -1.5, 0.75], [3.0, 3.0, 1.5], "Floor", 0.25),
        s("floor/sockets/floor-male/4", C, true, false, false, false, [1.5, 0.0, 0.0], [0.0, 0.7071068, 0.0, 0.7071067], [0.0, -1.5, 0.75], [3.0, 3.0, 1.5], "Floor", 0.25),
        s("floor/sockets/floor-female/1", C, false, true, true, false, [0.0, 0.0, -1.5], [0.0, 0.0, 0.0, 1.0], [0.0, 0.0, -0.5], [2.0, 0.2, 1.0], "Floor", 1.0),
        s("floor/sockets/floor-female/2", C, false, true, true, false, [0.0, 0.0, 1.5], [0.0, 1.0, 0.0, -1.62920685e-07], [0.0, 0.0, -0.5], [2.0, 0.2, 1.0], "Floor", 1.0),
        s("floor/sockets/floor-female/3", C, false, true, true, false, [-1.5, 0.0, 0.0], [0.0, 0.7071068, 0.0, 0.7071067], [0.0, 0.0, -0.5], [2.0, 0.2, 1.0], "Floor", 1.0),
        s("floor/sockets/floor-female/4", C, false, true, true, false, [1.5, 0.0, 0.0], [0.0, -0.7071068, 0.0, 0.7071067], [0.0, 0.0, -0.5], [2.0, 0.2, 1.0], "Floor", 1.0),
    ]
}

/// The three blocks' socket data.
pub fn block_defs() -> BlockDefs {
    let mut d = BlockDefs::default();
    for (prefab_id, grounded, sockets) in [
        (FOUNDATION, true, foundation()),
        (WALL, false, wall()),
        (FLOOR, false, floor()),
    ] {
        d.insert(BlockDef {
            prefab_id,
            stability: true,
            grounded,
            sockets: Arc::new(sockets),
        });
    }
    d
}

/// Their entity prefabs: `BuildingBlock` and its bounds (components.json).
pub fn prefab_infos() -> Vec<PrefabInfo> {
    let chain = [
        "BuildingBlock",
        "StabilityEntity",
        "DecayEntity",
        "BaseCombatEntity",
        "BaseEntity",
    ];
    let info = |id: u32, name: &str, c: [f32; 3], e: [f32; 3]| PrefabInfo {
        id,
        path: format!("assets/prefabs/building core/{name}/{name}.prefab"),
        type_name: "BuildingBlock".into(),
        chain: chain.iter().map(|s| (*s).to_owned()).collect(),
        bounds: Some(Bounds {
            center: v3(c[0], c[1], c[2]),
            extents: v3(e[0], e[1], e[2]),
        }),
        ..Default::default()
    };
    vec![
        info(FOUNDATION, "foundation", [0.0, -1.4, 0.0], [1.4, 1.4, 1.4]),
        info(
            WALL,
            "wall",
            [0.0, 1.500_000_1, 0.0],
            [0.1, 1.500_000_1, 1.5],
        ),
        info(FLOOR, "floor", [0.0, 0.0, 0.0], [1.5, 0.1, 1.500_000_2]),
    ]
}
