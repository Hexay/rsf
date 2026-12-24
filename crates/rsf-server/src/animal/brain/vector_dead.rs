//! `State_Dead.OnStateEnter` on the bench: the animal's own state body runs in its own host with the
//! recorded agent and payload, and its outputs report as vanilla's direct callees: the montage's
//! hash (`GetAnimHash`), the `Invoke`'s delay, and a corpse dropped at once (`StartRagdoll`).

use bevy_ecs::prelude::*;
use rsf_ai::agent::Agent;
use rsf_ai::fsm::{Host as _, Status};

use super::super::host::{Host, pose_of};
use super::super::livestock::vector as livestock;
use super::super::predator::Payload;
use super::super::{Ai, Brain, Excl, Graph, Parts, livestock_vector, predator_tick, tick};
use super::invoke::{Out, invokers, ret};
use crate::combat::hit::HitInfo;
use crate::entity::{Networkable, Transform};
use crate::probe::{self, Site, V};
use crate::truth::Prefabs;
use crate::vector::{Cx, FromValue, Vector, hit_arg};
use crate::world::layers::TerrainLayers;

const ON_STATE_ENTER: &str = "Rust.Ai.Gen2.State_Dead.OnStateEnter";
const GET_ANIM_HASH:&str = "Rust.Ai.Gen2.RootMotionPlayer+PlayServerState.GetAnimHash";
const INVOKE: &str = "FacepunchBehaviour.Invoke";
const START_RAGDOLL: &str = "Rust.Ai.Gen2.State_Dead.StartRagdoll";
const PLAY_MONTAGE: &str = "CL_PlayMontageDelayed";
/// `RustNavMeshAgent.Speeds.Run`, the index of `runSpeed` in the agent's speeds.
const RUN: usize = 3;

/// What the state's enter left to land.
pub struct Entered {
    pub status: Status,
    pub sends: Vec<(&'static str, Vec<u8>)>,
    /// `Invoke`'s delay.
    pub wait: Option<f32>,
    /// The corpse (or `Kill`) at once.
    pub now: bool,
}

/// The agent as vanilla's State_Dead read it.
pub struct Recorded {
    desired: f32,
    run: f32,
    can_swim: bool,
}

impl Recorded {
    fn of(v: &Vector) -> Result<Self, String> {
        let n = v.pre.nodes.iter().find(|n| n.ty == "State_Dead").ok_or("no State_Dead node")?;
        fn get<T: FromValue>(n: &rsf_vectors::format::Node, k: &str) -> Result<T, String> {
            n.v.get(k).and_then(T::from_value).ok_or_else(|| format!("State_Dead.{k} not recorded"))
        }
        Ok(Self { desired: get(n, "Agent._desiredSpeed")?, run: get(n, "Agent.runSpeed")?, can_swim: get(n, "Agent.canSwim")? })
    }

