//! Traps vectors: the trap node of `pre` built, the port run, its flags, `blocked`,
//! `triggerPlayerID`, `hurtTarget` (cleared) and invokes after. Engine leaves answer from the
//! vector's recorded callees: `CenterPoint` (RadiusDamage's `pos`), which `OnAttacked` override a
//! target dispatches to, the entered player's userID (`ToBaseEntity`). Draws nested in the engine's
//! parts (DecayEntity.ServerInit, a player's OnAttacked, RadiusDamage's self-hit → OnDied) leave
//! `Random.state` unmodelled there.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use rsf_vectors::check::Observed;
use rsf_vectors::{Node, Trace, Vector};
use serde_json::{Map, Value};

use super::oracle::{Oracle, UNRECORDED};
use crate::env::{Env, Ret};
use crate::rng::UnityRandom;
use crate::traps::{self, Kind, LandmineDef, Trap, TrapEnv, damage::COUNT};

const KNOWN: [&str; 21] = [
    "BaseTrap.Arm", "BearTrap.Arm", "BearTrap.Armed", "BearTrap.DelayedFire", "BearTrap.Fire", "BearTrap.ObjectEntered",
    "BearTrap.OnAttacked", "BearTrap.RPC_Arm", "BearTrap.RadialResetCorpses", "BearTrap.ServerInit", "Landmine.Arm",
    "Landmine.Armed", "Landmine.Explode", "Landmine.ObjectEntered", "Landmine.OnDied", "Landmine.OnEmpty",
    "Landmine.RPC_Disarm", "Landmine.ServerInit", "Landmine.Trigger", "Landmine.Triggered", "Landmine.TryExplode",
];

/// Fns whose draws are the engine's (see the module doc).
const ENGINE_DRAWS: [&str; 5] = ["BearTrap.ServerInit", "Landmine.ServerInit", "BearTrap.DelayedFire", "Landmine.Explode", "Landmine.TryExplode"];

/// Set by ObjectEntered, read by DelayedFire: the entered GameObject is the engine's.
pub const HURT_TARGET: &str = "hurtTarget.transform.position";

pub fn run(v: &Vector, probed: &HashSet<String>) -> Option<Result<Observed, String>> {
    if !KNOWN.contains(&v.f.as_str()) {
        return None;
    }
    let id = v.ent?;
    let mut env = TrapOracle::new(v, probed);
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| call(&mut env, v, id)));
    Some(match run {
        Ok(r) => r.map(|ret| env.observe(id, ret)),
        Err(e) => match e.downcast_ref::<String>() {
            Some(m) if m.starts_with(UNRECORDED) => Err(m.clone()),
            _ => std::panic::resume_unwind(e),
        },
    })
}

fn f32_at(x: &Value) -> Option<f32> {
    x.as_str()?.strip_prefix("0x").and_then(|s| u32::from_str_radix(s, 16).ok()).map(f32::from_bits)
}

fn f32_of(n: &Node, k: &str) -> Option<f32> {
    n.v.get(k).and_then(f32_at)
}

fn vec3(x: Option<&Value>) -> Option<[f32; 3]> {
    let a = x?.as_array()?;
    Some([f32_at(a.first()?)?, f32_at(a.get(1)?)?, f32_at(a.get(2)?)?])
}

/// `BasePlayer.UserIDString` (`userID` is an EncryptedValue the probe can't encode).
fn user_id(x: Option<&Value>) -> Option<u64> {
    x?.as_str()?.parse().ok()
}

fn trap_of(n: &Node) -> Result<Trap, String> {
    let kind = match n.ty.as_str() {
        "BearTrap" => Kind::BearTrap,
        "Landmine" => Kind::Landmine,
        t => return Err(format!("not a trap: {t}")),
    };
    let pos = vec3(n.v.get("transform.position")).ok_or("transform.position not recorded")?;
    let mut t = Trap::new(n.id.ok_or("node id")?, kind, pos);
    t.flags = n.v.get("flags").and_then(Value::as_i64).unwrap_or(0) as i32;
    t.blocked = n.v.get("blocked").and_then(Value::as_bool).unwrap_or(false);
    t.trigger_player = n.v.get("triggerPlayerID").and_then(Value::as_u64).unwrap_or(0);
    Ok(t)
}

fn def_of(n: &Node) -> LandmineDef {
    let ints = n.v.get("damageTypes.*.type").and_then(Value::as_array).cloned().unwrap_or_default();
    let amounts = n.v.get("damageTypes.*.amount").and_then(Value::as_array).cloned().unwrap_or_default();
    LandmineDef {
        min_radius: f32_of(n, "minExplosionRadius").unwrap_or(0.0),
        radius: f32_of(n, "explosionRadius").unwrap_or(0.0),
        damage: ints.iter().zip(&amounts).map(|(t, a)| (t.as_i64().unwrap_or(0) as i32, f32_at(a).unwrap_or(0.0))).collect(),
        vibration_level: n.v.get("vibrationLevel").and_then(Value::as_i64).unwrap_or(0) as i32,
    }
}

