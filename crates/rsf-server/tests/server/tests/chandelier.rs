//! `Chandelier.SERVER_AdjustChandelierLength`: its length is a sync var, its body follows in time,
//! what is in the way stops it.

use std::sync::Arc;
use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_net::Packet;
use rsf_physics::layers::layer;
use rsf_physics::library::{ColliderLibrary, Part, PartShape, Trs};
use rsf_physics::math::Quat;
use rsf_physics::{QueryFilter, v3};
use serde_json::{Value, json};

use super::blueprints::{Extra, Lab, content};
use super::harness::{Harness, packets};
use crate::entity::saved::Restored;
use crate::entity::sync_vars::{self, SentLog};
use crate::entity::{Networkable, Transform};
use crate::net::NetCommand;
use crate::physics::Physics;
use crate::truth::StringPool;
use crate::truth::field_poses::FieldPoses;

const CHANDELIER: u32 = 0x7200_0024;
const BLOCKER: u32 = 0x7200_0025;
const ADJUST: &str = "Chandelier.SERVER_AdjustChandelierLength";
const TOASTS: [(&str, u32); 2] = [("CLIENT_ShowBlockedByToast", 0x7100_0201), ("CLIENT_ShowToast", 0x7100_0202)];

/// `Art` 0.25 below the root, `MovingPart` at its origin, then the collider's own.
fn chain(own: f32) -> Vec<Trs> {
    let at = |y| Trs { position: v3(0.0, y, 0.0), rotation: Quat::IDENTITY, scale: v3(1.0, 1.0, 1.0) };
    vec![at(-0.25), at(0.0), at(own)]
}

fn pose(y: f32) -> Value {
    let bits = |v: f32| format!("{:08x}", v.to_bits());
    json!({"type": "Transform", "path": "t", "activeSelf": true, "localPosition": [bits(0.0), bits(y), bits(0.0)],
        "localRotation": [bits(0.0), bits(0.0), bits(0.0), bits(1.0)], "lossyScale": [bits(1.0), bits(1.0), bits(1.0)]})
}

fn lab() -> Lab {
    let prefab = |id: u32, class: &str| json!({"prefabID": id, "path": format!("assets/test/{class}.prefab"), "type": class,
        "typeChain": [class, "IOEntity", "DecayEntity", "BaseCombatEntity", "BaseEntity"], "fields": {}});
    let extra = Extra { prefabs: vec![prefab(CHANDELIER, "Chandelier"), prefab(BLOCKER, "SimpleLight")], ..Default::default() };
    let part = |layer, chain, size| Part { layer, exclude_layers: 0, chain, shape: PartShape::Box { center: v3(0.0, 0.0, 0.0), size: v3(size, 0.1, size) } };
    let mut library = ColliderLibrary::default();
    library.insert_prefab(CHANDELIER, vec![part(layer::DEPLOYED, chain(0.0), 0.1)]);
    library.insert_prefab(BLOCKER, vec![part(layer::DEPLOYED, vec![], 1.0)]);
    let mut c = content(&extra);
    c.physics = Some(Physics { library: Arc::new(library), ..Physics::empty() });
    let mut l = Lab::joined(Harness::with_content(|_| {}, c));
    let w = l.c.h.sim.world_mut();
    for (name, id) in TOASTS {
        w.resource_mut::<StringPool>().insert(name, id);
    }
    let bits = |v: f32| format!("{:08x}", v.to_bits());
    let mut sweep = pose(-0.457);
    let shape = json!({"collider": "BoxCollider", "center": [bits(0.0), bits(-0.1335), bits(0.0)], "size": [bits(0.85), bits(0.75), bits(0.82)]});
    sweep.as_object_mut().unwrap().extend(shape.as_object().unwrap().clone());
    let poses = json!({"prefabs": [{"prefabID": CHANDELIER, "fields": {"ChandelierBodyRoot": pose(-0.25), "ReferenceBoxTrace": sweep}}]});
    w.resource_mut::<crate::truth::Prefabs>().field_poses = Arc::new(FieldPoses::from_json(&poses.to_string()).unwrap());
    l
}

fn id(l: &Lab, e: Entity) -> u64 {
    l.c.h.sim.world().get::<Networkable>(e).unwrap().id.0
}

fn length(l: &Lab, e: Entity) -> f32 {
    f32::from_le_bytes(sync_vars::bytes(l.c.h.sim.world(), e).unwrap()[..4].try_into().unwrap())
}

