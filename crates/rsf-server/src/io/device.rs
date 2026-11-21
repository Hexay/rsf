//! The host side of rsf-io's `device` classes: engine state mirrored into the nodes each frame
//! (fuel slot, a furnace IO's parent oven, SAM ammo), their host requests, seismic `Notify`.

use bevy_ecs::prelude::*;
use rsf_io::device::{Device, cable, fuel, media, sam, sensors};
use rsf_io::kind::Kind;

use super::{IoState, node_id, with_io};
use crate::deployable::ctx;
use crate::loot::LootInventory;

enum Mirror {
    Fuel(i32),
    Parent(Option<bool>),
    Ammo(Option<i32>),
    Call(bool),
}

/// `Telephone.CallState` Ringing (2) / InProcess (3).
fn in_call(world: &World, e: Entity) -> bool {
    world.get::<crate::deployable::media::phone::Phone>(e).is_some_and(|p| matches!(p.state, 2 | 3))
}

/// port: SamSite.LoadAmmo — the first `ammoType` stack with ammo in the inventory.
#[crate::probe::hit]
pub fn sam_ammo(world: &World, e: Entity) -> Option<i32> {
    let name = ctx::prefab(world, e)?.io.as_ref()?.get("ammoType")?.as_str()?.strip_prefix("item:")?.to_owned();
    let itemid = world.resource::<crate::truth::ItemDefinitions>().by_name(&name)?.itemid;
    let inv = world.get::<LootInventory>(e)?;
    inv.0.items.iter().find(|i| i.itemid == itemid && i.amount > 0).map(|i| i.amount)
}

/// Every device node's engine state into the graph (FuelGenerator.GetFuelAmount, the parent
/// oven's `IsOn`, SamSite's `ammoItem`).
pub fn poll(world: &mut World) {
    let list: Vec<(u64, Entity, u8)> = {
        let s = world.resource::<IoState>();
        let tag = |k: &Kind| match k {
            Kind::Device(Device::FuelGenerator(_)) => Some(0),
            Kind::Device(Device::FurnaceIo { .. }) => Some(1),
            Kind::Device(Device::SamSite(_)) => Some(2),
            Kind::Device(Device::Telephone { .. }) => Some(3),
            _ => None,
        };
        s.io.nodes.of(|k| matches!(k, Kind::Device(_))).filter_map(|n| tag(&n.kind).and_then(|t| Some((n.id, *s.ents.get(&n.id)?, t)))).collect()
    };
    for (id, e, tag) in list {
        let m = match tag {
            0 => Mirror::Fuel(super::fog::fuel_amount(world, e)),
            1 => Mirror::Parent(crate::children::parent_of(world, e).map(|p| ctx::has(world, p, crate::base::flags::ON))),
            2 => Mirror::Ammo(sam_ammo(world, e)),
            _ => Mirror::Call(in_call(world, e)),
        };
        let io = &mut world.resource_mut::<IoState>().io;
        match m {
            Mirror::Fuel(a) => fuel::set_fuel(io, id, a),
            Mirror::Parent(on) => cable::set_furnace_parent(io, id, on),
            Mirror::Ammo(a) => sam::set_ammo(io, id, a),
            Mirror::Call(on) => media::set_in_call(io, id, on),
        }
    }
}

/// A device's host request; false when `method` is none of theirs.
pub fn host_invoke(world: &mut World, e: Entity, id: u64, method: &str) -> bool {
    match method {
        fuel::USE_FUEL => {
            let n = fuel::take_used(&mut world.resource_mut::<IoState>().io, id);
            super::fog::use_slot0(world, e, n);
            let a = super::fog::fuel_amount(world, e);
            fuel::set_fuel(&mut world.resource_mut::<IoState>().io, id, a);
        }
        cable::OVEN_START | cable::OVEN_STOP => {
            if let Some(oven) = crate::children::parent_of(world, e) {
                if method == cable::OVEN_START {
                    crate::base::oven::start_cooking(world, oven);
                } else {
                    crate::base::oven::stop_cooking(world, oven);
                }
            }
        }
        cable::RUN_COMMAND => super::command_block::run(world, e),
        media::BOX_PLAY | media::BOX_STOP => crate::deployable::media::sound::condition_clock(world, e, method == media::BOX_PLAY),
        _ => return false,
    }
    true
}

