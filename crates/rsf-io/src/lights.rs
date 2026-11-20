//! SimpleLight and its subclasses (PanelLight, OrientableLight), CeilingLight: On follows HasPower.

use crate::base;
use crate::graph::{Io, ON, RESERVED3, RESERVED8, Send};
use crate::trace::{int, traced};

/// The declaring class: ComputerStationIO's IOStateChanged / ResetIOState are SimpleLight's.
fn name(io: &Io, id: u64, method: &str) -> String {
    match io.recording() {
        false => String::new(),
        true if io.n(id).ty == "ComputerStationIO" => format!("ComputerStationIO.{method}"),
        true => format!("SimpleLight.{method}"),
    }
}

/// port: SimpleLight.ResetIOState
/// port: ComputerStationIO.ResetIOState
pub fn reset_io_state(io: &mut Io, id: u64) {
    let f = name(io, id, "ResetIOState");
    traced(io, &f, Some(id), Vec::new, |io| {
        base::reset_io_state(io, id);
        if io.n(id).has(ON) {
            io.m(id).set(ON, false);
            io.send(id, Send::Flags);
        }
    })
}

/// port: SimpleLight.IOStateChanged
/// port: ComputerStationIO.IOStateChanged
pub fn io_state_changed(io: &mut Io, id: u64, amount: i32, slot: i32) {
    let f = name(io, id, "IOStateChanged");
    traced(io, &f, Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        base::io_state_changed(io, id, amount, slot);
        let powered = io.n(id).has(RESERVED8);
        if io.n(id).has(ON) != powered {
            io.m(id).set(ON, powered);
            io.send(id, Send::Flags);
        }
    })
}

/// CeilingLight's `resetHitAction`.
pub const RESET_RECENTLY_HIT: &str = "ResetRecentlyHit";

/// `CeilingLight.RefreshGrowables`: a host request (Vis.Entities over growables).
pub const REFRESH_GROWABLES: &str = "CeilingLight.RefreshGrowables";

/// port: CeilingLight.IOStateChanged — On follows power; a change refreshes the growables in
/// range when `shouldAffectGrowables` (LightsOn/LightsOff).
pub fn ceiling_io_state_changed(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "CeilingLight.IOStateChanged", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        base::io_state_changed(io, id, amount, slot);
        let powered = io.n(id).has(RESERVED8);
        if io.n(id).has(ON) == powered {
            return;
        }
        io.m(id).set(ON, powered);
        io.send(id, Send::Flags);
        if let crate::kind::Kind::CeilingLight { affects_growables: true, .. } = io.n(id).kind {
            refresh_growables(io, id);
        }
    })
}

/// port: CeilingLight.RefreshGrowables — the growables' light update is the host's.
pub fn refresh_growables(io: &mut Io, id: u64) {
    traced(io, REFRESH_GROWABLES, Some(id), Vec::new, |io| io.host_invokes.push((id, REFRESH_GROWABLES)));
}

/// port: CeilingLight.MarkRecentlyHit — Reserved3 for 15 s (deploy, attack, explosion).
pub fn mark_recently_hit(io: &mut Io, id: u64) {
    traced(io, "CeilingLight.MarkRecentlyHit", Some(id), Vec::new, |io| {
        io.cancel_invoke(id, RESET_RECENTLY_HIT);
        io.invoke_in(id, RESET_RECENTLY_HIT, 15.0);
        io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(RESERVED3, true));
    })
}

/// port: CeilingLight.ResetRecentlyHit
pub fn reset_recently_hit(io: &mut Io, id: u64) {
    traced(io, "CeilingLight.ResetRecentlyHit", Some(id), Vec::new, |io| {
        io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(RESERVED3, false));
    })
}

/// Host: `Hurt(25)` on the search light.
pub const SEARCH_LIGHT_HURT: &str = "SearchLight.Hurt";

/// port: SearchLight.OnFlagsChanged — power arriving while the input flickers hurts the light.
pub fn search_light_on_flags_changed(io: &mut Io, id: u64, old: i32) {
    traced(io, "SearchLight.OnFlagsChanged", Some(id), || vec![("old", int(old))], |io| {
        if old & RESERVED8 == 0 && io.n(id).has(RESERVED8) && base::is_flickering(io, id) {
            io.host_invokes.push((id, SEARCH_LIGHT_HURT));
        }
    })
}
