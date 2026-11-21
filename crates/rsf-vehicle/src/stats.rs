//! Statistics stores and small static caches vehicle code reaches (`PlayerStatistics`,
//! `SteamStatistics`, `ServerStatistics.Storage`, `AssetNameCache`, `BakeStats`,
//! `BoatBuildingStation`'s global cooldown). The platform service is [`StatsEnv`]'s.

use std::collections::HashMap;

use crate::env::Env;

/// Which `PlayerStatistics` store `Save()` runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Store {
    Steam,
    Server,
    Combat,
}

pub trait StatsEnv: Env {
    /// `ConVar.Server.official`
    fn server_official(&self) -> bool;
    /// `steam.Save()` / `server.Save()` / `combat.Save()`
    fn save_store(&mut self, player: u64, store: Store);
    /// `PlatformService.Instance.IsValid`
    fn platform_valid(&self) -> bool;
    /// `PlatformService.Instance.GetPlayerStatInt(userID, name, 0L)`
    fn get_player_stat_int(&mut self, user: u64, name: &str) -> i64;
    /// `PlatformService.Instance.SetPlayerStatInt(userID, name, value)`
    fn set_player_stat_int(&mut self, user: u64, name: &str, value: i64) -> bool;
}

/// `PlayerStatistics.lastSteamSave` (a `TimeSince`: the stored `Time.time`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlayerStatistics {
    pub player: u64,
    pub last_steam_save: f32,
}

/// port: PlayerStatistics.Save(Boolean)
pub fn player_statistics_save(env: &mut dyn StatsEnv, s: &mut PlayerStatistics, force_steam_save: bool) {
    if env.server_official() && (force_steam_save || env.time() - s.last_steam_save > 60.0) {
        s.last_steam_save = env.time();
        env.save_store(s.player, Store::Steam);
    }
    env.save_store(s.player, Store::Server);
    env.save_store(s.player, Store::Combat);
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SteamStatistics {
    pub user: u64,
    /// `refresh != null && refresh.IsCompleted`
    pub refreshed: bool,
    pub int_stats: HashMap<String, i32>,
}

/// port: SteamStatistics.Add(String,Int32) — the developer warning log is not ported.
pub fn steam_statistics_add(env: &mut dyn StatsEnv, s: &mut SteamStatistics, name: &str, var: i32) {
    if !env.platform_valid() || !s.refreshed {
        return;
    }
    if let Some(v) = s.int_stats.get_mut(name) {
        *v = v.wrapping_add(var);
        let v = *v;
        env.set_player_stat_int(s.user, name, i64::from(v));
        return;
    }
    let value = env.get_player_stat_int(s.user, name) as i32;
    if env.set_player_stat_int(s.user, name, i64::from(value.wrapping_add(var))) {
        s.int_stats.insert(name.to_owned(), value.wrapping_add(var));
    }
}

/// port: ServerStatistics.Storage.Add(String,Int32)
pub fn storage_add(dict: &mut HashMap<String, i32>, name: &str, val: i32) {
    let v = dict.entry(name.to_owned()).or_insert(0);
    *v = v.wrapping_add(val);
}

/// port: ServerStatistics.Add(String,Int32) — `storage`: the player's `Storage` (`None`: null).
pub fn server_statistics_add(storage: Option<&mut HashMap<String, i32>>, name: &str, val: i32) {
    if let Some(s) = storage {
        storage_add(s, name, val);
    }
}

/// port: AssetNameCache.LookupNameLower(Object) — `obj`: the object's instance id and `name`
/// (`None`: null).
pub fn lookup_name_lower(lower: &mut HashMap<i64, String>, obj: Option<(i64, &str)>) -> String {
    let Some((id, name)) = obj else {
        return String::new();
    };
    // TODO(exact): C# ToLower() is culture-sensitive; the server runs the invariant culture.
    lower.entry(id).or_insert_with(|| name.to_lowercase()).clone()
}

/// port: Rust.Ai.Gen2.Nav.BakeStats.OnTileQueued() — `enabled` = `RustNav.bakeStatsEnabled`.
pub fn on_tile_queued(enabled: bool, tiles_queued: &std::sync::atomic::AtomicI64) {
    if enabled {
        tiles_queued.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// port: BoatBuildingStation.StartGlobalEditFinishCoolDown() — the new `NextGlobalEditFinishUseTime`.
pub fn start_global_edit_finish_cooldown(now: f32, global_edit_finish_use_interval: f32) -> f32 {
    now + global_edit_finish_use_interval
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_add_inserts_then_sums() {
        let mut d = HashMap::new();
        storage_add(&mut d, "a", 2);
        storage_add(&mut d, "a", 3);
        assert_eq!(d["a"], 5);
    }

    #[test]
    fn name_cache_lowers_once() {
        let mut c = HashMap::new();
        assert_eq!(lookup_name_lower(&mut c, Some((1, "Snow_Ice"))), "snow_ice");
        assert_eq!(lookup_name_lower(&mut c, Some((1, "Other"))), "snow_ice");
        assert_eq!(lookup_name_lower(&mut c, None), "");
    }
}
