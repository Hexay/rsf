//! `SenseComponent`'s perception: the sense tick (who is near, sight per entity, the memory's
//! upkeep, re-targeting), the sighting a hurt simulates. The host answers the engine: entity facts
//! and bodies, line of sight, smoke ([`SightWorld`]). Not ported: hearing (no noise events),
//! food and fire detection.

pub mod body;
pub mod dict;
pub mod sight;
pub mod status;

use crate::math::{self, V3};
use crate::senses::{Facts, Seen, Senses};
pub use body::{Body, EYE_OFFSET_Y, Me, Params, PlayerBody, Vehicle};
pub use status::{Dict, Status};

pub trait SightWorld {
    /// `None` = not valid (destroyed, no net).
    fn facts(&self, id: u64) -> Option<Facts>;
    fn body(&self, id: u64) -> Option<Body>;
    /// port: Rust.Ai.Gen2.SenseComponent.IsLineOccluded
    /// port: Rust.Ai.Gen2.SenseComponent.Trace
    /// `IsLineOccluded(a, b, 1218519041)`: `GamePhysics.Trace(ray(a, b - a), 0, |b - a|, mask)`.
    fn line_occluded(&mut self, a: V3, b: V3) -> bool;
    /// `IsSightLineBrokenBySmoke`.
    fn smoke_between(&self, a: V3, b: V3) -> bool;
}

/// One animal's perception state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sight {
    pub params: Params,
    pub memory: Dict<Status>,
    /// `_lastTickTime` (read through [`Sight::last_tick_time`]).
    pub last_tick: Option<f64>,
    pub next_refresh: f64,
    /// port: Rust.Ai.Gen2.SenseComponent.get_HasPlayerInVicinity
    /// port: Rust.Ai.Gen2.SenseComponent.set_HasPlayerInVicinity
    pub has_player: bool,
    /// `_alliesWeAreAwareOf` and `spawnTime`.
    pub allies: crate::sense::allies::Allies,
}

impl Sight {
    /// port: Rust.Ai.Gen2.SenseComponent.Forget
    /// (the pool's `Free` is the drop.)
    pub fn forget(&mut self, id: u64) -> bool {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.SenseComponent.Forget");
        self.memory.remove(id).is_some()
    }

    /// `FindTarget` (its `ClearTarget` forgets) then `FindLKP` with the height offset.
    fn target_look(&mut self, senses: &mut Senses, w: &impl SightWorld, now: f64) -> Option<V3> {
        let t = senses.target?;
        let f = w.facts(t);
        if !senses.can_target(f.as_ref(), now) {
            self.forget(t);
            senses.clear_target();
            return None;
        }
        let st = self.memory.get(t)?;
        let b = w.body(t)?;
        let lkp = if st.is_visible() && st.is_aware() { b.position } else { st.last_known };
        Some(sight::los_point(&b, lkp, false))
    }

    /// port: Rust.Ai.Gen2.SenseComponent.UpdateEntityVisibility
    /// Returns whether it touched the memory (`entitiesUpdatedThisFrame`).
    fn update_entity(&mut self, senses: &mut Senses, w: &mut impl SightWorld, me: &Me, id: u64, dt: f32) -> bool {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.SenseComponent.UpdateEntityVisibility");
        let Some(body) = w.body(id) else { return false };
        let look = if me.override_direction { None } else { self.target_look(senses, w, me.now) };
        let eye_rot = sight::eye_rotation(me.position, me.rotation, me.center, look);
        let r = sight::in_any_range(&self.params, me.center, eye_rot, me.extents_z, &body, me.day, me.in_combat);
        let point = sight::los_point(&body, body.position, false);
        let (mut seen, mut clarity) = (r.in_range, r.clarity);
        if r.sighted && w.smoke_between(me.center, point) {
            (seen, clarity) = (false, 0.0);
        }
        clarity = ((f64::from(clarity) * (1.0 / f64::from(self.params.reaction_time))) as f32).max(0.001);
        let player = w.facts(id).is_some_and(|f| f.non_npc_player());
        if seen && player {
            seen = !w.line_occluded(me.center, point);
        }
        if !seen {
            clarity = 0.0;
        }
        let u = status::Update {
            me_pos: me.position,
            me_fwd: math::rotate(me.rotation, [0.0, 0.0, 1.0]),
            target: &body,
            now: me.now,
            watched_angle: self.params.watched_angle,
            aimed_at_angle: self.params.aimed_at_angle,
        };
        if let Some(st) = self.memory.get_mut(id) {
            st.update(&u, seen, dt, clarity, None, None);
            return true;
        }
        if !seen {
            return false;
        }
        let mut st = Status::default();
        st.update(&u, true, dt, clarity, None, None);
        self.memory.insert(id, st);
        true
    }

