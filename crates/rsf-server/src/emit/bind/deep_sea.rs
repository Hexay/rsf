//! DeepSeaManager's portal statics ([`PortalStatics`]), DeepSeaPortal's mode and `OBB` values
//! ([`H::Obb`]): `DeepSeaPortal.InitBounds` and `DeepSeaManager.IsInsidePortal` (`emit::live::deep_sea`).

use rsf_emit::unbound;
use rsf_physics::vanilla::Obb;
use rsf_physics::{Quat, Vec3};

use super::{EcsCx, H};
use crate::deep_sea_portals::{Portal, PortalStatics};
use crate::emit::traits::*;

/// `default(OBB)`: every field zero, so it contains the origin alone.
const DEFAULT_OBB: Obb = Obb { rotation: Quat { x: 0.0, y: 0.0, z: 0.0, w: 0.0 }, position: Vec3::ZERO, extents: Vec3::ZERO, forward: Vec3::ZERO, right: Vec3::ZERO, up: Vec3::ZERO, reject: 0.0 };

impl EcsCx<'_> {
    pub fn hold_obb(&mut self, o: Obb) -> H {
        self.obbs.push(o);
        H::Obb(u32::try_from(self.obbs.len() - 1).unwrap_or_else(|_| unbound("obb count")))
    }

    fn obb(&self, h: H) -> Obb {
        match h {
            H::Obb(i) => self.obbs[i as usize],
            _ => unbound(&format!("OBB handle {h:?}")),
        }
    }

    fn statics(&self) -> PortalStatics {
        self.world.get_resource::<PortalStatics>().copied().unwrap_or_default()
    }

    fn set_statics(&mut self, f: impl FnOnce(&mut PortalStatics)) {
        let mut s = self.statics();
        f(&mut s);
        self.world.insert_resource(s);
    }

    /// A `Transform` static: the position of the entity whose transform it is.
    fn tf_position(&self, v: H) -> Option<crate::math::Vec3> {
        match v {
            H::Null => None,
            H::Tf(e) => Some(crate::entity::bounds::world_frame(&self.world, e).0.into()),
            _ => unbound(&format!("transform static {v:?}")),
        }
    }
}

impl T_DeepSeaManager for EcsCx<'_> {
    T_DeepSeaManager_generated!();
    fn DeepSeaManager__PortalEntranceBounds(&mut self) -> H {
        let o = self.statics().entrance_bounds.unwrap_or(DEFAULT_OBB);
        self.hold_obb(o)
    }

    fn DeepSeaManager__PortalExitBounds(&mut self) -> H {
        let o = self.statics().exit_bounds.unwrap_or(DEFAULT_OBB);
        self.hold_obb(o)
    }

    fn set_DeepSeaManager__PortalEntranceBounds(&mut self, v: H) {
        let o = self.obb(v);
        self.set_statics(|s| s.entrance_bounds = Some(o));
    }

    fn set_DeepSeaManager__PortalExitBounds(&mut self, v: H) {
        let o = self.obb(v);
        self.set_statics(|s| s.exit_bounds = Some(o));
    }

    fn set_DeepSeaManager__PortalEntranceTransform(&mut self, v: H) {
        let at = self.tf_position(v);
        self.set_statics(|s| s.entrance_at = at);
    }

    fn set_DeepSeaManager__PortalExitTransform(&mut self, v: H) {
        let at = self.tf_position(v);
        self.set_statics(|s| s.exit_at = at);
    }

    fn DeepSeaManager__ExitPortalDirection(&mut self, this: H) -> i32 {
        self.part_get(this, "ExitPortalDirection")
    }

    fn DeepSeaManager__nextWipeStepIndex(&mut self, this: H) -> i32 {
        self.part_get(this, "nextWipeStepIndex")
    }

    fn DeepSeaManager__serverVolumesParent(&mut self, this: H) -> H {
        self.part_get(this, "serverVolumesParent")
    }

    fn DeepSeaManager__wipeRadiationVolume(&mut self, this: H) -> H {
        self.part_get(this, "wipeRadiationVolume")
    }

    fn DeepSeaManager__wipeSteps(&mut self, this: H) -> H {
        self.part_get(this, "wipeSteps")
    }

    fn set_DeepSeaManager__ExitPortalDirection(&mut self, this: H, v: i32) {
        self.part_set(this, "ExitPortalDirection", v)
    }

    fn set_DeepSeaManager__nextWipeStepIndex(&mut self, this: H, v: i32) {
        self.part_set(this, "nextWipeStepIndex", v)
    }

    fn set_DeepSeaManager__serverVolumesParent(&mut self, this: H, v: H) {
        self.part_set(this, "serverVolumesParent", v)
    }

    fn set_DeepSeaManager__wipeRadiationVolume(&mut self, this: H, v: H) {
        self.part_set(this, "wipeRadiationVolume", v)
    }

    fn set_DeepSeaManager__wipeSteps(&mut self, this: H, v: H) {
        self.part_set(this, "wipeSteps", v)
    }
}

impl T_DeepSeaPortal for EcsCx<'_> {
    T_DeepSeaPortal_generated!();
    fn DeepSeaPortal__PortalMode(&mut self, this: H) -> i32 {
        let e = self.e(this);
        self.world.get::<Portal>(e).map_or_else(|| unbound("DeepSeaPortal.PortalMode of a portal with no Portal"), |p| p.mode)
    }
}

impl T_OBB for EcsCx<'_> {
    fn OBB__Contains(&mut self, this: H, target: Vec3) -> bool {
        self.obb(this).contains(target)
    }
}
