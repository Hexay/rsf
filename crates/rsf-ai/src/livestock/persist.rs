//! `LivestockAnimal`'s disk save (`ProtoBuf.LivestockAnimal`, the fields this class owns), its
//! needs array and teardown. Timers, familiarity and the base entity save are the host's.

use super::specials::Specials;
use super::{Livestock, LivestockEnv, Need, Population};
use crate::math::V3;

/// The `ProtoBuf.LivestockAnimal` fields `Save` writes besides `timers` and the familiarity's.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Saved {
    /// `needs` (`needValue`, `needTick`); None = the list is absent.
    pub needs: Option<Vec<(f32, f32)>>,
    pub mother: u64,
    pub father: u64,
    pub generation: i32,
    pub name_locale: Option<String>,
    pub line_stem: Option<String>,
    pub heir_named: bool,
    pub home_position: V3,
    pub breeding_paused: bool,
}

/// What `Save`/`Load`/`DoServerDestroy` hand to the host.
pub trait PersistEnv: LivestockEnv {
    /// `timers.Save(list, info.cachedTime.Time)` / `timers.Load(list)`.
    fn save_timers(&mut self);
    fn load_timers(&mut self);
    /// `SaveFamiliarity` / `LoadFamiliarity` (rsf-server's ports).
    fn save_familiarity(&mut self, saved: &mut Saved);
    fn load_familiarity(&mut self, saved: &Saved);
    /// `ReleaseLeaderSpeed()`.
    fn release_leader_speed(&mut self);
    /// `NeedsQueue.Remove(this)`.
    fn leave_needs_queue(&mut self);
    /// `BaseCombatEntity.DoServerDestroy()`.
    fn base_do_server_destroy(&mut self);
}

impl Livestock {
    /// port: Rust.Ai.Gen2.LivestockAnimal.StartingValueFor
    pub fn starting_value_for(&self, need: Need) -> f32 {
        match need {
            Need::Fullness => rsf_unity::mathf::clamp01(self.params.starting_fullness),
            Need::Hydration => rsf_unity::mathf::clamp01(self.params.starting_hydration),
            Need::PersonalSpace => 1.0,
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.InitShared — after `base.InitShared()` (the host's).
    pub fn init_shared(&mut self) {
        self.needs = [Need::Fullness, Need::PersonalSpace, Need::Hydration].map(|n| self.starting_value_for(n)).to_vec();
        self.need_ticks = vec![0.0; 3];
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_Fullness
    pub fn fullness(&self) -> f32 {
        self.need(Need::Fullness)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_PersonalSpace
    pub fn personal_space(&self) -> f32 {
        self.need(Need::PersonalSpace)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_Hydration
    pub fn hydration(&self) -> f32 {
        self.need(Need::Hydration)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.SaveName
    fn save_name(&self, s: &mut Saved) {
        s.generation = self.lineage.generation;
        s.name_locale = self.lineage.name_locale.clone();
        s.line_stem = self.lineage.line_stem.clone();
        s.heir_named = self.lineage.heir_named;
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.LoadName
    fn load_name(&mut self, s: &Saved) {
        self.lineage.generation = s.generation;
        self.lineage.name_locale = s.name_locale.clone();
        self.lineage.line_stem = s.line_stem.clone();
        self.lineage.heir_named = s.heir_named;
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.SaveHome
    fn save_home(&self, s: &mut Saved) {
        s.home_position = self.home_position;
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.LoadHome
    fn load_home(&mut self, s: &Saved) {
        if !rsf_unity::arr::eq(s.home_position, [0.0; 3]) {
            self.home_position = s.home_position;
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.SaveCondition
    fn save_condition(&self, s: &mut Saved) {
        s.breeding_paused = self.breeding_paused;
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.LoadCondition
    fn load_condition(&mut self, s: &Saved) {
        self.breeding_paused = s.breeding_paused;
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.Save — after `base.Save(info)`; None = not `forDisk`.
    pub fn save(&self, env: &mut impl PersistEnv, for_disk: bool) -> Option<Saved> {
        if !for_disk {
            return None;
        }
        let mut s = Saved::default();
        env.save_timers();
        let ticks = self.need_ticks.iter().copied().chain(std::iter::repeat(0.0));
        s.needs = Some(self.needs.iter().copied().zip(ticks).collect());
        s.mother = self.herd.mother.unwrap_or(0);
        s.father = self.father;
        self.save_name(&mut s);
        env.save_familiarity(&mut s);
        self.save_home(&mut s);
        self.save_condition(&mut s);
        Some(s)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.Load — after `base.Load(info)`, the `livestockAnimal`
    /// message of a server-side disk load. The trailing `fromDisk && IsLeading → StopLeading` is
    /// rsf-server's (`livestock::lead`).
    pub fn load(&mut self, env: &mut impl PersistEnv, s: &Saved) {
        env.load_timers();
        // LoadFamiliarity sits between LoadName and LoadHome in vanilla; it touches neither
        env.load_familiarity(s);
        self.load_saved(s);
    }

    /// `Load`'s own fields from `s`: needs, mother, father, name, home, condition.
    pub fn load_saved(&mut self, s: &Saved) {
        if let Some(list) = &s.needs {
            for (i, &(value, tick)) in list.iter().enumerate().take(self.needs.len()) {
                self.needs[i] = value;
                if let Some(t) = self.need_ticks.get_mut(i) {
                    *t = tick;
                }
            }
        }
        self.herd.mother = (s.mother != 0).then_some(s.mother);
        self.father = s.father;
        self.load_name(s);
        self.load_home(s);
        self.load_condition(s);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.DoServerDestroy
    pub fn do_server_destroy(&self, env: &mut impl PersistEnv, pop: &mut Population, specials: &mut Specials) {
        if Self::is_leading(env) {
            env.release_leader_speed();
        }
        env.base_do_server_destroy();
        env.leave_needs_queue();
        self.leave_population(pop);
        self.forget_special(env, specials, self.animal_name.as_deref());
    }
}
