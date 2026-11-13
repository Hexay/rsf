//! `HumanNPC.AttackTick` / `NPCPlayer.TriggerDown` vectors: the fire timeline's fields on the
//! NPC's node, the held weapon under `GetHeldEntity().…`, `CenterPoint()` on the target's node;
//! `IsTargetInRange`, `ServerUse` and reloads answered from the record, `TriggerDown`'s pending
//! invoke from the node's invokes.

use std::collections::HashSet;

use rsf_ai::math::V3;
use rsf_vectors::check::Observed;
use rsf_vectors::format::f32_val;
use rsf_vectors::Vector;
use serde_json::{Map, Value};

use super::host_impl::unrecorded;
use super::oracle::Oracle;
use super::value::{f, v3};
use crate::weapons::{Arms, Fire, Weapon, WeaponKind};

const FIELDS: [&str; 4] = ["targetAimedDuration", "triggerEndTime", "nextTriggerTime", "lastGunShotTime"];
const TRIGGER_DOWN: &str = "TriggerDown";
/// Probed calls the port makes itself.
const OWN: [&str; 4] = ["HumanNPC.IsTargetInRange", "NPCPlayer.TriggerDown", "BaseProjectile.ServerReload", "FlameThrower.ServerReload"];

struct Gun<'o, 'v> {
    o: &'o mut Oracle<'v>,
    /// `TriggerDown` pending on the owner.
    invoking: bool,
    /// A shot ran: its aim-cone draws are unrecorded, so Random after it is not compared.
    shot: bool,
}

impl Arms for Gun<'_, '_> {
    fn time(&self) -> f32 {
        crate::host::Host::time(self.o)
    }
    fn eyes_position(&mut self) -> V3 {
        self.o.this_v("eyes.position").and_then(v3).unwrap_or_else(|| unrecorded("eyes.position"))
    }
    fn eyes_forward(&mut self) -> V3 {
        crate::nav::Nav::eyes_body_forward(self.o)
    }
    fn center_point(&mut self, t: u64) -> V3 {
        self.o.node_v(t, "CenterPoint()").and_then(v3).unwrap_or_else(|| unrecorded("CenterPoint()"))
    }
    fn is_target_in_range(&mut self, t: u64) -> (bool, f32) {
        let owner = self.o.owner;
        let r = self.o.leaf("HumanNPC.IsTargetInRange", Some(owner), &[("entity", Value::from(t))]);
        // `out dist` = Vector3.Distance(target, owner), unrecorded: from the nodes.
        let dist = self.o.position_of(t).zip(self.o.position_of(owner)).map_or(f32::NAN, |(a, b)| rsf_ai::math::distance(a, b));
        (r.as_bool().unwrap_or(false), dist)
    }
    fn weapon(&mut self) -> Option<Weapon> {
        let g = |k: &str| self.o.this_v(&format!("GetHeldEntity().{k}"));
        self.o.this_v("GetHeldEntity()")?;
        let kind = match (g("primaryMagazine.contents").and_then(Value::as_i64), g("ammo").and_then(Value::as_i64)) {
            (Some(c), _) => WeaponKind::Projectile { contents: c as i32, next_attack_time: g("NextAttackTime").map_or(0.0, f) },
            (None, Some(a)) => WeaponKind::FlameThrower { ammo: a as i32 },
            _ => WeaponKind::Other,
        };
        Some(Weapon {
            kind,
            attack_length_min: g("attackLengthMin").map_or(0.0, f),
            attack_length_max: g("attackLengthMax").map_or(0.0, f),
            attack_spacing: g("attackSpacing").map_or(0.0, f),
        })
    }
    fn server_reload(&mut self) {
        let held = self.o.this_v("GetHeldEntity()").and_then(Value::as_u64);
        let name = if matches!(self.weapon().map(|w| w.kind), Some(WeaponKind::FlameThrower { .. })) {
            "FlameThrower.ServerReload"
        } else {
            "BaseProjectile.ServerReload"
        };
        self.o.leaf(name, held, &[]);
    }
    /// The shot is the engine's and its probe never binds (the virtual's overrides): the probed
    /// calls inside it (`InSafeZone`, `SetPlayerFlag`) are copied from the record up to the next
    /// call of the port's own.
    fn server_use(&mut self, _damage_scale: f32) {
        let start = self.o.trace.calls.len();
        let shot = self.o.v.calls.iter().skip(start).take_while(|c| !OWN.contains(&c.f.as_str()));
        let shot: Vec<_> = shot.cloned().collect();
        self.o.trace.calls.extend(shot);
        self.shot = true;
    }
    fn begin(&mut self, fname: &'static str) {
        let owner = self.o.owner;
        self.o.trace.enter(fname, Some(owner), &[]);
    }
    fn end(&mut self) {
        self.o.trace.exit(None);
    }
    fn is_invoking_trigger_down(&mut self) -> bool {
        self.invoking
    }
    fn invoke_trigger_down(&mut self) {
        self.invoking = true;
    }
    fn cancel_trigger_down(&mut self) {
        self.invoking = false;
    }
    fn range(&mut self, min: f32, max: f32) -> f32 {
        self.o.rng.range(min, max)
    }
}

