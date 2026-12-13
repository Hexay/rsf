//! By-value objects: [`H::Obj`], the vector's plain-class `this` (no net id, no host), and
//! [`H::Item`], a recorded item (`item.rs`): fields read from vanilla's recorded `pre`, independent of
//! the harness's member paths, and written in place; what `this` holds after is compared with
//! vanilla's post (`this_out`). Also the plain classes' calls.

use rsf_emit::unbound;
use rsf_physics::Vec3;
use serde_json::{Map, Value};

use super::part::PartVal;
use super::{EcsCx, H};
use crate::emit::traits::*;

impl EcsCx<'_> {
    fn by_value(&mut self, this: H) -> Option<&mut Map<String, Value>> {
        match this {
            H::Obj => self.obj.as_mut(),
            H::Item(k) => self.items.get_mut(k as usize),
            _ => None,
        }
    }

    pub(super) fn obj_get<T: PartVal>(&mut self, this: H, name: &str) -> T {
        let v = self.by_value(this).and_then(|o| o.get(name)).cloned().unwrap_or_else(|| unbound(&format!("by-value {this:?} field {name}")));
        T::from_json(self, &v, name)
    }

    pub(super) fn obj_set<T: PartVal>(&mut self, this: H, name: &str, v: T) {
        let json = v.to_json(self);
        let o = self.by_value(this).unwrap_or_else(|| unbound(&format!("by-value {this:?} field write {name}")));
        o.insert(name.to_owned(), json);
    }

    /// A by-value `this`'s fields after the body.
    pub fn this_out(&mut self, this: H) -> Option<Map<String, Value>> {
        self.by_value(this).cloned()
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
