//! Turrets vectors: the gun trap / flame turret / auto turret node of `pre` built, the port run,
//! its modelled fields after (flags, timers, sweep, fuel, inventory amounts, auth, RC id). Engine
//! leaves: the trigger contents and each occupant from the graph, the cached privilege from the
//! node (a recorded one skips: privilege auth is not modelled), the sight trace from the recorded
//! `CheckTrigger` return (the first occupant traced sees the turret iff it returned true: the
//! loop stops there either way). Bullets, flames, radius damage and fireballs are the engine's;
//! the targets they hurt (`IsAlive()`, the trigger leaving) are not compared, nor `Random.state`
//! under the shots and flames (aim cone, fireball spread).

use std::collections::HashSet;

use rsf_vectors::check::Observed;
use rsf_vectors::{Node, Vector};
use serde_json::{Map, Value};

use super::oracle::UNRECORDED;
use super::turrets_env::{Item, TurretOracle, f32_of, vec3};
use crate::env::Ret;
use crate::turrets::{auto, flame, gun_trap};

const KNOWN: [&str; 23] = [
    "GunTrap.ServerThink", "GunTrap.GunTrapScanWorkQueue.RunJob", "GunTrap.ServerInit", "GunTrap.DoServerDestroy",
    "GunTrap.CanFire", "GunTrap.UseAmmo", "GunTrap.CheckTrigger", "GunTrap.SetTriggered", "GunTrap.FireWeapon",
    "FlameTurret.ServerThink", "FlameTurret.UpdateFlameTurretWorkQueue.RunJob", "FlameTurret.ServerInit",
    "FlameTurret.MovementUpdate", "FlameTurret.GetSpinSpeed", "FlameTurret.GetFuelAmount", "FlameTurret.HasFuel",
    "FlameTurret.CheckTrigger", "FlameTurret.SetTriggered", "FlameTurret.UseFuel", "FlameTurret.DoFlame",
    "AutoTurret.UpdateIdentifier", "AutoTurret.OnEntityEnterTrigger", "AutoTurret.PostServerLoad",
];

/// Fns whose `Random.state` after is the engine's (see the module doc).
const ENGINE_DRAWS: [&str; 10] = [
    "GunTrap.ServerThink", "GunTrap.GunTrapScanWorkQueue.RunJob", "GunTrap.FireWeapon", "GunTrap.ServerInit",
    "GunTrap.DoServerDestroy", "FlameTurret.ServerThink", "FlameTurret.UpdateFlameTurretWorkQueue.RunJob",
    "FlameTurret.DoFlame", "FlameTurret.ServerInit", "AutoTurret.PostServerLoad",
];

/// Engine-side writes the oracle doesn't model: a target's death, the trigger's contents.
pub fn ignored(field: &str) -> bool {
    matches!(field, "IsAlive()" | "trigger.entityContents")
}

pub fn run(v: &Vector, probed: &HashSet<String>) -> Option<Result<Observed, String>> {
    if !KNOWN.contains(&v.f.as_str()) {
        return None;
    }
    // a work queue's RunJob: `this` is the queue, the turret its arg
    let id = v.ent.or_else(|| v.args.get("entity").and_then(Value::as_u64))?;
    let mut env = match TurretOracle::new(v, probed, id) {
        Ok(e) => e,
        Err(e) => return Some(Err(e)),
    };
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| call(&mut env, v, id)));
    Some(match run {
        Ok(r) => r.map(|(ret, fields)| observe(env, v, id, ret, fields)),
        Err(e) => match e.downcast_ref::<String>() {
            Some(m) if m.starts_with(UNRECORDED) => Err(m.clone()),
            _ => std::panic::resume_unwind(e),
        },
    })
}

fn i32_of(n: &Node, k: &str) -> i32 {
    n.v.get(k).and_then(Value::as_i64).unwrap_or(0) as i32
}

fn f32_or0(n: &Node, k: &str) -> f32 {
    f32_of(n, k).unwrap_or(0.0)
}

fn str_of(n: &Node, k: &str) -> String {
    n.v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned()
}

fn f32v(x: f32) -> Value {
    rsf_vectors::format::f32_val(x)
}

fn bool_arg(v: &Vector, k: &str) -> Result<bool, String> {
    v.args.get(k).and_then(Value::as_bool).ok_or_else(|| format!("arg {k}"))
}

fn f32_arg(v: &Vector, k: &str) -> Result<f32, String> {
    v.args.get(k).and_then(super::turrets_env::f32_at).ok_or_else(|| format!("arg {k}"))
}

fn privilege(n: &Node, now: f32) -> crate::turrets::CachedPrivilege {
    crate::turrets::CachedPrivilege { privilege: n.v.get("_cachedPriv").and_then(Value::as_u64), timeout: f32_of(n, "_cacheTimeout").unwrap_or(now) }
}

