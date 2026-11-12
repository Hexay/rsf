//! `BaseTrap.Arm` and the bear trap: springing on an entered entity, re-arming, firing on a big hit.

use serde_json::Value;

use super::damage::{BITE, BLUNT, COUNT, SLASH, STAB};
use super::{Trap, TrapEnv, arm, armed, flags};
use crate::env::traced;

/// port: BaseTrap.Arm
pub fn base_arm(env: &mut dyn TrapEnv, t: &mut Trap) {
    traced(env, "BaseTrap.Arm", t.id, &[], |env| {
        env.set_flag(t, flags::ON, true);
        env.send_network_update(t.id);
    })
}

/// port: BearTrap.RadialResetCorpses — the corpses within 5 m keep `duration` more seconds.
pub fn radial_reset_corpses(env: &mut dyn TrapEnv, t: &Trap, duration: f32) {
    let args = [("duration", rsf_vectors::format::f32_val(duration))];
    traced(env, "BearTrap.RadialResetCorpses", t.id, &args, |env| env.reset_corpses(t, duration))
}

/// port: BearTrap.Fire
pub fn fire(env: &mut dyn TrapEnv, t: &mut Trap) {
    traced(env, "BearTrap.Fire", t.id, &[], |env| {
        env.set_flag(t, flags::ON, false);
        env.send_network_update(t.id);
    })
}

/// The probe's `info` watch of a hit: damage types, initiator, hit position.
fn hit_args(types: &[f32; COUNT], initiator: u64, pos: [f32; 3]) -> [(&'static str, Value); 3] {
    let f = rsf_vectors::format::f32_val;
    [
        ("info.damageTypes.types.*", Value::Array(types.iter().map(|&x| f(x)).collect())),
        ("info.Initiator", Value::from(initiator)),
        ("info.HitPositionWorld", Value::Array(pos.iter().map(|&x| f(x)).collect())),
    ]
}

/// port: BearTrap.DelayedFire — the entered entity takes Bite 50 + Stab 30 from the trap (at its
/// position), then corpses reset, the trap fires and takes 25.
pub fn delayed_fire(env: &mut dyn TrapEnv, t: &mut Trap) {
    traced(env, "BearTrap.DelayedFire", t.id, &[], |env| {
        if let Some(target) = t.hurt_target.take()
            && env.alive(target)
        {
            let mut types = [0.0f32; COUNT];
            types[BITE] = 50.0;
            types[STAB] += 30.0;
            let f = env.on_attacked_fn(target);
            traced(env, &f, target, &hit_args(&types, t.id, t.pos), |env| env.attack(target, t.id, &types, t.pos));
        }
        radial_reset_corpses(env, t, 1800.0);
        fire(env, t);
        let args = [("amount", rsf_vectors::format::f32_val(25.0)), ("type", Value::Null), ("attacker", Value::Null), ("useProtection", Value::Null)];
        traced(env, "BaseCombatEntity.Hurt", t.id, &args, |env| env.hurt(t.id, 25.0));
    })
}

/// `DamageTypeList.Total`
pub fn total(types: &[f32; COUNT]) -> f32 {
    types.iter().filter(|x| x.is_finite()).sum()
}

/// `DamageTypeList.IsMeleeType`: the majority type (the last of equal maxima) is Blunt, Slash or Stab.
pub fn is_melee_type(types: &[f32; COUNT]) -> bool {
    let (mut result, mut max) = (0, 0.0f32);
    for (i, &x) in types.iter().enumerate() {
        if x.is_finite() && x >= max {
            result = i;
            max = x;
        }
    }
    matches!(result, BLUNT | SLASH | STAB)
}

/// port: BearTrap.OnAttacked — a melee hit over 20 or any hit over 30 springs it; then
/// `BaseCombatEntity.OnAttacked`.
pub fn on_attacked(env: &mut dyn TrapEnv, t: &mut Trap, types: &[f32; COUNT], initiator: u64, pos: [f32; 3]) {
    traced(env, "BearTrap.OnAttacked", t.id, &hit_args(types, initiator, pos), |env| {
        let n = total(types);
        if (is_melee_type(types) && n > 20.0) || n > 30.0 {
            fire(env, t);
        }
        traced(env, "BaseCombatEntity.OnAttacked", t.id, &hit_args(types, initiator, pos), |env| env.base_on_attacked(t.id));
    })
}

/// port: BearTrap.RPC_Arm (MaxDistance 3 is the caller's)
pub fn rpc_arm(env: &mut dyn TrapEnv, t: &mut Trap) {
    traced(env, "BearTrap.RPC_Arm", t.id, &[], |env| {
        if !armed(env, t) {
            arm(env, t);
        }
    })
}
