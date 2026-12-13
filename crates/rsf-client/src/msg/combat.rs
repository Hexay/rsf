//! RPCs about damage and gathering feedback: what the HUD and the held weapon react to.

use rsf_net::Vector3;

use super::RpcDef;

#[derive(Debug, Clone, PartialEq)]
pub enum CombatEvent {
    /// Hurt from `from`; `damage_type` is `DamageType`'s majority type, 12 for a silenced bullet.
    DirectionalDamage { from: Vector3, damage_type: i32, amount: i32 },
    /// Our hit landed; `predicted`: by the projectile this client simulated.
    HitNotify { predicted: bool },
    TakeDamageHit,
    JustAttacked,
    /// View punch on the held entity's owner.
    Punch { amount: Vector3, duration: f32 },
    /// A tree's X marker was hit (or missed: the plain hit point); `bonus_level` after the hit.
    TreeHotspot { pos: Vector3, normal: Vector3, bonus_level: i32 },
    /// An ore's hot spot was finished.
    OreBonus { bonuses: i32, pos: Vector3 },
    /// 1: the tree's last hits.
    TreeCrack(i32),
    TreeFall { direction: Vector3 },
    /// A reactive target was knocked down by `attacker`.
    TargetHit { attacker: u64 },
    /// A thrown weapon's server verdict.
    ThrowResult { throw_id: u32, entity: u64, pos: Vector3, velocity: Vector3, angular_velocity: Vector3 },
    /// A mounted weapon reloads from server time `start` to `end`.
    MountedReload { start: f32, end: f32 },
    MountedAttack,
    /// `userid`: who pulled the trigger, `u64::MAX` for nobody.
    MountedDryFire { userid: u64 },
    /// An auto turret, gun trap or Bradley fired at `target`; `muzzle`: the turret's muzzle name
    /// (`StringPool`), the Bradley's coax flag, absent on a gun trap.
    GunFired { muzzle: Option<u32>, target: Vector3 },
    /// The patrol helicopter's left or right gun.
    HeliGunFired { left: bool, target: Vector3 },
}

pub(super) const RPCS: &[RpcDef] = &[
    rpc!("DirectionalDamage", "BasePlayer.Hurt", |r| CombatEvent::DirectionalDamage {
        from: r.vector3()?,
        damage_type: r.i32()?,
        amount: r.i32()?,
    }),
    rpc!("HitNotify", "BaseCombatEntity.DoHitNotify", |r| CombatEvent::HitNotify { predicted: r.bool()? }),
    rpc!("TakeDamageHit", "BasePlayer.OnAttacked", CombatEvent::TakeDamageHit),
    rpc!("Client_SetJustAttacked", "BaseCombatEntity.SetJustAttacked", CombatEvent::JustAttacked),
    rpc!("CL_Punch", "HeldEntity.SendPunch", |r| CombatEvent::Punch { amount: r.vector3()?, duration: r.f32()? }),
    rpc!("HotspotHit", "TreeEntity.OnAttacked", |r| CombatEvent::TreeHotspot {
        pos: r.vector3()?,
        normal: r.vector3()?,
        bonus_level: r.i32()?,
    }),
    rpc!("PlayBonusLevelSound", "OreResourceEntity.OnAttacked", |r| CombatEvent::OreBonus { bonuses: r.i32()?, pos: r.vector3()? }),
    rpc!("CrackSound", "TreeEntity.OnAttacked", |r| CombatEvent::TreeCrack(r.i32()?)),
    rpc!("TreeFall", "TreeEntity.OnDied", |r| CombatEvent::TreeFall { direction: r.vector3()? }),
    rpc!("HitEffect", "ReactiveTarget.OnHitShared", |r| CombatEvent::TargetHit { attacker: r.u64()? }),
    rpc!("Client_ThrowResult", "ThrownWeapon.SendThrowResult", |r| CombatEvent::ThrowResult {
        throw_id: r.u32()?,
        entity: r.u64()?,
        pos: r.vector3()?,
        velocity: r.vector3()?,
        angular_velocity: r.vector3()?,
    }),
    rpc!("CL_StartReloading", "MountedWeapon.StartReload", |r| CombatEvent::MountedReload { start: r.f32()?, end: r.f32()? }),
    rpc!("CL_OnAttack", "MountedWeapon.Fire", CombatEvent::MountedAttack),
    rpc!("CL_OnDryFire", "MountedWeapon.TryFireWeapon", |r| CombatEvent::MountedDryFire { userid: r.u64()? }),
    // Three overloads under one name: by length, 12 = target only, 16 = u32 muzzle, 13 = bool.
    rpc!("CLIENT_FireGun", "AutoTurret.FireGun", |r| match r.remaining() {
        16 => CombatEvent::GunFired { muzzle: Some(r.u32()?), target: r.vector3()? },
        13 => CombatEvent::GunFired { muzzle: Some(r.u8()?.into()), target: r.vector3()? },
        _ => CombatEvent::GunFired { muzzle: None, target: r.vector3()? },
    }),
    rpc!("FireGun", "PatrolHelicopterAI.FireGun", |r| CombatEvent::HeliGunFired { left: r.bool()?, target: r.vector3()? }),
];
