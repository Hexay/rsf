//! AutoTurret's power side: startup/shutdown from `IOStateChanged`, `SetIsOnline`, the output
//! slots, peacekeeper mode and the interference between nearby turrets (`OnFire`). Targeting,
//! the attached weapon and ammo are the host's (`has_target` / `total_ammo` mirror them); effects
//! go to [`Io::effects`]. `nearbyTurrets` (a `Vis.Entities` query) is the host's to fill.

use crate::base;
use crate::graph::{Io, ON, ON_FIRE, RESERVED1, RESERVED8, Send};
use crate::kind::{Kind, Turret, UNPORTED};
use crate::trace::{int, traced};

/// `Sentry.maxinterference`.
pub const MAX_INTERFERENCE: usize = 12;

fn t(io: &Io, id: u64) -> &Turret {
    match &io.n(id).kind {
        Kind::AutoTurret(t) => t,
        k => std::panic::panic_any(format!("{UNPORTED}class {k:?}")),
    }
}

fn t_mut(io: &mut Io, id: u64) -> &mut Turret {
    match &mut io.m(id).kind {
        Kind::AutoTurret(t) => t,
        k => std::panic::panic_any(format!("{UNPORTED}class {k:?}")),
    }
}

fn is_turret(io: &Io, id: u64) -> bool {
    io.nodes.get(&id).is_some_and(|n| !n.destroyed && matches!(n.kind, Kind::AutoTurret(_)))
}

/// `ShouldApplyInterference`: `NPCAutoTurret` overrides it to false. The server builds no IO node for one, the
/// vectors do.
fn should_apply_interference(io: &Io, id: u64) -> bool {
    io.n(id).ty != "NPCAutoTurret"
}

/// `HasInterference`
fn has_interference(io: &Io, id: u64) -> bool {
    should_apply_interference(io, id) && io.n(id).has(ON_FIRE)
}

/// port: AutoTurret.GetPassthroughAmount — slot 0: has a target, 1: ammo ≤ 50, 2: no ammo.
pub fn get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "AutoTurret.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| {
        let result = base::get_current_energy(io, id).min(1);
        let t = t(io, id);
        match slot {
            0 if t.has_target => result,
            1 if t.total_ammo <= 50 => result,
            2 if t.total_ammo == 0 => result,
            _ => 0,
        }
    })
}

/// port: AutoTurret.IOStateChanged
pub fn io_state_changed(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "AutoTurret.IOStateChanged", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        base::io_state_changed(io, id, amount, slot);
        let (powered, on) = (io.n(id).has(RESERVED8), io.n(id).has(ON));
        if powered && !on {
            initiate_startup(io, id);
        } else if (!powered && on) || t(io, id).booting {
            initiate_shutdown(io, id);
        }
    })
}

/// port: AutoTurret.InitiateShutdown
pub fn initiate_shutdown(io: &mut Io, id: u64) {
    traced(io, "AutoTurret.InitiateShutdown", Some(id), Vec::new, |io| {
        if io.n(id).has(ON) || t(io, id).booting {
            io.cancel_invoke(id, "SetOnline");
            t_mut(io, id).booting = false;
            io.effects.push((id, "offlineSound"));
            set_is_online(io, id, false);
        }
    })
}

/// port: AutoTurret.InitiateStartup
pub fn initiate_startup(io: &mut Io, id: u64) {
    traced(io, "AutoTurret.InitiateStartup", Some(id), Vec::new, |io| {
        if !io.n(id).has(ON) && !t(io, id).booting {
            io.effects.push((id, "onlineSound"));
            io.invoke_in(id, "SetOnline", 2.0);
            t_mut(io, id).booting = true;
        }
    })
}

/// `SetIsOnline`'s `ITurretNotify.OnAddedRemovedToTurret(online)`, on every call: a host invoke.
pub const SET_ONLINE_NOTIFY: &str = "AutoTurret.SetIsOnline/true";
pub const SET_OFFLINE_NOTIFY: &str = "AutoTurret.SetIsOnline/false";

/// port: AutoTurret.SetIsOnline — the attached weapon's notify (a host invoke), lights and the
/// burst state are the host's.
pub fn set_is_online(io: &mut Io, id: u64, online: bool) {
    traced(io, "AutoTurret.SetIsOnline", Some(id), Vec::new, |io| {
        io.host_invokes.push((id, if online { SET_ONLINE_NOTIFY } else { SET_OFFLINE_NOTIFY }));
        if online == io.n(id).has(ON) || io.hooks.as_mut().is_some_and(|h| h.on_turret_toggle(id)) {
            return;
        }
        io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(ON, online));
        on_turret_power_changed(io, id, online);
        t_mut(io, id).booting = false;
        io.send(id, Send::Update);
        if !online {
            set_target_none(io, id);
        }
        let t = t_mut(io, id);
        t.is_lootable = !online;
        t.auth_dirty |= online;
    })
}

/// port: AutoTurret.SetTarget(BaseCombatEntity) — a null target (from `SetIsOnline`).
pub fn set_target_none(io: &mut Io, id: u64) {
    let changed = t(io, id).has_target;
    set_target(io, id, false, changed);
}

