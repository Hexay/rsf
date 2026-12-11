//! `ConnectionAuth` + Auth_Steam (research/17 §1) against a scripted Steam: each reject string, the
//! 30 s ticket wait, `server.authtimeout`, the licence owner, `EndAuthSession` calls, and Steam's
//! responses for players already in.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use rsf_net::{GiveUserInformation, Packet, Payload};

use super::harness::*;
use crate::conn::auth::{Auth, AuthResponse, TicketResponse};
use crate::conn::connection;
use crate::net::ConnId;
use crate::sim::Content;
use crate::testing::synthetic_truth;

#[derive(Default)]
struct State {
    refuse: bool,
    /// Answer every begun session with this at the next poll.
    auto: Option<AuthResponse>,
    begun: Vec<u64>,
    ended: Vec<u64>,
    updated: Vec<(u64, String)>,
    queued: Vec<TicketResponse>,
}

#[derive(Clone, Default)]
struct FakeSteam(Arc<Mutex<State>>);

impl FakeSteam {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap()
    }

    fn respond(&self, steamid: u64, owner: u64, response: AuthResponse) {
        self.state().queued.push(TicketResponse { steamid, owner, response });
    }

    fn ended(&self) -> Vec<u64> {
        self.state().ended.clone()
    }
}

impl Auth for FakeSteam {
    fn begin_session(&mut self, steamid: u64, _ticket: &[u8]) -> bool {
        let mut s = self.state();
        s.begun.push(steamid);
        if let Some(response) = s.auto {
            s.queued.push(TicketResponse { steamid, owner: steamid, response });
        }
        !s.refuse
    }

    fn end_session(&mut self, steamid: u64) {
        self.state().ended.push(steamid);
    }

    fn update_user(&mut self, steamid: u64, name: &str) {
        self.state().updated.push((steamid, name.to_owned()));
    }

    fn poll(&mut self) -> Vec<TicketResponse> {
        std::mem::take(&mut self.state().queued)
    }
}

const ID: u64 = 76561198000000042;

fn harness(f: impl FnOnce(&mut crate::config::ServerConfig)) -> (Harness, FakeSteam) {
    let fake = FakeSteam::default();
    let content = Content { truth: synthetic_truth(), ..Default::default() };
    (Harness::with_auth(f, content, Box::new(fake.clone())), fake)
}

/// Connected and GiveUserInformation sent: in the ticket wait.
fn waiting(f: impl FnOnce(&mut crate::config::ServerConfig)) -> (Harness, FakeSteam) {
    let (mut h, fake) = harness(f);
    h.connect(1);
    let out = h.send(1, user_info(ID).encode().unwrap());
    assert!(out.is_empty(), "waiting for Steam: {:?}", names(&packets(&out, 1)));
    assert_eq!(fake.state().begun, vec![ID]);
    (h, fake)
}

fn answer(h: &mut Harness, fake: &FakeSteam, response: AuthResponse) -> Option<String> {
    fake.respond(ID, ID, response);
    kicked(&h.advance(Duration::from_millis(1)), 1)
}

fn approved(out: &[crate::net::NetCommand]) -> bool {
    packets(out, 1).iter().any(|p| matches!(p, Packet::Approved(_)))
}

#[test]
fn short_token_is_invalid_before_the_steamid_check() {
    let (mut h, fake) = harness(|_| {});
    h.connect(1);
    let info = GiveUserInformation { token: vec![1; 31], ..user_info(0) };
    assert_eq!(kicked(&h.send(1, info.encode().unwrap()), 1).as_deref(), Some("Invalid Token"));
    assert!(fake.state().begun.is_empty());
}

#[test]
fn refused_ticket_fails_without_ending_a_session() {
    let (mut h, fake) = harness(|_| {});
    fake.state().refuse = true;
    h.connect(1);
    let out = h.send(1, user_info(ID).encode().unwrap());
    assert_eq!(kicked(&out, 1).as_deref(), Some("Steam Auth Failed"));
    assert!(fake.ended().is_empty());
}

#[test]
fn ok_approves_records_the_owner_and_ends_the_session_on_disconnect() {
    let (mut h, fake) = waiting(|_| {});
    let owner = 76561198000000099;
    fake.respond(ID, owner, AuthResponse::Ok);
    let out = h.advance(Duration::from_millis(1));
    assert!(!approved(&out), "AuthorisationRoutine's later steps take frames");
    assert!(approved(&h.auth_routine()));
    let c = connection(h.sim.world(), ConnId(1)).unwrap();
    assert_eq!((c.owner_id, c.auth_status_steam.as_str()), (owner, "ok"));
    assert_eq!(fake.state().updated, vec![(ID, format!("player{ID}"))]);
    assert!(fake.ended().is_empty());
    h.disconnect(1);
    assert_eq!(fake.ended(), vec![ID]);
}

