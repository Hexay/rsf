//! PoweredRemoteControlEntity / RemoteControlEntity (CCTV_RC, drones): the RC registry
//! (`RemoteControlEntity.allControllables`, the host's list), viewer state, AppIOEntity's
//! privilege cache.

use crate::base;
use crate::env::Env;
use crate::graph::Io;
use crate::trace::{int, traced};

/// port: PoweredRemoteControlEntity.UpdateHasPower — `UpdateRCAccess(IsPowered())` is a host request.
pub fn update_has_power(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "PoweredRemoteControlEntity.UpdateHasPower", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        base::update_has_power(io, id, amount, slot);
        io.host_invokes.push((id, crate::kind::UPDATE_RC_ACCESS));
    })
}

/// port: PoweredRemoteControlEntity.get_IsBeingControlled
pub fn is_being_controlled(viewer_count: i32, controlling_viewer: Option<u64>) -> bool {
    viewer_count > 0 && controlling_viewer.is_some()
}

/// port: RemoteControlEntity.InstallControllable — false when already listed.
pub fn install_controllable(all: &mut Vec<u64>, id: u64) -> bool {
    if all.contains(&id) {
        return false;
    }
    all.push(id);
    true
}

/// port: RemoteControlEntity.RemoveControllable — `List.Remove`: order kept.
pub fn remove_controllable(all: &mut Vec<u64>, id: u64) -> bool {
    let Some(i) = all.iter().position(|&x| x == id) else { return false };
    all.remove(i);
    true
}

/// AppIOEntity's `_cache` / `_cacheTime` (realtime; a fresh entity's is 0).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PrivilegeCache {
    pub cache: Option<u64>,
    pub time: f32,
}

/// port: AppIOEntity.GetBuildingPrivilege — re-asked after 5 s of realtime.
pub fn app_get_building_privilege(io: &Io, env: &mut dyn Env, id: u64, c: &mut PrivilegeCache) -> Option<u64> {
    let now = io.clock.realtime;
    if now - c.time > 5.0 {
        c.cache = env.building_privilege(id);
        c.time = now;
    }
    c.cache
}