    /// port: Rust.Ai.Gen2.SenseComponent.SimulateSighting
    pub fn simulate_sighting(&mut self, w: &impl SightWorld, me: &Me, id: u64, guess: V3) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.SenseComponent.SimulateSighting");
        let Some(body) = w.body(id) else { return };
        let u = status::Update { me_pos: me.position, me_fwd: math::rotate(me.rotation, [0.0, 0.0, 1.0]), target: &body, now: me.now, watched_angle: self.params.watched_angle, aimed_at_angle: self.params.aimed_at_angle };
        match self.memory.get_mut(id) {
            Some(st) if !st.is_visible() || !st.is_aware() => st.update(&u, false, 0.01, 0.0, Some(guess), Some(1.0)),
            Some(_) => {}
            None => {
                let mut st = Status::default();
                st.update(&u, false, 0.01, 0.0, Some(guess), Some(1.0));
                self.memory.insert(id, st);
            }
        }
    }

    /// port: Rust.Ai.Gen2.SenseComponent.Hurt
    /// (`BaseNPC2.Hurt`, after `NoteAttacker`.) `draw` = its `Random.Range(0, 360)`, drawn only
    /// for a targetable attacker.
    pub fn hurt(&mut self, senses: &mut Senses, w: &impl SightWorld, me: &Me, attacker: u64, draw: impl FnOnce() -> f32) {
        let Some(f) = w.facts(attacker).filter(|f| senses.can_target(Some(f), me.now)) else { return };
        let Some(at) = w.body(attacker).map(|b| b.position) else { return };
        let guess = math::add(at, angle_axis_forward(draw()).map(|x| x * 5.0));
        self.simulate_sighting(w, me, attacker, guess);
        if senses.target.is_none() {
            senses.try_set_target(Some(&f), false, me.now);
        } else if senses.target != Some(attacker)
            && !senses.switched_recently(me.now)
            && math::distance(me.position, at) < 50.0
            && senses.try_set_target(Some(&f), true, me.now)
        {
            senses.last_switch_to_aggressor = Some(me.now);
        }
    }

    /// port: Rust.Ai.Gen2.SenseComponent.Tick
    /// `near` = `GetPlayersAndBrainsInSphere(position, long range)` in the grid's order. Returns
    /// false when the refresh interval turned it away.
    pub fn tick(&mut self, senses: &mut Senses, w: &mut impl SightWorld, me: &Me, near: &[u64]) -> bool {
        self.tick_with(senses, w, me, near, |_, _| {})
    }

    /// `tick` with `detect` = its TickHearing, TickFoodDetection and TickFireDetection, run after
    /// the sight pass and before ForgetOldAttackers.
    pub fn tick_with(&mut self, senses: &mut Senses, w: &mut impl SightWorld, me: &Me, near: &[u64], detect: impl FnOnce(&mut Self, &mut Senses)) -> bool {
        self.tick_observed(senses, w, me, near, |_, _, _| {}, detect)
    }

    /// `tick_with` with `observer` = `Observer.OnPlayerSensed(player, deltaTime)` (the host's
    /// `ISenseObserver`), called per non-NPC player in `near` before its visibility update.
    pub fn tick_observed(
        &mut self,
        senses: &mut Senses,
        w: &mut impl SightWorld,
        me: &Me,
        near: &[u64],
        mut observer: impl FnMut(&mut Senses, u64, f32),
        detect: impl FnOnce(&mut Self, &mut Senses),
    ) -> bool {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.SenseComponent.Tick");
        let now = me.now;
        if now < self.next_refresh {
            return false;
        }
        let dt = (now - *self.last_tick.get_or_insert(now)) as f32;
        self.last_tick = Some(now);
        self.has_player = false;
        let mut updated = Vec::new();
        for &id in near.iter().filter(|&&id| id != me.id) {
            let f = w.facts(id);
            if f.as_ref().is_some_and(Facts::non_npc_player) {
                self.has_player = true;
                observer(senses, id, dt);
            }
            if let Some(f) = &f {
                self.allies.note(senses, f, now);
            }
            if senses.can_target(f.as_ref(), now) && self.update_entity(senses, w, me, id, dt) {
                updated.push(id);
            }
        }
        for id in self.memory.keys() {
            let Some(st) = self.memory.get(id) else { continue };
            let gone = !senses.can_target(w.facts(id).as_ref(), now);
            if gone || (!st.is_visible() && st.time_not_visible > senses.forget_after && !senses.hurt_us_recently(id, now)) {
                if senses.target == Some(id) {
                    senses.clear_target();
                }
                self.forget(id);
            } else if !updated.contains(&id) {
                if me.in_combat {
                    self.update_entity(senses, w, me, id, dt);
                } else if st.is_visible() {
                    let Some(body) = w.body(id) else { continue };
                    let u = status::Update { me_pos: me.position, me_fwd: math::rotate(me.rotation, [0.0, 0.0, 1.0]), target: &body, now, watched_angle: self.params.watched_angle, aimed_at_angle: self.params.aimed_at_angle };
                    if let Some(st) = self.memory.get_mut(id) {
                        st.update(&u, false, dt, 0.0, None, None);
                    }
                }
            }
        }
        detect(self, senses);
        senses.forget_old_attackers(|id| w.facts(id).is_some(), now);
        self.tick_targeting(senses, w, me);
        let fast = senses.should_refresh_fast(self.has_player, senses.target.and_then(|t| w.facts(t)).is_some_and(|f| f.non_npc_player()));
        self.next_refresh = now + f64::from(if fast { self.params.min_refresh } else { self.params.max_refresh });
        true
    }

    /// `TickTargeting` over the memory: an invalid target is cleared and forgotten first.
    fn tick_targeting(&mut self, senses: &mut Senses, w: &impl SightWorld, me: &Me) {
        if let Some(t) = senses.target
            && !senses.can_target(w.facts(t).as_ref(), me.now)
        {
            self.forget(t);
            senses.clear_target();
        }
        let memory: Vec<Seen> = self
            .memory
            .iter()
            .filter_map(|(id, st)| {
                let facts = Facts { position: w.body(id)?.position, ..w.facts(id)? };
                Some(Seen { facts, clarity: st.clarity, time_visible: st.time_visible, time_not_visible: st.time_not_visible, predicted: st.predicted })
            })
            .collect();
        let target = senses.target.and_then(|t| w.facts(t));
        senses.tick_targeting(target.as_ref(), &memory, |x| me.distance(x), me.now);
    }
}

/// `Quaternion.AngleAxis(deg, Vector3.up) * Vector3.forward`.
fn angle_axis_forward(deg: f32) -> V3 {
    math::rotate(rsf_unity::arr::arr4(rsf_unity::unity::angle_axis(deg, rsf_physics::Vec3::UP)), [0.0, 0.0, 1.0])
}
