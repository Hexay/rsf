//! Chandelier: its length is a sync var; the body (`ChandelierBodyRoot`, `Art/MovingPart`) and its
//! colliders follow it in time.

use bevy_ecs::prelude::*;
use rsf_physics::library::{ColliderLibrary, Part, Trs};
use rsf_physics::math::unity::normalize_on_store;
use rsf_physics::{ColliderRef, Obb, Vec3, v3};

use super::{Timer, can_build, timer};
use crate::deployable::ctx::{self, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::entity::saved::Restored;
use crate::entity::{Networkable, Transform, sync_vars};
use crate::math::cast::MonoClamp;
use crate::math::unity;
use crate::physics::Physics;
use crate::truth::field_poses::{FieldPose, FieldShape};

const MIN: f32 = 0.0;
const MAX: f32 = 5.0;
const STEP: f32 = 0.25;
const LERP_SPEED: f32 = 15.0;
const TICK_FOR: f32 = 2.5;
const SWEEP_MASK: i32 = 1_755_513_089;
const REACH: f32 = 3.0;
const ERROR: i32 = 5;
const BLOCKED: (&str, &str) = ("chandelier.blocked", "Cannot extend through solid objects");
const FX: &str = "assets/prefabs/deployable/playerioents/lights/cozypack/chandelier/effects/chandelier-adjust-height.prefab";

/// `ChandelierBodyRoot.localPosition.y`: 0 in the prefab, `-ChandelierLength` once settled.
#[derive(Component, Debug, Clone, Copy)]
pub struct ChandelierBody(f32);

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "ChandelierBodyRoot.localPosition",
        read: |w, e| w.get::<ChandelierBody>(e).map(|b| crate::vector::Leaf::to_v(&v3(0.0, b.0, 0.0), w)),
        set: Some(|w, e, v| {
            let at: Vec3 = crate::vector::Leaf::from_json(v, w)?;
            w.get_mut::<ChandelierBody>(e).ok_or("no ChandelierBody")?.0 = at.y;
            Ok(())
        }),
    }
}

fn length_layout(b: &[u8]) -> Option<Vec<std::ops::Range<usize>>> {
    (b.len() >= 4).then(|| std::iter::once(0..4).collect())
}

/// `Chandelier.ChandelierLength`, a sync var.
pub fn length(world: &World, e: Entity) -> f32 {
    sync_vars::bytes(world, e).and_then(|b| b.get(..4)?.try_into().ok()).map_or(0.0, f32::from_le_bytes)
}

/// port: Chandelier.ServerInit — the body at its length at once. `Load`'s 2.5 s of `ServerTick` start
/// from there and move nothing.
#[crate::probe::hit(vector = server_init_vector)]
pub(super) fn server_init(world: &mut World, e: Entity) {
    if !ctx::is(world, e, "Chandelier") {
        return;
    }
    if let Some(b) = world.get_mut::<Restored>(e).and_then(|r| r.into_inner().0.base_entity.as_mut())
        && b.sync_vars.as_ref().is_none_or(|v| v.len() < 4)
    {
        b.sync_vars = Some(vec![0; 4]);
    }
    world.entity_mut(e).insert(ChandelierBody(0.0));
    update_length(world, e, 1000.0);
}

fn server_init_vector(world: &mut World, v: &crate::vector::Vector) -> Result<Option<crate::vector::Json>, String> {
    use crate::vector::{Cx, FromProbe};
    let e = Entity::from_probe(&mut Cx::new(world, v), "this")?;
    crate::vector::base_init::decay_entity(world, e)?;
    server_init(world, e);
    Ok(None)
}

fn body_y(world: &World, e: Entity) -> f32 {
    world.get::<ChandelierBody>(e).map_or_else(|| 0.0 - length(world, e), |b| b.0)
}

/// port: Chandelier.UpdateChandelierLength
#[crate::probe::hit]
fn update_length(world: &mut World, e: Entity, delta_time: f32) {
    let to = 0.0 - length(world, e);
    let Some(mut body) = world.get_mut::<ChandelierBody>(e) else { return };
    let y = unity::mathx_lerp_v(v3(0.0, body.0, 0.0), v3(0.0, to, 0.0), LERP_SPEED, delta_time).y;
    if y != body.0 {
        body.0 = y;
        move_colliders(world, e);
    }
}

/// port: Chandelier.StartServerTick — its delegate that cancels the tick is [`Timer::ChandelierStop`].
#[crate::probe::hit]
fn start_server_tick(world: &mut World, e: Entity) {
    ctx::cancel(world, e, timer(Timer::ChandelierTick));
    ctx::invoke_repeating(world, e, timer(Timer::ChandelierTick), 0.0, 0.0);
    ctx::invoke(world, e, timer(Timer::ChandelierStop), TICK_FOR);
}

/// port: Chandelier.ServerTick
#[crate::probe::hit]
pub(super) fn server_tick(world: &mut World, e: Entity) {
    update_length(world, e, crate::determinism::start::delta(world));
    ctx::rearm(world, e, timer(Timer::ChandelierTick), 0.0);
}

