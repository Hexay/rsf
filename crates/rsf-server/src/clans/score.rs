//! Clan score events: `BasePlayer.AddClanScore` → `ClanManager.AddScore` →
//! `LocalClan.AddScoreEvent` → `LocalClanDatabase.AppendScoreEvent`.

use bevy_ecs::prelude::*;
use rusqlite::params;

use super::backend::{Backend, Now};
use super::db::{Db, DbResult, sid};
use super::model::source;
use super::{Clans, now};
use crate::entity::player::Player;

/// `ClanScoreEventType.EnableWaterTreatmentPlant` and `clan.scoreforenablingwatertreatmentplant` (3).
// TODO: the other `clan.scorefor*` convars and their events.
pub const ENABLE_WATER_TREATMENT_PLANT: (i32, i32) = (15, 3);

/// `BasePlayer.IsBot`.
const BOT_USERID_BELOW: u64 = 10_000_000;

/// port: BasePlayer.AddClanScore — multiplier 1, no other player or clan; a clanless player or a
/// bot adds nothing (`GiveAchievement` needs an official server).
#[crate::probe::hit]
pub fn add_clan_score(world: &mut World, p: Entity, (kind, score): (i32, i32)) {
    let id = super::player::clan_id(world, p);
    let Some(userid) = world.get::<Player>(p).map(|pl| pl.userid) else { return };
    if id == 0 || userid < BOT_USERID_BELOW || score == 0 {
        return;
    }
    let t = now(world);
    let backend = &mut world.resource_mut::<Clans>().into_inner().backend;
    if let Err(e) = backend.add_score_event(id, kind, score, userid, t) {
        tracing::warn!("failed to add clan score to clan {id}: {e}");
    }
}

impl Backend {
    /// port: LocalClan.AddScoreEvent
    #[crate::probe::hit]
    pub fn add_score_event(&mut self, id: i64, kind: i32, score: i32, steam_id: u64, now: Now) -> DbResult<()> {
        self.db.append_score_event(id, kind, score, steam_id, now.ms)?;
        self.changed(id, source::SCORE)
    }
}

impl Db {
    /// port: LocalClanDatabase.AppendScoreEvent — multiplier 1; other player, clan and args NULL.
    #[crate::probe::hit]
    pub fn append_score_event(&self, clan_id: i64, kind: i32, score: i32, steam_id: u64, ms: i64) -> DbResult<()> {
        self.begin()?;
        {
            let c = self.c();
            c.execute(
                "INSERT INTO score_events (clan_id, timestamp, type, score, multiplier, user_id, other_user_id, other_clan_id, arg1, arg2)
                 VALUES (?1, ?2, ?3, ?4, 1, ?5, NULL, NULL, NULL, NULL)",
                params![clan_id, ms, kind, score, sid(steam_id)],
            )?;
            c.execute("UPDATE clans SET score = score + ?1 WHERE clan_id = ?2", params![score, clan_id])?;
        }
        self.commit()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn score_event_appends_and_adds() {
        let mut b = Backend::new(Db::memory(None).unwrap(), 100);
        let t = Now { ms: 1_000, sim: 0.0 };
        let id = b.create(76_561_198_000_000_001, "Gears", t).unwrap().unwrap();
        let (kind, score) = ENABLE_WATER_TREATMENT_PLANT;
        b.add_score_event(id, kind, score, 76_561_198_000_000_001, t).unwrap();
        b.add_score_event(id, kind, score, 76_561_198_000_000_001, Now { ms: 2_000, sim: 0.0 }).unwrap();
        assert_eq!(b.db.read_clan_score(id).unwrap(), 6);
        let ev = b.db.read_score_events(id, 10).unwrap();
        assert_eq!((ev.len(), ev[0].timestamp, ev[0].kind, ev[0].multiplier, ev[0].other_clan_id), (2, 2_000, 15, 1, 0));
    }
}
