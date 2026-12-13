//! AutoTurret fields off the player-turret `Brain` (`autoturret`), as its watch fields read them; an
//! NPCAutoTurret's targeting lives in `clocks::sentry` and stays unbound.

use rsf_emit::unbound;

use super::{EcsCx, H};
use crate::autoturret::schedule::{self, WorkQueue};
use crate::emit::traits::*;

impl T_AutoTurret for EcsCx<'_> {
    T_AutoTurret_generated!();
    fn AutoTurret__target(&mut self, this: H) -> H {
        let e = self.e(this);
        crate::autoturret::brain(&self.world, e).map_or_else(|| unbound("AutoTurret.target off a Brain"), |b| H::of(b.target))
    }

    fn AutoTurret__TargetScan(&mut self, this: H) {
        let e = self.e(this);
        crate::autoturret::schedule::target_scan(&mut self.world, e);
    }

    fn AutoTurret__RunScheduledTick(&mut self, this: H) {
        let e = self.e(this);
        crate::autoturret::schedule::run_scheduled_tick(&mut self.world, e);
    }

    fn AutoTurret__updateTurretTick(&mut self) -> H {
        H::TurretQueue(WorkQueue::Tick)
    }

    fn AutoTurret__updateAutoTurretAmmoQueue(&mut self) -> H {
        H::TurretQueue(WorkQueue::Ammo)
    }
}

impl T_ObjectWorkQueue_AutoTurret for EcsCx<'_> {
    fn ObjectWorkQueue_AutoTurret__ShouldAdd(&mut self, _: H, entity: H) -> bool {
        super::obj::should_add(self, entity)
    }

    fn ObjectWorkQueue_AutoTurret__Add(&mut self, this: H, entity: H) {
        let H::TurretQueue(q) = this else { unbound(&format!("ObjectWorkQueue<AutoTurret>.Add on {this:?}")) };
        if !self.ObjectWorkQueue_AutoTurret__ShouldAdd(this, entity) {
            return;
        }
        let e = self.e(entity);
        schedule::enqueue(&mut self.world, q, e);
    }
}
