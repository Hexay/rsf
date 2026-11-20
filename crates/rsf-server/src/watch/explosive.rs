//! TimedExplosive prefab fields by vanilla name (crate::vector): the constants ours reads
//! (read-only; truth `ExplosiveFields`). `hadRB` lives with DoStick (weapons::explosive::stick).

use bevy_ecs::prelude::{Entity, World};

use crate::probe::{V, inventory};
use crate::truth::weapon::ExplosiveFields;

fn explosive(w: &World, e: Entity) -> Option<&ExplosiveFields> {
    crate::deployable::ctx::prefab(w, e)?.fields.weapon.explosive.as_ref()
}

macro_rules! explosive_consts {
    ($($path:literal => |$f:ident| $val:expr;)*) => {$(
        inventory::submit! {
            super::Field { path: $path, read: |w, e| explosive(w, e).map(|$f| V::from($val)), set: None }
        }
    )*};
}

explosive_consts! {
    "IgnoreAI" => |f| f.consts.ignore_ai;
    "BlindAI" => |f| f.consts.blind_ai;
    "aiBlindDuration" => |f| V::F32(f.consts.ai_blind_duration);
    "aiBlindRange" => |f| V::F32(f.consts.ai_blind_range);
    "explodeOnContact" => |f| f.explode_on_contact;
    "explosionMatchesInverseVelocity" => |f| f.consts.matches_inverse_velocity;
    "explosionMatchesNormal" => |f| f.explosion_matches_normal;
    "explosionMatchesOrientation" => |f| f.explosion_matches_orientation;
    "explosionMatchesVelocity" => |f| f.consts.matches_velocity;
    // ExplosionOffsetMode: Local = 0, World = 1
    "explosionOffsetMode" => |f| i32::from(!f.offset_local);
    "explosionRadius" => |f| V::F32(f.explosion_radius);
    "explosionUsesForward" => |f| f.explosion_uses_forward;
    "minExplosionRadius" => |f| V::F32(f.min_explosion_radius);
    "onlyDamageParent" => |f| f.only_damage_parent;
    "splashWallpaperThroughWalls" => |f| f.splash_wallpaper_through_walls;
    "underwaterExplosionDepth" => |f| V::F32(f.consts.underwater_explosion_depth);
    "vibrationLevel" => |f| f.vibration_level;
    "explosionEffectOffset" => |f| V::Floats(f.explosion_effect_offset.to_vec());
}
