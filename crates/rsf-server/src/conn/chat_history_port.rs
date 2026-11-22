//! `ConVar.Chat.History` and `Record` / `RecordPlayerAction` (ConVar/Chat.cs:101-111, 426-440).
//! Breadth pass: unwired; the live chat only broadcasts to RCON (`rcon::chat`).

use std::collections::VecDeque;

use bevy_ecs::prelude::*;

use crate::rcon::ChatEntry;

/// `ChatChannel.Server`.
const SERVER_CHANNEL: i32 = 2;

/// `Chat.History`: a `CircularBuffer` of the last `max(historysize, 10)` entries.
#[derive(Resource, Debug, Default)]
pub struct ChatHistory {
    pub capacity: usize,
    pub entries: VecDeque<ChatEntry>,
}

impl ChatHistory {
    fn push_back(&mut self, ce: ChatEntry) {
        if self.capacity == 0 {
            return;
        }
        if self.entries.len() >= self.capacity {
            self.entries.pop_front();
        }
        self.entries.push_back(ce);
    }
}

/// port: ConVar.Chat.Record — a resized buffer keeps the newest that fit; the entry is pushed and
/// returned for `RCon.Broadcast(Chat, …)`.
#[crate::probe::hit]
pub fn record<'a>(h: &'a mut ChatHistory, ce: ChatEntry, historysize: i32) -> &'a ChatEntry {
    let num = historysize.max(10) as usize;
    if h.capacity != num {
        let old = std::mem::take(&mut h.entries);
        h.capacity = num;
        for item in old {
            h.push_back(item);
        }
    }
    h.push_back(ce);
    &h.entries[h.entries.len() - 1]
}

/// port: ConVar.Chat.RecordPlayerAction — a server-channel entry about `subject`
/// (`(UserIDString, displayName)`; none: "0" / "SERVER").
#[crate::probe::hit]
pub fn record_player_action<'a>(h: &'a mut ChatHistory, message: &str, subject: Option<(String, String)>, now: i64, historysize: i32) -> &'a ChatEntry {
    let (user_id, username) = subject.unwrap_or_else(|| ("0".to_owned(), "SERVER".to_owned()));
    let ce = ChatEntry {
        channel: SERVER_CHANNEL,
        message: message.to_owned(),
        user_id,
        username,
        color: "#eee".to_owned(),
        time: now,
    };
    record(h, ce, historysize)
}
