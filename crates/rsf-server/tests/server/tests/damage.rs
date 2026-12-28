//! Player damage on the harness (tests::damage_fixture): a rock (10 Blunt, Damage.Melee →
//! Damage.Default: head ×2, legs ×0.75) on a 55 hp player, wood armor (wood_armor_helmet Blunt
//! 0.25, wood_armor Blunt 0.4), then lethal hits: crawling, death, corpse, respawn.

use rsf_net::{Packet, Payload};

use super::damage_fixture::*;
use super::harness::*;
use crate::combat::corpse::PlayerCorpse;
use crate::combat::wounded::WOUNDED;
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::{Player, life};
use crate::item::moves::WEAR;
use crate::net::NetCommand;
use crate::truth::ItemDefinitions;

fn rpcs(out: &[NetCommand], conn: u64) -> Vec<u32> {
    packets(out, conn)
        .into_iter()
        .filter_map(|p| match p {
            Packet::RpcMessage(r) => Some(r.name_id),
            _ => None,
        })
        .collect()
}

const TAKE_DAMAGE_HIT: u32 = 2_317_739_434;
const DIRECTIONAL_DAMAGE: u32 = 397_787_795;
const HIT_NOTIFY: u32 = 3_063_539_021;
const SET_HOSTILE_LENGTH: u32 = 2_932_979_989;
const WOUNDED_INFO: u32 = 337_840_744;
const ON_DIED: u32 = 1_710_591_064;
const ON_RESPAWN_INFORMATION: u32 = 1_760_224_946;

fn wear(f: &mut Fight, itemid: i32) {
    let b = f.b();
    let w = f.h.sim.world_mut();
    let def = w.resource::<ItemDefinitions>().get(itemid).unwrap().clone();
    let uid = w.resource_mut::<crate::entity::NetIds>().take().0;
    let item = crate::item::Item::new(uid, &def, 1, 0);
    let mut inv = w.get_mut::<PlayerInventory>(b).unwrap();
    inv.containers.0[WEAR].insert(item).unwrap();
}

#[test]
fn a_rock_takes_ten_from_the_body_twenty_from_the_head_and_seven_and_a_half_from_a_leg() {
    let mut f = Fight::new();
    assert_eq!(f.b_health(), 55.0);
    let out = f.swing(SPINE2, 1.2);
    assert_eq!(f.b_health(), 45.0);
    assert!(
        rpcs(&out, 2).contains(&TAKE_DAMAGE_HIT) && rpcs(&out, 2).contains(&DIRECTIONAL_DAMAGE)
    );
    let a = rpcs(&out, 1);
    assert!(
        a.contains(&HIT_NOTIFY) && a.contains(&SET_HOSTILE_LENGTH),
        "{a:?}"
    );
    f.wait(1.4);
    let out = f.swing(HEAD, 1.6);
    assert_eq!(f.b_health(), 25.0);
    // DoHitNotify skips a headshot on a player.
    assert!(!rpcs(&out, 1).contains(&HIT_NOTIFY));
    f.wait(1.4);
    f.swing(L_KNEE, 0.5);
    assert_eq!(f.b_health(), 17.5);
}

/// The baked 26139947 data (placebake --combat-out) against the fixture's hand-copied subset.
#[test]
#[ignore = "needs out/combat/26139947/combat.json and out/truth/26139947"]
fn the_baked_player_skeleton_and_damage_properties_match_the_fixture() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let pool = std::fs::read_to_string(root.join("out/truth/26139947/stringpool.json")).unwrap();
    let pool = crate::truth::StringPool::new(crate::truth::string_pool(&pool).unwrap());
    let path = root.join(crate::config::DEFAULT_COMBAT);
    let c = crate::combat::data::CombatData::load(&path, &pool).unwrap();
    let s = &c.skeletons["Skeleton.Player"];
    assert_eq!((s[&HEAD].name.as_str(), s[&HEAD].area), ("head", 1));
    assert_eq!((s[&SPINE2].name.as_str(), s[&SPINE2].area), ("stomach", 4));
    assert_eq!(s[&L_KNEE].area, 32);
    assert_eq!(c.multiplier("Damage.Melee", 1), 2.0);
    assert_eq!(c.multiplier("Damage.Melee", 32), 0.75);
    assert_eq!((c.armor["Armor.Head"], c.armor["Armor.Body"]), (1, 30));
}

#[test]
fn an_unknown_bone_is_a_melee_hack_and_does_nothing() {
    let mut f = Fight::new();
    f.swing(12345, 1.2);
    assert_eq!(f.b_health(), 55.0);
}

