//! `BaseMagnet.MagnetThink` (BaseMagnet.cs; split from crane_port for size). Breadth pass:
//! unwired. Float expressions evaluate in double and round at the store (Mono).

use rsf_unity::arr::{distance, normalized, scale, sub};
use rsf_unity::mathf::max;

use crate::math::V3;

/// One `magnetTrigger.entityContents` entry as `MagnetThink` reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MagnetContent {
    pub ent: u64,
    pub sync_position: bool,
    /// `GetComponent<Rigidbody>()`: `Some(isKinematic)`.
    pub body_kinematic: Option<bool>,
    pub position: V3,
    /// `new OBB(position, rotation, bounds).Contains(attachDepthPoint.position)`
    pub obb_contains_attach_point: bool,
    /// `GetComponent<MagnetLiftable>()`: `Some(requireObjectOff)`.
    pub liftable_require_off: Option<bool>,
    pub is_on: bool,
}

pub trait MagnetEnv {
    /// `magnetTrigger.transform.position`
    fn trigger_position(&mut self, magnet: u64) -> V3;
    /// `magnetTrigger.entityContents` (`None`: null set); nulls dropped.
    fn contents(&mut self, magnet: u64) -> Option<Vec<MagnetContent>>;
    /// `liftable.SetMagnetized(true, this, associatedPlayer)`
    fn set_magnetized(&mut self, magnet: u64, ent: u64);
    /// `fixedJoint.connectedBody`
    fn connected_body(&mut self, magnet: u64) -> Option<u64>;
    /// `Effect.server.Run(attachEffect, attachDepthPoint.position, -attachDepthPoint.up)`,
    /// `fixedJoint.connectedBody = body`, `SetCollisionsEnabled(body, false)`.
    fn attach(&mut self, magnet: u64, ent: u64);
    /// `body.AddForce(force, ForceMode.Acceleration)`
    fn add_force_acceleration(&mut self, ent: u64, force: V3);
}

/// port: BaseMagnet.MagnetThink
pub fn magnet_think(env: &mut dyn MagnetEnv, magnet: u64, is_magnet_on: bool, magnet_force: f32) {
    if !is_magnet_on {
        return;
    }
    let position = env.trigger_position(magnet);
    let Some(contents) = env.contents(magnet) else { return };
    for e in contents {
        if !e.sync_position {
            continue;
        }
        match e.body_kinematic {
            Some(false) => {}
            _ => continue,
        }
        if e.obb_contains_attach_point
            && let Some(require_off) = e.liftable_require_off
        {
            if require_off && e.is_on {
                continue;
            }
            env.set_magnetized(magnet, e.ent);
            if env.connected_body(magnet).is_none() {
                env.attach(magnet, e.ent);
                continue;
            }
        }
        if env.connected_body(magnet).is_none() {
            let position2 = e.position;
            let b = distance(position2, position);
            let vector = normalized(sub(position, position2));
            let num = (1.0 / max(1.0, b) as f64) as f32;
            env.add_force_acceleration(e.ent, scale(scale(vector, magnet_force), num));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct M {
        forces: Vec<(u64, V3)>,
        attached: Option<u64>,
        contents: Vec<MagnetContent>,
    }

    impl MagnetEnv for M {
        fn trigger_position(&mut self, _: u64) -> V3 { [0.0; 3] }
        fn contents(&mut self, _: u64) -> Option<Vec<MagnetContent>> { Some(self.contents.clone()) }
        fn set_magnetized(&mut self, _: u64, _: u64) {}
        fn connected_body(&mut self, _: u64) -> Option<u64> { self.attached }
        fn attach(&mut self, _: u64, e: u64) { self.attached = Some(e) }
        fn add_force_acceleration(&mut self, e: u64, f: V3) { self.forces.push((e, f)) }
    }

    fn content(ent: u64, inside: bool) -> MagnetContent {
        MagnetContent { ent, sync_position: true, body_kinematic: Some(false), position: [0.0, -4.0, 0.0], obb_contains_attach_point: inside, liftable_require_off: Some(false), is_on: false }
    }

    #[test]
    fn magnet_pulls_then_attaches() {
        let mut m = M { contents: vec![content(1, false), content(2, true), content(3, false)], ..Default::default() };
        magnet_think(&mut m, 9, true, 10.0);
        assert_eq!(m.attached, Some(2));
        assert_eq!(m.forces.len(), 1);
        assert_eq!(m.forces[0], (1, [0.0, 2.5, 0.0]));
    }
}
