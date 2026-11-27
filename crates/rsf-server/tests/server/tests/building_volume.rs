//! `DeployVolume.Check` against the map's Prevent_Building colliders: a workbench deployed into a
//! monument's tagged volume is refused with "Cannot build this close to {monument}" (no token),
//! an untagged one with "Not enough space", and outside both it deploys.

use std::sync::Arc;

use rsf_physics::{Collider, Geom, Obb, Quat, Vec3, v3 as pv3};

use super::building::{aim, h};
use super::building_fixture::*;
use super::building_harness::*;
use super::harness::Harness;

/// A builder at the origin with Prevent_Building boxes `(center x, monument)` 1 m wide, 4 m tall.
fn builder_with_prevent(zones: &[(f32, &str)]) -> Builder {
    let mut c = content(&[]);
    let world = &mut c.physics.as_mut().unwrap().world;
    let volumes = zones
        .iter()
        .map(|&(x, name)| {
            let geom = Geom::Box(Obb {
                center: pv3(x, h(x), 0.0),
                rotation: Quat::IDENTITY,
                half: pv3(0.5, 2.0, 0.5),
            });
            (Collider { geom, layer: 29, owner: 0, px: None }, name.to_owned())
        })
        .collect();
    Arc::get_mut(world).unwrap().set_prevent_building(volumes);
    let spawn = [0.0, h(0.0), 0.0];
    Builder::new(Harness::with_content(
        |c| c.spawn_point = Some((spawn, Some(0.0))),
        c,
    ))
}

fn deploy_workbench(b: &mut Builder, x: f32) -> (bool, Vec<String>) {
    let held = b.hold("workbench1");
    let normal: Vec3 = pv3(-0.05, 1.0, 0.0).normalize_or_zero();
    let m = aim(b, WORKBENCH, pv3(x, h(x), 0.0), normal, 0.0);
    let ps = b.place(held, &m);
    (snapshot(&ps, WORKBENCH).is_some(), commands(&ps))
}

fn toast(english: &str, token: &str) -> String {
    format!("gametip.showtoast_translated \"5\" {token:?} {english:?} \"False\"")
}

#[test]
fn a_monument_prevent_building_volume_names_the_monument() {
    let mut b = builder_with_prevent(&[(3.0, "Harbor")]);
    let (spawned, cmds) = deploy_workbench(&mut b, 3.0);
    assert!(!spawned);
    assert!(
        cmds.contains(&toast("Cannot build this close to Harbor", "")),
        "{cmds:?}"
    );
    assert!(b.spawned(WORKBENCH).is_empty());
}

#[test]
fn an_untagged_prevent_building_volume_is_not_enough_space() {
    let mut b = builder_with_prevent(&[(3.0, "")]);
    let (spawned, cmds) = deploy_workbench(&mut b, 3.0);
    assert!(!spawned);
    assert!(
        cmds.contains(&toast("Not enough space", "error_notenoughspace")),
        "{cmds:?}"
    );
}

#[test]
fn an_entity_prevent_building_collider_is_not_enough_space() {
    use crate::entity::{NetId, Networkable, Transform};
    use rsf_physics::library::{Part, PartShape};
    const PORTAL: u32 = 1;
    let mut c = content(&[]);
    let sphere = Part {
        layer: 29,
        exclude_layers: 0,
        chain: Vec::new(),
        shape: PartShape::Sphere { center: pv3(0.0, 0.0, 0.0), radius: 2.0 },
    };
    let phys = c.physics.as_mut().unwrap();
    Arc::get_mut(&mut phys.library).unwrap().set_prevent(PORTAL, vec![(sphere, String::new())]);
    let mut b = Builder::new(Harness::with_content(
        |c| c.spawn_point = Some(([0.0, h(0.0), 0.0], Some(0.0))),
        c,
    ));
    let net = Networkable { id: NetId(999_999), prefab_id: PORTAL, group: None, creation_frame: 0 };
    let tf = Transform { position: crate::math::Vec3::new(3.0, h(3.0), 0.0), rotation: crate::math::Vec3::ZERO };
    b.h.sim.world_mut().spawn((net, tf));
    let (spawned, cmds) = deploy_workbench(&mut b, 3.0);
    assert!(!spawned);
    assert!(cmds.contains(&toast("Not enough space", "error_notenoughspace")), "{cmds:?}");
}

#[test]
fn outside_the_volume_the_workbench_deploys() {
    let mut b = builder_with_prevent(&[(-3.0, "Harbor")]);
    let (spawned, cmds) = deploy_workbench(&mut b, 3.0);
    assert!(spawned, "{cmds:?}");
}
