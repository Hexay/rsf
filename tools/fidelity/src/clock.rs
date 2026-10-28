//! `System.DateTime.ToBinary` values, as `ProtoBuf.Environment.dateTime` carries the TOD clock:
//! 100 ns ticks since 0001-01-01 in the low 62 bits, `DateTimeKind` in the top two. How the
//! client follows a synced time: `client_clock`.

const TICKS_PER_DAY: i64 = 864_000_000_000;
const TICKS_PER_HOUR: f64 = 36_000_000_000.0;
const TICKS_MASK: i64 = 0x3FFF_FFFF_FFFF_FFFF;
/// Days from 0001-01-01 to 1970-01-01.
const EPOCH_DAYS: i64 = 719_162;

/// Days since 1970-01-01 of a proleptic Gregorian date (Hinnant's `days_from_civil`).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (i64::from(m) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `ToBinary` of `date` at `hours`, keeping `kind_from`'s kind bits (the restored value's).
pub fn to_binary(date: [u32; 3], hours: f32, kind_from: i64) -> i64 {
    let days = days_from_civil(i64::from(date[0]), date[1], date[2]) + EPOCH_DAYS;
    let ticks = days * TICKS_PER_DAY + (f64::from(hours) * TICKS_PER_HOUR).round() as i64;
    (kind_from & !TICKS_MASK) | ticks
}

/// Hour of day (0..24) of a `ToBinary` value.
pub fn hours_of(binary: i64) -> f32 {
    let ticks = binary & TICKS_MASK;
    (ticks.rem_euclid(TICKS_PER_DAY) as f64 / TICKS_PER_HOUR) as f32
}

/// `binary` moved by `seconds` of game time.
pub fn add_seconds(binary: i64, seconds: f64) -> i64 {
    let ticks = (binary & TICKS_MASK) + (seconds * 1e7).round() as i64;
    (binary & !TICKS_MASK) | ticks
}

/// `a − b` in game seconds.
pub fn seconds_between(a: i64, b: i64) -> f64 {
    ((a & TICKS_MASK) - (b & TICKS_MASK)) as f64 / 1e7
}

/// Day of year (1..366) of a `ToBinary` value.
pub fn day_of_year(binary: i64) -> u32 {
    let days = (binary & TICKS_MASK).div_euclid(TICKS_PER_DAY) - EPOCH_DAYS;
    let mut y = 1970 + days.div_euclid(366);
    while days_from_civil(y + 1, 1, 1) <= days {
        y += 1;
    }
    while days_from_civil(y, 1, 1) > days {
        y -= 1;
    }
    (days - days_from_civil(y, 1, 1) + 1) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_dotnet_ticks() {
        // new DateTime(2024, 6, 1, 12, 0, 0).Ticks
        assert_eq!(to_binary([2024, 6, 1], 12.0, 0), 638_528_400_000_000_000);
        // 1970-01-01 = DateTime.UnixEpoch.Ticks
        assert_eq!(to_binary([1970, 1, 1], 0.0, 0), 621_355_968_000_000_000);
    }

    #[test]
    fn keeps_kind_and_round_trips_hours() {
        let utc = 0x4000_0000_0000_0000_i64;
        let b = to_binary([2024, 6, 1], 18.25, utc | 123);
        assert_eq!(b & !TICKS_MASK, utc);
        assert!((hours_of(b) - 18.25).abs() < 1e-4);
        assert_eq!(day_of_year(b), 153);
        assert_eq!(day_of_year(to_binary([2023, 1, 1], 0.0, 0)), 1);
        assert_eq!(day_of_year(to_binary([2024, 12, 31], 23.0, 0)), 366);
    }
}
