//! `HitInfo` as [`H::Hit`]: fields read and written on the held value unprobed, getters through
//! their tagged ports. `WeaponPrefab`, `Predicted`, `damageTypes` and `UseProtectionForNPCs` stay
//! unbound: ours' HitInfo has no field for them (`weapon` stands for both weapon fields).

use rsf_emit::unbound;
use rsf_physics::Vec3;

use super::{EcsCx, H};
use crate::combat::hit::HitInfo;
use crate::emit::traits::*;

impl EcsCx<'_> {
    pub(super) fn hit(&self, h: H) -> &HitInfo {
        match h {
            H::Hit(i) => self.hits.get(i as usize).unwrap_or_else(|| unbound("hit handle")),
            _ => unbound(&format!("hit handle {h:?}")),
        }
    }

    fn hit_mut(&mut self, h: H) -> &mut HitInfo {
        match h {
            H::Hit(i) => self.hits.get_mut(i as usize).unwrap_or_else(|| unbound("hit handle")),
            _ => unbound(&format!("hit handle {h:?}")),
        }
    }

    fn ent_or_null(&self, h: H) -> Option<bevy_ecs::prelude::Entity> {
        match h {
            H::Null => None,
            h => Some(self.e(h)),
        }
    }
}

impl T_HitInfo for EcsCx<'_> {
    T_HitInfo_generated!();
    fn HitInfo__Initiator(&mut self, this: H) -> H {
        H::of(self.hit(this).initiator)
    }

    fn set_HitInfo__Initiator(&mut self, this: H, v: H) {
        let v = self.ent_or_null(v);
        self.hit_mut(this).initiator = v;
    }

    fn HitInfo__HitEntity(&mut self, this: H) -> H {
        H::of(self.hit(this).hit_entity)
    }

    fn set_HitInfo__HitEntity(&mut self, this: H, v: H) {
        let v = self.ent_or_null(v);
        self.hit_mut(this).hit_entity = v;
    }

    fn HitInfo__Weapon(&mut self, this: H) -> H {
        H::of(self.hit(this).weapon)
    }

    fn set_HitInfo__Weapon(&mut self, this: H, v: H) {
        let v = self.ent_or_null(v);
        self.hit_mut(this).weapon = v;
    }

    fn HitInfo__UseProtection(&mut self, this: H) -> bool {
        self.hit(this).use_protection
    }

    fn set_HitInfo__UseProtection(&mut self, this: H, v: bool) {
        self.hit_mut(this).use_protection = v;
    }

    fn HitInfo__CanGather(&mut self, this: H) -> bool {
        self.hit(this).can_gather
    }

    fn set_HitInfo__CanGather(&mut self, this: H, v: bool) {
        self.hit_mut(this).can_gather = v;
    }

    fn HitInfo__DidGather(&mut self, this: H) -> bool {
        self.hit(this).did_gather
    }

    fn set_HitInfo__DidGather(&mut self, this: H, v: bool) {
        self.hit_mut(this).did_gather = v;
    }

    fn HitInfo__gatherScale(&mut self, this: H) -> f32 {
        self.hit(this).gather_scale
    }

    fn set_HitInfo__gatherScale(&mut self, this: H, v: f32) {
        self.hit_mut(this).gather_scale = v;
    }

    fn HitInfo__PointStart(&mut self, this: H) -> Vec3 {
        self.hit(this).point_start
    }

    fn set_HitInfo__PointStart(&mut self, this: H, v: Vec3) {
        self.hit_mut(this).point_start = v;
    }

    fn HitInfo__PointEnd(&mut self, this: H) -> Vec3 {
        self.hit(this).point_end
    }

    fn set_HitInfo__PointEnd(&mut self, this: H, v: Vec3) {
        self.hit_mut(this).point_end = v;
    }

    fn HitInfo__get_InitiatorPlayer(&mut self, this: H) -> H {
        H::of(crate::events::misc_port::initiator_player(&self.world, self.hit(this)))
    }

    fn HitInfo__get_isHeadshot(&mut self, this: H) -> bool {
        crate::combat::skeleton::is_headshot(&self.world, self.hit(this))
    }

    fn HitInfo__get_boneArea(&mut self, this: H) -> i32 {
        crate::combat::skeleton::bone_area(&self.world, self.hit(this))
    }
}
