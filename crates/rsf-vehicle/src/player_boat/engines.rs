//! `PlayerBoat.CalcEnginesForces`: the small engines' force on the boat and its torque.

use rsf_unity::arr::{Q4, V3, add, arr, arr4, cross, dot, lerp, normalized, rotate, scale, sub, vec3};

/// `PlayerBoat.EnginePositionInfluences` (server var, default).
const POSITION_INFLUENCE: f32 = 0.05;
/// The engines' turn at full rudder, degrees.
const FULL_RUDDER: f32 = 30.0;

/// An engine that runs and had its fuel, as the forces read it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Push {
    /// `CurrentThrust`, times `ReverseMod` in reverse.
    pub thrust: f32,
    /// `ThrustPosition`
    pub position: V3,
}

impl Push {
    /// The engine whose transform is at `at`, `q`; `reverse`: its `ReverseMod`.
    pub fn new(thrust: f32, reverse: Option<f32>, at: V3, q: Q4) -> Self {
        let thrust = reverse.map_or(thrust, |r| thrust * r);
        Self { thrust, position: add(at, rotate(q, [0.0, 1.0, 0.0])) }
    }
}

/// port: PlayerBoat.CalcEnginesForces — in water; `centre`: `rigidBody.centerOfMass + rigidBody.position`. `TryUseFuel`
/// is the caller's.
pub fn calc_engines_forces(pushes: &[Push], centre: V3, forward: V3, steering: f32) -> (V3, V3) {
    let turned = |degrees: f32| rotate(arr4(rsf_unity::unity::native::angle_axis(degrees, vec3([0.0, 1.0, 0.0]))), forward);
    let (astern, ahead) = (turned(steering * FULL_RUDDER), turned(-steering * FULL_RUDDER));
    // `new Plane(forward, centre)`
    let normal = normalized(forward);
    let distance = -dot(normal, centre);
    pushes.iter().fold(([0.0; 3], [0.0; 3]), |(force, torque), p| {
        let at = lerp(centre, p.position, POSITION_INFLUENCE);
        let side = (f64::from(dot(normal, at)) + f64::from(distance)) as f32 > 0.0;
        let f = scale(if side { ahead } else { astern }, p.thrust);
        (add(force, f), add(torque, cross(sub(at, centre), f)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stern_engine_turns_with_the_rudder() {
        let stern = Push { thrust: 10_000.0, position: [0.0, 1.0, -3.0] };
        let (f, t) = calc_engines_forces(&[stern], [0.0; 3], [0.0, 0.0, 1.0], 1.0);
        assert!(f[0] > 4_999.0 && f[0] < 5_001.0 && f[2] > 8_600.0, "{f:?}");
        assert!(t[1] < 0.0, "the stern pushed to +x, so the bow to -x: {t:?}");
        let bow = Push { position: [0.0, 1.0, 3.0], ..stern };
        assert!(calc_engines_forces(&[bow], [0.0; 3], [0.0, 0.0, 1.0], 1.0).0[0] < 0.0);
    }

    #[test]
    fn reverse_is_half_the_thrust_backwards() {
        let p = Push::new(10_000.0, Some(-0.5), [0.0; 3], [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(p, Push { thrust: -5_000.0, position: [0.0, 1.0, 0.0] });
    }
}
