//! `NpcFireManager` (burning entities, recent fire melee) and `NpcFoodManager` (meat and corpses):
//! 32 m grids of entity ids NPCs query around them.

use rsf_nav::dict::Dict;

use crate::math::{self, V3};
use crate::spatial::Grid;

/// What the managers read of an entity.
pub trait HazardEnv {
    /// `Time.timeAsDouble`.
    fn now(&self) -> f64;
    fn draw_range(&mut self, site: &'static str, min: f32, max: f32) -> f32;
    /// `BaseNetworkable.IsValid()`.
    fn is_valid(&mut self, id: u64) -> bool;
    fn position(&mut self, id: u64) -> V3;
    /// `BaseEntity.IsOnFire()`.
    fn has_on_fire_flag(&mut self, id: u64) -> bool;
    /// `entity is BaseOven o && o.IsOn() && o.hasOpenFlame`.
    fn is_open_flame_oven_on(&mut self, id: u64) -> bool;
    /// `AI.logIssues`.
    fn log_issues(&self) -> bool;
    fn log_warning(&mut self, msg: String);
    /// `DroppedItem`: Some(item's `Traits` has Meat), None item = Some(false); not a DroppedItem = None.
    fn dropped_item_is_meat(&mut self, id: u64) -> Option<bool>;
    fn is_corpse(&mut self, id: u64) -> bool;
}

pub struct FireManager {
    pub grid: Grid<u64>,
    /// `recentFireMeleeEvents`.
    pub recent_melee: Dict<u64, f64>,
    pub next_tick_time: f64,
}

impl Default for FireManager {
    fn default() -> Self {
        Self { grid: Grid::new(32, 8096.0), recent_melee: Dict::default(), next_tick_time: 0.0 }
    }
}

/// port: NpcFireManager.IsOnFire
pub fn is_on_fire(env: &mut impl HazardEnv, id: u64) -> bool {
    if !env.is_valid(id) {
        return false;
    }
    env.has_on_fire_flag(id) || env.is_open_flame_oven_on(id)
}

impl FireManager {
    /// port: NpcFireManager.Add
    pub fn add(&mut self, env: &mut impl HazardEnv, id: u64) {
        let p = env.position(id);
        self.grid.add(id, p[0], p[2]);
    }

    /// port: NpcFireManager.Move
    pub fn move_entity(&mut self, env: &mut impl HazardEnv, id: u64) {
        if is_on_fire(env, id) {
            let p = env.position(id);
            self.grid.move_to(&id, p[0], p[2]);
        }
    }

    /// port: NpcFireManager.Remove
    pub fn remove(&mut self, id: u64) {
        self.grid.remove(&id);
    }

    /// port: NpcFireManager.GetFiresAround
    pub fn get_fires_around(&self, env: &mut impl HazardEnv, position: V3, range: f32, results: &mut Vec<u64>) {
        self.grid.query(position[0], position[2], range, results);
        for i in (0..results.len()).rev() {
            if !env.is_valid(results[i]) {
                if env.log_issues() {
                    let [x, y, z] = position;
                    env.log_warning(format!(
                        "Removed null fire from results list near ({x:.2}, {y:.2}, {z:.2}), this is unusual as fires should be removed from the grid when destroyed."
                    ));
                }
                results.remove(i);
            }
        }
    }

    fn note_melee(&mut self, who: u64, now: f64) {
        match self.recent_melee.get_mut(&who) {
            Some(t) => *t = now,
            None => {
                self.recent_melee.try_add(who, now);
            }
        }
    }

    /// port: NpcFireManager.OnReceivedSignalServer
    /// `signal` = `BaseEntity.Signal` (0 = Attack); `held_owner` = a HeldEntity's `GetOwnerPlayer()`
    /// (Some(None): held, no owner); `player_held` = a BasePlayer's `GetHeldEntity()`.
    pub fn on_received_signal_server(
        &mut self,
        env: &mut impl HazardEnv,
        entity: u64,
        signal: i32,
        held_owner: Option<Option<u64>>,
        player_held: Option<Option<u64>>,
    ) {
        if signal != 0 {
            return;
        }
        if let Some(owner) = held_owner
            && is_on_fire(env, entity)
            && let Some(p) = owner
        {
            let now = env.now();
            self.note_melee(p, now);
        }
        if let Some(held) = player_held
            && held.is_some_and(|h| is_on_fire(env, h))
        {
            let now = env.now();
            self.note_melee(entity, now);
        }
    }

    /// port: NpcFireManager.DidMeleeWithFireRecently
    /// Default `max_distance` 10; Some(meleeTime) when true.
    pub fn did_melee_with_fire_recently(&self, env: &mut impl HazardEnv, querier: u64, target: u64, max_distance: f32) -> Option<f64> {
        let t = *self.recent_melee.get(&target)?;
        (math::distance(env.position(querier), env.position(target)) <= max_distance).then_some(t)
    }

    /// port: NpcFireManager.Tick
    pub fn tick(&mut self, env: &mut impl HazardEnv) {
        if env.now() < self.next_tick_time {
            return;
        }
        self.next_tick_time = env.now() + f64::from(env.draw_range("NpcFireManager.Tick", 4.0, 6.0));
        let now = env.now();
        let entries: Vec<(u64, f64)> = self.recent_melee.iter().map(|(&e, &t)| (e, t)).collect();
        let stale: Vec<u64> = entries.into_iter().filter(|&(e, t)| !env.is_valid(e) || now - t > 1.0).map(|(e, _)| e).collect();
        for e in stale {
            self.recent_melee.remove(&e);
        }
    }
}

pub struct FoodManager {
    pub grid: Grid<u64>,
}

impl Default for FoodManager {
    fn default() -> Self {
        Self { grid: Grid::new(32, 8096.0) }
    }
}

/// port: NpcFoodManager.IsFood
pub fn is_food(env: &mut impl HazardEnv, id: u64) -> bool {
    match env.dropped_item_is_meat(id) {
        Some(meat) => meat,
        None => env.is_corpse(id),
    }
}

impl FoodManager {
    /// port: NpcFoodManager.Add
    /// `short_prefab_net` = `{ShortPrefabName}_{net.ID}` for the warning.
    pub fn add(&mut self, env: &mut impl HazardEnv, id: u64, short_prefab_net: &str) -> bool {
        if !is_food(env, id) {
            return false;
        }
        if self.grid.contains(&id) {
            if env.log_issues() {
                env.log_warning(format!("Failed to add food to grid: {short_prefab_net}"));
            }
            return false;
        }
        let p = env.position(id);
        self.grid.add(id, p[0], p[2]);
        true
    }

    /// port: NpcFoodManager.Move
    pub fn move_entity(&mut self, env: &mut impl HazardEnv, id: u64) {
        if is_food(env, id) {
            let p = env.position(id);
            self.grid.move_to(&id, p[0], p[2]);
        }
    }

    /// port: NpcFoodManager.Contains
    pub fn contains(&self, env: &mut impl HazardEnv, id: u64) -> bool {
        is_food(env, id) && self.grid.contains(&id)
    }

    /// port: NpcFoodManager.Remove
    pub fn remove(&mut self, env: &mut impl HazardEnv, id: u64) -> bool {
        is_food(env, id) && self.grid.remove(&id)
    }

    /// port: NpcFoodManager.GetFoodAround
    pub fn get_food_around(&self, position: V3, range: f32, results: &mut Vec<u64>) {
        self.grid.query(position[0], position[2], range, results);
    }
}
