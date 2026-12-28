//! Sleeping bags and beds: deploy (the bag-limit toast, the deployer's snapshot), respawn
//! options, respawning at a bag after its reuse timer, renaming, unassigning, destruction.

use std::time::Duration;

use rsf_net::{ConsoleCommandC2S, Packet, Payload};
use rsf_proto::generated::protobuf::RespawnInformation;

use super::base_fixture::*;
use super::base_harness::*;
use super::building::id_of;
use super::building_harness::{Builder, commands};
use super::harness::packets;
use super::privilege::{entity, on_entity};
use crate::entity::player::{Player, life};

fn respawn_infos(ps: &[Packet], b: &Builder) -> Vec<RespawnInformation> {
    use rsf_proto::Message;
    let _ = b;
    ps.iter()
        .filter_map(|p| match p {
            Packet::RpcMessage(r) if r.name_id == crate::entity::rpc::ON_RESPAWN_INFORMATION => {
                Some(RespawnInformation::decode(&r.args, rsf_proto::Limits::NONE).unwrap())
            }
            _ => None,
        })
        .collect()
}

/// A console command from connection 1: what it got.
fn console(b: &mut Builder, line: &str) -> Vec<Packet> {
    let mut out = b.h.send(1, ConsoleCommandC2S(line.into()).encode().unwrap());
    out.extend(b.h.advance(Duration::from_millis(200)));
    packets(&out, 1)
}

fn replies(ps: &[Packet]) -> Vec<String> {
    ps.iter()
        .filter_map(|p| match p {
            Packet::ConsoleMessage(m) => Some(m.0.clone()),
            _ => None,
        })
        .collect()
}

/// Kills player 1 (1000 Suicide).
fn die(b: &mut Builder) -> Vec<Packet> {
    let p = b.player();
    let w = b.h.sim.world_mut();
    let t = crate::truth::fields::damage_type("Suicide").unwrap();
    let mut info = crate::combat::hit::HitInfo::new_damage(None, p, t, 1000.0, rsf_physics::Vec3::ZERO, rsf_physics::Vec3::ZERO);
    crate::combat::player::hurt(w, p, &mut info);
    advance(b, 200)
}

