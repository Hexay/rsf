//! An explosive's non-saved fields by vanilla name (`watch::Field`, crate::vector).

use super::Explosive;
use crate::probe::V;
use crate::weapons::flight::Body;

crate::part_fields!(Explosive {
    "creatorEntity" => |x| x.creator;
    "predictedThrower" => |x| x.predicted_thrower;
});

fn is_timed(w: &bevy_ecs::world::World, e: bevy_ecs::entity::Entity) -> bool {
    crate::deployable::ctx::is(w, e, "TimedExplosive")
}

/// The prefab's constants: held (ours reads them from truth, never writes them).
macro_rules! prefab_field {
    ($path:literal, $f:expr) => {
        crate::probe::inventory::submit! {
            crate::watch::Field { path: $path, read: |w, e| super::fields(w, e).map(|x| ($f)(&x)), set: None }
        }
    };
}

prefab_field!("timerAmountMin", |x: &super::ExplosiveFields| V::F32(x.timer_min));
prefab_field!("timerAmountMax", |x: &super::ExplosiveFields| V::F32(x.timer_max));
// the rest of the prefab's constants: watch/explosive.rs
prefab_field!("waterCausesExplosion", |x: &super::ExplosiveFields| V::Bool(x.consts.water_causes_explosion));

// `TimedExplosive.lastBounceTime`: ServerInit's Time.time (the Body's), 0 before it
crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "lastBounceTime",
        read: |w, e| is_timed(w, e).then(|| V::F32(w.get::<Body>(e).map_or(0.0, |b| b.last_bounce))),
        set: Some(|w, e, v| {
            let t = rsf_vectors::format::f32_of(v).ok_or("not a float")?;
            match w.get_mut::<Body>(e) {
                Some(mut b) => b.last_bounce = t,
                None if t == 0.0 => {}
                None => return Err("no Body".into()),
            }
            Ok(())
        }),
    }
}

// `SmokeGrenade.smokeDuration`: the spawner's (`SmokeDuration`), else the prefab's
crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "smokeDuration",
        read: |w, e| crate::events::smoke_grenade::is_smoke_grenade(w, e).then(|| V::F32(crate::events::smoke_grenade::duration(w, e))),
        set: Some(|w, e, v| {
            let d = rsf_vectors::format::f32_of(v).ok_or("not a float")?;
            w.entity_mut(e).insert(crate::events::smoke_grenade::SmokeDuration(d));
            Ok(())
        }),
    }
}