fn gun_trap_of(n: &Node, id: u64) -> gun_trap::GunTrap {
    let def = gun_trap::GunTrapDef {
        num_pellets: i32_of(n, "numPellets"),
        aim_cone: i32_of(n, "aimCone"),
        ammo_type: i32_of(n, "ammoType.itemid"),
        gun_fire_effect: str_of(n, "gun_fire_effect.resourcePath"),
        muzzle_bone: 0,
    };
    gun_trap::GunTrap {
        id,
        def,
        flags: i32_of(n, "flags"),
        triggered_time: f32_or0(n, "triggeredTime"),
        trigger_cooldown: f32_or0(n, "triggerCooldown"),
        privilege: privilege(n, 0.0),
    }
}

fn flame_of(n: &Node, id: u64) -> flame::FlameTurret {
    let types = n.v.get("damagePerSec.*.type").and_then(Value::as_array).cloned().unwrap_or_default();
    let amounts = n.v.get("damagePerSec.*.amount").and_then(Value::as_array).cloned().unwrap_or_default();
    let def = flame::FlameDef {
        arc: f32_or0(n, "arc"),
        triggered_duration: f32_or0(n, "triggeredDuration"),
        flame_range: f32_or0(n, "flameRange"),
        flame_radius: f32_or0(n, "flameRadius"),
        fuel_per_sec: f32_or0(n, "fuelPerSec"),
        damage_per_sec: types.iter().zip(&amounts).map(|(t, a)| (t.as_i64().unwrap_or(0) as i32, super::turrets_env::f32_at(a).unwrap_or(0.0))).collect(),
        triggered_effect: str_of(n, "triggeredEffect.resourcePath"),
        fireball_prefab: str_of(n, "fireballPrefab.resourcePath"),
    };
    let mut t = flame::FlameTurret::new(id, def);
    t.flags = i32_of(n, "flags");
    t.turn_dir = i32_of(n, "turnDir");
    t.aim_dir = vec3(n.v.get("aimDir")).unwrap_or_default();
    t.last_movement_update = f32_or0(n, "lastMovementUpdate");
    t.next_fireball_time = f32_or0(n, "nextFireballTime");
    t.triggered_time = f32_or0(n, "triggeredTime");
    t.last_server_think = f32_or0(n, "lastServerThink");
    t.trigger_check_rate = f32_or0(n, "triggerCheckRate");
    t.next_trigger_check_time = f32_or0(n, "nextTriggerCheckTime");
    t.pending_fuel = f32_or0(n, "pendingFuel");
    t.privilege = privilege(n, 0.0);
    t
}

/// The port run; (ret, the turret's modelled fields after).
fn call(env: &mut TurretOracle, v: &Vector, id: u64) -> Result<(Option<Value>, Map<String, Value>), String> {
    let n = v.pre.node(id).ok_or("no this node")?;
    let mut m = Map::new();
    let ret = match v.f.split_once('.').map_or("", |s| s.0) {
        "GunTrap" => {
            let mut t = gun_trap_of(n, id);
            let ret = match v.f.as_str() {
                "GunTrap.ServerThink" => {
                    gun_trap::server_think(env, &mut t);
                    None
                }
                "GunTrap.GunTrapScanWorkQueue.RunJob" => {
                    gun_trap::run_job(env, &mut t);
                    None
                }
                "GunTrap.ServerInit" => {
                    gun_trap::server_init(env, &t);
                    None
                }
                "GunTrap.DoServerDestroy" => {
                    gun_trap::do_server_destroy(env, &t);
                    None
                }
                "GunTrap.CanFire" => gun_trap::can_fire(env, &t).ret(),
                "GunTrap.UseAmmo" => gun_trap::use_ammo(env, &t).ret(),
                "GunTrap.CheckTrigger" => gun_trap::gun_trap_check_trigger(env, &mut t).ret(),
                "GunTrap.SetTriggered" => {
                    gun_trap::set_triggered(env, &mut t, bool_arg(v, "triggered")?);
                    None
                }
                "GunTrap.FireWeapon" => {
                    gun_trap::fire_weapon(env, &t);
                    None
                }
                f => return Err(format!("not ported: {f}")),
            };
            m.insert("flags".into(), t.flags.into());
            m.insert("triggeredTime".into(), f32v(t.triggered_time));
            m.insert("triggerCooldown".into(), f32v(t.trigger_cooldown));
            m.insert("_cacheTimeout".into(), f32v(t.privilege.timeout));
            env.items_into(&mut m);
            ret
        }
        "FlameTurret" => {
            let mut t = flame_of(n, id);
            let ret = match v.f.as_str() {
                "FlameTurret.ServerThink" => {
                    flame::server_think(env, &mut t);
                    None
                }
                "FlameTurret.UpdateFlameTurretWorkQueue.RunJob" => {
                    flame::run_job(env, &mut t);
                    None
                }
                "FlameTurret.ServerInit" => {
                    flame::server_init(env, &t);
                    None
                }
                "FlameTurret.MovementUpdate" => {
                    flame::movement_update(env, &mut t);
                    None
                }
                "FlameTurret.GetSpinSpeed" => flame::get_spin_speed(env, &t).ret(),
                "FlameTurret.GetFuelAmount" => flame::get_fuel_amount(env, &t).ret(),
                "FlameTurret.HasFuel" => flame::has_fuel(env, &t).ret(),
                "FlameTurret.CheckTrigger" => flame::flame_check_trigger(env, &mut t).ret(),
                "FlameTurret.SetTriggered" => {
                    flame::set_triggered(env, &mut t, bool_arg(v, "triggered")?);
                    None
                }
                "FlameTurret.UseFuel" => {
                    flame::use_fuel(env, &mut t, f32_arg(v, "seconds")?);
                    None
                }
                "FlameTurret.DoFlame" => {
                    flame::do_flame(env, &mut t, f32_arg(v, "delta")?);
                    None
                }
                f => return Err(format!("not ported: {f}")),
            };
            m.insert("flags".into(), t.flags.into());
            m.insert("turnDir".into(), t.turn_dir.into());
            m.insert("aimDir".into(), Value::Array(t.aim_dir.iter().map(|&x| f32v(x)).collect()));
            for (k, x) in [
                ("lastMovementUpdate", t.last_movement_update),
                ("nextFireballTime", t.next_fireball_time),
                ("triggeredTime", t.triggered_time),
                ("lastServerThink", t.last_server_think),
                ("nextTriggerCheckTime", t.next_trigger_check_time),
                ("pendingFuel", t.pending_fuel),
                ("_cacheTimeout", t.privilege.timeout),
            ] {
                m.insert(k.into(), f32v(x));
            }
            env.items_into(&mut m);
            ret
        }
        _ => auto_turret(env, v, n, id, &mut m)?,
    };
    Ok((ret, m))
}