/// port: Chandelier.SERVER_AdjustChandelierLength
#[crate::probe::hit]
pub fn adjust_length(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let (e, player) = (rpc.target, rpc.player);
    let Some(body) = body_position(world, e) else { return Ok(()) };
    if !can_build(world, player) || crate::entity::bounds::distance(world, player, body) > REACH {
        return Ok(());
    }
    let shorten = rpc.read().bool().or_kick(rpc)?;
    let now = length(world, e);
    if !shorten && now >= MAX {
        ctx::toast(world, player, ERROR, BLOCKED.0, BLOCKED.1);
        return Ok(());
    }
    if shorten && now == MIN {
        return Ok(());
    }
    match blocker(world, e, shorten) {
        Some(Some(by)) => ctx::blocked_by_entity_toast(world, player, by, BLOCKED),
        Some(None) => ctx::toast(world, player, ERROR, BLOCKED.0, BLOCKED.1),
        None => {
            let step = if shorten { -STEP } else { STEP };
            set_length(world, e, (now + step).mono_clamp(MIN, MAX));
        }
    }
    Ok(())
}

/// port: Chandelier.SetChandelierLength
#[crate::probe::hit]
fn set_length(world: &mut World, e: Entity, new: f32) {
    if new == length(world, e) {
        return;
    }
    if let Some(b) = sync_vars::bytes_mut(world, e).filter(|b| b.len() >= 4) {
        b[..4].copy_from_slice(&new.to_le_bytes());
        sync_vars::queue(world, e, 0, length_layout);
    }
    start_server_tick(world, e);
    if let Some(at) = world.get::<Transform>(e).map(|t| t.position) {
        crate::combat::effects::run_at(world, FX, at.into(), Vec3::ZERO, 0);
    }
}

/// The first collider in the way of `ReferenceBoxTrace`'s step that isn't the chandelier's own, and
/// its entity.
fn blocker(world: &World, e: Entity, shorten: bool) -> Option<Option<Entity>> {
    let obb = reference_box(world, e)?;
    let phys = world.get_resource::<Physics>()?;
    let direction = if shorten { Vec3::UP } else { -Vec3::UP };
    phys.game()
        .obb_sweep(&obb, direction, STEP, SWEEP_MASK)
        .into_iter()
        .map(|c: ColliderRef| phys.world.describe(c).and_then(|(_, owner)| crate::building::vis::entity_of(world, owner)))
        .find(|by| *by != Some(e))
}

fn field<'w>(world: &'w World, e: Entity, name: &str) -> Option<&'w FieldPose> {
    world.resource::<crate::truth::Prefabs>().field_poses.get(ctx::prefab(world, e)?.id, name)
}

/// `ChandelierBodyRoot`'s Transform chain. `Art` over it has no turn or scale: one level holds both.
fn body_chain(world: &World, e: Entity) -> Vec<unity::transform::Local> {
    let mut chain = crate::vehicle::ballista::pose::entity_chain(world, e);
    let rest = field(world, e, "ChandelierBodyRoot").map_or(Vec3::ZERO, |b| b.position);
    chain.push(unity::transform::Local {
        position: v3(rest.x, rest.y + body_y(world, e), rest.z),
        rotation: rsf_physics::Quat::IDENTITY,
        scale: Vec3::ONE,
    });
    chain
}

/// `ChandelierBodyRoot.position`
fn body_position(world: &World, e: Entity) -> Option<Vec3> {
    world.get::<Transform>(e)?;
    Some(unity::transform::transform_point(&body_chain(world, e), Vec3::ZERO))
}

/// `new OBB(ReferenceBoxTrace.transform, new Bounds(center, size))`
fn reference_box(world: &World, e: Entity) -> Option<Obb> {
    let trace = field(world, e, "ReferenceBoxTrace")?;
    let FieldShape::Box { center, size } = trace.shape else { return None };
    let rest = field(world, e, "ChandelierBodyRoot")?.position;
    let at = unity::transform::transform_point(&body_chain(world, e), trace.position - rest);
    let rotation = crate::entity::bounds::world_frame(world, e).1.mul_native(trace.rotation);
    let scale = trace.lossy_scale;
    Some(Obb { center: at + rotation.rotate(scale.mul_elem(center)), rotation, half: scale.mul_elem(size * 0.5) })
}

/// The prefab's parts with the body's where it hangs now; `None` for anything but a chandelier with
/// known field poses.
pub fn parts(world: &World, e: Entity, lib: &ColliderLibrary) -> Option<Vec<Part>> {
    let id = world.get::<Networkable>(e)?.prefab_id;
    if !world.get_resource::<crate::truth::Prefabs>()?.get(id)?.is("Chandelier") {
        return None;
    }
    let rest = field(world, e, "ChandelierBodyRoot")?.position;
    let y = body_y(world, e);
    let mut parts = lib.prefab(id).unwrap_or_default().to_vec();
    for part in &mut parts {
        // `Art`, then `MovingPart` (the cable root beside it rests elsewhere)
        if let [art, body, ..] = &mut part.chain[..]
            && art.position + body.position == rest
        {
            body.position.y = y;
        }
    }
    Some(parts)
}

/// The moved body's colliders, each in place: rebuilding them would reorder queries and the entity's
/// components.
fn move_colliders(world: &World, e: Entity) {
    let (Some(phys), Some(had)) = (world.get_resource::<Physics>(), world.get::<crate::entity::colliders::EntityColliders>(e)) else {
        return;
    };
    let (Some(parts), Some(net)) = (parts(world, e, &phys.library), world.get::<Networkable>(e)) else { return };
    let (at, rotation) = crate::entity::child_colliders::pose(world, e);
    let root = Trs { position: at, rotation: normalize_on_store(rotation), scale: crate::entity::bounds::scale_of(world, e) };
    let owner = crate::entity::colliders::owner(net.id);
    let placed = parts.iter().filter_map(|p| phys.library.place_collider(p, &root, None, owner));
    for (&h, c) in had.0.iter().zip(placed) {
        phys.world.set_dynamic_geom(h, c.geom, c.px);
    }
}
