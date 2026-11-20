//! The vector harness's view of a WaterTreatmentWaterTank's rsf-io node (its fields by vanilla
//! name, the tank and broadcast statics) and the invokers of its ServerInit, DoServerDestroy and
//! set_Pressure.

use bevy_ecs::prelude::{Entity, World};
use rsf_io::kind::Kind;
use rsf_io::tank::Tank;

use super::IoState;
use crate::probe::{V, inventory};
use crate::vector::{Cx, FromProbe, Json, Vector};

fn this(world: &mut World, v: &Vector) -> Result<Entity, String> {
    Entity::from_probe(&mut Cx::new(world, v), "this")
}

/// `WaterTreatmentWaterTank.ServerInit` over the bench's mid-ServerInit save of a fresh spawn: the
/// restore made the node; the base chain first: BaseCombatEntity's `InitializeHealth(StartHealth())`
/// (health 0), DecayEntity's `decayVariance` draw (restored, so `draw_variance`'s gate skips it).
pub fn server_init(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let e = this(world, v)?;
    let prefab = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id);
    let start = prefab.and_then(|p| world.resource::<crate::truth::Prefabs>().get(p)?.start_health).ok_or("no startHealth")?;
    crate::combat::hurt::server_init(world, e);
    crate::combat::hurt::set_health(world, e, start);
    crate::rand::unpinned_range(world, "DecayEntity.ServerInit", 0.95, 1.0);
    super::tank::server_init(world, e);
    Ok(None)
}

/// The node as DoServerDestroy left it: vanilla's destroyed entity keeps its fields, ours drops
/// the node, so post reads this.
#[derive(bevy_ecs::component::Component)]
struct Destroyed(rsf_io::node::Node);

pub(super) fn kept_node(w: &World, e: Entity) -> Option<&rsf_io::node::Node> {
    w.get::<Destroyed>(e).map(|d| &d.0)
}

/// `DoServerDestroy` on `this`: the tank's, then IOEntity's (`io::spawn::on_kill`, node dropped);
/// its record is opened here to span both.
pub fn do_server_destroy(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let e = this(world, v)?;
    let ent = world.get::<crate::entity::Networkable>(e).map(|n| n.id.0);
    let _rec = crate::probe::open("WaterTreatmentWaterTank.DoServerDestroy", true, false, || None, |s| s.ent = ent);
    super::tank::destroy(world, e);
    if let Some(kept) = super::node_id(world, e).and_then(|id| world.resource::<IoState>().io.nodes.get(&id)).cloned() {
        world.entity_mut(e).insert(Destroyed(kept));
    }
    super::spawn::on_kill(world, e);
    Ok(crate::vector::ret_json(world, None))
}

/// `set_Pressure(value)` on `this`.
pub fn set_pressure(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let e = this(world, v)?;
    let value = v.args.get("value").and_then(rsf_vectors::format::f32_of).ok_or("no value")?;
    super::tank::set_pressure(world, e, value);
    Ok(None)
}

fn tank(w: &World, e: Entity) -> Option<&Tank> {
    let node = match super::node_id(w, e) {
        Some(id) => w.resource::<IoState>().io.nodes.get(&id)?,
        None => kept_node(w, e)?,
    };
    match &node.kind {
        Kind::Tank(x) => Some(x),
        _ => None,
    }
}

fn set_tank(w: &mut World, e: Entity, f: impl FnOnce(&mut Tank)) -> Result<(), String> {
    let id = super::node_id(w, e).ok_or("no IO node")?;
    match w.resource_mut::<IoState>().io.nodes.get_mut(&id).map(|n| &mut n.kind) {
        Some(Kind::Tank(x)) => {
            f(x);
            Ok(())
        }
        _ => Err("not a tank node".into()),
    }
}

fn f32_arg(v: &Json) -> Result<f32, String> {
    rsf_vectors::format::f32_of(v).ok_or_else(|| format!("not a float: {v}"))
}

inventory::submit! {
    crate::watch::Field {
        path: "__sync_Pressure",
        read: |w, e| tank(w, e).map(|x| V::F32(x.pressure)),
        set: Some(|w, e, v| { let x = f32_arg(v)?; set_tank(w, e, |t| t.pressure = x) }),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "FlowRatePerMinute",
        read: |w, e| tank(w, e).map(|x| V::F32(x.flow_rate_per_minute)),
        set: Some(|w, e, v| { let x = f32_arg(v)?; set_tank(w, e, |t| t.flow_rate_per_minute = x) }),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "timeSinceLastPressureIncrease",
        read: |w, e| tank(w, e).map(|x| V::F32(x.last_increase)),
        set: Some(|w, e, v| { let x = f32_arg(v)?; set_tank(w, e, |t| t.last_increase = x) }),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "latestFlowRate",
        read: |w, e| tank(w, e).map(|x| V::Int(x.latest_flow_rate.into())),
        set: Some(|w, e, v| {
            let x = v.as_i64().and_then(|x| i32::try_from(x).ok()).ok_or("not an int")?;
            set_tank(w, e, |t| t.latest_flow_rate = x)
        }),
    }
}

// `broadcaster.Tank`: the tank itself once registered (every tank prefab has its broadcaster)
inventory::submit! {
    crate::watch::Field {
        path: "broadcaster.Tank",
        read: |w, e| {
            let id = super::node_id(w, e).filter(|id| super::tank::is_tank(w, *id))?;
            Some(if w.resource::<IoState>().io.world.treatment_tanks.contains(&id) { V::Id(id) } else { V::Null })
        },
        set: Some(|w, e, v| {
            let id = super::node_id(w, e).ok_or("no IO node")?;
            let tanks = &mut w.resource_mut::<IoState>().into_inner().io.world.treatment_tanks;
            tanks.retain(|&t| t != id);
            if !v.is_null() {
                tanks.push(id);
            }
            Ok(())
        }),
    }
}

macro_rules! world_static {
    ($path:literal, $field:ident) => {
        inventory::submit! {
            crate::watch::Static {
                path: $path,
                read: |w| w.get_resource::<IoState>().map_or(V::Null, |s| V::F32(s.io.world.$field)),
                set: Some(|w, v| {
                    let x = f32_arg(v)?;
                    w.get_resource_or_init::<IoState>().io.world.$field = x;
                    Ok(())
                }),
            }
        }
    };
}

world_static!("WaterTreatmentFlowRateBroadcast.WaterTreatmentBroadcastFlowRate", treatment_flow_rate);
world_static!("WaterTreatmentFlowRateBroadcast.forcedFlowRate", treatment_forced_flow_rate);
world_static!("WaterTreatmentWaterTank.maximumPressure", tank_maximum_pressure);
world_static!("WaterTreatmentWaterTank.maxFlowRatePerMinute", tank_max_flow_rate_per_minute);
world_static!("WaterTreatmentWaterTank.pressureDecayPerMinute", tank_pressure_decay_per_minute);
