//! The rest of `LifeEnv` over [`WorldEnv`] for a fresh spawn's `ServerInit`: draws at their
//! `rand` sites, the name packs (the install's, beside the truth dump), sync var queueing, timers.

use rsf_ai::animal::syncvars::{SyncBase, SyncRead};
use rsf_ai::livestock::LifeEnv;
use rsf_ai::livestock::names::{NameEnv, NameFile};
use rsf_ai::livestock::sync::SyncQueue;
use rsf_ai::math::V3;
use rsf_ai::rng::Draws;
use serde_json::Value;

use super::world_env::WorldEnv;

impl Draws for WorldEnv<'_> {
    fn draw_value(&mut self, site: &'static str) -> f32 {
        crate::rand::value(self.world, site)
    }
    fn draw_range(&mut self, site: &'static str, min: f32, max: f32) -> f32 {
        crate::rand::range(self.world, site, min, max)
    }
    fn draw_int(&mut self, site: &'static str, min: i32, max: i32) -> i32 {
        crate::rand::range_int(self.world, site, min, max)
    }
}

impl SyncQueue for WorldEnv<'_> {
    fn queue_sync_var(&mut self, id: u8) {
        self.out.queued.push(id);
    }
}

fn names(v: &Value, k: &str) -> Option<Vec<String>> {
    Some(v.get(k)?.as_array()?.iter().filter_map(|s| s.as_str().map(str::to_owned)).collect())
}

impl NameEnv for WorldEnv<'_> {
    fn read_name_file(&mut self, file: &str) -> Result<NameFile, String> {
        let path = self.world.resource::<crate::config::ServerConfig>().truth.join(file);
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let v: Value = serde_json::from_str(&text).map_err(|e| format!("{file}: {e}"))?;
        Ok(NameFile { male: names(&v, "Male"), female: names(&v, "Female"), unisex: names(&v, "Unisex") })
    }
    fn random_username(&mut self, i: i32) -> Result<String, String> {
        let u = self.world.get_resource::<crate::truth::usernames::RandomUsernames>().ok_or("no RandomUsernames")?;
        Ok(u.get(u64::try_from(i).map_err(|_| "negative index")?).to_string())
    }
    fn frame_count(&self) -> i32 {
        self.world.resource::<crate::sim::SimTime>().frame as i32
    }
    fn validate_server_language(&mut self, language: &str) -> String {
        if self.out.languages.iter().any(|l| l == language) { language.to_string() } else { "en".to_string() }
    }
    fn active_player_languages(&mut self) -> Vec<String> {
        crate::admin::active_players(self.world)
            .into_iter()
            .filter_map(|p| crate::conn::connection(self.world, self.world.get::<crate::entity::player::Player>(p)?.owner?))
            .map(|c| c.user.language.clone())
            .collect()
    }
    fn is_loading_save(&self) -> bool {
        self.world.contains_resource::<crate::stability::LoadingSave>()
    }
}

impl LifeEnv for WorldEnv<'_> {
    fn log_combat(&mut self, _level: i32, _msg: &str) {}
    // TODO(exact): the dung/age timers start (their draws are vanilla's) but don't fire yet; the save's `timers` are next
    fn start_timer(&mut self, id: i32, seconds: f32) {
        self.out.timers.retain(|t| t.0 != id);
        self.out.timers.push((id, seconds));
    }
    fn stop_timer(&mut self, id: i32) {
        self.out.timers.retain(|t| t.0 != id);
    }
    fn is_population_spawn(&mut self) -> bool {
        self.world.get::<crate::entity::spawn::Spawnable>(self.e).is_some_and(|s| s.population != 0)
    }
    fn has_adult_form(&mut self) -> bool {
        false
    }
    fn grow_into_adult(&mut self) -> bool {
        false
    }
    fn set_gait_penalty(&mut self, _v: i32) {}
    fn set_roam_home_radius_scale(&mut self, _v: f32) {}
    fn dung_spawn_point(&mut self) -> Option<V3> {
        None
    }
    fn draw_inside_unit_sphere(&mut self, site: &'static str) -> V3 {
        crate::rand::inside_unit_sphere(self.world, site)
    }
    fn draw_rotation_uniform(&mut self, _site: &'static str) -> [f32; 4] {
        [0.0, 0.0, 0.0, 1.0]
    }
    fn create_dung(&mut self, _owner: &str) -> bool {
        false
    }
    fn drop_dung(&mut self, _pos: V3, _velocity: V3, _rotation: [f32; 4]) {}
    fn record_dung(&mut self, _pos: V3) {}
    fn categorize(&mut self) -> String {
        String::new()
    }
}

/// `BaseNPC2`'s (and `BaseEntity`'s) sync vars under `LivestockAnimal`'s: none.
impl SyncBase for WorldEnv<'_> {
    fn developer(&self) -> i32 {
        0
    }
    fn debug_log(&mut self, _message: &str) {}
    fn net_id(&self) -> u64 {
        rsf_ai::livestock::LivestockEnv::own_id(self)
    }
    fn base_write_sync_var(&mut self, _id: u8, _out: &mut Vec<u8>) -> bool {
        false
    }
    fn base_on_sync_var(&mut self, _id: u8, _r: &mut dyn SyncRead, _from_auto_save: bool) -> bool {
        false
    }
    fn base_write_autosave(&mut self, _out: &mut Vec<u8>) {}
    fn base_read_autosave(&mut self, _r: &mut dyn SyncRead) {}
    fn base_reset_sync_vars(&mut self) {}
    fn base_should_invalidate_cache(&self, _id: u8) -> bool {
        false
    }
    fn log_exception(&mut self, _var: &str) {}
}