/// port: HumanNPC.AttackTick
/// Also `NPCPlayer.TriggerDown` (its invoke repeat).
pub fn run(v: &Vector, probed: &HashSet<String>) -> Result<Observed, String> {
    let owner = v.ent.ok_or("no this id")?;
    let mut o = Oracle::new(v, probed, owner);
    if o.this_v("targetAimedDuration").is_none() {
        return Err("no fire-timeline state (pre-npc7 capture)".into());
    }
    let mut fire = Fire {
        target_aimed_duration: o.this_f("targetAimedDuration"),
        trigger_end_time: o.this_f("triggerEndTime"),
        next_trigger_time: o.this_f("nextTriggerTime"),
        last_gun_shot_time: o.this_f("lastGunShotTime"),
        short_range: o.this_f("shortRange"),
        attack_length_max_short_range_scale: o.this_f("attackLengthMaxShortRangeScale"),
        damage_scale: o.this_f("damageScale"),
    };
    let pre_inv = v.pre.node(owner).and_then(|n| n.inv.clone()).unwrap_or_default();
    let invoking = pre_inv.iter().any(|n| n == TRIGGER_DOWN);
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut g = Gun { o: &mut o, invoking, shot: false };
        g.o.trace.enter(&v.f, Some(owner), &[]);
        if v.f == "NPCPlayer.TriggerDown" {
            fire.trigger_down(&mut g);
        } else {
            let delta = v.args.get("delta").map_or(0.0, f);
            let target = v.args.get("target").and_then(Value::as_u64);
            let los = v.args.get("targetIsLOS").and_then(Value::as_bool).unwrap_or(false);
            fire.tick_attack(&mut g, delta, target, los);
        }
        g.o.trace.exit(None);
        (g.invoking, g.shot)
    }));
    let (invoking, shot) = match run {
        Ok(x) => x,
        Err(e) => {
            return match e.downcast_ref::<String>() {
                Some(m) if m.starts_with(super::UNRECORDED) => Err(m.clone()),
                _ => std::panic::resume_unwind(e),
            };
        }
    };
    let mut m = Map::new();
    let vals = [fire.target_aimed_duration, fire.trigger_end_time, fire.next_trigger_time, fire.last_gun_shot_time];
    for (k, x) in FIELDS.iter().zip(vals) {
        m.insert((*k).into(), f32_val(x));
    }
    // A shot's own invoke changes (a scientist's radio chatter cancelled) are the engine's: post's.
    let post_inv = v.post.node(owner).and_then(|n| n.inv.clone()).filter(|_| shot);
    let mut inv: Vec<String> = post_inv.unwrap_or(pre_inv).into_iter().filter(|n| n != TRIGGER_DOWN).collect();
    if invoking {
        inv.push(TRIGGER_DOWN.into());
    }
    inv.sort();
    let mut obs = Observed { rng: (!shot).then(|| o.rng_state()), ..Default::default() };
    obs.nodes.insert(owner, m);
    if v.pre.node(owner).is_some_and(|n| n.inv.is_some()) {
        obs.inv.insert(owner, inv);
    }
    obs.calls = std::mem::take(&mut o.trace.calls);
    Ok(obs)
}
