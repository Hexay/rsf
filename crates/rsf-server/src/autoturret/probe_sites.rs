//! Probe sites of `AutoTurret.SetTarget` / `TargetTick`, shared by player turrets and NPC sentries:
//! the watch paths of data/probes-io.toml (a path asked for and not given records null).

use bevy_ecs::prelude::{Entity, World};
use rsf_physics::Vec3;

use crate::probe::{self, Site, V};

probe::inventory::submit! { probe::Port("AutoTurret.SetTarget") }
probe::inventory::submit! { probe::Port("AutoTurret.TargetTick") }

fn ent_v(w: &World, e: Option<Entity>) -> V {
    e.map_or(V::Null, |e| V::ent(w, e))
}

/// `aim`: `this.aimDir` when the caller has it; `visible`: `this.targetVisible`.
pub fn set_target(w: &World, e: Entity, aim: Option<Vec3>, target: Option<Entity>, new: Option<Entity>, visible: bool) -> Site {
    let mut v = vec![
        ("targ", ent_v(w, new)),
        ("this.target", ent_v(w, target)),
        ("this.targetVisible", visible.into()),
        ("this.flags", V::from(crate::deployable::ctx::flags(w, e))),
    ];
    v.extend(aim.map(|a| ("this.aimDir", V::from(a))));
    Site { ent: probe::ent(w, e), user: None, v }
}

/// `next_vis`: `this.nextVisCheck` (vanilla's realtime clock).
pub fn target_tick(w: &World, e: Entity, aim: Vec3, visible: bool, next_vis: f64) -> Site {
    let v = vec![("this.aimDir", aim.into()), ("this.targetVisible", visible.into()), ("this.nextVisCheck", next_vis.into())];
    Site { ent: probe::ent(w, e), user: None, v }
}
