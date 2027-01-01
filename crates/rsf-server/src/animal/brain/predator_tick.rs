//! A predator graph's tick over [`Predator`]: the host built from the world ([`lend`], also an
//! invoke's: predator_invoke.rs), and the writes its bodies queued, landed once the brain is back.

use std::cell::RefCell;

use bevy_ecs::prelude::*;
use rsf_ai::fsm::states::hunt_env::FoodKind;
use rsf_ai::fsm::trans::TransKind;
use rsf_ai::hazards::HazardEnv;
use rsf_ai::networking::Inputs;
use rsf_ai::vision::SightWorld;

use super::host::Host;
use super::predator::{AllyWrite, Graph, InvokeOp, Payload, Predator, apply_ally};
use super::predator_env::{Effect, Known};
use super::sight::ServerSight;
use super::{Ai, Brain};
use crate::combat::hit::HitInfo;
use crate::combat::hurt::Combat;
use crate::combat::shield_port;
use crate::entity::bounds::position;
use crate::entity::player::{Player, model_flags};
use crate::entity::rpc::rpc_to_group;
use crate::entity::{NetId, NetIndex};
use crate::truth::StringPool;

/// `AI.defaultInterpolationDelay` (ConVar/AI.cs:269); nothing ours runs sets it.
const DEFAULT_INTERPOLATION_DELAY: f32 = 0.1;

/// What a predator tick or invoke queued for the world, in each kind's call order.
pub(super) struct Writes {
    now: f64,
    invokes: Vec<InvokeOp>,
    effects: Vec<Effect>,
    ally_writes: Vec<AllyWrite>,
}

fn entity(world: &World, id: u64) -> Option<Entity> {
    world.resource::<NetIndex>().0.get(&NetId(id)).copied()
}

/// The predator host over `host` for brain `e` of graph `g` (its blackboard and bodies lent:
/// [`give_back`]), knowing every entity a body or guard may ask about ([`Known`]).
pub(super) fn lend(world: &World, e: Entity, ai: &Ai, g: &mut Graph, mut host: Host) -> Predator {
    host.state_pause = g.state_pause;
    let sw = ServerSight { me: Some(e), ..ServerSight::new(world, ai) };
    let gone_allies = host.parts.sight.allies.seen.keys().into_iter().filter(|&id| sw.facts(id).is_none_or(|f| f.dead)).collect();
    let now = host.now;
    let known = known_ids(g, &host).into_iter().filter_map(|id| known_of(world, ai, e, id, now)).collect();
    let breaking = g.fsm.current.is_some_and(|s| g.fsm.states[usize::from(s.0)].data == rsf_ai::predator::Kind::CrocBreakFoundation);
    let twig_foundation = host.parts.senses.target.filter(|_| breaking).and_then(|t| super::predator_prey::nearest_twig_foundation(world, e, entity(world, t)?));
    Predator {
        host,
        invokes: Vec::new(),
        state: 0,
        known,
        effects: Vec::new(),
        ally_writes: Vec::new(),
        blackboard: std::mem::take(&mut g.blackboard),
        bodies: std::mem::take(&mut g.bodies),
        gone_allies,
        interp_delay: DEFAULT_INTERPOLATION_DELAY,
        health: crate::combat::state::health(world, e),
        max_health: crate::combat::health_port::max_health(world, e),
        physics: world.get_resource::<crate::physics::Physics>().cloned(),
        me: e,
        net_id: world.get::<crate::entity::Networkable>(e).map_or(0, |n| n.id.0),
        world: None,
        ai: None,
        twig_foundation,
    }
}

/// `p`'s blackboard and bodies back on `g`; its animal host and queued writes.
pub(super) fn give_back(mut p: Predator, g: &mut Graph) -> (Host, Writes) {
    p.take_montage_invokes();
    g.blackboard = p.blackboard;
    g.bodies = p.bodies;
    g.state_pause = p.host.state_pause;
    let w = Writes { now: p.host.now, invokes: p.invokes, effects: p.effects, ally_writes: p.ally_writes };
    (p.host, w)
}

/// The target, the senses' allies and the triggers' payload entities, once each.
fn known_ids(g: &Graph, h: &Host) -> Vec<u64> {
    let payload = |p: &Payload| p.entity.into_iter().chain(p.hit.as_ref().and_then(|h| h.initiator));
    let mut ids: Vec<u64> = h.target.iter().map(|f| f.id).chain(h.parts.senses.target).chain(h.parts.sight.allies.seen.keys()).chain(h.parts.detect.nearest_food).collect();
    for t in &g.fsm.trans {
        if let TransKind::Triggerable { param: Some(p), .. } = &t.kind {
            ids.extend(payload(p));
        }
    }
    if let Some((_, p, _)) = &g.fsm.pending {
        ids.extend(payload(p));
    }
    let mut once = Vec::with_capacity(ids.len());
    ids.retain(|id| !once.contains(id) && {
        once.push(*id);
        true
    });
    ids
}

