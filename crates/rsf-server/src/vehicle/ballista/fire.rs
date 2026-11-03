//! Firing a Cannon or Mortar from the server side: the seams the reload (`Mortar.LoadAmmo`) and
//! `cannon.adminfire` call. Plan: docs/server/BALLISTA-PLAN.md §2(c).

use bevy_ecs::prelude::*;

/// port: Cannon.Fire / Mortar.Fire
// TODO(T8): FireProjectile + SERVER_OnProjectileFired; a Mortar's spread, self-hurt, lateral curve.
pub fn fire(_world: &mut World, _gun: Entity, _player: Entity) {}

/// port: Mortar.ApplyServerPitchRecoil
// TODO(T8): Random.Range(5, 15) off the pitch, clamped, then SendAimDirImmediate(true).
pub fn apply_server_pitch_recoil(_world: &mut World, _gun: Entity) {}
