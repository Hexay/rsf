//! AutoTurret fields off the player-turret `Brain` (`autoturret`), as its watch fields read them; an
//! NPCAutoTurret's targeting lives in `clocks::sentry` and stays unbound.

use rsf_emit::unbound;

use super::{EcsCx, H};
use crate::emit::traits::*;

impl T_AutoTurret for EcsCx<'_> {
    fn AutoTurret__target(&mut self, this: H) -> H {
        let e = self.e(this);
        crate::autoturret::brain(self.world, e).map_or_else(|| unbound("AutoTurret.target off a Brain"), |b| H::of(b.target))
    }
}
