//! `chat.say` (ConVar.Chat.sayImpl / sayAs): global chat to every connection, team chat to the
//! team, the rate limit for players without admin rights, and channels without a team or clan.

use rsf_net::Packet;

use super::craft_fixture::{crafter, lines};
use super::harness::packets;

fn chat2(out: &[crate::net::NetCommand], conn: u64) -> Vec<String> {
    packets(out, conn)
        .into_iter()
        .filter_map(|p| match p {
            Packet::ConsoleCommandS2C(l) if l.0.starts_with("chat.add2") => Some(l.0),
            _ => None,
        })
        .collect()
}

#[test]
fn global_chat_reaches_every_connection_escaped_and_coloured() {
    let mut c = crafter();
    c.h.join(2, 8);
    let out = c.console(r#"chat.say "  hi <b>  ""#);
    let want = "chat.add2 \"0\" \"7\" \"hi <\u{200b}b\u{200b}>\" \"player7\" \"#5af\" \"1\"";
    assert_eq!(chat2(&out, 1), [want]);
    assert_eq!(chat2(&out, 2), [want]);
}

#[test]
fn a_second_message_within_the_wait_is_refused_with_the_new_wait() {
    let mut c = crafter();
    c.console("chat.say one");
    let out = c.console("chat.say two");
    assert!(chat2(&out, 1).is_empty());
    assert_eq!(
        lines(&out),
        [r#"chat.add "2" "0" "You're chatting too fast - try again in 4 seconds""#]
    );
}

#[test]
fn say_without_an_argument_says_text() {
    let mut c = crafter();
    let out = c.console("chat.say");
    assert_eq!(chat2(&out, 1), ["chat.add2 \"0\" \"7\" \"text\" \"player7\" \"#5af\" \"1\""]);
}

#[test]
fn team_chat_reaches_only_the_teams_online_members() {
    let mut c = crafter();
    c.h.join(2, 8);
    c.h.join(3, 9);
    let w = c.h.sim.world_mut();
    let team = crate::teams::create_team(w);
    for id in [7, 8] {
        let p = crate::admin::find_by_id(w, id).unwrap();
        crate::teams::add_player(w, team, p);
    }
    let out = c.console("chat.teamsay hi");
    let want = "chat.add2 \"1\" \"7\" \"hi\" \"player7\" \"#5af\" \"1\"";
    assert_eq!(chat2(&out, 1), [want]);
    assert_eq!(chat2(&out, 2), [want]);
    assert!(chat2(&out, 3).is_empty());
}

#[test]
fn commands_and_other_channels_send_nothing() {
    let mut c = crafter();
    for line in ["chat.say /kill", "chat.teamsay hi", "chat.localsay hi", "chat.clansay hi"] {
        let out = c.console(line);
        assert!(lines(&out).is_empty(), "{line}: {:?}", lines(&out));
    }
}
