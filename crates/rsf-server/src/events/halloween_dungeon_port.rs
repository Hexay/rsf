//! `HalloweenDungeon` (the portal into a procedural dungeon): lifetime, exit radiation, collapse,
//! save/load. Breadth pass: unwired. The dungeon entity's queries and kills are [`DungeonHost`]'s.

use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::IOEntity as IoEntity;

/// `HalloweenDungeon` server state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HalloweenDungeonState {
    /// `dungeonInstance.uid`
    pub dungeon_uid: u64,
    pub seconds_used: f32,
    pub time_alive: f32,
    pub anyplayers_cached: bool,
    pub next_player_check_time: f32,
}

impl Default for HalloweenDungeonState {
    fn default() -> Self {
        HalloweenDungeonState { dungeon_uid: 0, seconds_used: 0.0, time_alive: 0.0, anyplayers_cached: false, next_player_check_time: f32::NEG_INFINITY }
    }
}

/// `HalloweenDungeon` convars.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DungeonConVars {
    pub population: f32,
    pub lifetime: f32,
}

impl Default for DungeonConVars {
    fn default() -> Self {
        DungeonConVars { population: 1.0, lifetime: 600.0 }
    }
}

/// The portal entity and its dungeon.
pub trait DungeonHost {
    /// `Time.time`
    fn time(&self) -> f32;
    /// `dungeonInstance.IsValid(serverside: true)`
    fn dungeon_valid(&self, uid: u64) -> bool;
    /// `radiationCurve.Evaluate(t)` — TODO(exact): prefab curve.
    fn radiation_curve(&self, t: f32) -> f32;
    /// `dungeon.exitRadiation.RadiationAmountOverride = v`
    fn set_exit_radiation(&mut self, uid: u64, v: f32);
    /// `dungeon.ContainsAnyPlayers(includeSleepers: false)`
    fn dungeon_contains_any_players(&self, uid: u64) -> bool;
    /// `dungeon.GetEntitiesInside`: valid, live entities, each with whether it is a `LootableCorpse`.
    fn entities_inside(&self, uid: u64) -> Vec<(u64, bool)>;
    /// `LootableCorpse.blockBagDrop = true`
    fn block_bag_drop(&mut self, corpse: u64);
    fn kill(&mut self, uid: u64);
    /// the portal's own `Kill()`
    fn kill_self(&mut self);
}

/// port: HalloweenDungeon.GetLifetime
#[crate::probe::hit]
pub fn get_lifetime(cv: &DungeonConVars) -> f32 {
    cv.lifetime
}

/// port: HalloweenDungeon.GetLifeFraction
#[crate::probe::hit]
pub fn get_life_fraction(s: &HalloweenDungeonState, cv: &DungeonConVars) -> f32 {
    crate::math::mathf::clamp01(s.seconds_used / get_lifetime(cv))
}

/// port: HalloweenDungeon.Update — the used clock runs once entered; exit radiation follows the
/// life curve (×80); spent: collapse when empty; never entered for an hour: collapse.
#[crate::probe::hit]
pub fn update(s: &mut HalloweenDungeonState, cv: &DungeonConVars, host: &mut dyn DungeonHost, delta_time: f32) {
    if s.seconds_used > 0.0 {
        s.seconds_used += delta_time;
    }
    s.time_alive += delta_time;
    let life = get_life_fraction(s, cv);
    if host.dungeon_valid(s.dungeon_uid) {
        let v = (f64::from(host.radiation_curve(life)) * 80.0) as f32;
        host.set_exit_radiation(s.dungeon_uid, crate::math::mathf::clamp(v, 0.0, f32::INFINITY));
    }
    if life >= 1.0 {
        kill_if_no_players(s, host);
    } else if s.time_alive > 3600.0 && s.seconds_used == 0.0 {
        clear_all_entities_in_dungeon(s, host);
        host.kill_self();
    }
}

