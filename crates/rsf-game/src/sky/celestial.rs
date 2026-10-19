//! Sun and moon positions as TOD_Sky computes them: Paul Schlyter's low-precision orbital
//! formulas (days since 2000-01-00, obliquity, eccentric anomaly, sidereal time), evaluated at the
//! sky's latitude/longitude/UTC offset. f32 throughout, like the C#.

use std::f32::consts::{FRAC_PI_2, PI};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Celestial {
    /// Radians from straight up.
    pub sun_zenith: f32,
    /// Radians from +z (north) towards +x (east).
    pub sun_azimuth: f32,
    pub moon_zenith: f32,
    pub moon_azimuth: f32,
    /// Hours of day (sun 6 degrees below the horizon); NaN in polar day or night.
    pub sunrise: f32,
    pub sunset: f32,
    /// Local sidereal angle in radians (rotates the star dome).
    pub sidereal: f32,
}

/// Unit vector in the sky dome's local frame (Unity axes) for a zenith/azimuth pair.
pub fn orbital_to_local(zenith: f32, azimuth: f32) -> [f32; 3] {
    let (st, ct) = zenith.sin_cos();
    let (sp, cp) = azimuth.sin_cos();
    [st * sp, ct, st * cp]
}

struct Orbit {
    /// True anomaly + argument of perihelion, degrees.
    lon: f32,
    dist: f32,
    v_plus_w: f32,
}

/// The sun's ecliptic longitude and distance on day `d`.
fn sun_orbit(d: f32) -> Orbit {
    let w = 282.9404 + 4.70935e-5 * d;
    let e = 0.016709 - 1.151e-9 * d;
    let m = (356.047 + 0.985_600_23 * d).to_radians();
    let ecc = m + e * m.sin() * (1.0 + e * m.cos());
    let xv = ecc.cos() - e;
    let yv = (1.0 - e * e).sqrt() * ecc.sin();
    let v = yv.atan2(xv).to_degrees();
    Orbit {
        lon: v + w,
        dist: (xv * xv + yv * yv).sqrt(),
        v_plus_w: v + w,
    }
}

/// Equatorial (right ascension, declination) of an ecliptic-frame position.
fn equatorial(x: f32, y: f32, z: f32, sin_e: f32, cos_e: f32) -> (f32, f32) {
    let ye = y * cos_e - z * sin_e;
    let ze = y * sin_e + z * cos_e;
    (ye.atan2(x), ze.atan2((x * x + ye * ye).sqrt()))
}

/// (zenith, azimuth) for a right ascension/declination at a local sidereal angle.
fn horizontal(ra: f32, decl: f32, sidereal: f32, sin_lat: f32, cos_lat: f32) -> (f32, f32) {
    let ha = sidereal - ra;
    let x = ha.cos() * decl.cos();
    let y = ha.sin() * decl.cos();
    let z = decl.sin();
    let xh = x * sin_lat - z * cos_lat;
    let zh = x * cos_lat + z * sin_lat;
    let azimuth = y.atan2(xh) + PI;
    let altitude = zh.atan2((xh * xh + y * y).sqrt());
    (FRAC_PI_2 - altitude, azimuth)
}

