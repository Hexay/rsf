//! Harmony routing (docs/server/PLUGINS.md § Harmony routing): a port whose vanilla method a plugin
//! patched calls the patched stand-in method instead of running its body; the stand-in's body
//! comes back here (`original`) with the arguments the prefixes left. Each entry returns false
//! when unpatched (one load + branch) or when the host cannot route it (no host, a call already in
//! flight, no proxy): the port then runs its body itself.

use bevy_ecs::prelude::*;
use rsf_plugins::{Route, Site, patched};

use super::{Plugins, with_host};
use crate::entity::{NetId, NetIndex, Networkable};
use crate::math::Vec3;

/// BasePlayer.Teleport(Vector3): `vec` = position.
pub fn teleport(world: &mut World, e: Entity, to: Vec3) -> bool {
    patched(Site::BasePlayerTeleport) && call(world, Site::BasePlayerTeleport, e, Route { vec: [to.x, to.y, to.z], ..Route::default() })
}

/// BaseEntity.SignalBroadcast(Signal,string,Connection,string,float): `i` = (signal, source
/// user id), `s` = (arg, fallback effect), `f[0]` = max distance. Our callers pass `arg` "".
pub fn signal_broadcast(world: &mut World, e: Entity, signal: i32, source: u64, fallback: Option<&str>, max_distance: f32) -> bool {
    if !patched(Site::BaseEntitySignalBroadcast) {
        return false;
    }
    let call_args = Route {
        i: [signal.into(), source as i64],
        s: [String::new(), fallback.unwrap_or_default().to_owned()],
        f: [max_distance, 0.0],
        ..Route::default()
    };
    call(world, Site::BaseEntitySignalBroadcast, e, call_args)
}

fn call(world: &mut World, site: Site, e: Entity, mut args: Route) -> bool {
    let Some(net) = world.get::<Networkable>(e) else { return false };
    args.ent = net.id.0;
    let Some(fx) = with_host(world, |h| h.routed(site, &args)).flatten() else { return false };
    if let Some(mut p) = world.get_resource_mut::<Plugins>() {
        p.queued.push(fx);
    }
    true
}

/// The vanilla body of `site` (our port, unrouted) with the arguments the patched method passed.
pub(super) fn original(world: &mut World, site: Site, call: &Route) {
    let Some(e) = world.get_resource::<NetIndex>().and_then(|i| i.0.get(&NetId(call.ent)).copied()) else { return };
    match site {
        Site::BasePlayerTeleport => {
            let [x, y, z] = call.vec;
            crate::entity::antihack::teleport_unrouted(world, e, Vec3::new(x, y, z));
        }
        Site::BaseEntitySignalBroadcast => {
            let fallback = (!call.s[1].is_empty()).then_some(call.s[1].as_str());
            crate::guns::broadcast::signal_broadcast_unrouted(world, e, call.i[0] as i32, call.i[1] as u64, fallback, call.f[0]);
        }
    }
}
