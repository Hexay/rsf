//! The sky clock as `watch` statics under vanilla's paths (docs/net/replay/STATEDIFF.md § Watch).

use crate::probe::V;
use crate::watch::Static;

use super::tod::TodClock;

fn clock(w: &bevy_ecs::world::World, f: fn(&TodClock) -> V) -> V {
    w.get_resource::<TodClock>().map_or(V::Null, f)
}

crate::probe::inventory::submit! {
    Static { path: "TOD_Sky.Instance.Cycle.Hour", read: |w| clock(w, |c| V::F32(c.cycle.hour)), set: None }
}

crate::probe::inventory::submit! {
    Static { path: "TOD_Sky.Instance.Cycle.Day", read: |w| clock(w, |c| V::Int(c.cycle.date().2.into())), set: None }
}

crate::probe::inventory::submit! {
    Static { path: "TOD_Sky.Instance.Components.Time.timeFraction", read: |w| clock(w, |c| V::F32(c.fraction)), set: None }
}