/// port: TOD_Sky.UpdateCelestials (positions only)
pub fn compute(
    latitude: f32,
    longitude: f32,
    utc: f32,
    (year, month, day, hour): (i32, u32, u32, f32),
    realistic_moon: bool,
) -> Celestial {
    let (sin_lat, cos_lat) = latitude.to_radians().sin_cos();
    let hour_utc = hour - utc;
    let (y, m) = (year, month as i32);
    let days = (367 * y - 7 * (y + (m + 9) / 12) / 4 + 275 * m / 9 + day as i32 - 730_530) as f32;
    let d = days + hour_utc / 24.0;
    let (sin_e, cos_e) = (23.4393 - 3.563e-7 * d).to_radians().sin_cos();

    let noon = sun_orbit(days + 0.5);
    let (sx, sy) = (noon.lon.to_radians().cos(), noon.lon.to_radians().sin());
    let (ra, decl) = equatorial(noon.dist * sx, noon.dist * sy, 0.0, sin_e, cos_e);
    let south = ra.to_degrees() - (noon.v_plus_w + 180.0) - longitude;
    let lha = (((-6f32).to_radians().sin() - sin_lat * decl.sin()) / (cos_lat * decl.cos()))
        .acos()
        .to_degrees();
    let sunset = (24.0 + (south + lha) / 15.0 % 24.0) % 24.0;
    let sunrise = (24.0 + (south - lha) / 15.0 % 24.0) % 24.0;

    let now = sun_orbit(d);
    let lon = now.lon.to_radians();
    let (ra, decl) = equatorial(
        now.dist * lon.cos(),
        now.dist * lon.sin(),
        0.0,
        sin_e,
        cos_e,
    );
    let sidereal = (now.v_plus_w + 180.0 + 15.0 * hour_utc + longitude).to_radians();
    let (sun_zenith, sun_azimuth) = horizontal(ra, decl, sidereal, sin_lat, cos_lat);

    let (moon_zenith, moon_azimuth) = if realistic_moon {
        moon(d, sidereal, sin_e, cos_e, sin_lat, cos_lat)
    } else {
        (sun_zenith - PI, sun_azimuth)
    };
    Celestial {
        sun_zenith,
        sun_azimuth,
        moon_zenith,
        moon_azimuth,
        sunrise,
        sunset,
        sidereal,
    }
}

fn moon(d: f32, sidereal: f32, sin_e: f32, cos_e: f32, sin_lat: f32, cos_lat: f32) -> (f32, f32) {
    let node = (125.1228 - 0.052_953_81 * d).to_radians();
    let incl = 5.1454f32.to_radians();
    let w = 318.0634 + 0.164_357_32 * d;
    let e = 0.0549f32;
    let m = (115.3654 + 13.064_993 * d).to_radians();
    let ecc = m + e * m.sin() * (1.0 + e * m.cos());
    let xv = 60.2666 * (ecc.cos() - e);
    let yv = 60.2666 * ((1.0 - e * e).sqrt() * ecc.sin());
    let r = (xv * xv + yv * yv).sqrt();
    let lon = (yv.atan2(xv).to_degrees() + w).to_radians();
    let (sn, cn) = node.sin_cos();
    let (sl, cl) = lon.sin_cos();
    let xh = r * (cn * cl - sn * sl * incl.cos());
    let yh = r * (sn * cl + cn * sl * incl.cos());
    let zh = r * (sl * incl.sin());
    let (ra, decl) = equatorial(xh, yh, zh, sin_e, cos_e);
    horizontal(ra, decl, sidereal, sin_lat, cos_lat)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAT: f32 = -10.0;
    const LON: f32 = -25.0;

    #[test]
    fn noon_sun_is_high_and_north_in_june_south_of_the_equator() {
        let c = compute(LAT, LON, 0.0, (2024, 6, 1, 13.67), false);
        let dir = orbital_to_local(c.sun_zenith, c.sun_azimuth);
        assert!(c.sun_zenith.to_degrees() < 35.0, "{c:?}");
        assert!(dir[2] > 0.5, "sun north of zenith: {dir:?}");
        assert!(c.sunrise > 6.0 && c.sunrise < 8.5, "{c:?}");
        assert!(c.sunset > 18.5 && c.sunset < 20.5, "{c:?}");
    }

    #[test]
    fn evening_sun_sets_in_the_west() {
        let c = compute(LAT, LON, 0.0, (2024, 6, 1, 17.5), false);
        let dir = orbital_to_local(c.sun_zenith, c.sun_azimuth);
        assert!(dir[0] < -0.5, "west: {dir:?}");
        assert!(dir[1] > 0.0 && dir[1] < 0.7, "{dir:?}");
        assert!((c.moon_zenith - (c.sun_zenith - PI)).abs() < 1e-6);
    }
}
