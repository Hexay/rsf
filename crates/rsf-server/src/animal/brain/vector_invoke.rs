//! Hand vector invokers for rsf-ai's `Livestock` (`LivestockAnimal`) and `Agent`
//! (`RustNavMeshAgent`) methods: `this` is the bench brain's state with its recorded fields set by
//! the pre build (`set_owner`, the agent rows); `now` is the vector's clock.

use bevy_ecs::prelude::*;
use rsf_ai::agent::Agent;
use rsf_ai::livestock::{Convars, Livestock};

use super::super::gen2::{NO_HOST, with_gen2};
use super::super::predator_ground::GroundEnv;
use crate::probe::V;
use crate::vector::{Cx, FromValue, Json, Vector, foreign::gene_of};

pub(super) type Out = Result<Option<Json>, String>;

fn now(world: &World) -> f32 {
    world.resource::<crate::sim::SimTime>().seconds()
}

fn arg<T: FromValue>(v: &Vector, name: &str) -> Result<T, String> {
    let a = v.args.get(name).ok_or_else(|| format!("arg {name} not recorded"))?;
    T::from_value(a).ok_or_else(|| format!("arg {name}: can't decode {a}"))
}

/// Field `k` of the entity node vanilla's `this` is.
fn this_field<T: FromValue>(v: &Vector, k: &str) -> Result<T, String> {
    let n = v.pre.nodes.iter().find(|n| n.id.is_some() && n.id == v.ent).ok_or("this: no pre node")?;
    n.v.get(k).and_then(T::from_value).ok_or_else(|| format!("this.{k} not recorded"))
}

pub(super) fn ret(v: V) -> Out {
    Ok(Some(v.json()))
}

fn owner<R>(world: &mut World, v: &Vector, f: impl FnOnce(&mut Livestock, f32, &Convars) -> R) -> Result<R, String> {
    let e = Cx::new(world, v).host()?;
    let (t, cv) = (now(world), crate::livestock::convars::of(world));
    super::super::livestock::with_owner(world, e, |l| f(l, t, &cv)).ok_or_else(|| "no livestock FSM host".into())
}

fn agent<R>(world: &mut World, v: &Vector, f: impl FnOnce(&mut Agent, f32) -> R) -> Result<R, String> {
    let e = Cx::new(world, v).host()?;
    let t = now(world);
    let r = with_gen2(world, e, |_, _, p| p.agent.as_mut().map(|a| f(a, t)).ok_or_else(|| "brain has no agent (no navmesh)".to_owned()));
    r.unwrap_or_else(|| Err(NO_HOST.into()))
}

fn clear_herd_distress(w: &mut World, v: &Vector) -> Out {
    owner(w, v, |l, t, _| l.clear_herd_distress(t)).map(|()| None)
}

fn start_getting_up(w: &mut World, v: &Vector) -> Out {
    let (settle, rise) = (arg::<f32>(v, "settleDuration")?, arg::<f32>(v, "riseDuration")?);
    owner(w, v, |l, t, _| l.start_getting_up(t, settle, rise)).map(|()| None)
}

fn try_get_herd_flee_heading(w: &mut World, v: &Vector) -> Out {
    ret(V::Bool(owner(w, v, |l, t, _| l.try_get_herd_flee_heading(t).0)?))
}

fn aging_enabled(w: &mut World, v: &Vector) -> Out {
    ret(V::Bool(owner(w, v, |l, _, cv| l.aging_enabled(cv))?))
}

fn expected_fullness_ceiling(w: &mut World, v: &Vector) -> Out {
    ret(V::F32(owner(w, v, |l, _, _| l.expected_fullness_ceiling())?))
}

fn gene_scale(w: &mut World, v: &Vector) -> Out {
    let (genome, gene) = (this_field::<i32>(v, "__sync_Genes")?, gene_of(arg(v, "gene")?)?);
    ret(V::F32(rsf_ai::livestock::genome::gene_scale(genome, gene, &crate::livestock::convars::of(w))))
}

fn good_scale_for(w: &mut World, v: &Vector) -> Out {
    ret(V::F32(rsf_ai::livestock::genome::good_scale_for(gene_of(arg(v, "gene")?)?, &crate::livestock::convars::of(w))))
}

fn should_repull(w: &mut World, v: &Vector) -> Out {
    ret(V::Bool(agent(w, v, |a, t| a.should_repull(t))?))
}

/// No Unity agent, so `velocity_ns` (`GroundEnv` answers as ours' agents run).
fn desired_velocity(w: &mut World, v: &Vector) -> Out {
    ret(V::Floats(agent(w, v, |a, _| a.desired_velocity(&mut GroundEnv { physics: None, dt: 0.0 }))?.to_vec()))
}

fn adjust_current_speed(w: &mut World, v: &Vector) -> Out {
    let (stop, remaining, stopping, dt) = (arg::<bool>(v, "shouldStopAtDestination")?, arg::<f32>(v, "remainingDistance")?, arg::<f32>(v, "stoppingDistance")?, arg::<f32>(v, "dt")?);
    agent(w, v, |a, _| a.adjust_current_speed_from_desired_speed(stop, remaining, stopping, dt, &GroundEnv { physics: None, dt }))?;
    Ok(None)
}

fn zone_init_shared(w: &mut World, v: &Vector) -> Out {
    let e = Cx::new(w, v).host()?;
    crate::npc::sci2::zones::bench_init_shared(w, e).map(|()| None).ok_or_else(|| NO_HOST.into())
}

fn try_open_doors(w: &mut World, v: &Vector) -> Out {
    let can_open = agent(w, v, |a, _| a.p.can_open_doors)?;
    let e = Cx::new(w, v).host()?;
    ret(V::Bool(crate::npc::sci2::doors::try_open_doors(w, e, can_open)))
}

macro_rules! invokers {
    ($($tag:literal => $f:ident),* $(,)?) => {$(
        crate::probe::inventory::submit! {
            crate::vector::Invoker { tag: $tag, site: concat!(module_path!(), "::", stringify!($f)), params: None, by_value: false, call: $f }
        }
    )*};
}
pub(super) use invokers;

invokers! {
    "Rust.Ai.Gen2.LivestockAnimal.ClearHerdDistress" => clear_herd_distress,
    "Rust.Ai.Gen2.LivestockAnimal.StartGettingUp" => start_getting_up,
    "Rust.Ai.Gen2.LivestockAnimal.TryGetHerdFleeHeading" => try_get_herd_flee_heading,
    "Rust.Ai.Gen2.LivestockAnimal.get_AgingEnabled" => aging_enabled,
    "Rust.Ai.Gen2.LivestockAnimal.get_ExpectedFullnessCeiling" => expected_fullness_ceiling,
    "Rust.Ai.Gen2.LivestockAnimal.GeneScale" => gene_scale,
    "Rust.Ai.Gen2.LivestockAnimal.GoodScaleFor" => good_scale_for,
    "Rust.Ai.Gen2.NpcZoneComponent.InitShared" => zone_init_shared,
    "Rust.Ai.Gen2.RustNavMeshAgent.ShouldRepullSteeringCorners" => should_repull,
    "Rust.Ai.Gen2.RustNavMeshAgent.get_desiredVelocity" => desired_velocity,
    "Rust.Ai.Gen2.RustNavMeshAgent.AdjustCurrentSpeedFromDesiredSpeed" => adjust_current_speed,
    "Rust.Ai.Gen2.RustNavMeshAgent.TryOpenDoors" => try_open_doors,
}
