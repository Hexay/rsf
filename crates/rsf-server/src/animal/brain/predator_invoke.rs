//! A predator body's `Owner.Invoke`s. Under `+rsf.lockstep` they go on vanilla's `InvokeHandler`
//! list, queued right after the writer's brain is back (vanilla queues them inside its tick, and
//! nothing queues between): one key per delegate, a named action by its state, a closure by its
//! own seq. Without lockstep they wait on the predator graph's `pending` with their due times.

use bevy_ecs::prelude::*;
use rsf_ai::fsm::states::attack::DO_DAMAGE;
use rsf_ai::fsm::states::circle::{END_BURST, UPDATE_ANGLE, UPDATE_BURST};
use rsf_ai::fsm::states::croc::{REALLOW, RESET_SURPRISE, SURPRISE};

use super::host::{Host, pose_of};
use super::predator::{InvokeOp, Pending};
use super::{Ai, Brain, Excl, Graph, predator_tick, tick};
use crate::entity::invoke_handler::{InvokeAction, InvokeHandler, Key, invoke_closure};
use crate::entity::{Networkable, Transform};
use crate::world::layers::TerrainLayers;

/// Each named action's delegate method, as the census names one (`State_AnimalBite.DoDamage`).
/// TODO(exact): State_AttackWithTracking's DoDamage shares State_Attack's row (one action name)
const METHODS: [(&str, &str); 7] = [
    (DO_DAMAGE, "State_Attack.DoDamage"),
    (UPDATE_BURST, "State_CircleDynamic.UpdateBurst"),
    (END_BURST, "State_CircleDynamic.EndBurst"),
    (UPDATE_ANGLE, "State_CircleDynamic.UpdateAngle"),
    (SURPRISE, "State_CrocCharge.Surprise"),
    (RESET_SURPRISE, "State_CrocCharge.ResetSurprise"),
    (REALLOW, "State_CrocCharge.ResetStamina"),
];

/// State_Bark's and State_Howl's ally closure as InvokeLog names it (IL: both
/// `<>c__DisplayClass1_1::<OnStateEnter>b__0`, so one name for either).
const CLOSURE: &str = "<>c__DisplayClass1_1.<OnStateEnter>b__0";

/// A named action's key `seq`: this bit over its state's index. Gotcha: closure seqs count up
/// from 1 (`invoke_closure`) and reach this range only after 2^31 closures.
const STATE_SEQ: u32 = 1 << 31;

/// Whether lockstep's `method` is a predator body's invoke.
pub fn is_method(method: &str) -> bool {
    method == CLOSURE || METHODS.iter().any(|(_, m)| *m == method)
}

fn named(e: Entity, id: u64, action: &str, state: usize, delay: f32) -> Option<InvokeAction> {
    let method = METHODS.iter().find(|(a, _)| *a == action)?.1;
    Some(InvokeAction { key: Key { sender: e.into(), method, seq: STATE_SEQ | state as u32 }, id, initial: delay, repeat: -1.0, random: 0.0 })
}

pub const CLEAN_EXPIRED_FACTS: &str = "BlackboardComponent.CleanExpiredFacts";

/// port: Rust.Ai.Gen2.BlackboardComponent.CleanExpiredFacts — on brain `e`'s blackboard at `Time.time`.
// TODO(exact): only the predator and scientist hosts hold a blackboard; the livestock and critter hosts' facts aren't cleaned here
#[crate::probe::hit]
pub fn clean_expired_facts(world: &mut World, e: Entity) {
    let now = crate::clocks::vanilla::time(world) as f32;
    if let Some(b) = crate::npc::sci2::blackboard(world, e) {
        b.clean_expired(now);
    } else if let Some(mut b) = world.get_mut::<Brain>(e)
        && let Graph::Predator(g) = &mut b.fsm
    {
        g.blackboard.clean_expired(now);
    }
}

fn with_pending(world: &mut World, e: Entity, f: impl FnOnce(&mut Vec<Pending>)) {
    if let Some(mut b) = world.get_mut::<Brain>(e)
        && let Graph::Predator(g) = &mut b.fsm
    {
        f(&mut g.pending);
    }
}

impl super::predator::Predator {
    /// Queues a body's `op` behind the clip player's own so far: State_Howl's ally invokes precede the
    /// `PlayServer` its base `OnStateEnter` runs, and one `InvokeHandler` list takes both in call order.
    pub(super) fn queue_invoke(&mut self, op: InvokeOp) {
        self.take_montage_invokes();
        self.invokes.push(op);
    }

    pub(super) fn take_montage_invokes(&mut self) {
        self.invokes.extend(self.host.montage_invokes.drain(..).map(InvokeOp::Montage));
    }
}

