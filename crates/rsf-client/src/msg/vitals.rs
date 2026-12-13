//! A player's metabolism as the server last sent it.

use rsf_proto::generated::protobuf::PlayerMetabolism;

/// `PlayerMetabolism.GetChangedMask` bits.
pub mod mask {
    pub const CALORIES: u32 = 1;
    pub const HYDRATION: u32 = 2;
    pub const HEARTRATE: u32 = 4;
    pub const TEMPERATURE: u32 = 8;
    pub const RADIATION_LEVEL: u32 = 0x10;
    pub const RADIATION_POISON: u32 = 0x20;
    pub const WETNESS: u32 = 0x40;
    pub const OXYGEN: u32 = 0x80;
    pub const BLEEDING: u32 = 0x100;
    pub const COMFORT: u32 = 0x200;
    pub const POISON: u32 = 0x400;
    pub const PENDING_HEALTH: u32 = 0x800;
    pub const HEALTH: u32 = 0x1000;
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Vitals {
    pub health: f32,
    pub calories: f32,
    pub hydration: f32,
    pub heartrate: f32,
    pub temperature: f32,
    pub radiation_level: f32,
    pub radiation_poisoning: f32,
    pub wetness: f32,
    pub dirtyness: f32,
    pub oxygen: f32,
    pub bleeding: f32,
    pub comfort: f32,
    pub poison: f32,
    pub pending_health: f32,
    /// `UpdateMetabolism` messages folded in; 0 = nothing received yet.
    pub updates: u64,
}

impl Vitals {
    /// port: PlayerMetabolism.Load
    // TODO(exact): calories, hydration and comfort go through MetabolismAttribute.SetValue (a
    // clamp to the attribute's min and max, which the client holds in its prefab).
    pub fn load(&mut self, s: &PlayerMetabolism) {
        self.updates += 1;
        let changed = s.changed_mask;
        // Gotcha: a mask of 0 is the full snapshot (`Save`), not "nothing changed".
        let has = |bit: u32| changed == 0 || changed & bit != 0;
        if has(mask::CALORIES) {
            self.calories = s.calories;
        }
        if has(mask::HYDRATION) {
            self.hydration = s.hydration;
        }
        if has(mask::HEARTRATE) {
            self.heartrate = s.heartrate;
        }
        if has(mask::TEMPERATURE) {
            self.temperature = s.temperature;
        }
        if has(mask::RADIATION_LEVEL) {
            self.radiation_level = s.radiation_level;
        }
        if has(mask::RADIATION_POISON) {
            self.radiation_poisoning = s.radiation_poisoning;
        }
        if has(mask::WETNESS) {
            self.wetness = s.wetness;
        }
        if changed == 0 {
            self.dirtyness = s.dirtyness;
        }
        if has(mask::OXYGEN) {
            self.oxygen = s.oxygen;
        }
        if has(mask::BLEEDING) {
            self.bleeding = s.bleeding;
        }
        if has(mask::COMFORT) {
            self.comfort = s.comfort;
        }
        if has(mask::POISON) {
            self.poison = s.poison;
        }
        if has(mask::PENDING_HEALTH) {
            self.pending_health = s.pending_health;
        }
        if has(mask::HEALTH) {
            self.health = s.health;
        }
    }
}
