//! The NPC's fire timeline: `HumanNPC.TickAttack` (aim time, burst cancel) over `NPCPlayer`'s
//! `ShotTest` / `TriggerDown` / `CancelBurst`. The shot itself (`AttackEntity.ServerUse`: aim
//! cone, projectiles, hits) and reloads are the engine's ([`Arms`]).

use rsf_ai::math::{dot, normalized, sub, V3};

/// `NPCPlayer` / `HumanNPC` fields the timeline reads and writes.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Fire {
    pub target_aimed_duration: f32,
    pub trigger_end_time: f32,
    pub next_trigger_time: f32,
    pub last_gun_shot_time: f32,
    pub short_range: f32,
    pub attack_length_max_short_range_scale: f32,
    pub damage_scale: f32,
}

/// The held `AttackEntity`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Weapon {
    pub kind: WeaponKind,
    pub attack_length_min: f32,
    pub attack_length_max: f32,
    pub attack_spacing: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WeaponKind {
    /// `BaseProjectile`: `primaryMagazine.contents`, `NextAttackTime`.
    Projectile { contents: i32, next_attack_time: f32 },
    FlameThrower { ammo: i32 },
    Other,
}

pub trait Arms {
    fn time(&self) -> f32;
    fn eyes_position(&mut self) -> V3;
    /// `eyes.BodyForward()`.
    fn eyes_forward(&mut self) -> V3;
    /// `target.CenterPoint()`.
    fn center_point(&mut self, target: u64) -> V3;
    /// `IAIAttack.IsTargetInRange(target, out dist)`.
    fn is_target_in_range(&mut self, target: u64) -> (bool, f32);
    /// `GetHeldEntity() as AttackEntity`.
    fn weapon(&mut self) -> Option<Weapon>;
    /// `BaseProjectile` / `FlameThrower.ServerReload`.
    fn server_reload(&mut self);
    /// `AttackEntity.ServerUse(new HeldEntityServerUseParams(damageScale, 1, null))`.
    fn server_use(&mut self, damage_scale: f32);
    fn is_invoking_trigger_down(&mut self) -> bool;
    /// `InvokeRepeating(TriggerDown, 0, 0.01)`.
    fn invoke_trigger_down(&mut self);
    fn cancel_trigger_down(&mut self);
    /// `UnityEngine.Random.Range(min, max)`.
    fn range(&mut self, min: f32, max: f32) -> f32;
    /// A probe's view of ShotTest's own `TriggerDown` call.
    fn begin(&mut self, _f: &'static str) {}
    fn end(&mut self) {}
}

/// `Mathf.Approximately`.
fn approximately(a: f32, b: f32) -> bool {
    (b - a).abs() < (1e-6 * a.abs().max(b.abs())).max(f32::EPSILON * 8.0)
}

impl Fire {
    /// port: HumanNPC.TickAttack
    /// Via `AttackTick(delta, target, targetIsLOS)`; `target` = it `as BaseCombatEntity`.
    pub fn tick_attack(&mut self, h: &mut dyn Arms, delta: f32, target: Option<u64>, los: bool) {
        let Some(t) = target else { return };
        let eyes = h.eyes_position();
        let fwd = h.eyes_forward();
        let num = dot(fwd, normalized(sub(h.center_point(t), eyes)));
        if los {
            if num > 0.2 {
                self.target_aimed_duration += delta;
            }
        } else {
            if num < 0.5 {
                self.target_aimed_duration = 0.0;
            }
            self.cancel_burst(h, 0.2);
        }
        if self.target_aimed_duration >= 0.2 && los {
            let (in_range, dist) = h.is_target_in_range(t);
            if in_range {
                self.shot_test(h, dist);
            }
        } else {
            self.cancel_burst(h, 0.2);
        }
    }

    /// port: NPCPlayer.ShotTest
    pub fn shot_test(&mut self, h: &mut dyn Arms, target_dist: f32) -> bool {
        let Some(w) = h.weapon() else { return false };
        match w.kind {
            WeaponKind::Projectile { contents, .. } if contents <= 0 => {
                h.server_reload();
                return false;
            }
            WeaponKind::Projectile { next_attack_time, .. } if next_attack_time > h.time() => return false,
            WeaponKind::FlameThrower { ammo } if ammo <= 0 => {
                h.server_reload();
                return false;
            }
            _ => {}
        }
        if !approximately(w.attack_length_min, -1.0) {
            if h.is_invoking_trigger_down() || h.time() < self.next_trigger_time {
                return true;
            }
            h.invoke_trigger_down();
            let max = if target_dist <= self.short_range {
                w.attack_length_max * self.attack_length_max_short_range_scale
            } else {
                w.attack_length_max
            };
            self.trigger_end_time = h.time() + h.range(w.attack_length_min, max);
            h.begin("NPCPlayer.TriggerDown");
            self.trigger_down(h);
            h.end();
            return true;
        }
        h.server_use(self.damage_scale);
        self.last_gun_shot_time = h.time();
        true
    }

    /// port: NPCPlayer.TriggerDown
    /// Also each repeat of its 0.01 s invoke.
    pub fn trigger_down(&mut self, h: &mut dyn Arms) {
        let w = h.weapon();
        if w.is_some() {
            h.server_use(self.damage_scale);
        }
        let now = h.time();
        self.last_gun_shot_time = now;
        if now > self.trigger_end_time {
            h.cancel_trigger_down();
            self.next_trigger_time = now + w.map_or(1.0, |w| w.attack_spacing);
        }
    }

    /// port: NPCPlayer.CancelBurst
    pub fn cancel_burst(&mut self, h: &mut dyn Arms, delay: f32) {
        let t = f64::from(h.time()) + f64::from(delay);
        if f64::from(self.trigger_end_time) > t {
            self.trigger_end_time = t as f32;
        }
    }
}
