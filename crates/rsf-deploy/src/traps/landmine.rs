//! The landmine: triggered by a player entering while armed, exploding when the trigger empties
//! (or 0.1–0.3 s after it dies), disarmed by anyone but its trigger player (15 % it goes off).

use rsf_vectors::format::f32_val;
use serde_json::Value;

use super::{Kind, LandmineDef, Trap, TrapEnv, arm, armed, flags, triggered};
use crate::env::{traced, traced_on};

/// `Landmine.Explode`'s RadiusDamage layer mask.
pub const EXPLOSION_LAYERS: i32 = 2_263_296;

/// port: Landmine.Trigger — `player`: the entering player's net id and userID.
pub fn trigger(env: &mut dyn TrapEnv, t: &mut Trap, player: Option<(u64, u64)>) {
    let ply = player.map_or(Value::Null, |p| Value::from(p.0));
    traced(env, "Landmine.Trigger", t.id, &[("ply", ply)], |env| {
        if let Some((_, userid)) = player {
            t.trigger_player = userid;
        }
        env.set_flag(t, flags::OPEN, true);
        env.send_network_update(t.id);
    })
}

/// port: Landmine.OnEmpty (a bear trap's is BaseTrap's: nothing)
pub fn on_empty(env: &mut dyn TrapEnv, t: &mut Trap) {
    let f = format!("{}.OnEmpty", t.kind.class());
    traced(env, &f, t.id, &[], |env| {
        if t.kind != Kind::Landmine {
            return;
        }
        if t.blocked {
            arm(env, t);
            t.blocked = false;
        } else if triggered(env, t) {
            env.invoke(t.id, "TryExplode", 0.05);
        }
    })
}

/// port: Landmine.TryExplode
pub fn try_explode(env: &mut dyn TrapEnv, t: &mut Trap, def: &LandmineDef) {
    traced(env, "Landmine.TryExplode", t.id, &[], |env| {
        if armed(env, t) {
            explode(env, t, def);
        }
    })
}

fn vec3(v: [f32; 3]) -> Value {
    Value::Array(v.iter().map(|&x| f32_val(x)).collect())
}

/// port: Landmine.Explode — `health = +∞` and the effect are [`TrapEnv::radius_damage`]'s.
pub fn explode(env: &mut dyn TrapEnv, t: &mut Trap, def: &LandmineDef) {
    traced(env, "Landmine.Explode", t.id, &[], |env| {
        let center = env.center_point(t);
        let args = [
            ("attackingPlayer", Value::from(t.id)),
            ("pos", vec3(center)),
            ("minradius", f32_val(def.min_radius)),
            ("radius", f32_val(def.radius)),
            ("layers", Value::from(EXPLOSION_LAYERS)),
            ("useLineOfSight", Value::from(true)),
            ("damage.*.type", Value::Array(def.damage.iter().map(|d| Value::from(d.0)).collect())),
            ("damage.*.amount", Value::Array(def.damage.iter().map(|d| f32_val(d.1)).collect())),
        ];
        traced_on(env, "DamageUtil.RadiusDamage", None, &args, |env| env.radius_damage(t, def, center));
        let args = [("position", vec3(center)), ("value", Value::from(def.vibration_level))];
        traced_on(env, "SeismicSensor.Notify", None, &args, |env| env.seismic_notify(center, def.vibration_level));
        if !env.is_destroyed(t.id) {
            kill(env, t.id);
        }
    })
}

/// `Kill()`, traced.
fn kill(env: &mut dyn TrapEnv, ent: u64) {
    traced(env, "BaseNetworkable.Kill", ent, &[("mode", Value::from(0))], |env| env.kill(ent))
}

/// port: Landmine.OnDied — no `base.OnDied`: the mine stays until its delayed `Explode` kills it.
pub fn on_died(env: &mut dyn TrapEnv, t: &Trap) {
    traced(env, "Landmine.OnDied", t.id, &[], |env| {
        let delay = env.random_range(0.1, 0.3);
        env.invoke(t.id, "Explode", delay);
    })
}

/// port: Landmine.RPC_Disarm (MaxDistance 3 is the caller's) — `player`: (net id, userID). A
/// disarm gives the mine's item back and kills it.
pub fn rpc_disarm(env: &mut dyn TrapEnv, t: &mut Trap, player: (u64, u64)) {
    traced(env, "Landmine.RPC_Disarm", t.id, &[], |env| {
        if player.1 == t.trigger_player || !armed(env, t) || !triggered(env, t) {
            return;
        }
        if env.random_range_int(0, 100) < 15 {
            env.invoke(t.id, "TryExplode", 0.05);
            return;
        }
        if t.has(flags::ON) {
            env.set_flag(t, flags::ON, false);
            env.send_network_update(t.id);
        }
        // GiveItemReason.PickedUp
        let args = [("reason", Value::from(2)), ("item.amount", Value::from(1))];
        traced(env, "BasePlayer.GiveItem", player.0, &args, |env| env.give_landmine(player.0));
        kill(env, t.id);
    })
}

/// port: Landmine.Save — `landmine.triggeredID`, network only.
pub fn save(t: &Trap, for_disk: bool) -> Option<u64> {
    (!for_disk).then_some(t.trigger_player)
}
