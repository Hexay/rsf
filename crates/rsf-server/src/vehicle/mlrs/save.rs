//! `MLRS.Save` / `MLRS.Load` (`ProtoBuf.MLRS`).

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, MLRS as ProtoMlrs};
use rsf_proto::generated::unityengine::Vector3;

use super::{Mlrs, aim};

fn proto(v: Vec3) -> Vector3 {
    Vector3 { x: v.x, y: v.y, z: v.z }
}

/// port: MLRS.Save — the targets, storages and rocket count. Gotcha: its `lastSent*` side effect
/// is taken where ours marks the entity dirty (`vehicle_fixed_update`).
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    let Some(m) = world.get::<Mlrs>(e) else { return };
    msg.mlrs = Some(Box::new(ProtoMlrs {
        target_pos: proto(m.user_target),
        cur_hit_pos: proto(m.true_hit),
        rocket_storage_id: NetworkableId(m.storage_ids.0),
        dashboard_storage_id: NetworkableId(m.storage_ids.1),
        ammo_count: m.ammo.max(0) as u32,
    }));
}

/// port: MLRS.Load (server) — the user target through `SetUserTargetHitPos`, `TrueHitPos`, the
/// rotators and gravity it implies, the storages and the rocket count; `lastSent*` as saved.
#[crate::probe::hit]
pub fn load(world: &World, e: Entity, m: &mut Mlrs) {
    let Some(p) = world.get::<crate::entity::saved::Restored>(e).and_then(|r| r.0.mlrs.as_deref()).cloned() else { return };
    let v = |p: &Vector3| v3(p.x, p.y, p.z);
    aim::set_user_target_hit_pos(world, m, v(&p.target_pos));
    m.true_hit = v(&p.cur_hit_pos);
    // Gotcha: settled on its target as in a live snapshot (every window's save, flagged or not);
    // a boot's Load aims at TrueHitPos and realigns once
    let (h, vr, g) = aim::hit_pos_to_rotation(world, e, m, m.true_target);
    m.gravity_mult = (f64::from(g) / -f64::from(aim::GRAVITY_Y)) as f32;
    aim::set_h_rotation(world, e, m, h);
    aim::set_v_rotation(m, vr);
    m.storage_ids = (p.rocket_storage_id.0, p.dashboard_storage_id.0);
    m.ammo = p.ammo_count as i32;
    m.last_sent = (m.user_target, m.true_hit);
    m.initial_load = false;
}
