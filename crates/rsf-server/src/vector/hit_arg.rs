//! A recorded `HitInfo` arg (tools/tap ProbeHit.cs: its public fields by vanilla name) as ours'
//! [`HitInfo`]. A projectile hit skips: its `ProjectileHit` fields aren't recorded.

use bevy_ecs::prelude::Entity;
use rsf_vectors::format::f32_of;
use serde_json::{Map, Value};

use super::arg::{Cx, FromProbe, FromValue};
use crate::combat::hit::HitInfo;
use crate::truth::fields::DAMAGE_TYPES;

fn field<'a>(o: &'a Map<String, Value>, name: &str, k: &str) -> Result<&'a Value, String> {
    o.get(k).ok_or_else(|| format!("arg {name}: no {k}"))
}

fn dec<T: FromValue>(o: &Map<String, Value>, name: &str, k: &str) -> Result<T, String> {
    let v = field(o, name, k)?;
    T::from_value(v).ok_or_else(|| format!("arg {name}.{k}: can't decode {v}"))
}

fn ent(cx: &Cx, o: &Map<String, Value>, name: &str, k: &str) -> Result<Option<Entity>, String> {
    match field(o, name, k)? {
        Value::Null => Ok(None),
        v => v.as_u64().ok_or_else(|| format!("arg {name}.{k}: not a net id")).and_then(|id| cx.entity(id)).map(Some),
    }
}

impl FromProbe for HitInfo {
    fn from_probe(cx: &mut Cx, name: &str) -> Result<Self, String> {
        let v = cx.arg(name)?;
        decode_opt(cx, name, v)?.ok_or_else(|| format!("arg {name}: a null HitInfo"))
    }
}

impl FromProbe for Option<HitInfo> {
    fn from_probe(cx: &mut Cx, name: &str) -> Result<Self, String> {
        let v = cx.arg(name)?;
        decode_opt(cx, name, v)
    }
}

/// `v`, the HitInfo recorded as (or inside) arg `name`; `None`: null.
pub fn decode_opt(cx: &Cx, name: &str, v: &Value) -> Result<Option<HitInfo>, String> {
    if v.is_null() { Ok(None) } else { decode(cx, name, v).map(Some) }
}

fn decode(cx: &Cx, name: &str, v: &Value) -> Result<HitInfo, String> {
    let o = v.as_object().ok_or_else(|| format!("arg {name}: not a HitInfo"))?;
    if !field(o, name, "ProjectilePrefab")?.is_null() {
        return Err(format!("arg {name}: a projectile hit"));
    }
    let types = field(o, name, "damageTypes")?.as_array().filter(|a| a.len() == DAMAGE_TYPES).ok_or_else(|| format!("arg {name}.damageTypes: not {DAMAGE_TYPES} floats"))?;
    let mut info = HitInfo {
        initiator: ent(cx, o, name, "Initiator")?,
        weapon: ent(cx, o, name, "Weapon")?,
        do_hit_effects: dec(o, name, "DoHitEffects")?,
        do_decals: dec(o, name, "DoDecals")?,
        use_protection: dec(o, name, "UseProtection")?,
        source: dec::<Option<u64>>(o, name, "Predicted")?.unwrap_or(0),
        did_hit: dec(o, name, "DidHit")?,
        hit_entity: ent(cx, o, name, "HitEntity")?,
        hit_bone: dec(o, name, "HitBone")?,
        hit_part: dec(o, name, "HitPart")?,
        hit_material: dec(o, name, "HitMaterial")?,
        hit_position_world: dec(o, name, "HitPositionWorld")?,
        hit_position_local: dec(o, name, "HitPositionLocal")?,
        hit_normal_world: dec(o, name, "HitNormalWorld")?,
        hit_normal_local: dec(o, name, "HitNormalLocal")?,
        point_start: dec(o, name, "PointStart")?,
        point_end: dec(o, name, "PointEnd")?,
        can_gather: dec(o, name, "CanGather")?,
        did_gather: dec(o, name, "DidGather")?,
        gather_scale: dec(o, name, "gatherScale")?,
        damage_properties: dec(o, name, "damageProperties")?,
        ..Default::default()
    };
    for (d, t) in info.damage_types.0.iter_mut().zip(types) {
        *d = f32_of(t).ok_or_else(|| format!("arg {name}.damageTypes: can't decode {t}"))?;
    }
    Ok(info)
}