/// port: FuelGenerator.RPC_EngineSwitch → SetGeneratorState, with the slot as it is now.
#[crate::probe::hit]
pub fn engine_switch(world: &mut World, e: Entity, on: bool) {
    let Some(id) = node_id(world, e) else { return };
    let a = super::fog::fuel_amount(world, e);
    with_io(world, |io| {
        fuel::set_fuel(io, id, a);
        fuel::set_generator_state(io, id, on);
    });
}

/// port: ReactiveTarget.OnAttacked → OnHitShared (before `BaseCombatEntity.OnAttacked`): a hit
/// on the target or bullseye bone (an AutoTurret's bullet or arrow, `HitBone` 0: on their
/// colliders) takes knockdown health (a turret's undoing its gun's `turretDamageScale`; bullseye
/// ×2 and its effect); at 0 the knockdown effect, else `HitEffect` to the group; then
/// `Hurt(1, Suicide)` unprotected.
#[crate::probe::hit]
pub fn reactive_on_attacked(world: &mut World, e: Entity, info: &crate::combat::hit::HitInfo) {
    let Some(id) = node_id(world, e).filter(|&id| matches!(world.resource::<IoState>().io.n(id).kind, Kind::Device(Device::Reactive(_)))) else { return };
    if rsf_io::device::reactive::is_lowered(&world.resource::<IoState>().io, id) {
        return;
    }
    let Some(f) = ctx::prefab(world, e).and_then(|p| p.io.clone()) else { return };
    let field = |k: &str| f.get(k).and_then(|v| v.as_str()).unwrap_or("").to_owned();
    let pool = world.resource::<crate::truth::StringPool>();
    let (main, eye) = (pool.get(&field("mainBoneCollider")), pool.get(&field("bullseyeBoneCollider")));
    let (mut on_main, mut bullseye) = (info.hit_bone == main, info.hit_bone == eye);
    let turret = info.initiator.is_some_and(|i| ctx::is(world, i, "AutoTurret"));
    let shot = info.damage_types.has(crate::combat::damage::BULLET) || info.damage_types.has(crate::combat::damage::ARROW);
    if info.hit_bone == 0 && turret && shot {
        let at = info.hit_position_world;
        on_main = crate::deployable::electric::target_hit::is_hit_on_collider(world, e, at, &field("mainBoneCollider"));
        bullseye = crate::deployable::electric::target_hit::is_hit_on_collider(world, e, at, &field("bullseyeBoneCollider"));
    }
    if !on_main && !bullseye {
        return;
    }
    let mut damage = info.damage_types.total();
    let scale = info.weapon.filter(|_| turret).and_then(|w| crate::guns::magazine::weapon_fields(world, w)).map(|g| g.turret_damage_scale);
    if let Some(s) = scale.filter(|&s| s > 0.0) {
        damage /= s;
    }
    let zero = rsf_physics::v3(0.0, 0.0, 0.0);
    if bullseye {
        damage *= 2.0;
        crate::combat::effects::run_on(world, &field("bullseyeEffect"), e, eye, zero, zero, 0, 0);
    }
    match with_io(world, |io| rsf_io::device::reactive::on_hit(io, id, damage)) {
        rsf_io::device::reactive::Hit::Ignored => return,
        rsf_io::device::reactive::Hit::KnockedDown => crate::combat::effects::run_on(world, &field("knockdownEffect"), e, eye, zero, zero, 0, 0),
        rsf_io::device::reactive::Hit::Damaged => {
            let by = info.initiator.map_or(0, |i| ctx::net_id(world, i));
            ctx::rpc_group(world, e, "HitEffect", ctx::Args::new().u64(by));
        }
    }
    crate::combat::hurt_call::hurt_amount(world, e, 1.0, crate::combat::damage::SUICIDE, info.initiator, false);
}

/// port: SeismicSensor.Notify
#[crate::probe::hit]
pub fn seismic_notify(world: &mut World, pos: [f32; 3], value: i32) {
    if value == 0 || world.get_resource::<IoState>().is_none() {
        return;
    }
    with_io(world, |io| sensors::notify(io, pos, value));
}