#[test]
fn a_bag_deploys_assigned_with_its_timer_running() {
    let (mut b, f) = base(1.5, 0.0, 50);
    let (bag, ps) = deploy(&mut b, &f, "sleepingbag", BAG, origin_offset());
    let toast = "gametip.showtoast_translated \"2\" \"bag_limit_update\" \"You are now at {0}/{1} bags\" \"False\" \"1\" \"15\"";
    assert!(commands(&ps).iter().any(|c| c == toast), "{:?}", commands(&ps));
    let sb = bag.sleeping_bag.as_deref().unwrap();
    assert_eq!(sb.name.as_deref(), Some("Unnamed Bag"));
    assert!(sb.client_assigned && sb.is_assigned);
    assert_eq!((sb.team_member_id, sb.team_member_name.as_deref()), (7, Some("player7")));
    let info = respawn_infos(&ps, &b);
    let opt = &info.last().expect("NotifyPlayer").spawn_options[0];
    assert_eq!((opt.id.0, opt.r#type.0, opt.name.as_deref()), (id_of(&bag), 1, Some("Unnamed Bag")));
    assert!((299.0..=300.0).contains(&opt.unlock_seconds), "{}", opt.unlock_seconds);

    let ps = rpc(&mut b, id_of(&bag), crate::base::bag_rpc::RENAME, string_arg("a very very long bag name indeed"));
    let s = last_of(&ps, id_of(&bag)).unwrap();
    assert_eq!(s.sleeping_bag.unwrap().name.as_deref(), Some("a very very long bag n.."));
    assert_eq!(respawn_infos(&ps, &b).len(), 1, "the deployer told");
}

/// Planner.DoPlace's CanBuild near another's shelter (everyday e3 #59); the foundation stands in for
/// both the shelter and its EntityPrivilege.
#[test]
fn a_shelter_blocks_building_for_whoever_its_privilege_does_not_list() {
    use crate::deployable::small::legacy_shelter::LegacyShelter;
    use crate::deployable::small::legacy_shelter_port::LegacyShelterState;
    use crate::entity::saved::Restored;
    use rsf_proto::generated::protobuf::{Entity as ProtoEntity, PlayerNameID};

    let (mut b, f) = base(1.5, 0.0, 50);
    let shelter = entity(&b, id_of(&f)).unwrap();
    let state = LegacyShelterState { net_id: id_of(&f), entity_privilege: id_of(&f), ..Default::default() };
    b.h.sim.world_mut().entity_mut(shelter).insert(LegacyShelter(state));
    let list = |b: &mut Builder, userid: u64| {
        let mut record = ProtoEntity::default();
        record.building_privilege.get_or_insert_default().users.push(PlayerNameID { userid, ..Default::default() });
        b.h.sim.world_mut().entity_mut(shelter).insert(Restored(record));
    };

    list(&mut b, 8);
    let (_, held) = hold_item(&mut b, "sleepingbag");
    let m = on_entity(&b, BAG, &f, origin_offset());
    let ps = b.place(held, &m);
    assert!(b.spawned(BAG).is_empty(), "refused");
    assert!(commands(&ps).iter().any(|c| c.contains("error_buildpermission")), "{:?}", commands(&ps));

    list(&mut b, 7);
    let ps = b.place(held, &m);
    assert_eq!(b.spawned(BAG).len(), 1, "{:?}", commands(&ps));
}

#[test]
fn a_dead_player_respawns_at_a_ready_bag_which_then_cools_down() {
    let (mut b, f) = base(1.5, 0.0, 50);
    let (bag, _) = deploy(&mut b, &f, "sleepingbag", BAG, origin_offset());
    let id = id_of(&bag);
    let ps = die(&mut b);
    let infos = respawn_infos(&ps, &b);
    assert_eq!(infos.last().unwrap().spawn_options.len(), 1, "the death screen lists the bag");
    let ps = console(&mut b, &format!("respawn_sleepingbag {id}"));
    assert_eq!(replies(&ps), vec!["Couldn't spawn in sleeping bag!".to_string()], "300 s timer");
    for _ in 0..300 {
        b.h.advance(Duration::from_secs(1));
    }
    let ps = console(&mut b, "respawn_sleepingbag 0");
    assert_eq!(replies(&ps), vec!["Missing sleeping bag ID".to_string()]);
    let ps = console(&mut b, &format!("respawn_sleepingbag {id}"));
    assert!(replies(&ps).is_empty(), "{:?}", replies(&ps));
    let w = b.h.sim.world();
    let p = w.get::<Player>(b.player()).unwrap();
    assert_eq!(p.lifestate, life::ALIVE);
    let at = w.get::<crate::entity::Transform>(b.player()).unwrap().position;
    let bp = bag.base_entity.as_deref().unwrap().pos.clone();
    assert!((at.x - bp.x).abs() < 1e-4 && (at.y - bp.y).abs() < 1e-4 && (at.z - bp.z).abs() < 1e-4);
    // PostPlayerSpawn's options go out before SetBagTimer restarts the timer, as vanilla's.
    let infos = respawn_infos(&ps, &b);
    assert_eq!(infos.last().unwrap().spawn_options[0].unlock_seconds, 0.0);
    let now = crate::base::respawn::spawn_options(b.h.sim.world_mut(), 7);
    assert!((299.0..=300.0).contains(&now[0].unlock_seconds), "reused: 300 s again");

    // Unassigning drops it from the options; a corpse-less bag stays in the world.
    let ps = console(&mut b, &format!("respawn_sleepingbag_remove {id}"));
    assert!(respawn_infos(&ps, &b).last().unwrap().spawn_options.is_empty());
    assert!(entity(&b, id).is_some());
}

#[test]
fn the_bag_addition_shortens_a_bags_timer_and_no_beds() {
    const VARS: &str = r#"[{"fullName":"server.respawntimeadditionbag","current":"-275","type":"Single","flags":["ServerAdmin"],"variable":true}]"#;
    for (item, prefab, want) in [("sleepingbag", BAG, 25.0), ("bed", BED, 120.0)] {
        let (mut b, f) = base(1.5, 0.0, 50);
        b.h.sim.world_mut().insert_resource(crate::conn::convars::ConsoleVars::from_json(VARS).unwrap());
        let (_, ps) = deploy(&mut b, &f, item, prefab, origin_offset());
        let s = respawn_infos(&ps, &b).last().unwrap().spawn_options[0].unlock_seconds;
        assert!((want - 1.0..=want).contains(&s), "{item}: {s}");
    }
}

#[test]
fn a_bed_reuses_after_120_s_and_spawns_0_6_m_up() {
    let (mut b, f) = base(1.5, 0.0, 50);
    let (bed, ps) = deploy(&mut b, &f, "bed", BED, origin_offset());
    let opt = respawn_infos(&ps, &b).last().unwrap().spawn_options[0].clone();
    assert_eq!((opt.r#type.0, opt.name.as_deref()), (2, Some("Bed")));
    assert!((119.0..=120.0).contains(&opt.unlock_seconds), "{}", opt.unlock_seconds);
    die(&mut b);
    for _ in 0..121 {
        b.h.advance(Duration::from_secs(1));
    }
    console(&mut b, &format!("respawn_sleepingbag {}", id_of(&bed)));
    let at = b.h.sim.world().get::<crate::entity::Transform>(b.player()).unwrap().position;
    let y = bed.base_entity.as_deref().unwrap().pos.y;
    // Spawned 0.6 m up, ServerFall then drops the sleeper onto the bed.
    assert!(at.y > y && at.y < y + 0.6, "{} vs {}", at.y, y);
}

#[test]
fn a_sleeper_falls_when_its_floor_is_destroyed() {
    let (mut b, f) = base(1.5, 0.0, 50);
    let (bed, _) = deploy(&mut b, &f, "bed", BED, origin_offset());
    die(&mut b);
    for _ in 0..121 {
        b.h.advance(Duration::from_secs(1));
    }
    console(&mut b, &format!("respawn_sleepingbag {}", id_of(&bed)));
    advance(&mut b, 1000);
    let at = |b: &Builder| b.h.sim.world().get::<crate::entity::Transform>(b.player()).unwrap().position;
    let ground = at(&b);
    // The harness's floor lies on the terrain and has no collider: a sleeper upstairs is one in the air.
    let player = b.player();
    let w = b.h.sim.world_mut();
    w.get_mut::<crate::entity::Transform>(player).unwrap().position.y += 0.5;
    crate::entity::colliders::move_colliders(w, player);
    for _ in 0..20 {
        advance(&mut b, 100);
    }
    assert_eq!(at(&b).y, ground.y + 0.5, "nothing makes it fall yet");
    let floor = entity(&b, id_of(&f)).unwrap();
    crate::entity::kill::kill(b.h.sim.world_mut(), floor);
    for _ in 0..20 {
        advance(&mut b, 100);
    }
    let after = at(&b);
    assert_eq!((after.x, after.z), (ground.x, ground.z));
    assert!((after.y - ground.y).abs() < 0.01, "{} vs {}: still in the air", after.y, ground.y);
}

#[test]
fn a_friend_at_max_sleeping_bags_gets_no_second_bag() {
    const VARS: &str = r#"[{"fullName":"server.max_sleeping_bags","current":"1","type":"Int32","flags":["ServerAdmin"],"variable":true}]"#;
    const FRIEND: u64 = 8;
    let (mut b, f) = base(1.5, 0.0, 50);
    b.h.sim.world_mut().insert_resource(crate::conn::convars::ConsoleVars::from_json(VARS).unwrap());
    let give_away = |b: &mut Builder| {
        let (bag, _) = deploy(b, &f, "sleepingbag", BAG, origin_offset());
        let ps = rpc(b, id_of(&bag), crate::base::bag_rpc::ASSIGN_TO_FRIEND, FRIEND.to_le_bytes().to_vec());
        let e = entity(b, id_of(&bag)).unwrap();
        (b.h.sim.world().get::<crate::base::bag::Bag>(e).unwrap().deployer, commands(&ps), e)
    };
    let (owner, _, first) = give_away(&mut b);
    assert_eq!(owner, FRIEND);
    // out of the way of the second one, the friend's still
    b.h.sim.world_mut().get_mut::<crate::entity::Transform>(first).unwrap().position.x += 50.0;
    let (owner, toasts, _) = give_away(&mut b);
    assert_eq!(owner, 7, "refused: it stays the deployer's");
    assert!(toasts.iter().any(|c| c.contains("cannot_assign_bag_limit")), "{toasts:?}");
}

#[test]
fn a_spawn_option_out_of_the_pool_carries_an_empty_nexus_zone() {
    let (mut b, f) = base(1.5, 0.0, 50);
    let (bag, ps) = deploy(&mut b, &f, "sleepingbag", BAG, origin_offset());
    let zones = |ps: &[Packet], b: &Builder| respawn_infos(ps, b).iter().map(|i| i.spawn_options[0].nexus_zone.clone()).collect::<Vec<_>>();
    assert_eq!(zones(&ps, &b)[0], None, "the first one is new");
    let player = b.player();
    crate::entity::loading::send_respawn_options(b.h.sim.world_mut(), player);
    let ps = advance(&mut b, 100);
    assert_eq!(zones(&ps, &b).last(), Some(&Some(String::new())), "{}", id_of(&bag));
}

#[test]
fn a_destroyed_bag_leaves_the_options() {
    let (mut b, f) = base(1.5, 0.0, 50);
    let (bag, _) = deploy(&mut b, &f, "sleepingbag", BAG, origin_offset());
    let e = entity(&b, id_of(&bag)).unwrap();
    crate::entity::kill::kill(b.h.sim.world_mut(), e);
    let ps = advance(&mut b, 100);
    let info = respawn_infos(&ps, &b);
    assert!(info.last().expect("DoServerDestroy → NotifyPlayer").spawn_options.is_empty());
}
