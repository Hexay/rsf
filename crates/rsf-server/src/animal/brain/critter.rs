//! Critters (`CritterAnimal`: rabbit, squirrel, frog, crabs) on `CritterAnimalFSM`
//! (rsf-ai `animal::critter`): the host's critter leaves and its Deactivate/Interested bodies.
//! Gotcha: the agent has two pausing sources here (a montage and Deactivate, vanilla's
//! `pausingSources`); it unpauses only when both let go.

use rsf_ai::animal::Leaf;
use rsf_ai::animal::critter::{Hearing, Mind};
use rsf_ai::animal::critter_fsm::{self, ConnectionsEnv, CritterFsmEnv, NoPlayerConnections, StopIdle};
use rsf_ai::animal::critter_states::{self as cs, CritterEnv, Deactivate, Interested};
use rsf_ai::fsm::Status;
use rsf_ai::life::record::Rec;
use rsf_ai::math::V3;
use serde_json::Value;

use super::host::Host;

/// `BaseNetworkable.HasCloseConnections` radius of `Trans_NoPlayerConnectionsInRange`.
const CLOSE: f32 = 128.0;

/// `HasCloseConnections(Owner.transform.position, 128f)`, only when a
/// `Trans_NoPlayerConnectionsInRange` on the current state chain is due (its 5 s
/// `timeSinceLastCheck`): vanilla calls it from nowhere else. One transition per tick, so the
/// chain before the tick is the one evaluated.
pub(super) fn close_connections<H: rsf_ai::fsm::Host<Leaf = Leaf>>(world: &bevy_ecs::world::World, fsm: &rsf_ai::fsm::Fsm<H>, pos: [f32; 3], now: f32) -> Option<bool> {
    use rsf_ai::fsm::TransKind;
    let due = |t: &rsf_ai::fsm::TransId| matches!(&fsm.trans[t.0 as usize].kind, TransKind::Leaf(Leaf::NoPlayerConnectionsInRange(n)) if n.due(now));
    let mut s = fsm.current;
    while let Some(id) = s {
        let node = &fsm.states[id.0 as usize];
        if node.transitions.iter().any(|(t, _)| due(t)) {
            return Some(crate::entity::close_connections::has_close_connections(world, crate::math::Vec3::new(pos[0], pos[1], pos[2]), CLOSE));
        }
        s = node.parent;
    }
    None
}

/// A critter brain's FSM-level state and its own bodies.
#[derive(Debug, Clone, Default)]
pub(crate) struct Part {
    pub mind: Mind,
    pub hearing: Hearing,
    pub interested: Option<Interested>,
    pub stop_idle: Option<StopIdle>,
    /// Deactivate holds the agent paused.
    pub deactivated: bool,
    /// Its networked flags (Reserved8 interested, Reserved12 deactivated).
    pub flags: i32,
    /// Unpaused once: until then binds and warps move only its nav position, the transform keeps
    /// the spawn/save pose (npc42 rabbit 2690; ai5-roam/ai8-herd window.end.sav critters' y).
    pub woke: bool,
    pub frog: Option<super::frog::Frog>,
}

/// A serialized `Vector2` field.
fn pair(r: &Rec, k: &str, default: [f32; 2]) -> [f32; 2] {
    let a = r.pre.get(k).and_then(Value::as_array);
    let g = |n: usize| a.and_then(|a| rsf_ai::life::record::f32_hex(a.get(n)?)).unwrap_or(default[n]);
    [g(0), g(1)]
}

fn stop_idle(r: Option<&Rec>) -> StopIdle {
    let d = StopIdle::default();
    StopIdle { idle_duration_range: r.map_or(d.idle_duration_range, |r| pair(r, "idleDurationRange", d.idle_duration_range)), ..d }
}

fn interested(r: Option<&Rec>) -> Interested {
    let d = Interested::default();
    let Some(r) = r else { return d };
    let i = |k: &str, x: i32| r.pre.get(k).and_then(Value::as_i64).map_or(x, |v| v as i32);
    Interested {
        distance: pair(r, "distanceRange", d.distance),
        min_speed: i("minSpeed", d.min_speed),
        max_speed: i("maxSpeed", d.max_speed),
        duration: pair(r, "interestedDurationRange", d.duration),
        post_animation: r.pre_f32("postAnimationDuration").unwrap_or(d.post_animation),
        ..d
    }
}

/// A critter not yet woken (unpaused or on a path) keeps its transform position `tf`
/// ([`Part::woke`]): its agent, bound on the navmesh, takes it before each write to the body.
pub(super) fn keep_asleep_pose(parts: &mut super::Parts, tf: [f32; 3]) {
    let (Some(a), Some(c)) = (&mut parts.agent, &mut parts.critter) else { return };
    c.woke |= a.following;
    if !c.woke {
        a.hold_at(tf);
    }
}

impl Host {
    fn critter(&mut self) -> &mut Part {
        self.parts.critter.get_or_insert_with(Part::default)
    }

    /// A pausing source let go: unpause unless the other still holds the agent.
    pub(super) fn release_pause(&mut self) {
        let montage = self.parts.current.is_some_and(|c| self.parts.clips[c].pauses);
        let deact = self.parts.critter.as_ref().is_some_and(|c| c.deactivated);
        if !montage
            && !deact
            && !self.state_pause
            && self.nav.is_some()
        {
            let was = self.parts.agent.as_ref().is_some_and(|a| a.paused);
            self.agent_unpause();
            if was && let Some(c) = &mut self.parts.critter {
                c.woke = true;
            }
        }
    }

