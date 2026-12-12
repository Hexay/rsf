//! PoweredRemoteControlEntity over a camera's `Camera` / `Viewers` components (CCTV_RC is its only
//! modelled subclass).

use super::{EcsCx, H};
use crate::deployable::electric::{Camera, cctv_tick, cctv_view::Viewers};
use crate::emit::traits::*;

impl T_PoweredRemoteControlEntity for EcsCx<'_> {
    T_PoweredRemoteControlEntity_generated!();
    fn PoweredRemoteControlEntity__Save__nv(&mut self, this: H, _: H) {
        self.base_save(this)
    }

    fn PoweredRemoteControlEntity__isStatic(&mut self, this: H) -> bool {
        let e = self.e(this);
        self.world.get::<Camera>(e).unwrap_or_else(|| rsf_emit::unbound(&format!("isStatic of a non-camera {e:?}"))).is_static
    }

    fn PoweredRemoteControlEntity___ViewerCount_k__BackingField(&mut self, this: H) -> i32 {
        self.world.get::<Viewers>(self.e(this)).map_or(0, |v| v.count)
    }

    fn PoweredRemoteControlEntity__rcControls(&mut self, this: H) -> i32 {
        cctv_tick::rc_controls(&self.world, self.e(this))
    }
}