fn types_arg(v: &Vector) -> Result<[f32; COUNT], String> {
    let a = v.args.get("info.damageTypes.types.*").and_then(Value::as_array).ok_or("arg info.damageTypes")?;
    let mut t = [0.0; COUNT];
    for (i, x) in a.iter().take(COUNT).enumerate() {
        t[i] = f32_at(x).ok_or("damage type bits")?;
    }
    Ok(t)
}

fn call(env: &mut TrapOracle, v: &Vector, id: u64) -> Result<Option<Value>, String> {
    let n = v.pre.node(id).ok_or("no this node")?;
    let mut t = trap_of(n)?;
    let def = def_of(n);
    if n.v.get(HURT_TARGET).is_some_and(|x| !x.is_null()) {
        t.hurt_target = Some(env.attacked_target().unwrap_or(0));
    }
    let ret = match v.f.as_str() {
        "BearTrap.Armed" | "Landmine.Armed" => traps::armed(env, &t).ret(),
        "Landmine.Triggered" => traps::triggered(env, &t).ret(),
        f => {
            void(env, v, f, &mut t, &def)?;
            None
        }
    };
    env.trap = Some(t);
    Ok(ret)
}

/// The void fns.
fn void(env: &mut TrapOracle, v: &Vector, f: &str, t: &mut Trap, def: &LandmineDef) -> Result<(), String> {
    match f {
        "BaseTrap.Arm" => traps::base_arm(env, t),
        "BearTrap.Arm" | "Landmine.Arm" => traps::arm(env, t),
        "BearTrap.ServerInit" | "Landmine.ServerInit" => traps::server_init(env, t),
        "BearTrap.Fire" => traps::fire(env, t),
        "BearTrap.DelayedFire" => traps::delayed_fire(env, t),
        "BearTrap.RadialResetCorpses" => {
            let d = v.args.get("duration").and_then(f32_at).ok_or("arg duration")?;
            traps::radial_reset_corpses(env, t, d)
        }
        "BearTrap.OnAttacked" => {
            let initiator = v.args.get("info.Initiator").and_then(Value::as_u64).unwrap_or(0);
            let pos = vec3(v.args.get("info.HitPositionWorld")).ok_or("arg info.HitPositionWorld")?;
            traps::on_attacked(env, t, &types_arg(v)?, initiator, pos)
        }
        "BearTrap.RPC_Arm" => traps::rpc_arm(env, t),
        "BearTrap.ObjectEntered" | "Landmine.ObjectEntered" => {
            let (ent, user) = env.entered(v);
            traps::object_entered(env, t, ent, user)
        }
        "Landmine.Trigger" => {
            let ply = v.args.get("ply").and_then(Value::as_u64);
            let user = ply.and_then(|p| v.pre.node(p)).and_then(|p| user_id(p.v.get("UserIDString")));
            traps::trigger(env, t, ply.zip(user))
        }
        "Landmine.OnEmpty" => traps::on_empty(env, t),
        "Landmine.TryExplode" => traps::try_explode(env, t, def),
        "Landmine.Explode" => traps::explode(env, t, def),
        "Landmine.OnDied" => traps::on_died(env, t),
        "Landmine.RPC_Disarm" => {
            let p = env.disarmer().ok_or_else(|| format!("{UNRECORDED}RPC_Disarm's player"))?;
            traps::rpc_disarm(env, t, p)
        }
        f => return Err(format!("not ported: {f}")),
    }
    Ok(())
}

struct TrapOracle<'a> {
    o: Oracle<'a>,
    v: &'a Vector,
    inv: BTreeMap<u64, BTreeSet<String>>,
    rng: UnityRandom,
    trap: Option<Trap>,
    destroyed: bool,
}

impl<'a> TrapOracle<'a> {
    fn new(v: &'a Vector, probed: &HashSet<String>) -> Self {
        let inv = v.pre.nodes.iter().filter_map(|n| Some((n.id?, n.inv.iter().flatten().cloned().collect()))).collect();
        let rng = UnityRandom { s: v.pre.rng.map_or([0; 4], |s| s.map(|x| x as u32)) };
        Self { o: Oracle::new(v, probed), v, inv, rng, trap: None, destroyed: false }
    }

    /// The entity a recorded `*.OnAttacked` callee hit.
    fn attacked_target(&self) -> Option<u64> {
        self.v.calls.iter().find(|c| c.f.ends_with(".OnAttacked")).and_then(|c| c.ent)
    }

