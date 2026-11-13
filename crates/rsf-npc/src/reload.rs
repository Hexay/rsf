//! `NPCPlayer.AttemptReload` over the held `AttackEntity`'s `CanReload` override.

/// `GetAttackEntity()` as far as `CanReload` reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeldReload {
    /// `BaseProjectile`: `primaryMagazine`.
    Projectile { contents: i32, capacity: i32 },
    /// `FlameThrower`.
    FlameThrower { ammo: i32, max_ammo: i32 },
    /// Any other `AttackEntity` (base `CanReload` = false).
    Other,
}

impl HeldReload {
    /// port: AttackEntity.CanReload
    /// With the `BaseProjectile` / `FlameThrower` overrides.
    pub fn can_reload(self) -> bool {
        match self {
            Self::Projectile { contents, capacity } => contents < capacity,
            Self::FlameThrower { ammo, max_ammo } => ammo < max_ammo,
            Self::Other => false,
        }
    }
}

pub trait ReloadHost {
    /// `GetAttackEntity()`; None = no attack entity held.
    fn attack_entity(&mut self) -> Option<HeldReload>;
    /// `attackEntity.ServerReload()` (BaseProjectile / FlameThrower).
    fn server_reload(&mut self);
}

/// port: NPCPlayer.AttemptReload
pub fn attempt_reload(h: &mut dyn ReloadHost) {
    if h.attack_entity().is_some_and(HeldReload::can_reload) {
        h.server_reload();
    }
}