/// What entity `id` shows `me`'s bodies now.
pub(super) fn known_of(world: &World, ai: &Ai, me: Entity, id: u64, now: f64) -> Option<Known> {
    let facts = ServerSight { me: Some(me), ..ServerSight::new(world, ai) }.facts(id)?;
    let t = entity(world, id)?;
    let player = world.get::<Player>(t).is_some();
    // TODO(exact): a BaseCombatEntity ours keeps no Combat for (structures, deployables)
    let combat = player || world.get::<Combat>(t).is_some();
    let estimated = crate::entity::estimated::stored(world, t);
    let model = world.get::<Player>(t).map_or(0, |p| p.model_state.flags);
    let mut hz = super::hazards::WorldHazards(world);
    let food = match hz.dropped_item_is_meat(id) {
        Some(_) => Some(FoodKind::DroppedItem),
        None => hz.is_corpse(id).then_some(FoodKind::Corpse),
    };
    let item_amount = world.get::<crate::entity::world_item::WorldItem>(t).map_or(0, |w| w.0.amount);
    let view_forward = view_forward(world, t, facts.non_npc_player());
    Some(Known {
        food,
        item_amount,
        facts,
        combat,
        distance: crate::entity::base_misc_port::distance_to(world, me, t),
        health: if combat { crate::combat::state::health(world, t) } else { 0.0 },
        health_fraction: if combat { crate::combat::health_port::health_fraction(world, t) } else { 0.0 },
        mounted: player.then(|| crate::entity::player_flags::is_mounted(world, t)),
        on_ground: player && crate::entity::standing::is_on_ground(world, t),
        view_forward,
        wounded: player && crate::combat::wounded::is_wounded(world, t),
        has_target: has_target(world, ai, t, now),
        velocity: [estimated.velocity.x, estimated.velocity.y, estimated.velocity.z],
        infered_velocity: if player { crate::entity::estimated::infered_velocity(world, t) } else { [0.0; 3] },
        estimated_speed: estimated.speed,
        sprinting: model & model_flags::SPRINTING != 0,
        ducked: model & model_flags::DUCKED != 0,
        // TODO(exact): a non-player's baseProtection: a tiger's killing bite on an animal would count no armour
        protection: if player { crate::combat::protection::base_protection(world, t).to_vec() } else { Vec::new() },
        mount_protects: crate::entity::player_flags::get_mounted(world, t).map(|m| crate::vehicle::mountable_port::protects_from_animals(world, m)),
    })
}

/// The target's forward for rsf-ai `growl::is_in_target_view_cone`:
/// `(target.ToNonNpcPlayer(out player) ? player.eyes.BodyForward() : target.transform.forward)`.
fn view_forward(world: &World, t: Entity, non_npc_player: bool) -> rsf_ai::math::V3 {
    let f = if non_npc_player {
        crate::combat::player::body_forward(world, t)
    } else {
        crate::entity::bounds::rotation_of(world, t).rotate(rsf_physics::v3(0.0, 0.0, 1.0))
    };
    [f.x, f.y, f.z]
}

/// A Gen2 brain's `Senses.FindTarget` as its last tick left it.
fn has_target(world: &World, ai: &Ai, e: Entity, now: f64) -> bool {
    let Some(p) = world.get::<Brain>(e).and_then(|b| b.parts.as_ref()) else { return false };
    super::sight::target_facts_read(world, e, ai, &p.0.senses, now).is_some()
}

/// Gen2 brain `id`'s `Senses.FindTarget` now, its untargetable target cleared and forgotten.
pub(super) fn ally_find_target(world: &mut World, ai: &Ai, id: u64, now: f64) -> bool {
    let Some(a) = entity(world, id) else { return false };
    let Some(target) = world.get::<Brain>(a).and_then(|b| b.parts.as_ref()).map(|p| p.0.senses.target) else { return false };
    let facts = target.and_then(|t| ServerSight { me: Some(a), ..ServerSight::new(world, ai) }.facts(t));
    let Some(mut b) = world.get_mut::<Brain>(a) else { return false };
    b.parts.as_mut().is_some_and(|p| super::host::find_target(p.get_mut(), facts.as_ref(), now))
}

/// What a frame brings a predator's FSM tick: whether its senses + FSM run (`queued`), whether
/// the sense tick fired `onFireMelee`, a replay's mid-life entry to restore.
pub(super) struct Ticking<'a> {
    pub queued: bool,
    pub fire_melee: bool,
    pub restore: Option<&'a super::restore::Entry>,
}