/// `InvokeHandler.Invoke` / `CancelInvoke` (each a `QueueAdd` / `QueueRemove`) for brain `e`'s
/// `ops`, in order, at vanilla time `now`.
pub(super) fn flush(world: &mut World, e: Entity, now: f64, ops: Vec<InvokeOp>) {
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id.0) else { return };
    let lockstep = world.contains_resource::<InvokeHandler>();
    for op in ops {
        match op {
            InvokeOp::Montage(play) => super::montage::queue(world, e, &[play]),
            InvokeOp::Add { action, state, delay } if lockstep => {
                if let Some(a) = named(e, id, action, state, delay) {
                    world.resource_mut::<InvokeHandler>().queue_add(a);
                }
            }
            InvokeOp::Cancel { action, state } if lockstep => {
                if let Some(a) = named(e, id, action, state, 0.0) {
                    world.resource_mut::<InvokeHandler>().queue_remove(a);
                }
            }
            InvokeOp::Closure { call, delay } if lockstep => {
                if let Some(seq) = invoke_closure(world, e, CLOSURE, delay) {
                    with_pending(world, e, |p| p.push(Pending { action: CLOSURE, state: 0, due: 0.0, call: Some(call), seq }));
                }
            }
            // TODO(exact): without lockstep's list, the invokes' order among the frame's others
            InvokeOp::Add { action, state, delay } => with_pending(world, e, |p| {
                p.retain(|x| x.call.is_some() || x.action != action || x.state != state);
                p.push(Pending { action, state, due: now + f64::from(delay), call: None, seq: 0 });
            }),
            InvokeOp::Cancel { action, state } => with_pending(world, e, |p| p.retain(|x| x.call.is_some() || x.action != action || x.state != state)),
            InvokeOp::Closure { call, delay } => with_pending(world, e, |p| p.push(Pending { action: CLOSURE, state: 0, due: now + f64::from(delay), call: Some(call), seq: 0 })),
        }
    }
}

/// Lockstep's due `method` on `e` (`invoke_actions::run`): a closure's ally call, else the
/// named action of the state `seq` tags.
pub fn run(world: &mut World, e: Entity, method: &'static str, seq: u32) {
    if method == CLOSURE {
        let mut call = None;
        with_pending(world, e, |p| {
            if let Some(i) = p.iter().position(|x| x.seq == seq) {
                call = p.remove(i).call;
            }
        });
        let now = crate::clocks::vanilla::time(world);
        if let Some(c) = call {
            predator_tick::land_ally(world, now, &c);
        }
        return;
    }
    if let Some(&(action, _)) = METHODS.iter().find(|(_, m)| *m == method) {
        run_named(world, e, (seq & !STATE_SEQ) as usize, action);
    }
}

/// Without lockstep, in InvokeHandler.LateUpdate's slot after the bites: the predators' due
/// invokes. TODO(exact): their order among the frame's other invokes.
pub fn land_due(world: &mut World) {
    if world.contains_resource::<InvokeHandler>() {
        return;
    }
    let now = crate::clocks::vanilla::time(world);
    let owners: Vec<Entity> = crate::entity::net_cached::with_query::<(Entity, &Brain), (), _>(world, |q, w| {
        q.iter(w).filter(|(_, b)| matches!(&b.fsm, Graph::Predator(g) if g.pending.iter().any(|p| p.due <= now))).map(|(e, _)| e).collect()
    });
    for e in owners {
        let mut due = Vec::new();
        with_pending(world, e, |p| {
            let (d, keep) = std::mem::take(p).into_iter().partition(|x| x.due <= now);
            (due, *p) = (d, keep);
        });
        for p in due {
            match &p.call {
                Some(c) => predator_tick::land_ally(world, now, c),
                None => run_named(world, e, p.state, p.action),
            }
        }
    }
}

fn run_named(world: &mut World, e: Entity, state: usize, action: &'static str) {
    let uid = world.get::<Networkable>(e).map(|n| n.id.0);
    crate::rand::with_scope(world, uid, |w| invoke_body(w, e, state, action));
}

/// The body of state `state` (its index in the graph's bodies) runs `action` over a predator host
/// lent from the world, then its writes land as a tick's do (no agent pose: an invoke moves nothing).
fn invoke_body(world: &mut World, e: Entity, state: usize, action: &'static str) {
    let Some(mut ai) = world.remove_resource::<Ai>() else { return };
    let lent = super::hazards::lend(world, &mut ai);
    let mut layers = world.remove_resource::<TerrainLayers>();
    if let Some(mut brain) = world.entity_mut(e).take::<Brain>() {
        let tf = world.get::<Transform>(e).cloned();
        let parts = matches!(brain.fsm, Graph::Predator(_)).then(|| brain.parts.take()).flatten();
        match (parts, tf, &mut brain.fsm) {
            (Some(parts), Some(tf), Graph::Predator(g)) => {
                let parts = parts.into_inner();
                let pose = pose_of(&parts, &tf);
                let target = super::sight::target_facts(world, e, &ai, &parts.senses);
                let h = Host::lend(world, e, &mut ai, &mut layers, parts, pose, target);
                let mut p = predator_tick::lend(world, e, &ai, g, h);
                if let Some(name) = p.bodies.by_name.get(state).map(|(n, _)| n.clone()) {
                    let ran = p.with_body(&name, |b, env| b.invoked(env, &name, action));
                    debug_assert!(ran, "{name} queued {action}, which its body lacks");
                }
                let (h, w) = predator_tick::give_back(p, g);
                let (parts, left) = tick::give_back(world, &mut ai, &mut layers, h);
                brain.parts = Some(Excl(parts));
                world.entity_mut(e).insert(brain);
                super::with_ai(world, &mut ai, |world| {
                    predator_tick::land(world, e, w);
                    tick::land(world, e, left, false);
                });
            }
            (parts, _, _) => {
                if parts.is_some() {
                    brain.parts = parts;
                }
                world.entity_mut(e).insert(brain);
            }
        }
    }
    if let Some(l) = layers {
        world.insert_resource(l);
    }
    super::hazards::take_back(world, &mut ai, lent);
    world.insert_resource(ai);
}