    pub(in crate::animal::brain) fn onto(&self, parts: &mut Parts, hit: Option<&HitInfo>) -> Result<(), String> {
        let a: &mut Agent = parts.agent.as_mut().ok_or("brain has no agent (no navmesh)")?;
        a.desired = self.desired;
        a.p.speeds[RUN] = self.run;
        a.p.can_swim = self.can_swim;
        parts.death_hit = hit.map(|i| {
            let n = i.attack_normal();
            [n.x, n.y, n.z]
        });
        Ok(())
    }
}

/// The payload's hit without its entities: they join no pre graph, and `enter` reads none.
fn payload_hit(cx: &Cx) -> Result<Option<HitInfo>, String> {
    let mut hit = cx.arg("payload")?.get("hitInfo").cloned().ok_or("arg payload: no hitInfo")?;
    if let Some(o) = hit.as_object_mut() {
        for k in ["Initiator", "Weapon", "HitEntity"] {
            o.insert(k.to_owned(), serde_json::Value::Null);
        }
    }
    hit_arg::decode_opt(cx, "payload.hitInfo", &hit)
}

fn on_state_enter(world: &mut World, v: &Vector) -> Out {
    let (e, hit) = {
        let cx = Cx::new(world, v);
        (cx.host()?, payload_hit(&cx)?)
    };
    let agent = Recorded::of(v)?;
    let status = match livestock_vector::hosts(world, e) {
        true => livestock::enter_dead(world, e, &agent, hit.as_ref(), report)?,
        false => enter_brain(world, e, &agent, hit.as_ref())?,
    };
    ret(V::Int(i64::from(status.0)))
}

/// `o` as vanilla's direct callees, in its order.
fn report(world: &World, e: Entity, o: &Entered) {
    let id = world.get::<Networkable>(e).map(|n| n.id.0);
    let _rec = traced(ON_STATE_ENTER, |s| s.ent = id);
    for (_, args) in o.sends.iter().filter(|(n, _)| *n == PLAY_MONTAGE) {
        let hash = args.first_chunk::<4>().map_or(0, |b| i32::from_le_bytes(*b));
        probe::ret(traced(GET_ANIM_HASH, |_| ()), V::Int(i64::from(hash)));
    }
    if let Some(t) = o.wait {
        drop(traced(INVOKE, |s| (s.ent, s.v) = (id, vec![("time", t.into())])));
    }
    // without a corpse vanilla's OnStateEnter calls Kill itself
    let corpse = world.get::<Networkable>(e).is_some_and(|n| world.resource::<Prefabs>().corpses.get(&n.prefab_id).is_some_and(Option::is_some));
    if o.now && corpse {
        drop(traced(START_RAGDOLL, |s| s.ent = id));
    }
}

/// `tag` in the bench's trace: a direct callee only inside a record of the vector's own fn.
pub(in crate::animal::brain) fn traced(tag: &str, site: impl FnOnce(&mut Site)) -> Option<probe::Call> {
    probe::open(tag, true, false, || None, site)
}

/// The `Dead` state of `e`'s animal or predator graph entered, its writes landed as a tick's.
fn enter_brain(world: &mut World, e: Entity, agent: &Recorded, hit: Option<&HitInfo>) -> Result<Status, String> {
    let mut brain = world.entity_mut(e).take::<Brain>().ok_or(super::NO_HOST)?;
    let mut parts = brain.parts.take().ok_or("the brain's parts are lent")?.into_inner();
    agent.onto(&mut parts, hit)?;
    let tf = world.get::<Transform>(e).cloned().ok_or("no transform")?;
    let mut ai = world.remove_resource::<Ai>().ok_or("no rsf.ai")?;
    let mut layers = world.remove_resource::<TerrainLayers>();
    let pose = pose_of(&parts, &tf);
    let mut h = Host::lend(world, e, &mut ai, &mut layers, parts, pose, None);
    let dead = brain.handles.dead;
    let status;
    match &mut brain.fsm {
        Graph::Animal(fsm) => {
            let s = &mut fsm.states[dead.0 as usize];
            status = h.enter(&s.name.clone(), &mut s.data, &());
        }
        Graph::Predator(g) => {
            let (name, mut kind) = {
                let s = &g.fsm.states[dead.0 as usize];
                (s.name.clone(), s.data.clone())
            };
            let mut p = predator_tick::lend(world, e, &ai, g, h);
            status = p.enter(&name, &mut kind, &Payload::default());
            h = predator_tick::give_back(p, g).0;
        }
    }
    let wait = h.parts.ragdoll_at.map(|at| (at - h.now) as f32);
    let (parts, left) = tick::give_back(world, &mut ai, &mut layers, h);
    brain.parts = Some(Excl(parts));
    world.entity_mut(e).insert(brain);
    if let Some(l) = layers {
        world.insert_resource(l);
    }
    world.insert_resource(ai);
    report(world, e, &Entered { status, sends: left.sends.clone(), wait, now: left.ragdoll });
    tick::land(world, e, left, false);
    Ok(status)
}

invokers! { "Rust.Ai.Gen2.State_Dead.OnStateEnter" => on_state_enter }
