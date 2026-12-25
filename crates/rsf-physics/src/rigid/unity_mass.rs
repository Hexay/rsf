//! Unity's Rigidbody mass setters over `Body` (UnityPlayer.so 26139947, research/vehicles/car-sim.md § d2 (b)), for an
//! automatic inertia tensor (every car's) and no `+0xbd` gate.

use super::body::Body;
use crate::math::Vec3;

impl Body {
    /// `rigidBody.mass = m` (icall 0x842470 → 0xda8d00): `m < 1e-7 ? 1e-7 : minss(1e9, m)` (NaN passes), Unity's cached
    /// mass, slot 3's PhysX setMass, then UpdateMassDistribution (0xda86a0).
    pub fn unity_set_mass(&mut self, m: f32) -> Result<(), String> {
        // constant bounds, min < max: clamp can't panic and matches the native compares (NaN m passes through)
        let m = m.clamp(1e-7, 1e9);
        self.mass = m;
        self.set_mass(m);
        self.update_mass_distribution_com(self.unity_com)
    }

    /// `rigidBody.centerOfMass = com` (icall 0x842570 → 0xda8e60): nothing when it equals the stored one per lane
    /// (`ucomiss`: ±0 equal, NaN never) and the COM is already explicit; else stored, explicit, UpdateMassDistribution.
    pub fn unity_set_center_of_mass(&mut self, com: Vec3) -> Result<(), String> {
        if self.unity_com.is_some_and(|c| c.x == com.x && c.y == com.y && c.z == com.z) {
            return Ok(());
        }
        self.unity_com = Some(com);
        self.update_mass_distribution_com(self.unity_com)
    }

    /// The end of `SetActive(true)` on an instantiated hierarchy, its colliders joined one round each: the Rigidbody's and
    /// each collider's AwakeFromLoad run UpdateMassDistribution once more. The rounds change only the actor's pose, whose
    /// rounding they accumulate (tools/tap VehicleStepTap, a MagnetCrane's 43 shapes: 43 + 1 + 43 rounds).
    pub fn unity_awake_from_load(&mut self) -> Result<(), String> {
        (0..=self.shapes.len()).try_for_each(|_| self.update_mass_distribution_com(self.unity_com))
    }

    /// `rigidBody.isKinematic = on`: turning it off runs one mass update over the shapes held (the first a car's
    /// chassis gets, BaseModularVehicle.ServerInit).
    pub fn unity_set_kinematic(&mut self, on: bool) -> Result<(), String> {
        let was = std::mem::replace(&mut self.kinematic, on);
        if was && !on { self.update_mass_distribution_com(self.unity_com) } else { Ok(()) }
    }

    /// `rigidBody.ResetInertiaTensor()` (icall 0x842820 → 0xdac4b0): nothing while the tensor is automatic already, else
    /// automatic and one UpdateMassDistribution about the explicit centre of mass; no transform sync. True when it ran.
    pub fn unity_reset_inertia_tensor(&mut self) -> Result<bool, String> {
        if !std::mem::take(&mut self.explicit_tensor) {
            return Ok(false);
        }
        self.update_mass_distribution()?;
        Ok(true)
    }

    /// `rigidBody.inertiaTensor = d` (icall 0x842630 → 0xda9230) under an explicit centre of mass: slot 0x1c only, the
    /// tensor's rotation stays. A lane that isn't positive logs and changes nothing.
    pub fn unity_set_inertia_tensor(&mut self, d: Vec3) {
        if d.x > 0.0 && d.y > 0.0 && d.z > 0.0 {
            self.explicit_tensor = true;
            self.set_mass_space_inertia_tensor(d);
        }
    }
}
