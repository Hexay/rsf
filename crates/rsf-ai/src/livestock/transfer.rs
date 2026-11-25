//! `LivestockAnimal.TransferStateTo` (`ReplaceWith`, GrowIntoAdult's): the infant's state onto the
//! adult its `Spawn` just made. rsf-ai's members move here; leading, the mount, the timers and the
//! acquaintances are the host's ([`TransferEnv`]), called in vanilla's order.

use super::life::LifeEnv;
use super::{Convars, Livestock, SexForm};

/// The host's parts of `TransferStateTo`, on the next animal (`self` of the env).
pub trait TransferEnv: LifeEnv {
    /// `next.SetLeading(IsLeading())`.
    fn set_leading_as_old(&mut self);
    /// `next.leaderBeforeMount = leaderBeforeMount`, the old one's cleared, `HandOverMountTo(next)`.
    fn hand_over_mount(&mut self);
    /// `timers.CopyTo(next.timers)`.
    fn copy_timers(&mut self);
    /// `TransferFamiliarityTo`'s `CopyAcquaintancesTo(next)` (with next's `RefreshHusbandryClocks`).
    fn copy_acquaintances(&mut self);
}

impl Livestock {
    /// port: Rust.Ai.Gen2.LivestockAnimal.TransferStateTo — `self` the old animal, `health_fraction`
    /// its `healthFraction`; `env` is `next`'s.
    pub fn transfer_state_to(&self, next: &mut Livestock, health_fraction: f32, env: &mut impl TransferEnv, cv: &Convars) {
        let health = env.max_health() * health_fraction;
        env.set_health(health);
        if next.params.form == SexForm::Either {
            next.set_is_male(env, self.is_male);
        }
        env.set_leading_as_old();
        next.set_leading_player(env, self.leading_player);
        env.hand_over_mount();
        env.copy_timers();
        next.set_pregnant_partner(env, self.pregnant_partner);
        next.life.sleep_fraction = self.life.sleep_fraction;
        next.set_animal_name(env, self.animal_name.clone());
        next.take_lineage_from(self);
        next.lineage.heir_named = self.lineage.heir_named;
        next.herd.mother = self.herd.mother;
        next.father = self.father;
        next.decay_started = self.decay_started;
        next.is_curious = self.is_curious;
        env.copy_acquaintances();
        next.set_genes(env, self.genes);
        next.restart_lifespan_for_genes(env, cv);
        next.restart_dung_for_genes(env, cv);
        for (n, &v) in next.needs.iter_mut().zip(&self.needs) {
            *n = v;
        }
        next.breeding_paused = self.breeding_paused;
        next.take_home_from(env, self);
    }
}
