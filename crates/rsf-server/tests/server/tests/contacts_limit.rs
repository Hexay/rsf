//! Changing a contact: the other's reputation follows, and a full list loses who was not seen for long.

use std::time::Duration;

use super::harness::*;
use super::mugshots::{A, B, ENEMY, FRIEND, call_them, contacts, joined, met, world};
use crate::notify::contacts::{Contacts, kind};
use crate::notify::relationship_port::{MAX_PLAYER_RELATIONSHIPS, Reputation};

const OLD: u64 = 76561198000001000;
const LONG_AGO: f32 = -960.0 * 60.0 - 100.0;

fn reputation(h: &Harness) -> i32 {
    let w = h.sim.world();
    w.get::<Reputation>(crate::teams::find_player(w, B).unwrap()).unwrap().value
}

/// `activePlayerList` is a `ListHashSet`: the last to join takes the place of the first, who left.
#[test]
fn the_last_player_takes_a_leavers_turn_for_a_reputation() {
    use crate::notify::relationship_port::{requesting_reputation_update, set_requesting_reputation_update, update_reputations};
    let mut h = Harness::new();
    for (conn, id) in [(1, A), (2, B), (3, OLD)] {
        h.join(conn, id);
    }
    update_reputations(h.sim.world_mut());
    let players = [B, OLD].map(|id| crate::teams::find_player(h.sim.world(), id).unwrap());
    h.disconnect(1);
    let w = h.sim.world_mut();
    let mut s = w.resource::<crate::notify::relationship_port::ManagerState>().clone();
    s.last_reputation_update_index = 0;
    w.insert_resource(s);
    for p in players {
        set_requesting_reputation_update(w, p, true);
    }
    update_reputations(w);
    assert_eq!(players.map(|p| requesting_reputation_update(w, p)), [true, false]);
}

/// A's list filled up to the limit with `n` of `kind` seen `last_seen`, the rest friends.
fn fill(h: &mut Harness, n: u64, kind: i32, last_seen: f32) {
    let mut c = h.sim.world_mut().resource_mut::<Contacts>();
    for i in 0..MAX_PLAYER_RELATIONSHIPS as u64 {
        let r = c.relation(A, OLD + i, None);
        r.kind = if i < n { kind } else { FRIEND };
        r.last_seen = last_seen;
    }
}

fn old_ones(h: &mut Harness) -> usize {
    contacts(h).iter().filter(|r| r.player_id >= OLD).count()
}

#[test]
fn being_called_enemy_or_friend_moves_the_reputation() {
    let mut h = met();
    assert_eq!(reputation(&h), 0);
    for (kind, expected) in [(ENEMY, -1), (FRIEND, 1)] {
        call_them(&mut h, kind);
        // one player a frame
        for _ in 0..4 {
            h.advance(Duration::from_millis(100));
        }
        assert_eq!(reputation(&h), expected);
    }
}

#[test]
fn a_full_list_drops_acquaintances_unseen_for_long() {
    let mut h = met();
    fill(&mut h, 5, kind::ACQUAINTANCE, LONG_AGO);
    call_them(&mut h, ENEMY);
    assert_eq!(old_ones(&mut h), MAX_PLAYER_RELATIONSHIPS as usize - 5);
    assert!(contacts(&mut h).iter().any(|r| r.player_id == B));
}

#[test]
fn a_full_list_drops_old_enemies_when_no_acquaintance_can_go() {
    let mut h = met();
    fill(&mut h, 5, ENEMY, LONG_AGO);
    call_them(&mut h, ENEMY);
    assert_eq!(old_ones(&mut h), MAX_PLAYER_RELATIONSHIPS as usize - 5);
}

#[test]
fn an_admin_wipes_the_own_contacts_or_after_a_confirm_everyones() {
    let run = |h: &mut Harness, line: &str| {
        h.send(1, rsf_net::Payload::encode(&rsf_net::ConsoleCommandC2S(line.into())).unwrap());
    };
    let known = |h: &Harness, owner: u64, other: u64| h.sim.world().resource::<Contacts>().has_relations(owner, other);
    let mut h = joined(Harness::with_content(|c| c.startup = vec![format!("moderatorid {A}")], world()));
    call_them(&mut h, ENEMY);
    h.sim.world_mut().resource_mut::<Contacts>().relation(B, A, None).kind = FRIEND;
    run(&mut h, "relationshipmanager.wipecontacts");
    assert_eq!((known(&h, A, B), known(&h, B, A)), (false, true));
    run(&mut h, "relationshipmanager.wipe_all_contacts");
    assert!(known(&h, B, A), "not confirmed");
    run(&mut h, "relationshipmanager.wipe_all_contacts confirm");
    assert!(!known(&h, B, A));
}

#[test]
fn a_full_list_keeps_friends_and_whoever_was_seen() {
    let mut h = met();
    fill(&mut h, 5, kind::ACQUAINTANCE, 0.0);
    call_them(&mut h, ENEMY);
    assert_eq!(old_ones(&mut h), MAX_PLAYER_RELATIONSHIPS as usize);
}
