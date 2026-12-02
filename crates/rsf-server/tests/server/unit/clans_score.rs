use rsf_server::clans::backend::{Backend, Now};
use rsf_server::clans::db::Db;
use rsf_server::clans::score::*;

#[test]
fn score_event_appends_and_adds() {
    let mut b = Backend::new(Db::memory(None).unwrap(), 100);
    let t = Now { ms: 1_000, real: 0.0 };
    let id = b.create(76_561_198_000_000_001, "Gears", t).unwrap().unwrap();
    let (kind, score) = ENABLE_WATER_TREATMENT_PLANT;
    b.add_score_event(id, kind, score, 76_561_198_000_000_001, t).unwrap();
    b.add_score_event(id, kind, score, 76_561_198_000_000_001, Now { ms: 2_000, real: 0.0 }).unwrap();
    assert_eq!(b.db.read_clan_score(id).unwrap(), 6);
    let ev = b.db.read_score_events(id, 10).unwrap();
    assert_eq!((ev.len(), ev[0].timestamp, ev[0].kind, ev[0].multiplier, ev[0].other_clan_id), (2, 2_000, 15, 1, 0));
}