/// The FSM part of brain `e`'s tick (tick.rs runs the rest).
/// `fire_melee`: the sense tick's `onFireMelee` fired (Wolf2FSM's listener triggers FireMeleeTrans;
/// TODO(exact): TigerFSM's, no tiger handles).
pub(super) fn tick(world: &mut World, e: Entity, ai: &mut Ai, g: &mut Graph, h: Host, ticking: Ticking) -> (Host, Writes, Option<Inputs>) {
    if ticking.fire_melee && let Some(w) = g.wolf {
        g.fsm.trigger(h.now, w.fire_melee, None);
    }
    let queued = ticking.queued;
    let mut p = lend(world, e, ai, g, h);
    p.world = Some(move_out(world));
    p.ai = Some(std::mem::take(ai));
    if g.fsm.current.is_none() {
        rsf_ai::predator::start(&mut g.fsm, &mut p, g.first);
    }
    if let Some(r) = ticking.restore {
        super::restore::enter_predator(&mut g.fsm, &mut p, r);
    }
    if queued {
        g.fsm.tick(&mut p);
    }
    if let Some(w) = p.world.take() {
        move_back(world, w);
    }
    if let Some(a) = p.ai.take() {
        *ai = a;
    }
    let net = queued.then(|| {
        let at = p.host.parts.agent.as_ref().map_or(p.host.pose, |a| (a.position, a.rotation));
        super::networking::inputs(world, e, ai, &mut p.host.parts, at, p.host.now)
    });
    let (h, w) = give_back(p, g);
    (h, w, net.flatten())
}

thread_local! {
    /// The empty World a tick leaves in the world's place, kept: `World::new` + drop is ~27.6k
    /// instructions a tick, the two swaps ~0.9k.
    static STAND_IN: RefCell<Option<World>> = const { RefCell::new(None) };
}

/// The World itself (ids, change ticks, archetypes with it), the stand-in in its place; the
/// stand-in's only trace is the WorldId its first `World::new` drew.
fn move_out(world: &mut World) -> World {
    let mut w = STAND_IN.with_borrow_mut(Option::take).unwrap_or_default();
    std::mem::swap(world, &mut w);
    w
}

fn move_back(world: &mut World, w: World) {
    let stand_in = std::mem::replace(world, w);
    STAND_IN.with_borrow_mut(|s| *s = Some(stand_in));
}

/// `w` on the world, brain `e` back (after the tick's own sends): its invokes, then the allies'
/// and world writes (a tick's `OnAttacked` already ran inline: predator_inline.rs).
pub(super) fn land(world: &mut World, e: Entity, w: Writes) {
    super::predator_invoke::flush(world, e, w.now, w.invokes);
    for a in &w.ally_writes {
        land_ally(world, w.now, a);
    }
    for x in w.effects {
        land_effect(world, e, x);
    }
}

/// An [`AllyWrite`] on the ally's graph.
pub(super) fn land_ally(world: &mut World, now: f64, w: &AllyWrite) {
    let (AllyWrite::Blackboard { ally, .. } | AllyWrite::Call { ally, .. }) = *w;
    let Some(a) = entity(world, ally) else { return };
    let Some(mut b) = world.get_mut::<Brain>(a) else { return };
    // TODO(exact): an ally with no predator graph (vanilla's GetComponent finds no BlackboardComponent / Wolf2FSM)
    if let super::Graph::Predator(g) = &mut b.fsm {
        apply_ally(g, now, w);
    }
}

/// The world side of an [`Effect`]: inline at its call in a tick (predator_inline.rs), else after
/// the invoke that queued it.
pub(super) fn land_effect(world: &mut World, e: Entity, x: Effect) {
    match x {
        Effect::Attacked { target, damage, damage_type, rotation } => {
            let Some(t) = entity(world, target) else { return };
            let (at, from) = (position(world, t).unwrap_or_default(), position(world, e).unwrap_or_default());
            // `OnAttacked(…, ignoreShield: false)`
            let attacker = shield_port::Attacker { entity: e, position: [from.x, from.y, from.z], rotation };
            if shield_port::process_angle_based_shield_detection(world, t, damage, damage_type as usize, attacker) {
                return;
            }
            let mut info = HitInfo::new_damage(Some(e), t, damage_type as usize, damage, at, from);
            crate::melee::on_attacked(world, t, &mut info);
        }
        Effect::Push { player, force } => {
            if let Some(p) = entity(world, player) {
                crate::entity::player_misc::do_push(world, p, crate::math::Vec3 { x: force[0], y: force[1], z: force[2] }, false);
            }
        }
        Effect::KillGib { entity } => crate::entity::kill::kill_mode(world, entity, rsf_net::DestroyMode::GIB),
        Effect::Rpc { name } => {
            let id = world.resource::<StringPool>().get(name);
            rpc_to_group(world, e, id, Vec::new());
        }
    }
}