    fn set_flag(&mut self, flag: i32, on: bool) {
        let c = self.critter();
        c.flags = if on { c.flags | flag } else { c.flags & !flag };
        self.flags.push((flag, on));
    }

    /// The critter leaves; None = not a critter leaf.
    pub(super) fn critter_guard(&mut self, leaf: &mut Leaf) -> Option<bool> {
        let now = self.now as f32;
        Some(match leaf {
            Leaf::NoPlayerConnectionsInRange(n) => self.no_players_in_range(n, now),
            Leaf::RecentlyHurt { threshold } => cs::recently_hurt(now, self.last_attacked, *threshold),
            // no OnHeardNoise (hearing unported): lastLoudNoise stays ServerInit's 100 s
            Leaf::LoudNoiseNearby => critter_fsm::loud_noise_nearby(&self.critter().hearing, now),
            Leaf::IsInterestingLocationInRange { search_radius, topology, timeout } => {
                let mut mind = self.critter().mind;
                let r = cs::interesting_location(self, &mut mind, *search_radius, *topology, *timeout);
                self.critter().mind = mind;
                r
            }
            _ => return None,
        })
    }

    /// port: Rust.Ai.Gen2.CritterAnimalFSM+Trans_NoPlayerConnectionsInRange.EvaluateInternal
    #[crate::probe::hit]
    fn no_players_in_range(&mut self, n: &mut NoPlayerConnections, now: f32) -> bool {
        // None: due but not on the pre-tick chain (see `close_connections`); checked next tick
        if self.close_connections.is_none() {
            return n.no_players_in_range;
        }
        let owner = self.pose.0;
        n.evaluate(self, now, owner)
    }

    /// The host-run critter bodies (Deactivate, Interested, StopIdle); None = not one of them.
    pub(super) fn critter_body(&mut self, kind: rsf_ai::animal::Kind, method: &str, rec: Option<&Rec>) -> Option<Status> {
        use rsf_ai::animal::Kind;
        Some(match (kind, method) {
            (Kind::Deactivate, ".OnStateEnter") => Deactivate::enter(self),
            (Kind::Deactivate, ".OnStateExit") => {
                Deactivate::exit(self);
                Status::NONE
            }
            (Kind::Deactivate, _) => critter_fsm::deactivate_update(),
            (Kind::StopIdle, m) => {
                let mut body = self.critter().stop_idle.take().unwrap_or_else(|| stop_idle(rec));
                let s = match m {
                    ".OnStateEnter" => body.enter(self),
                    ".OnStateUpdate" => body.update(self.now as f32),
                    _ => Status::NONE,
                };
                self.critter().stop_idle = Some(body);
                s
            }
            (Kind::Interested, m) => {
                let mut body = self.critter().interested.take().unwrap_or_else(|| interested(rec));
                let mut mind = self.critter().mind;
                let s = match m {
                    ".OnStateEnter" => body.enter(self, &mut mind),
                    ".OnStateUpdate" => body.update(self, &mut mind),
                    _ => {
                        Interested::exit(self);
                        Status::NONE
                    }
                };
                let c = self.critter();
                c.mind = mind;
                c.interested = Some(body);
                s
            }
            _ => return None,
        })
    }
}

/// port: Rust.Ai.Gen2.CritterAnimal.SetNetworkedFlag
/// An animal without a flags store gets one.
#[crate::probe::hit]
pub(super) fn set_networked_flag(world: &mut bevy_ecs::world::World, e: bevy_ecs::entity::Entity, flag: i32, on: bool) {
    use crate::base::flags;
    let stored = world.get::<crate::building::Placed>(e).is_some() || world.get::<flags::BaseFlags>(e).is_some();
    if !stored {
        let now = flags::get(world, e);
        world.entity_mut(e).insert(flags::BaseFlags(now));
    }
    flags::set(world, e, flag, on);
}

impl CritterEnv for Host {
    fn set_deactivated(&mut self, on: bool) {
        critter_fsm::set_deactivated(self, on);
    }

    fn set_networked_flag(&mut self, flag: i32, on: bool) {
        self.set_flag(flag, on);
    }

    fn is_interested(&mut self) -> bool {
        let flags = self.critter().flags;
        rsf_ai::animal::critter_sync::is_interested(|f| flags as u32 & f != 0)
    }

    fn topology(&mut self, p: V3) -> Option<i32> {
        let l = self.layers.as_ref()?;
        Some(l.topology.topology(l.normalize(p[0]), l.normalize(p[2])))
    }
}

/// `Agent.Pause/Unpause(state)` for Deactivate, one of the two pausing sources ([`Host::release_pause`]).
impl CritterFsmEnv for Host {
    fn agent_pause(&mut self) {
        self.critter().deactivated = true;
        if let Some(a) = &mut self.parts.agent {
            a.pause();
        }
    }

    fn agent_unpause(&mut self) {
        self.critter().deactivated = false;
        self.release_pause();
    }
}

/// The pre-tick `HasCloseConnections` answer ([`close_connections`], at the pre-tick pose).
impl ConnectionsEnv for Host {
    fn has_close_connections(&mut self, _p: V3, _radius: f32) -> bool {
        self.close_connections.unwrap_or(false)
    }
}
