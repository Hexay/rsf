//! SamSite's power side: 25 to run, input 1 flips the target mode, outputs 0–2 report target /
//! low ammo / no ammo. Targeting and the ammo slot are the host's (`has_target`, `ammo`).

use crate::base::{self, mark_dirty_force_update_outputs};
use crate::device::Device;
use crate::graph::{Io, RESERVED8, RESERVED9, Send};
use crate::kind::Kind;
use crate::trace::{int, traced};

pub const CONSUMPTION: i32 = 25;
/// `Flag_TargetMode` (Reserved9) / `Flag_ManuallySetMode` (Reserved10).
pub const TARGET_MODE: i32 = RESERVED9;
pub const MANUALLY_SET_MODE: i32 = 0x40000;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sam {
    pub static_respawn: bool,
    pub input1_amount: i32,
    /// `currentTarget` is set.
    pub has_target: bool,
    /// `ammoItem`'s amount when loaded in the inventory (None: no ammo item).
    pub ammo: Option<i32>,
    pub low_ammo_threshold: i32,
}

fn sam(io: &Io, id: u64) -> &Sam {
    match &io.n(id).kind {
        Kind::Device(Device::SamSite(x)) => x,
        k => std::panic::panic_any(format!("{}class {k:?}", crate::kind::UNPORTED)),
    }
}

fn sam_mut(io: &mut Io, id: u64) -> &mut Sam {
    match &mut io.m(id).kind {
        Kind::Device(Device::SamSite(x)) => x,
        k => std::panic::panic_any(format!("{}class {k:?}", crate::kind::UNPORTED)),
    }
}

/// port: SamSite.HasAmmo
pub fn has_ammo(io: &mut Io, id: u64) -> bool {
    traced(io, "SamSite.HasAmmo", Some(id), Vec::new, |io| {
        let x = sam(io, id);
        x.static_respawn || x.ammo.is_some_and(|a| a > 0)
    })
}

/// port: SamSite.IsPowered — a static (monument) SAM always is.
pub fn is_powered(io: &Io, id: u64) -> bool {
    sam(io, id).static_respawn || io.n(id).has(RESERVED8)
}

/// port: SamSite.MarkIODirty
pub fn mark_io_dirty(io: &mut Io, id: u64) {
    traced(io, "SamSite.MarkIODirty", Some(id), Vec::new, |io| {
        if !sam(io, id).static_respawn {
            io.m(id).last_passthrough_energy = -1;
            mark_dirty_force_update_outputs(io, id);
        }
    })
}

/// The host's ammo state; a change while powered runs `MarkIODirty` (the inventory callback's).
pub fn set_ammo(io: &mut Io, id: u64, ammo: Option<i32>) {
    // read first: see media::set_in_call
    if sam(io, id).ammo == ammo {
        return;
    }
    let x = sam_mut(io, id);
    let changed = x.ammo != ammo;
    x.ammo = ammo;
    if changed && is_powered(io, id) {
        mark_io_dirty(io, id);
    }
}

/// SetTarget's half: `currentTarget` set or not; a change runs `MarkIODirty`.
pub fn set_has_target(io: &mut Io, id: u64, has_target: bool) {
    let x = sam_mut(io, id);
    let changed = x.has_target != has_target;
    x.has_target = has_target;
    if changed {
        mark_io_dirty(io, id);
    }
}

/// port: SamSite.UpdateFromInput
pub fn update_from_input(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "SamSite.UpdateFromInput", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| match slot {
        0 => base::update_from_input(io, id, amount, slot),
        1 => {
            if sam(io, id).input1_amount != amount {
                let manual = io.n(id).has(MANUALLY_SET_MODE);
                io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(TARGET_MODE, if amount == 0 { manual } else { !manual }));
            }
            sam_mut(io, id).input1_amount = amount;
        }
        _ => {}
    })
}

/// port: SamSite.UpdateHasPower — slot 0 only.
pub fn update_has_power(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "SamSite.UpdateHasPower", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        if slot == 0 {
            base::update_has_power(io, id, amount, slot);
        }
    })
}

/// port: SamSite.GetPassthroughAmount
pub fn get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "SamSite.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| {
        let energy = crate::virt::get_current_energy(io, id);
        let result = energy.min(1);
        let x = sam(io, id);
        match slot {
            0 => if x.has_target { result } else { 0 },
            1 => match x.ammo {
                Some(a) if a < x.low_ammo_threshold => result,
                _ => 0,
            },
            2 => if has_ammo(io, id) { 0 } else { result },
            _ => energy,
        }
    })
}
