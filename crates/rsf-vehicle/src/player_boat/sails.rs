//! `PlayerBoat.CalcSailsForces`: the sails' force on the boat and its torque.

use rsf_unity::arr::{Q4, V3, add, cross, lerp, rotate, scale, sub};

/// `PlayerBoat.SailPositionInfluence` (server var, default).
const POSITION_INFLUENCE: f32 = 0.1;

/// A sail as the forces read it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pull {
    pub thrust: f32,
    /// `Direction`
    pub direction: V3,
    /// `ThrustPosition`
    pub position: V3,
}

impl Pull {
    /// The sail whose transform is at `at`, `q`.
    pub fn new(thrust: f32, at: V3, q: Q4) -> Self {
        Self { thrust, direction: rotate(q, [0.0, 0.0, 1.0]), position: add(at, rotate(q, [0.0, 1.0, 0.0])) }
    }
}

/// port: PlayerBoat.CalcSailsForces — in water; `centre`: `rigidBody.centerOfMass + rigidBody.position`.
pub fn calc_sails_forces(pulls: &[Pull], centre: V3) -> (V3, V3) {
    let with_thrust = pulls.iter().filter(|p| p.thrust >= f32::from_bits(1));
    with_thrust.fold(([0.0; 3], [0.0; 3]), |(force, torque), p| {
        let at = lerp(centre, p.position, POSITION_INFLUENCE);
        let f = scale(p.direction, p.thrust);
        (add(force, f), add(torque, cross(sub(at, centre), f)))
    })
}
