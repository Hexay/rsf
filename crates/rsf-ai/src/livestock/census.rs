//! `LivestockCensus` (static): server-wide and per-area tallies of livestock births, dung and
//! deaths by cause. Areas are the debug commands'; the first whose sphere holds the point counts.

use crate::math::{self, V3};

/// `LivestockCensus.DeathCause` (`Count` excluded).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeathCause {
    OldAge,
    Neglect,
    Killed,
    Other,
}

/// `HitInfo` as `CauseOf` reads it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DeathHit {
    /// `damageTypes.Has(DamageType.Hunger)`; None = `damageTypes` null.
    pub hunger: Option<bool>,
    /// `Initiator != null` / `InitiatorPlayer != null`.
    pub has_initiator: bool,
    pub has_initiator_player: bool,
}

/// `LivestockCensus.AreaTally`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AreaTally {
    pub centre: V3,
    pub radius: f32,
    pub births: i32,
    pub dung_dropped: i32,
    pub trough_items_eaten: i32,
    pub deaths: [i32; 4],
}

/// The class's statics.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Census {
    pub deaths: [i32; 4],
    pub areas: Vec<AreaTally>,
    pub births: i32,
    pub dung_dropped: i32,
    pub trough_items_eaten: i32,
}

/// port: Rust.Ai.Gen2.LivestockCensus.CauseOf
pub fn cause_of(info: Option<&DeathHit>) -> DeathCause {
    let Some(info) = info else { return DeathCause::OldAge };
    if info.hunger == Some(true) && !info.has_initiator {
        return DeathCause::Neglect;
    }
    if !info.has_initiator_player {
        return DeathCause::Other;
    }
    DeathCause::Killed
}

impl Census {
    /// port: Rust.Ai.Gen2.LivestockCensus.TallyAt
    fn tally_at(&mut self, position: V3) -> Option<&mut AreaTally> {
        self.areas.iter_mut().find(|a| rsf_unity::arr::magnitude(math::sub(position, a.centre)) <= a.radius)
    }

    /// port: Rust.Ai.Gen2.LivestockCensus.RecordBirth
    pub fn record_birth(&mut self, at: V3) {
        self.births = self.births.wrapping_add(1);
        if let Some(a) = self.tally_at(at) {
            a.births = a.births.wrapping_add(1);
        }
    }

    /// port: Rust.Ai.Gen2.LivestockCensus.RecordDung
    pub fn record_dung(&mut self, at: V3) {
        self.dung_dropped = self.dung_dropped.wrapping_add(1);
        if let Some(a) = self.tally_at(at) {
            a.dung_dropped = a.dung_dropped.wrapping_add(1);
        }
    }

    /// port: Rust.Ai.Gen2.LivestockCensus.RecordDeath
    pub fn record_death(&mut self, info: Option<&DeathHit>, at: V3) {
        let c = cause_of(info) as usize;
        self.deaths[c] = self.deaths[c].wrapping_add(1);
        if let Some(a) = self.tally_at(at) {
            a.deaths[c] = a.deaths[c].wrapping_add(1);
        }
    }
}
