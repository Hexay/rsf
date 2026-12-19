//! `Component.transform` as [`H::Tf`]: engine getters, unprobed (vanilla records no call for
//! them), over the same frame the hand ports read (`entity::bounds`).

use rsf_physics::math::unity::rotate_native;
use rsf_physics::{Quat, Vec3, v3};

use super::{EcsCx, H};
use crate::emit::traits::*;
use crate::entity::Transform;
use crate::entity::bounds;
use crate::math::unity::transform;

impl EcsCx<'_> {
    fn tf(&self, h: H) -> bevy_ecs::prelude::Entity {
        match h {
            H::Tf(e) => self.e(H::Ent(e)),
            _ => rsf_emit::unbound(&format!("transform handle {h:?}")),
        }
    }

    fn local_position(&self, h: H) -> Vec3 {
        // hierarchy_port::server_position's gotcha: a non-restored child's component holds its world pose
        self.world.get::<Transform>(self.tf(h)).map_or(Vec3::ZERO, |t| t.position.into())
    }

    /// A root transform's one-node chain; a child's is unbound (scales below a root are not tracked).
    fn root_chain(&self, h: H) -> [transform::Local; 1] {
        let e = self.tf(h);
        let (position, rotation, parent) = bounds::local_frame(&self.world, e);
        if parent.is_some() {
            rsf_emit::unbound("a child transform's point transform");
        }
        [transform::Local { position, rotation, scale: bounds::scale_of(&self.world, e) }]
    }

    /// `rotation * dir`, the engine's direction getters (`transform.forward` …).
    fn direction(&self, h: H, dir: Vec3) -> Vec3 {
        rotate_native(bounds::world_frame(&self.world, self.tf(h)).1, dir)
    }
}

impl T_UnityEngine_Component for EcsCx<'_> {
    fn UnityEngine_Component__get_transform(&mut self, this: H) -> H {
        H::Tf(self.e(this))
    }
}

impl T_UnityEngine_Transform for EcsCx<'_> {
    fn UnityEngine_Transform__get_position(&mut self, this: H) -> Vec3 {
        bounds::world_frame(&self.world, self.tf(this)).0
    }

    fn UnityEngine_Transform__get_rotation(&mut self, this: H) -> Quat {
        bounds::world_frame(&self.world, self.tf(this)).1
    }

    fn UnityEngine_Transform__get_localPosition(&mut self, this: H) -> Vec3 {
        self.local_position(this)
    }

    fn UnityEngine_Transform__get_localRotation(&mut self, this: H) -> Quat {
        bounds::transform_rotation(&self.world, self.tf(this))
    }

    fn UnityEngine_Transform__get_forward(&mut self, this: H) -> Vec3 {
        self.direction(this, v3(0.0, 0.0, 1.0))
    }

    fn UnityEngine_Transform__get_right(&mut self, this: H) -> Vec3 {
        self.direction(this, v3(1.0, 0.0, 0.0))
    }

    fn UnityEngine_Transform__get_up(&mut self, this: H) -> Vec3 {
        self.direction(this, v3(0.0, 1.0, 0.0))
    }

    fn UnityEngine_Transform__get_localScale(&mut self, this: H) -> Vec3 {
        self.root_chain(this)[0].scale
    }

    fn UnityEngine_Transform__TransformPoint__UnityEngine_Vector3(&mut self, this: H, position: Vec3) -> Vec3 {
        transform::transform_point(&self.root_chain(this), position)
    }

    fn UnityEngine_Transform__InverseTransformPoint__UnityEngine_Vector3(&mut self, this: H, position: Vec3) -> Vec3 {
        transform::inverse_transform_point(&self.root_chain(this), position)
    }

    fn UnityEngine_Transform__get_hasChanged(&mut self, this: H) -> bool {
        let e = self.tf(this);
        self.has_changed.get(&e).copied().unwrap_or_else(|| rsf_emit::unbound("transform.hasChanged not recorded"))
    }

    fn UnityEngine_Transform__set_hasChanged(&mut self, this: H, value: bool) {
        let e = self.tf(this);
        self.has_changed.insert(e, value);
    }
}

/// `BaseNetworkable._transformHandle`: the same transform, read off-thread under parallel saves.
impl T_UnityEngine_TransformHandle for EcsCx<'_> {
    fn UnityEngine_TransformHandle__get_localPosition(&mut self, this: H) -> Vec3 {
        self.local_position(this)
    }

    fn UnityEngine_TransformHandle__get_localRotation(&mut self, this: H) -> Quat {
        bounds::transform_rotation(&self.world, self.tf(this))
    }
}

impl T_Extend_TransformEx_Unsafe for EcsCx<'_> {
    fn Extend_TransformEx_Unsafe__GetLocalPosMT(&mut self, handle: &mut H) -> Vec3 {
        self.local_position(*handle)
    }

    fn Extend_TransformEx_Unsafe__GetLocalRotMT(&mut self, handle: &mut H) -> Quat {
        bounds::transform_rotation(&self.world, self.tf(*handle))
    }
}