    /// ObjectEntered's entity: the recorded `Trigger`'s player (net id, its userID after) or the
    /// bear trap's later victim; nothing recorded is a non-player.
    fn entered(&self, v: &Vector) -> (u64, Option<u64>) {
        let ply = v.calls.iter().find(|c| c.f == "Landmine.Trigger").and_then(|c| c.args.get("ply")).and_then(Value::as_u64);
        let user = v.ent.and_then(|id| v.post.node(id)).and_then(|n| n.v.get("triggerPlayerID")).and_then(Value::as_u64);
        match ply {
            Some(p) => (p, user),
            None => (0, Some(0)),
        }
    }

    /// RPC_Disarm's `rpc.player`: (net id, userID).
    fn disarmer(&self) -> Option<(u64, u64)> {
        let a = &self.v.args;
        Some((a.get("rpc.player")?.as_u64()?, user_id(a.get("rpc.player.UserIDString"))?))
    }

    fn observe(mut self, id: u64, ret: Option<Value>) -> Observed {
        let mut o = Observed { ret, calls: std::mem::take(&mut self.o.trace.calls), ..Default::default() };
        // a killed trap's post node has no id: nothing of it compares
        if let Some(t) = self.trap.as_ref().filter(|_| !self.destroyed) {
            let mut m = Map::new();
            m.insert("flags".into(), Value::from(t.flags));
            if t.kind == Kind::Landmine {
                m.insert("blocked".into(), Value::from(t.blocked));
                m.insert("triggerPlayerID".into(), Value::from(t.trigger_player));
            }
            if t.hurt_target.is_none() {
                m.insert(HURT_TARGET.into(), Value::Null);
            }
            m.insert("IsDestroyed".into(), Value::from(false));
            o.nodes.insert(id, m);
            for (id, names) in self.inv {
                o.inv.insert(id, names.into_iter().collect());
            }
        }
        if !ENGINE_DRAWS.contains(&self.v.f.as_str()) {
            o.rng = Some(self.rng.s.map(i64::from));
        }
        o
    }
}

impl Env for TrapOracle<'_> {
    fn can_build(&mut self, _player: u64) -> bool {
        std::panic::panic_any(format!("{UNRECORDED}BasePlayer.CanBuild"))
    }

    fn trace(&mut self) -> Option<&mut Trace> {
        Some(&mut self.o.trace)
    }

    fn answer(&mut self, f: &str) -> Option<Value> {
        self.o.answer(f)
    }
}

impl TrapEnv for TrapOracle<'_> {
    fn set_flag(&mut self, t: &mut Trap, flag: i32, on: bool) {
        t.flags = if on { t.flags | flag } else { t.flags & !flag };
    }

    fn send_network_update(&mut self, _ent: u64) {}

    fn invoke(&mut self, ent: u64, method: &'static str, _delay: f32) {
        self.inv.entry(ent).or_default().insert(method.to_string());
    }

    fn cancel_invoke(&mut self, ent: u64, method: &'static str) {
        self.inv.entry(ent).or_default().remove(method);
    }

    fn reset_corpses(&mut self, _t: &Trap, _duration: f32) {}

    fn alive(&mut self, ent: u64) -> bool {
        ent != 0
    }

    fn on_attacked_fn(&mut self, ent: u64) -> String {
        let hit = self.v.calls.iter().find(|c| c.f.ends_with(".OnAttacked") && c.ent == Some(ent));
        hit.map_or_else(|| "BaseEntity.OnAttacked".into(), |c| c.f.clone())
    }

    fn attack(&mut self, _target: u64, _trap: u64, _types: &[f32; COUNT], _pos: [f32; 3]) {}

    fn hurt(&mut self, _ent: u64, _amount: f32) {}

    fn base_on_attacked(&mut self, _ent: u64) {}

    /// Explode's recorded RadiusDamage `pos`; under TryExplode it only feeds nested (uncompared) calls.
    fn center_point(&mut self, t: &Trap) -> [f32; 3] {
        let c = self.v.calls.iter().find(|c| c.f == "DamageUtil.RadiusDamage");
        c.and_then(|c| vec3(c.args.get("pos"))).unwrap_or(t.pos)
    }

    fn radius_damage(&mut self, _t: &Trap, _def: &LandmineDef, _center: [f32; 3]) {}

    fn seismic_notify(&mut self, _center: [f32; 3], _vibration: i32) {}

    fn is_destroyed(&mut self, _ent: u64) -> bool {
        self.destroyed
    }

    fn kill(&mut self, _ent: u64) {
        self.destroyed = true;
    }

    fn give_landmine(&mut self, _player: u64) {}

    fn random_range_int(&mut self, min: i32, max: i32) -> i32 {
        self.rng.range_int(min, max)
    }

    fn random_range(&mut self, min: f32, max: f32) -> f32 {
        self.rng.range(min, max)
    }
}
