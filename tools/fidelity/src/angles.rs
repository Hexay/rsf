//! Unity view angles <-> the world forward vector `ForceViewAnglesTo` carries.

/// Forward of `Quaternion.Euler(pitch, yaw, 0)` (degrees; pitch positive looks down).
pub fn forward(yaw: f32, pitch: f32) -> [f32; 3] {
    let (y, p) = (yaw.to_radians(), pitch.to_radians());
    [y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()]
}

/// (yaw 0..360, pitch -90..90) of a forward vector; zero length gives (0, 0).
pub fn yaw_pitch(f: [f32; 3]) -> (f32, f32) {
    let len = (f[0] * f[0] + f[1] * f[1] + f[2] * f[2]).sqrt();
    if len < 1e-6 {
        return (0.0, 0.0);
    }
    let yaw = f[0].atan2(f[2]).to_degrees().rem_euclid(360.0);
    let pitch = (-f[1] / len).clamp(-1.0, 1.0).asin().to_degrees();
    (yaw, pitch)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        for (yaw, pitch) in [(0.0, 0.0), (90.0, 10.0), (225.0, -30.0), (359.0, 80.0)] {
            let (y, p) = yaw_pitch(forward(yaw, pitch));
            assert!(
                (y - yaw).abs() < 1e-3 && (p - pitch).abs() < 1e-3,
                "{yaw} {pitch}"
            );
        }
        let f = forward(90.0, 0.0);
        assert!(
            (f[0] - 1.0).abs() < 1e-6 && f[2].abs() < 1e-6,
            "yaw 90 faces +x"
        );
        assert!(forward(0.0, 30.0)[1] < 0.0, "pitch + looks down");
    }
}
