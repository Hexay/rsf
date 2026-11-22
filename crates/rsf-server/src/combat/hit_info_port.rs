//! `HitInfo` pool/copy helpers and the `Rust.DamageTypeList` accessors `combat::DamageTypes`
//! lacks (HitInfo.cs:94, 184-273; Rust/DamageTypeList.cs). Breadth pass: unwired.

use super::DamageTypes;
use super::hit::HitInfo;

/// port: Rust.DamageTypeList.Get
#[crate::probe::hit]
pub fn damage_get(d: &DamageTypes, index: usize) -> f32 {
    d.0[index]
}

/// port: Rust.DamageTypeList.Set
#[crate::probe::hit]
pub fn damage_set(d: &mut DamageTypes, index: usize, amount: f32) {
    d.0[index] = amount;
}

/// port: Rust.DamageTypeList.Add(DamageType,Single)
#[crate::probe::hit]
pub fn damage_add(d: &mut DamageTypes, index: usize, amount: f32) {
    damage_set(d, index, damage_get(d, index) + amount);
}

/// port: Rust.DamageTypeList.Clear
#[crate::probe::hit]
pub fn damage_clear(d: &mut DamageTypes) {
    for t in d.0.iter_mut() {
        *t = 0.0;
    }
}

/// port: Rust.DamageTypeList.Contains — out-of-range and non-finite entries are false.
#[crate::probe::hit]
pub fn damage_contains(d: &DamageTypes, damage: i32) -> bool {
    if damage < 0 || damage as usize >= d.0.len() {
        return false;
    }
    let num = d.0[damage as usize];
    if num.is_finite() {
        return num > 0.0;
    }
    false
}

/// port: Rust.DamageTypeList.IsConsideredAnAttack — of the majority type.
#[crate::probe::hit]
pub fn damage_is_considered_an_attack(d: &DamageTypes) -> bool {
    super::is_considered_an_attack(d.majority())
}

/// port: Rust.DamageTypeList.Clone
#[crate::probe::hit]
pub fn damage_clone(d: &DamageTypes) -> DamageTypes {
    let mut out = DamageTypes::default();
    for (i, t) in d.0.iter().enumerate() {
        out.0[i] = *t;
    }
    out
}

/// port: HitInfo.get_hasDamage
#[crate::probe::hit]
pub fn has_damage(info: &HitInfo) -> bool {
    info.damage_types.total() > 0.0
}

/// port: HitInfo.IsProjectile — `ProjectileID != 0`; ours carries a projectile hit only then.
#[crate::probe::hit]
pub fn is_projectile(info: &HitInfo) -> bool {
    info.projectile.is_some()
}

/// port: HitInfo.Clear — every field back to its initializer.
/// TODO(exact): IsPredicting, UseProtectionForNPCs, DstParentID, material are not on ours' HitInfo.
#[crate::probe::hit]
pub fn clear(info: &mut HitInfo) {
    info.initiator = None;
    info.weapon = None;
    info.do_hit_effects = true;
    info.do_decals = true;
    info.use_protection = true;
    info.source = 0;
    info.did_hit = false;
    info.hit_entity = None;
    info.hit_bone = 0;
    info.hit_part = 0;
    info.hit_material = 0;
    info.hit_position_world = Default::default();
    info.hit_position_local = Default::default();
    info.hit_normal_world = Default::default();
    info.hit_normal_local = Default::default();
    info.point_start = Default::default();
    info.point_end = Default::default();
    info.projectile = None;
    info.damage_properties = None;
    damage_clear(&mut info.damage_types);
    info.can_gather = false;
    info.did_gather = false;
    info.gather_scale = 1.0;
}

/// port: HitInfo.CopyFrom — field by field; damage types copied element-wise.
#[crate::probe::hit]
pub fn copy_from(info: &mut HitInfo, other: &HitInfo) {
    info.initiator = other.initiator;
    info.weapon = other.weapon;
    info.do_hit_effects = other.do_hit_effects;
    info.do_decals = other.do_decals;
    info.use_protection = other.use_protection;
    info.source = other.source;
    info.did_hit = other.did_hit;
    info.hit_entity = other.hit_entity;
    info.hit_bone = other.hit_bone;
    info.hit_part = other.hit_part;
    info.hit_material = other.hit_material;
    info.hit_position_world = other.hit_position_world;
    info.hit_position_local = other.hit_position_local;
    info.hit_normal_world = other.hit_normal_world;
    info.hit_normal_local = other.hit_normal_local;
    info.point_start = other.point_start;
    info.point_end = other.point_end;
    info.projectile = other.projectile.clone();
    info.damage_properties = other.damage_properties.clone();
    for (t, o) in info.damage_types.0.iter_mut().zip(&other.damage_types.0) {
        *t = *o;
    }
    info.can_gather = other.can_gather;
    info.did_gather = other.did_gather;
    info.gather_scale = other.gather_scale;
}

/// port: HitInfo.Facepunch.Pool.IPooled.EnterPool
#[crate::probe::hit]
pub fn enter_pool(info: &mut HitInfo) {
    clear(info);
}

/// port: HitInfo.Facepunch.Pool.IPooled.LeavePool — nothing.
#[crate::probe::hit]
pub fn leave_pool(_info: &mut HitInfo) {}

/// port: HitInfo.System.IDisposable.Dispose — `Pool.Free` (EnterPool) and the object is gone.
#[crate::probe::hit]
pub fn dispose(mut info: HitInfo) {
    enter_pool(&mut info);
}
