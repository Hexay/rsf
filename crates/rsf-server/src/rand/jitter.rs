//! Pinned `InvokeHandlerBase.DoTick` repeat jitter off lockstep: tools/tap `RandTap.Jitter`
//! records each IO entity's draw as site `DoTick/<Type.Method>` tagged with its net id, so a
//! replayed repeating invoke keeps vanilla's phase. Unrecorded invokes keep their own stream.

use bevy_ecs::prelude::*;

use super::Draws;

const PREFIX: &str = "DoTick/";

/// Whether the recording has any invoke's jitter.
pub fn any(world: &World) -> bool {
    world.get_resource::<Draws>().is_some_and(|d| d.sites.keys().any(|s| s.starts_with(PREFIX)))
}

/// `Random.Range(-r, r)` as vanilla drew it for `method` (`Type.Method`) on entity `id`, when the
/// recording still has a call of that invoke on that entity.
pub fn pinned(world: &mut World, method: &str, id: u64, r: f32) -> Option<f32> {
    let site = format!("{PREFIX}{method}");
    let open = world
        .get_resource::<Draws>()
        .and_then(|d| d.sites.get(&site))
        .is_some_and(|s| s.live.as_ref().is_some_and(|l| l.2 == id && l.0.s != l.1) || s.calls.iter().any(|c| c.1 == id));
    open.then(|| super::with_scope(world, Some(id), |w| super::range(w, &site, -r, r)))
}