#[test]
fn no_response_times_out_after_30_seconds() {
    let (mut h, fake) = waiting(|_| {});
    assert_eq!(kicked(&h.advance(Duration::from_millis(29_900)), 1), None);
    let out = h.advance(Duration::from_millis(200));
    assert_eq!(kicked(&out, 1).as_deref(), Some("Steam Auth Timeout: No auth response"));
    assert_eq!(fake.ended(), vec![ID]);
}

#[test]
fn bans_and_failures_reject_and_end_the_session() {
    for (response, reason) in [
        (AuthResponse::VacBanned, "Steam Auth: vacbanned"),
        (AuthResponse::PublisherBanned, "Steam Auth: gamebanned"),
        (AuthResponse::AuthTicketCanceled, "Steam Auth Failed"),
        (AuthResponse::Invalid, "Steam Auth Failed"),
    ] {
        let (mut h, fake) = waiting(|_| {});
        assert_eq!(answer(&mut h, &fake, response).as_deref(), Some(reason), "{response:?}");
        assert_eq!(fake.ended(), vec![ID], "{response:?}");
    }
}

#[test]
fn steam_timed_out_passes_only_unprivileged_non_strict() {
    let (mut h, fake) = waiting(|_| {});
    fake.respond(ID, ID, AuthResponse::TimedOut);
    h.advance(Duration::from_millis(1));
    assert!(approved(&h.auth_routine()));

    let (mut h, fake) = waiting(|c| c.auth.strict_steam = true);
    assert_eq!(answer(&mut h, &fake, AuthResponse::TimedOut).as_deref(), Some("Steam Auth Failed"));

    let (mut h, fake) = waiting(|c| c.startup = vec![format!("moderatorid {ID}")]);
    assert_eq!(answer(&mut h, &fake, AuthResponse::TimedOut).as_deref(), Some("Steam Auth Failed"));
}

#[test]
fn unauthenticated_connections_time_out() {
    let (mut h, _fake) = harness(|_| {});
    h.connect(1);
    assert_eq!(kicked(&h.advance(Duration::from_secs(59)), 1), None);
    let out = h.advance(Duration::from_secs(2));
    assert_eq!(kicked(&out, 1).as_deref(), Some("Authentication Timed Out"));
}

/// Two players in, both Steam-ok; returns the harness and the fake.
fn two_in() -> (Harness, FakeSteam) {
    let (mut h, fake) = harness(|_| {});
    fake.state().auto = Some(AuthResponse::Ok);
    h.join(1, ID);
    h.join(2, ID + 1);
    h.advance_updates();
    (h, fake)
}

fn chat(out: &[crate::net::NetCommand], conn: u64) -> Vec<String> {
    packets(out, conn)
        .into_iter()
        .filter_map(|p| match p {
            Packet::ConsoleCommandS2C(c) if c.0.starts_with("chat.add") => Some(c.0),
            _ => None,
        })
        .collect()
}

#[test]
fn a_revoked_ticket_kicks_a_connected_player() {
    let (mut h, fake) = two_in();
    fake.respond(ID, ID, AuthResponse::AuthTicketCanceled);
    let out = h.advance(Duration::from_millis(1));
    assert_eq!(kicked(&out, 1).as_deref(), Some("Steam: AuthTicketCanceled"));
    assert!(chat(&out, 2).is_empty());
    // The status was no longer "ok" at the disconnect.
    assert!(fake.ended().is_empty());
}

#[test]
fn an_anticheat_ban_is_announced_once_then_kicks() {
    let (mut h, fake) = two_in();
    fake.respond(ID, ID, AuthResponse::VacBanned);
    let out = h.advance(Duration::from_millis(1));
    assert_eq!(kicked(&out, 1).as_deref(), Some("Steam: VACBanned"));
    let line = format!("chat.add \"2\" \"0\" \"<color=#fff>SERVER</color> Kicking player{ID} (banned by anticheat)\"");
    assert_eq!(chat(&out, 2), vec![line]);

    h.join(3, ID);
    fake.respond(ID, ID, AuthResponse::PublisherBanned);
    let out = h.advance(Duration::from_millis(1));
    assert_eq!(kicked(&out, 3).as_deref(), Some("Steam: PublisherBanned"));
    assert!(chat(&out, 2).is_empty(), "one notice per SteamID");
}

#[test]
fn ok_and_timed_out_for_a_connected_player_are_ignored() {
    let (mut h, fake) = two_in();
    fake.respond(ID, ID, AuthResponse::Ok);
    fake.respond(ID, ID, AuthResponse::TimedOut);
    fake.respond(999, 999, AuthResponse::AuthTicketCanceled);
    let out = h.advance(Duration::from_millis(1));
    assert_eq!(kicked(&out, 1), None);
}
