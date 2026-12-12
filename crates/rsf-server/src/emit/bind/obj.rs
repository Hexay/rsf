//! [`H::Obj`]: the vector's by-value `this` (no net id, no host), its fields read from vanilla's
//! recorded `pre`, independent of the harness's member paths; and the plain classes' calls.

use rsf_emit::unbound;
use rsf_physics::Vec3;

use super::part::PartVal;
use super::{EcsCx, H};
use crate::emit::traits::*;

impl EcsCx<'_> {
    pub(super) fn obj_get<T: PartVal>(&mut self, name: &str) -> T {
        let v = self.obj.as_ref().and_then(|o| o.get(name)).cloned().unwrap_or_else(|| unbound(&format!("plain this field {name}")));
        T::from_json(self, &v, name)
    }

    /// A plain `this`'s field store, seen by the body's later reads. Its post isn't compared, so the
    /// run counts apart (`via_registry`).
    pub(super) fn obj_set<T: PartVal>(&mut self, name: &str, v: T) {
        let json = v.to_json(self);
        let o = self.obj.as_mut().unwrap_or_else(|| unbound(&format!("plain this field write {name}")));
        o.insert(name.to_owned(), json);
        self.via_registry = true;
    }

    fn obj_spline(&self) -> crate::truth::trains::SplineData {
        let o = self.obj.as_ref().unwrap_or_else(|| unbound("WorldSplineData this"));
        crate::vector::trains::spline_of(&self.world, o).unwrap_or_else(|e| unbound(&format!("WorldSplineData this: {e}")))
    }
}

impl T_WorldSplineData for EcsCx<'_> {
    fn WorldSplineData__GetPointAndTangentCubicHermite(&mut self, this: H, distance: f32, tangent: &mut Vec3) -> Vec3 {
        if this != H::Obj {
            unbound("WorldSplineData off a plain this");
        }
        let (p, t) = crate::vehicle::engine::train_track::point_and_tangent(&self.obj_spline(), distance);
        *tangent = t;
        p
    }
}

/// `UpdateAutoTurretScanQueue` / `UpdateAutoTurretTick`'s `ShouldAdd` override, as the hand jobs test it.
fn should_add(cx: &mut EcsCx, entity: H) -> bool {
    match entity {
        H::Null => false,
        H::Ent(e) => crate::entity::is_valid(&cx.world, Some(e)),
        h => unbound(&format!("ShouldAdd of {h:?}")),
    }
}

impl T_PersistentObjectWorkQueue_AutoTurret for EcsCx<'_> {
    fn PersistentObjectWorkQueue_AutoTurret__ShouldAdd(&mut self, _: H, entity: H) -> bool {
        should_add(self, entity)
    }
}

impl T_ObjectWorkQueue_AutoTurret for EcsCx<'_> {
    fn ObjectWorkQueue_AutoTurret__ShouldAdd(&mut self, _: H, entity: H) -> bool {
        should_add(self, entity)
    }
}
