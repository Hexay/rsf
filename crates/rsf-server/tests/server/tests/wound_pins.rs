//! What a replayed window pins about wounding (`combat::pins`), fall damage, and what an admin
//! viewer sees of another player's health (BasePlayer.Save).

use rsf_net::Payload;

use super::damage_fixture::*;
use crate::combat::wounded::WOUNDED;
use crate::entity::player::{Player, flags, life};
use crate::entity::save::{SaveInfo, save};
use crate::net::ConnId;

use super::pins::load as pins;

/// EligibleForWounding's `rewounddelay`: a wound vanilla gave before the window's save (not in
/// it) makes the lethal hit kill outright; the respawn forgets it and takes the pinned
/// StartHealth.
#[test]
fn a_wound_pinned_before_the_window_kills_outright_until_the_respawn() {
    let mut f = Fight::new();
    f.h.sim.world_mut().insert_resource(pins(r#"{"wounded_before":{"8":-10.0},"start_health":{"8":[57.5]}}"#));
    let b = f.b();
    f.h.sim.world_mut().get_mut::<Player>(b).unwrap().health = 5.0;
    f.swing(SPINE2, 1.2);
    let p = f.h.sim.world().get::<Player>(b).unwrap();
    assert!(p.lifestate == life::DEAD && !p.has(WOUNDED), "killed, not downed");
    f.h.send(2, rsf_net::ConsoleCommandC2S("respawn".into()).encode().unwrap());
    let p = f.h.sim.world().get::<Player>(b).unwrap();
    assert_eq!((p.lifestate, p.health), (life::ALIVE, 57.5));
    assert!(crate::combat::pins::wounded_before(f.h.sim.world(), 8).is_none());
}

/// Without the pin the same hit downs (the fixture's control case).
#[test]
fn an_unpinned_lethal_hit_downs() {
    let mut f = Fight::new();
    let b = f.b();
    f.h.sim.world_mut().get_mut::<Player>(b).unwrap().health = 5.0;
    f.swing(SPINE2, 1.2);
    assert!(f.h.sim.world().get::<Player>(b).unwrap().has(WOUNDED));
}

/// `lastWoundedStartTime` is `realtimeSinceStartup` (ApplyWoundedStartTime), not `Time.time`: with
/// realtime 1000 s ahead, the wound starts at realtime and its 0.25 s immortality still holds.
#[test]
fn a_wound_starts_on_realtime() {
    let mut f = Fight::new();
    f.h.sim.world_mut().insert_resource(crate::sim::RealTimeSkew(1000.0));
    let b = f.b();
    f.h.sim.world_mut().get_mut::<Player>(b).unwrap().health = 5.0;
    f.swing(SPINE2, 1.2);
    let w = f.h.sim.world();
    let started = w.get::<crate::combat::state::CombatState>(b).unwrap().wounding.started;
    assert_eq!(started, Some(crate::sim::realtime(w)));
    f.swing(SPINE2, 1.2);
    let p = f.h.sim.world().get::<Player>(b).unwrap();
    assert!(p.has(WOUNDED) && p.lifestate != life::DEAD, "immortal right after the wound");
}

/// A pinned NPC hit (`combat::npc_hits`): a scarecrow's weaponless Slash kills outright (vanilla
/// speed-after2 s4: a fresh-spawned bot died, never downed); a bite still downs.
#[test]
fn an_npc_slash_kills_outright_and_a_bite_downs() {
    for (kind, downed) in [(crate::combat::damage::SLASH, false), (crate::combat::damage::BITE, true)] {
        let mut f = Fight::new();
        let b = f.b();
        f.h.sim.world_mut().get_mut::<Player>(b).unwrap().health = 5.0;
        let at = rsf_physics::Vec3::from(f.b_pos);
        let mut info = crate::combat::hit::HitInfo::new_damage(None, b, kind, 16.0, at, at);
        info.use_protection = false;
        crate::combat::player::on_attacked(f.h.sim.world_mut(), b, &mut info);
        let p = f.h.sim.world().get::<Player>(b).unwrap();
        assert_eq!((p.has(WOUNDED), p.lifestate == life::DEAD), (downed, !downed), "type {kind}");
    }
}

/// ServerUse_Strike's ImpactEffect: a pinned NPC Slash plays the Flesh impact (`fleshbloodimpact`)
/// on the victim for its viewers; a bite (State_AnimalBite.DoDamage) plays none.
#[test]
fn a_pinned_npc_slash_plays_the_flesh_impact_a_bite_none() {
    for (kind, fx) in [(crate::combat::damage::SLASH, true), (crate::combat::damage::BITE, false)] {
        let mut f = Fight::new();
        let path = "assets/bundled/prefabs/fx/impacts/blunt/flesh/fleshbloodimpact.prefab";
        f.h.sim
            .world_mut()
            .resource_mut::<crate::truth::EffectDictionary>()
            .0
            .insert("assets/bundled/prefabs/fx/impacts/blunt/flesh".into(), vec![path.into()]);
        let b = f.b();
        let userid = f.h.sim.world().get::<Player>(b).unwrap().userid;
        let [x, y, z] = [f.b_pos.x + 1.0, f.b_pos.y, f.b_pos.z];
        let hit = crate::combat::npc_hits::NpcHit { t: 0.0, userid, point_start: [x, y, z], damage_type: kind, damage: 16.0, impact: None, killer: None };
        crate::combat::npc_hits::land(f.h.sim.world_mut(), &hit);
        let out = f.h.advance(std::time::Duration::from_millis(1));
        let pool = f.h.sim.world().resource::<crate::truth::StringPool>();
        let names: Vec<String> = super::harness::packets(&out, 1)
            .iter()
            .filter_map(|p| match p {
                rsf_net::Packet::Effect(e) => Some(pool.name(e.0.pooledstringid).to_owned()),
                _ => None,
            })
            .collect();
        assert_eq!(names.iter().any(|n| n.ends_with("fleshbloodimpact.prefab")), fx, "type {kind}: {names:?}");
        assert!(f.b_health() < 55.0, "type {kind} landed");
    }
}

/// loot-countdown at 1.5: `OnAttacked`'s flinch goes by `PointEnd - PointStart` against the facing. A gun's
/// `PointEnd` is the hit point, a blast's the closest point: from ahead `Flinch_Chest`, from behind `Flinch_RearTorso`.
#[test]
fn a_pinned_npc_hit_flinches_by_where_it_came_from() {
    for kind in [crate::combat::damage::BULLET, crate::combat::damage::EXPLOSION] {
        for (side, flinch) in [(3.0, 6), (-3.0, 9)] {
            let mut f = Fight::new();
            let b = f.b();
            let w = f.h.sim.world_mut();
            let userid = w.get::<Player>(b).unwrap().userid;
            let from = rsf_physics::Vec3::from(f.b_pos) + crate::combat::player::body_forward(f.h.sim.world(), b) * side;
            let hit = crate::combat::npc_hits::NpcHit { t: 0.0, userid, point_start: [from.x, from.y + 1.0, from.z], damage_type: kind, damage: 16.0, impact: Some([0.0, 1.0, 0.0]), killer: None };
            crate::combat::npc_hits::land(f.h.sim.world_mut(), &hit);
            let out = f.h.advance(std::time::Duration::from_millis(1));
            let signal = f.h.sim.world().resource::<crate::truth::StringPool>().get("SignalFromServerEx");
            let sent: Vec<i32> = super::harness::packets(&out, 1)
                .iter()
                .filter_map(|p| match p {
                    rsf_net::Packet::RpcMessage(r) if r.name_id == signal => rsf_net::NetReader::new(&r.args).i32().ok(),
                    _ => None,
                })
                .collect();
            assert_eq!(sent, [flinch], "type {kind} from {side} m ahead");
        }
    }
}

/// A pinned player-type NPC's lethal hit names it as vanilla's `BasePlayer` initiator.
#[test]
fn a_pinned_npc_kill_names_the_npc_in_the_death_line() {
    let mut f = Fight::new();
    let b = f.b();
    f.h.sim.world_mut().get_mut::<Player>(b).unwrap().health = 5.0;
    let at = rsf_physics::Vec3::from(f.b_pos);
    let w = f.h.sim.world_mut();
    w.entity_mut(b).insert(crate::combat::npc_hits::NpcKiller("6 (6)".into()));
    let mut info = crate::combat::hit::HitInfo::new_damage(None, b, crate::combat::damage::SLASH, 16.0, at, at);
    info.use_protection = false;
    crate::combat::player::on_attacked(w, b, &mut info);
    let out = f.h.advance(std::time::Duration::from_millis(50));
    let echoes: Vec<String> = super::harness::packets(&out, 2)
        .into_iter()
        .filter_map(|p| match p {
            rsf_net::Packet::ConsoleCommandS2C(c) if c.0.starts_with("echo") => Some(c.0),
            _ => None,
        })
        .collect();
    assert_eq!(echoes, ["echo You died: killed by 6 (6)"]);
}

/// BasePlayer.OnPlayerLanded → ApplyFallDamageFromVelocity: −15 m/s is harmless; −57.5 m/s is
/// 250 Fall, a fall wound (incapacitated, 2–6 health).
#[test]
fn a_hard_landing_incapacitates_a_soft_one_does_nothing() {
    let mut f = Fight::new();
    let b = f.b();
    crate::combat::fall::on_player_landed(f.h.sim.world_mut(), b, -15.0);
    assert_eq!(f.b_health(), 55.0);
    crate::combat::fall::on_player_landed(f.h.sim.world_mut(), b, -57.5);
    let p = f.h.sim.world().get::<Player>(b).unwrap();
    assert!(p.has(WOUNDED) && p.has(crate::combat::wounded::INCAPACITATED), "{:#x}", p.flags);
    assert!((2.0..6.0).contains(&p.health), "{}", p.health);
}

/// BasePlayer.Save: other players' health reads 100 unless the viewer is an admin.
#[test]
fn only_an_admin_viewer_sees_another_players_health() {
    let mut f = Fight::new();
    let (a, b) = (player(&f.h, 1), f.b());
    f.h.sim.world_mut().get_mut::<Player>(b).unwrap().health = 23.0;
    let seen = |f: &Fight| {
        let info = SaveInfo { for_connection: ConnId(1), time: 0.0, frame: 0, for_disk: false, real: None };
        save(f.h.sim.world(), b, info).unwrap().base_combat.unwrap().health
    };
    assert_eq!(seen(&f), 100.0);
    f.h.sim.world_mut().get_mut::<Player>(a).unwrap().set(flags::IS_ADMIN, true);
    assert_eq!(seen(&f), 23.0);
}