/// port: AutoTurret.SetTarget — `changed`: the target entity differs. The entity, `nextShotTime`,
/// `nextVisCheck` and `OnTargetSeen` are the host's.
pub fn set_target(io: &mut Io, id: u64, some: bool, changed: bool) {
    if changed {
        io.effects.push((id, if some { "targetAcquiredEffect" } else { "targetLostEffect" }));
        if io.n(id).outputs.first().is_some_and(|s| s.connected.is_some()) {
            base::mark_dirty_force_update_outputs(io, id);
        }
        t_mut(io, id).auth_dirty = true;
    }
    let t = t_mut(io, id);
    t.has_target = some;
    if !some {
        t.target_visible = false;
    }
}

/// port: AutoTurret.UpdateTotalAmmo — `total` is the host's `GetTotalAmmo`.
pub fn set_total_ammo(io: &mut Io, id: u64, total: i32) {
    let old = std::mem::replace(&mut t_mut(io, id).total_ammo, total);
    let wired = |k: usize| io.n(id).outputs.get(k).is_some_and(|s| s.connected.is_some());
    if old != total && (wired(1) || wired(2)) {
        base::mark_dirty_force_update_outputs(io, id);
    }
}

/// port: AutoTurret.SetPeacekeepermode
pub fn set_peacekeeper_mode(io: &mut Io, id: u64, on: bool) {
    traced(io, "AutoTurret.SetPeacekeepermode", Some(id), Vec::new, |io| {
        if io.n(id).has(RESERVED1) != on {
            io.set_flag(id, RESERVED1, on);
            io.effects.push((id, "peacekeeperToggleSound"));
        }
    })
}

/// port: AutoTurret.OnTurretPowerChanged
fn on_turret_power_changed(io: &mut Io, id: u64, online: bool) {
    if !should_apply_interference(io, id) {
        return;
    }
    if online {
        // `GlobalPowerCounter` starts at 1
        let order = io.world.turret_power_counter.max(1);
        t_mut(io, id).power_order = order;
        io.world.turret_power_counter = order + 1;
        recalculate_interference(io, id);
    } else {
        on_turret_disabled(io, id);
        io.set_flag(id, ON_FIRE, false);
    }
}

fn live_nearby(io: &Io, id: u64) -> Vec<u64> {
    t(io, id).nearby.iter().copied().filter(|&n| is_turret(io, n)).collect()
}

/// A nearby turret that is on and not itself interfered with.
fn active(io: &Io, id: u64) -> bool {
    io.n(id).has(ON) && !has_interference(io, id)
}

/// port: AutoTurret.ShouldTurretOverload
fn should_turret_overload(io: &Io, id: u64) -> bool {
    let mut estimated = 0;
    for n in live_nearby(io, id) {
        if active(io, n) {
            if t(io, n).interfering.len() + 1 == MAX_INTERFERENCE {
                return true;
            }
            estimated += 1;
            if estimated >= MAX_INTERFERENCE {
                return true;
            }
        }
    }
    false
}

fn add_unique(v: &mut Vec<u64>, id: u64) {
    if !v.contains(&id) {
        v.push(id);
    }
}

/// port: AutoTurret.RecalculateInterference
fn recalculate_interference(io: &mut Io, id: u64) {
    if should_turret_overload(io, id) {
        io.set_flag(id, ON_FIRE, true);
        return;
    }
    io.set_flag(id, ON_FIRE, false);
    for n in live_nearby(io, id) {
        if active(io, n) {
            add_unique(&mut t_mut(io, n).interfering, id);
            add_unique(&mut t_mut(io, id).interfering, n);
        }
    }
}

/// port: AutoTurret.OnTurretDisabled (+ SortTurretsByInterferenceLevel, a stable order by how
/// many active turrets each has nearby)
fn on_turret_disabled(io: &mut Io, id: u64) {
    if has_interference(io, id) {
        return;
    }
    t_mut(io, id).interfering.clear();
    let mut list = Vec::new();
    for n in live_nearby(io, id) {
        t_mut(io, n).interfering.retain(|&x| x != id);
        if has_interference(io, n) && t(io, n).interfering.len() < MAX_INTERFERENCE {
            list.push(n);
        }
    }
    list.sort_by_key(|&n| live_nearby(io, n).into_iter().filter(|&y| active(io, y)).count());
    for n in list {
        io.set_flag(n, ON_FIRE, false);
        recalculate_interference(io, n);
    }
}

/// port: AutoTurret.AddNearbyTurrets — `found`: the host's `Vis.Entities` hits, in its order.
pub fn add_nearby_turrets(io: &mut Io, id: u64, found: &[u64]) {
    t_mut(io, id).nearby.clear();
    for &n in found {
        if n != id && is_turret(io, n) {
            add_unique(&mut t_mut(io, n).nearby, id);
            add_unique(&mut t_mut(io, id).nearby, n);
        }
    }
}

/// port: AutoTurret.RemoveFromNeabyTurrets (+ DoServerDestroy's interference clean-up)
pub fn remove_from_nearby_turrets(io: &mut Io, id: u64) {
    for n in live_nearby(io, id) {
        t_mut(io, n).nearby.retain(|&x| x != id);
    }
    t_mut(io, id).nearby.clear();
}