#[test]
fn wood_armor_scales_by_its_protection_and_loses_condition() {
    let mut f = Fight::new();
    wear(&mut f, HELMET);
    wear(&mut f, JACKET);
    f.swing(HEAD, 1.6);
    // 10 × (1 − 0.25) × 2.
    assert_eq!(f.b_health(), 40.0);
    f.wait(1.4);
    f.swing(SPINE2, 1.2);
    // 10 × (1 − 0.4).
    assert_eq!(f.b_health(), 34.0);
    let w = f.h.sim.world();
    let inv = w.get::<PlayerInventory>(f.b()).unwrap();
    let cond = |id: i32| {
        let c = &inv.containers.0[WEAR];
        c.items
            .iter()
            .find(|i| i.itemid == id)
            .unwrap()
            .condition
            .unwrap()
            .0
    };
    // ItemModWearable.OnAttacked: the raw 10 Blunt × protection.
    assert_eq!(cond(HELMET), 97.5);
    assert_eq!(cond(JACKET), 71.0);
}

#[test]
fn a_downed_player_recovers_or_dies_once_the_wounded_duration_runs_out() {
    let mut f = Fight::new();
    let b = f.b();
    f.h.sim.world_mut().get_mut::<Player>(b).unwrap().health = 5.0;
    f.swing(SPINE2, 1.2);
    assert!(f.h.sim.world().get::<Player>(b).unwrap().has(WOUNDED));
    // StartWoundedTick(40, 50): still down at 39 s, decided by 51 s.
    for _ in 0..39 {
        f.wait(1.0);
    }
    assert!(f.h.sim.world().get::<Player>(b).unwrap().has(WOUNDED));
    for _ in 0..12 {
        f.wait(1.0);
    }
    let p = f.h.sim.world().get::<Player>(b).unwrap();
    assert!(!p.has(WOUNDED));
    assert!(
        p.lifestate == life::DEAD || (2.0..6.0).contains(&p.health),
        "{}",
        p.health
    );
}

#[test]
fn a_lethal_hit_downs_the_next_kills_and_the_corpse_holds_the_items_until_respawn() {
    let mut f = Fight::new();
    wear(&mut f, JACKET);
    let b = f.b();
    f.h.sim.world_mut().get_mut::<Player>(b).unwrap().health = 5.0;
    let out = f.swing(SPINE2, 1.2);
    let p = f.h.sim.world().get::<Player>(b).unwrap();
    assert!(p.has(WOUNDED) && p.lifestate == life::ALIVE);
    assert!(
        (7.0..12.0).contains(&p.health) && p.health.fract() == 0.0,
        "{}",
        p.health
    );
    assert!(rpcs(&out, 2).contains(&WOUNDED_INFO));
    // Die dropped the active rock before wounding.
    let inv = f.h.sim.world().get::<PlayerInventory>(b).unwrap();
    assert_eq!(inv.active_item, 0);
    assert!(inv.containers.item(B_ROCK).is_none());
    f.wait(1.4);
    let out = f.swing(HEAD, 1.6);
    let p = f.h.sim.world().get::<Player>(b).unwrap();
    assert_eq!(p.lifestate, life::DEAD);
    // Vanilla too: OnDied's StopWounded → RecoverFromWounded gives a crawler 2–6 health back.
    assert!(
        !p.has(WOUNDED) && (2.0..6.0).contains(&p.health),
        "{}",
        p.health
    );
    let to_b = rpcs(&out, 2);
    assert!(
        to_b.contains(&ON_DIED) && to_b.contains(&ON_RESPAWN_INFORMATION),
        "{to_b:?}"
    );
    let w = f.h.sim.world_mut();
    let corpses: Vec<_> = w.query::<&PlayerCorpse>().iter(w).cloned().collect();
    assert_eq!(corpses.len(), 1);
    let c = &corpses[0];
    assert_eq!(c.player_steam_id, 8);
    assert!(c.containers[1].items.iter().any(|i| i.itemid == JACKET));
    assert_eq!(
        c.containers[2].items.len(),
        1,
        "the torch (the rock was dropped)"
    );
    let inv = w.get::<PlayerInventory>(b).unwrap();
    assert!(inv.containers.0.iter().all(|c| c.items.is_empty()));
    let respawn = rsf_net::ConsoleCommandC2S("respawn".into())
        .encode()
        .unwrap();
    f.h.send(2, respawn);
    let p = f.h.sim.world().get::<Player>(b).unwrap();
    assert_eq!(p.lifestate, life::ALIVE);
    assert!((50.0..=60.0).contains(&p.health), "StartHealth: {}", p.health);
    assert!(!p.has(WOUNDED));
    let inv = f.h.sim.world().get::<PlayerInventory>(b).unwrap();
    assert_eq!(inv.containers.0[1].items.len(), 2, "rock and torch again");
}

