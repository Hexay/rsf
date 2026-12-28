//! BasePortal.RPC_UsePortal through its RPC: a mirrored door keeps the player's place, a dungeon portal
//! puts it on the exit point, a collapsing dungeon keeps it out.

use std::sync::Arc;
use std::time::Duration;

use bevy_ecs::prelude::Entity;
use serde_json::{Value, json};

use super::blueprints::{Extra, Lab, content};
use super::harness::Harness;
use crate::entity::Transform;
use crate::entity::saved::Restored;
use crate::events::portal;
use crate::truth::Prefabs;
use crate::truth::field_poses::FieldPoses;

const DOOR: u32 = 0x7200_0024;
const DUNGEON: u32 = 0x7200_0025;

fn prefab(id: u32, chain: &[&str], mirrored: bool) -> Value {
    json!({"prefabID": id, "path": format!("assets/test/portal{id}.prefab"), "type": chain[0], "typeChain": chain,
        "fields": {"isMirrored": mirrored, "collapsePhrase": "The portal is collapsing"}})
}

/// A transform `z` m ahead of its root.
fn ahead(z: f32) -> Value {
    json!({"type": "Transform", "path": "t", "activeSelf": true,
        "localPosition": ["00000000", "00000000", format!("{:08x}", z.to_bits())],
        "localRotation": ["00000000", "00000000", "00000000", "3f800000"], "lossyScale": ["3f800000", "3f800000", "3f800000"]})
}

/// `id`'s portal by the player, linked to a door 40 m to the right.
fn lab(id: u32) -> (Lab, Entity) {
    let prefabs = vec![
        prefab(DOOR, &["BasePortal", "BaseCombatEntity", "BaseEntity"], true),
        prefab(DUNGEON, &["HalloweenDungeon", "BasePortal", "BaseCombatEntity", "BaseEntity"], false),
    ];
    let mut l = Lab::joined(Harness::with_content(|_| {}, content(&Extra { prefabs, ..Default::default() })));
    let fields = json!({"localEntryExitPos": ahead(2.0), "relativeAnchor": ahead(3.0)});
    let poses = json!({"prefabs": [{"prefabID": DOOR, "fields": fields}, {"prefabID": DUNGEON, "fields": fields}]});
    l.c.h.sim.world_mut().resource_mut::<Prefabs>().field_poses = Arc::new(FieldPoses::from_json(&poses.to_string()).unwrap());
    let (e, far) = (l.spawn(id, 1.5), l.spawn_at(DOOR, 40.0, 1.5));
    let w = l.c.h.sim.world_mut();
    for p in [e, far] {
        if w.get::<Restored>(p).is_none() {
            w.entity_mut(p).insert(Restored(Default::default()));
        }
    }
    portal::link(w, e, far);
    (l, e)
}

/// How far the player moved by using `e`.
fn moved(l: &mut Lab, e: Entity) -> [f32; 2] {
    let at = |l: &Lab| l.c.h.sim.world().get::<Transform>(l.player).unwrap().position;
    let from = at(l);
    l.call(e, "BasePortal.RPC_UsePortal", vec![]);
    l.c.h.advance(Duration::from_millis(50));
    let to = at(l);
    [to.x - from.x, to.z - from.z]
}

fn near(a: [f32; 2], b: [f32; 2]) {
    assert!((a[0] - b[0]).abs() < 0.01 && (a[1] - b[1]).abs() < 0.01, "{a:?}, want {b:?}");
}

#[test]
fn a_mirrored_door_keeps_the_place_relative_to_the_anchor() {
    let (mut l, e) = lab(DOOR);
    near(moved(&mut l, e), [40.0, 3.0]);
}

#[test]
fn a_dungeon_portal_leads_to_the_exit_point_and_starts_its_clock() {
    let (mut l, e) = lab(DUNGEON);
    near(moved(&mut l, e), [40.0, 3.5]);
    assert_eq!(portal::seconds_used(l.c.h.sim.world(), e), 1.0);
}

#[test]
fn a_dungeon_collapses_by_the_lifetime_convar() {
    const VARS: &str = r#"[{"fullName":"halloweendungeon.lifetime","current":"1000","type":"Single","flags":["ServerAdmin"],"variable":true}]"#;
    let (mut l, e) = lab(DUNGEON);
    let w = l.c.h.sim.world_mut();
    w.insert_resource(crate::conn::convars::ConsoleVars::from_json(VARS).unwrap());
    portal::set_io(w, e, |io| io.generic_float1 = 500.0);
    near(moved(&mut l, e), [40.0, 3.5]);
}

#[test]
fn a_collapsing_dungeon_keeps_the_player_out() {
    let (mut l, e) = lab(DUNGEON);
    portal::set_io(l.c.h.sim.world_mut(), e, |io| io.generic_float1 = 500.0);
    near(moved(&mut l, e), [0.0, 0.0]);
}
