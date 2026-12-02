//! A pinned livestock attack landing in ours' world: a `herd_state` entry into a
//! `State_ShovingAttack` (`Kick`, `KickBehind`) or `State_AttackWithTracking` (`Headbutt`) runs its
//! `DoDamage` delay + `AI.defaultInterpolationDelay` later, against ours' poses; the next entry
//! cancels it (`OnStateExit`'s `CancelInvoke`).

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use serde_json::Value;

use crate::clocks::pins::Tick;
use crate::combat::hit::HitInfo;
use crate::entity::Transform;
use crate::entity::player::Player;

/// `AI.defaultInterpolationDelay`.
const INTERPOLATION_DELAY: f32 = 0.1;

/// An attack state's damage fields (truth gen2.json `fsm.<state>`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Blow {
    pub damage: f32,
    pub damage_type: usize,
    pub delay: f32,
    pub reach: Reach,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reach {
    /// `State_ShovingAttack`: `MagnitudeXZ <= hitRange` (`hitAngle` 180: no facing test).
    Shove { hit_range: f32 },
    /// `State_AttackWithTracking`: `Vector3.Distance < radius`.
    Tracking { radius: f32 },
}

#[derive(Debug, Clone, Default)]
pub struct Kicks {
    /// By (prefab id, state `_Name`); `None` until the first entry reads gen2.json.
    blows: Option<HashMap<(u32, String), Blow>>,
    due: Vec<Pending>,
}

#[derive(Debug, Clone)]
struct Pending {
    at: f32,
    owner: u64,
    /// The entry's senses target (`herd_state` `other`, captures since fix-gen2fsm5).
    target: Option<u64>,
    blow: Blow,
}

/// Truth gen2.json's livestock attack states by (prefab id, `_Name`).
pub fn blows(gen2_json: &str) -> HashMap<(u32, String), Blow> {
    let Ok(j) = serde_json::from_str::<Value>(gen2_json) else { return HashMap::new() };
    let prefabs = j.get("prefabs").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    let mut out = HashMap::new();
    for p in prefabs {
        let (Some(id), Some(fsm)) = (p.get("prefabID").and_then(Value::as_u64).and_then(|i| u32::try_from(i).ok()), p.get("fsm").and_then(Value::as_object)) else { continue };
        for s in fsm.values() {
            if let Some(b) = blow(s) {
                out.insert((id, b.0), b.1);
            }
        }
    }
    out
}

fn blow(s: &Value) -> Option<(String, Blow)> {
    let f = |k: &str| s.get(k).and_then(Value::as_f64).map(|v| v as f32);
    let damage_type = crate::truth::fields::damage_type(s.get("DamageType")?.as_str()?)?;
    let b = match (f("hitRange"), f("radius")) {
        // TODO(exact): a shove's facing test (hitAngle < 180; none in 26139947)
        (Some(hit_range), _) if f("hitAngle")? >= 180.0 => Blow { damage: f("Damage")?, damage_type, delay: f("Delay")?, reach: Reach::Shove { hit_range } },
        (None, Some(radius)) => Blow { damage: f("damage")?, damage_type, delay: f("damageDelay")?, reach: Reach::Tracking { radius } },
        _ => return None,
    };
    Some((s.get("_Name")?.as_str()?.to_owned(), b))
}

/// A pinned `herd_state` entry of animal `id`: cancels its pending blow, schedules the new state's.
pub fn on_state(world: &World, k: &mut Kicks, id: u64, tick: &Tick, at: f32) {
    let prefab = crate::entity::id_pins::pinned_entity(world, id).and_then(|e| world.get::<crate::entity::Networkable>(e)).map(|n| n.prefab_id);
    let truth = world.resource::<crate::config::ServerConfig>().truth.join(rsf_ai::motion_curves::FILE);
    k.due.retain(|p| p.owner != id);
    let blows = k.blows.get_or_insert_with(|| std::fs::read_to_string(&truth).map_or_else(|_| HashMap::new(), |t| blows(&t)));
    let (Some(prefab), Some(state)) = (prefab, tick.state.as_deref()) else { return };
    if let Some(&blow) = blows.get(&(prefab, state.to_owned())) {
        k.due.push(Pending { at: at + blow.delay + INTERPOLATION_DELAY, owner: id, target: tick.other, blow });
    }
}

/// The blows due by game time `now`, in schedule order.
pub fn land_due(world: &mut World, k: &mut Kicks, now: f32) {
    if k.due.is_empty() {
        return;
    }
    let (now_due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut k.due).into_iter().partition(|p| p.at <= now);
    k.due = later;
    for p in now_due {
        let Some(e) = crate::entity::id_pins::pinned_entity(world, p.owner) else { continue };
        let target = match p.target {
            Some(t) => world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(t)).copied(),
            None => world.get::<crate::combat::state::CombatState>(e).and_then(|c| c.last_attacker),
        };
        if let Some(t) = target {
            do_damage(world, e, t, &p.blow);
        }
    }
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_ShovingAttack.DoDamage
/// port: Rust.Ai.Gen2.State_AttackWithTracking.DoDamage
/// `target` = `FindTarget`'s: the entry's recorded senses target, else (older captures) ours' last
/// attacker of the animal; a tracking attack's visibility test passes (the herd's senses are pinned,
/// not run). A player target is skipped: its hit is a pinned bite (docs/server/ANIMALS.md § Pins).
pub fn do_damage(world: &mut World, owner: Entity, t: Entity, b: &Blow) {
    if world.get::<Player>(t).is_some() || world.get::<crate::combat::hurt::Combat>(t).is_none() {
        return;
    }
    let (Some(me), Some(at)) = (world.get::<Transform>(owner).map(|x| x.position), world.get::<Transform>(t).map(|x| x.position)) else { return };
    let (me3, at3) = ([me.x, me.y, me.z], [at.x, at.y, at.z]);
    let hits = match b.reach {
        Reach::Shove { hit_range } => rsf_ai::math::magnitude_xz(rsf_ai::math::sub(at3, me3)) <= hit_range,
        Reach::Tracking { radius } => rsf_ai::math::distance(me3, at3) < radius,
    };
    if !hits {
        return;
    }
    let p = |x: crate::math::Vec3| rsf_physics::v3(x.x, x.y, x.z);
    let mut info = HitInfo::new_damage(Some(owner), t, b.damage_type, b.damage, p(at), p(me));
    crate::melee::on_attacked(world, t, &mut info);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gen2_json_gives_shoves_and_tracking_blows_by_state_name() {
        let j = r#"{"prefabs":[{"prefabID":7,"fsm":{
            "kickBehind":{"_Name":"KickBehind","Damage":15.0,"DamageType":"Blunt","Delay":0.5,"hitRange":3.5,"hitAngle":180.0},
            "headbutt":{"_Name":"Headbutt","damage":35.0,"DamageType":"Blunt","damageDelay":0.7,"radius":2.5},
            "narrow":{"_Name":"Narrow","Damage":1.0,"DamageType":"Blunt","Delay":0.5,"hitRange":2.0,"hitAngle":60.0},
            "graze":{"_Name":"Graze"}}}]}"#;
        let b = blows(j);
        assert_eq!(b.len(), 2);
        assert_eq!(b.get(&(7, "KickBehind".into())), Some(&Blow { damage: 15.0, damage_type: 11, delay: 0.5, reach: Reach::Shove { hit_range: 3.5 } }));
        assert_eq!(b.get(&(7, "Headbutt".into())), Some(&Blow { damage: 35.0, damage_type: 11, delay: 0.7, reach: Reach::Tracking { radius: 2.5 } }));
    }
}