/// port: HalloweenDungeon.KillIfNoPlayers
#[crate::probe::hit]
pub fn kill_if_no_players(s: &mut HalloweenDungeonState, host: &mut dyn DungeonHost) {
    if !any_players_inside(s, host) {
        clear_all_entities_in_dungeon(s, host);
        host.kill_self();
    }
}

/// port: HalloweenDungeon.AnyPlayersInside — rechecked at most every 10 s.
#[crate::probe::hit]
pub fn any_players_inside(s: &mut HalloweenDungeonState, host: &dyn DungeonHost) -> bool {
    if !host.dungeon_valid(s.dungeon_uid) {
        s.anyplayers_cached = false;
    } else if host.time() > s.next_player_check_time {
        s.next_player_check_time = host.time() + 10.0;
        s.anyplayers_cached = host.dungeon_contains_any_players(s.dungeon_uid);
    }
    s.anyplayers_cached
}

/// port: HalloweenDungeon.ClearAllEntitiesInDungeon — corpses drop no bag.
#[crate::probe::hit]
pub fn clear_all_entities_in_dungeon(s: &HalloweenDungeonState, host: &mut dyn DungeonHost) {
    if !host.dungeon_valid(s.dungeon_uid) {
        return;
    }
    for (e, corpse) in host.entities_inside(s.dungeon_uid) {
        if corpse {
            host.block_bag_drop(e);
        }
        host.kill(e);
    }
}

/// port: HalloweenDungeon.Save (after base) — `ioEntity.genericEntRef3/genericFloat1/genericFloat2`.
#[crate::probe::hit]
pub fn save(s: &HalloweenDungeonState, io: &mut IoEntity) {
    io.generic_ent_ref3 = NetworkableId(s.dungeon_uid);
    io.generic_float1 = s.seconds_used;
    io.generic_float2 = s.time_alive;
}

/// port: HalloweenDungeon.Load (after base) — disk loads only.
#[crate::probe::hit]
pub fn load(s: &mut HalloweenDungeonState, io: Option<&IoEntity>, from_disk: bool) {
    if let (true, Some(io)) = (from_disk, io) {
        s.dungeon_uid = io.generic_ent_ref3.0;
        s.seconds_used = io.generic_float1;
        s.time_alive = io.generic_float2;
    }
}

/// port: HalloweenDungeon.PostServerLoad (after base) — `timeAlive += Random.Range(0, 60)` (`draw`).
#[crate::probe::hit]
pub fn post_server_load(s: &mut HalloweenDungeonState, draw: impl FnOnce(f32, f32) -> f32) {
    s.time_alive += draw(0.0, 60.0);
}

/// What `UsePortal` does for a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsePortal {
    /// toast `collapsePhrase`
    Collapsing,
    /// toast `mountPhrase`
    Mounted,
    /// `BasePortal.UsePortal`
    Enter,
}

/// port: HalloweenDungeon.UsePortal — closed past 80 % life or to a mounted player; the first
/// entry starts the used clock.
#[crate::probe::hit]
pub fn use_portal(s: &mut HalloweenDungeonState, cv: &DungeonConVars, player_mounted: bool) -> UsePortal {
    if get_life_fraction(s, cv) > 0.8 {
        return UsePortal::Collapsing;
    }
    if player_mounted {
        return UsePortal::Mounted;
    }
    if s.seconds_used == 0.0 {
        s.seconds_used = 1.0;
    }
    UsePortal::Enter
}

/// port: HalloweenDungeon.DoServerDestroy (after base) — the dungeon goes with the portal.
#[crate::probe::hit]
pub fn do_server_destroy(s: &HalloweenDungeonState, host: &mut dyn DungeonHost) {
    if host.dungeon_valid(s.dungeon_uid) {
        host.kill(s.dungeon_uid);
    }
}

/// port: HalloweenDungeon.DelayedDestroy
#[crate::probe::hit]
pub fn delayed_destroy(host: &mut dyn DungeonHost) {
    host.kill_self();
}