/// ConVar.Global.kill: Hurt(1000, Suicide) kills outright (no wounding), leaves a corpse; a
/// non-admin's second suicide within 60 s is refused.
#[test]
fn kill_dies_at_once_and_a_second_suicide_waits_a_minute() {
    super::harness::steam_clients();
    let mut f = Fight::new();
    let b = f.b();
    let kill = || rsf_net::ConsoleCommandC2S("kill".into()).encode().unwrap();
    let out = f.h.send(2, kill());
    let p = f.h.sim.world().get::<Player>(b).unwrap();
    assert_eq!(p.lifestate, life::DEAD);
    assert!(!p.has(WOUNDED));
    assert!(rpcs(&out, 2).contains(&ON_DIED));
    let w = f.h.sim.world_mut();
    assert_eq!(w.query::<&PlayerCorpse>().iter(w).count(), 1);
    f.h.send(2, rsf_net::ConsoleCommandC2S("respawn".into()).encode().unwrap());
    f.h.send(2, kill());
    assert_eq!(f.h.sim.world().get::<Player>(b).unwrap().lifestate, life::ALIVE);
}

/// BasePlayer.RPC_Assist: another player picks the downed one up; the downed one cannot.
#[test]
fn an_assist_from_another_player_stops_the_wounding() {
    let mut f = Fight::new();
    let b = f.b();
    f.h.sim.world_mut().get_mut::<Player>(b).unwrap().health = 5.0;
    f.swing(SPINE2, 1.2);
    assert!(f.h.sim.world().get::<Player>(b).unwrap().has(WOUNDED));
    let assist = |entity| {
        rsf_net::RpcMessage { entity, name_id: crate::combat::assist::RPC_ASSIST, args: Vec::new() }
            .encode()
            .unwrap()
    };
    f.h.send(2, assist(B_ID));
    assert!(f.h.sim.world().get::<Player>(b).unwrap().has(WOUNDED));
    f.h.send(1, assist(B_ID));
    assert!(!f.h.sim.world().get::<Player>(b).unwrap().has(WOUNDED));
}

/// BasePlayer.RPC_KeepAlive: another player adds 10 s to the wound's time; the downed one cannot.
#[test]
fn keeping_a_downed_player_alive_prolongs_the_wound() {
    let mut f = Fight::new();
    let b = f.b();
    f.h.sim.world_mut().get_mut::<Player>(b).unwrap().health = 5.0;
    f.swing(SPINE2, 1.2);
    f.h.sim.world_mut().get_mut::<crate::combat::state::CombatState>(b).unwrap().wounding.duration = 4.0;
    let duration = |f: &Fight| f.h.sim.world().get::<crate::combat::state::CombatState>(b).unwrap().wounding.duration;
    let name_id = *crate::rpc_surface::by_id().iter().find(|(_, d)| d.iter().any(|d| d.key == "BasePlayer.RPC_KeepAlive")).unwrap().0;
    let keep = || rsf_net::RpcMessage { entity: B_ID, name_id, args: Vec::new() }.encode().unwrap();
    f.h.send(2, keep());
    assert_eq!(duration(&f), 4.0);
    f.h.send(1, keep());
    assert!((10.0..14.0).contains(&duration(&f)), "{}", duration(&f));
}

/// AttackEntity.VerifyClientAttack, shared with guns: a second swing inside the repeat delay is
/// a CooldownHack with the time left, and a downed attacker's swing is refused.
#[test]
fn a_swing_inside_the_cooldown_or_from_a_downed_player_is_refused_with_vanillas_reasons() {
    let mut f = Fight::new();
    f.swing(SPINE2, 1.2);
    assert_eq!(f.b_health(), 45.0);
    let (_, logs) = super::guns_fixture::validate_logs(|| f.swing(SPINE2, 1.2));
    assert_eq!(f.b_health(), 45.0);
    assert!(
        logs.iter().any(|l| l.contains("CooldownHack: T-") && l.contains("s (rock.entity)")),
        "{logs:?}"
    );
    f.wait(1.4);
    let a = player(&f.h, 1);
    f.h.sim.world_mut().get_mut::<Player>(a).unwrap().set(WOUNDED, true);
    let (_, logs) = super::guns_fixture::validate_logs(|| f.swing(SPINE2, 1.2));
    assert_eq!(f.b_health(), 45.0);
    assert!(
        // A downed player's tick holsters (PlayerBelt.CanHoldItem), so the guard refuses first.
        logs.iter().any(|l| l.contains("PlayerAttack: IsActiveItem failed")),
        "{logs:?}"
    );
}