fn auto_turret(env: &mut TurretOracle, v: &Vector, n: &Node, id: u64, m: &mut Map<String, Value>) -> Result<Option<Value>, String> {
    let authorized: Vec<u64> = n.v.get("authorizedPlayers").and_then(Value::as_array).into_iter().flatten().filter_map(|x| x.as_str()?.parse().ok().or(x.as_u64())).collect();
    match v.f.as_str() {
        "AutoTurret.UpdateIdentifier" => {
            let mut rc = str_of(n, "rcIdentifier");
            let new = v.args.get("newID").and_then(Value::as_str).ok_or("arg newID")?.to_owned();
            auto::update_identifier(env, id, &mut rc, &new);
            m.insert("rcIdentifier".into(), rc.into());
        }
        "AutoTurret.OnEntityEnterTrigger" => {
            let mut dirty = n.v.get("authDirty").and_then(Value::as_bool).ok_or("authDirty not recorded")?;
            let ent = v.args.get("entity").and_then(Value::as_u64).and_then(|e| v.pre.node(e));
            let player = ent.filter(|e| e.v.get("IsSleeping()").is_some_and(|x| !x.is_null())).map(|e| str_of(e, "UserIDString").parse().unwrap_or(0));
            auto::on_entity_enter_trigger(&authorized, &mut dirty, player);
            m.insert("authDirty".into(), dirty.into());
        }
        "AutoTurret.PostServerLoad" => {
            let mut dirty = n.v.get("totalAmmoDirty").and_then(Value::as_bool).ok_or("totalAmmoDirty not recorded")?;
            auto::post_server_load(env, id, &mut dirty, n.ty != "NPCAutoTurret");
            m.insert("totalAmmoDirty".into(), dirty.into());
        }
        f => return Err(format!("not ported: {f}")),
    }
    Ok(None)
}

fn observe(env: TurretOracle, v: &Vector, id: u64, ret: Option<Value>, fields: Map<String, Value>) -> Observed {
    let draws = !ENGINE_DRAWS.contains(&v.f.as_str());
    let (calls, inv, rng) = env.finish();
    let mut o = Observed { ret, calls, ..Default::default() };
    o.nodes.insert(id, fields);
    if let Some(inv) = inv {
        o.inv.insert(id, inv);
    }
    if draws {
        o.rng = Some(rng);
    }
    o
}

pub(super) fn items_of(n: &Node) -> Vec<Item> {
    let list = |k: &str| n.v.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    let (uids, ids, amounts, pos) = (list("inventory.itemList.*.uid"), list("inventory.itemList.*.info.itemid"), list("inventory.itemList.*.amount"), list("inventory.itemList.*.position"));
    (0..ids.len())
        .map(|i| Item {
            uid: uids.get(i).cloned().unwrap_or(Value::Null),
            itemid: ids[i].as_i64().unwrap_or(0) as i32,
            amount: amounts.get(i).and_then(Value::as_i64).unwrap_or(0) as i32,
            position: pos.get(i).and_then(Value::as_i64).unwrap_or(0) as i32,
        })
        .collect()
}
