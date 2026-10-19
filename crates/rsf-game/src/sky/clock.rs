//! The sky's date and time as .NET `DateTime` ticks (what EnvSync sends, `DateTime.ToBinary`,
//! and what TOD_Sky.Cycle.Ticks and Climate's weather schedule count in).

use bevy::prelude::Resource;

pub const TICKS_PER_HOUR: i64 = 36_000_000_000;
const TICKS_PER_DAY: i64 = 24 * TICKS_PER_HOUR;
const TICKS_MASK: i64 = 0x3FFF_FFFF_FFFF_FFFF;
/// Days from 0001-01-01 to 1970-01-01.
const EPOCH_DAYS: i64 = 719_162;

#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct SkyClock {
    pub ticks: i64,
}

impl SkyClock {
    /// `DateTime.ToBinary`; the kind bits are dropped (EnvSync's are UTC).
    pub fn from_binary(binary: i64) -> Self {
        Self {
            ticks: binary & TICKS_MASK,
        }
    }

    pub fn from_date(year: i32, month: u32, day: u32, hours: f32) -> Self {
        let days = days_from_civil(i64::from(year), month, day) + EPOCH_DAYS;
        Self {
            ticks: days * TICKS_PER_DAY + (f64::from(hours) * TICKS_PER_HOUR as f64).round() as i64,
        }
    }

    /// (year, month, day, hour of day).
    pub fn date(&self) -> (i32, u32, u32, f32) {
        let days = self.ticks.div_euclid(TICKS_PER_DAY);
        let (y, m, d) = civil_from_days(days - EPOCH_DAYS);
        let hours = self.ticks.rem_euclid(TICKS_PER_DAY) as f64 / TICKS_PER_HOUR as f64;
        (y as i32, m, d, hours as f32)
    }

    pub fn advance_hours(&mut self, hours: f64) {
        self.ticks += (hours * TICKS_PER_HOUR as f64).round() as i64;
    }
}

/// Days since 1970-01-01 (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(m);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_round_trip_through_ticks() {
        let c = SkyClock::from_date(2024, 6, 1, 17.5);
        assert_eq!(c.date(), (2024, 6, 1, 17.5));
        // DateTime(2024, 6, 1).Ticks
        assert_eq!(
            SkyClock::from_date(2024, 6, 1, 0.0).ticks,
            638_527_968_000_000_000
        );
        let mut c = SkyClock::from_date(1983, 12, 31, 23.0);
        c.advance_hours(2.0);
        assert_eq!(c.date(), (1984, 1, 1, 1.0));
        assert_eq!(SkyClock::from_binary(c.ticks | 1 << 62), c);
    }
}