fn adjust(l: &mut Lab, e: Entity, shorten: bool) -> Vec<NetCommand> {
    let out = l.call(e, ADJUST, vec![u8::from(shorten)]);
    l.c.h.advance(Duration::from_millis(400));
    out
}

/// The toasts in `out`: name id, args.
fn toasts(out: &[NetCommand]) -> Vec<(u32, Vec<u8>)> {
    let f = |p| match p {
        Packet::RpcMessage(r) if TOASTS.iter().any(|t| t.1 == r.name_id) => Some((r.name_id, r.args.clone())),
        _ => None,
    };
    packets(out, 1).into_iter().filter_map(f).collect()
}

/// Whether one of `e`'s colliders is `down` metres under its root.
fn body_at(l: &Lab, e: Entity, down: f32) -> bool {
    let w = l.c.h.sim.world();
    let at = w.get::<Transform>(e).unwrap().position;
    let phys = w.resource::<Physics>();
    let mut hits = Vec::new();
    phys.world.overlap_sphere(v3(at.x, at.y - down, at.z), 0.01, &QueryFilter::mask(1 << layer::DEPLOYED), &mut hits);
    hits.into_iter().any(|r| phys.world.describe(r) == Some((layer::DEPLOYED, id(l, e))))
}

#[test]
fn a_new_length_is_queued_as_a_sync_var_and_kept_in_the_record() {
    let mut l = lab();
    let e = l.spawn(CHANDELIER, 1.5);
    l.c.h.sim.world_mut().insert_resource(SentLog::default());
    // longer, longer, shorter, then shorter past the minimum twice
    for shorten in [false, false, true, true, true] {
        adjust(&mut l, e, shorten);
    }
    let world = l.c.h.sim.world();
    let sent: Vec<(u32, Vec<u8>)> = world.resource::<SentLog>().0.iter().map(|(_, m, v)| (*m, v.clone())).collect();
    let want = [0.25f32, 0.5, 0.25, 0.0].map(|v| (1, v.to_le_bytes().to_vec()));
    assert_eq!(sent, want);
    let base = world.get::<Restored>(e).unwrap().0.base_entity.as_deref().unwrap();
    assert_eq!(base.sync_vars.as_deref(), Some(&[0u8; 4][..]), "a snapshot carries it");
}

/// The box's lower edge is 0.97 m under the root: the next 0.25 m down meets what stands 1.1 m under it.
#[test]
fn an_entity_below_stops_it_and_is_named() {
    let mut l = lab();
    let e = l.spawn(CHANDELIER, 1.5);
    l.c.pos.y -= 1.1;
    let below = l.spawn(BLOCKER, 1.5);
    let out = adjust(&mut l, e, false);
    assert_eq!(length(&l, e), 0.0);
    let [(name, args)] = &toasts(&out)[..] else { panic!("one toast: {:?}", toasts(&out)) };
    assert_eq!(*name, TOASTS[0].1);
    assert_eq!(args[..8], id(&l, below).to_le_bytes());
}

#[test]
fn an_entity_the_body_already_touches_stops_it_both_ways() {
    let mut l = lab();
    let e = l.spawn(CHANDELIER, 1.5);
    adjust(&mut l, e, false);
    l.c.h.advance(Duration::from_secs(3));
    l.c.pos.y -= 1.0;
    l.spawn(BLOCKER, 1.5);
    for shorten in [false, true] {
        assert_eq!(toasts(&adjust(&mut l, e, shorten)).len(), 1, "shorten {shorten}");
        assert_eq!(length(&l, e), 0.25);
    }
}

#[test]
fn an_entity_out_of_reach_does_not_stop_it() {
    let mut l = lab();
    let e = l.spawn(CHANDELIER, 1.5);
    l.c.pos.y -= 1.4;
    l.spawn(BLOCKER, 1.5);
    assert!(toasts(&adjust(&mut l, e, false)).is_empty());
    assert_eq!(length(&l, e), 0.25);
    l.c.h.advance(Duration::from_secs(3));
    assert_eq!(toasts(&adjust(&mut l, e, false)).len(), 1, "a step nearer");
    assert_eq!(length(&l, e), 0.25);
}

#[test]
fn the_body_moves_to_its_new_length_in_time() {
    let mut l = lab();
    let e = l.spawn(CHANDELIER, 1.5);
    assert!(body_at(&l, e, 0.25));
    l.call(e, ADJUST, vec![0]);
    assert!(!body_at(&l, e, 0.5), "not at once");
    l.c.h.advance(Duration::from_secs(3));
    assert!(body_at(&l, e, 0.5) && !body_at(&l, e, 0.25));
}
