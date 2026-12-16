//! `ConVar.Chat.History`: every recorded chat line (player chat, broadcasts, player actions), kept
//! for `chat.tail` / `chat.search` and sent to RCON as it is recorded.

use std::collections::VecDeque;

use bevy_ecs::prelude::*;

use crate::console::Arg;
use crate::rcon::ChatEntry;

/// `Chat.History`'s `CircularBuffer<ChatEntry>`: oldest first, the oldest dropped when full.
#[derive(Resource, Debug)]
pub struct ChatHistory {
    capacity: usize,
    entries: VecDeque<ChatEntry>,
}

impl Default for ChatHistory {
    /// The static initializer's `new CircularBuffer(historysize)` (1000 before any cfg loads).
    fn default() -> Self {
        Self { capacity: 1000, entries: VecDeque::new() }
    }
}

impl ChatHistory {
    fn push_back(&mut self, ce: ChatEntry) {
        if self.entries.len() == self.capacity {
            self.entries.pop_front();
        }
        self.entries.push_back(ce);
    }
}

/// port: ConVar.Chat.Record — a changed `max(chat.historysize, 10)` rebuilds the buffer at that size
/// (a smaller one keeps the newest), the entry is pushed, then `RCon.Broadcast(Chat, ce)`.
#[crate::probe::hit]
pub fn record(world: &mut World, ce: ChatEntry) {
    let num = crate::conn::convars::int(world, "chat.historysize", 1000).max(10) as usize;
    let mut h = world.get_resource_or_insert_with(ChatHistory::default);
    if h.capacity != num {
        let old = std::mem::take(&mut h.entries);
        h.capacity = num;
        for item in old {
            h.push_back(item);
        }
    }
    h.push_back(ce);
    let world: &World = world;
    let h = world.resource::<ChatHistory>();
    crate::rcon::broadcast_chat(world, &h.entries[h.entries.len() - 1]);
}

/// `ChatEntry` with `Time = Epoch.Current`, then [`record`].
pub fn record_now(world: &mut World, channel: i32, message: String, user_id: String, username: String, color: String) {
    let time = crate::users::now(world);
    record(world, ChatEntry { channel, message, user_id, username, color, time });
}

/// port: ConVar.Chat.tail — the last `arg0` (default 200) entries as indented JSON.
#[crate::probe::hit]
pub fn tail(world: &mut World, arg: &Arg) -> String {
    let n = arg.args.int(0, 200);
    let entries = history(world);
    let skip = (entries.len() as i64 - i64::from(n)).max(0) as usize;
    json(entries.iter().skip(skip))
}

/// port: ConVar.Chat.search — the entries whose message (under 4096 UTF-16 units) holds `arg0`,
/// ignoring case; none without an argument. TODO(exact): InvariantCulture IgnoreCase IndexOf (ICU
/// ignorables such as the zero-width space EscapeRichText inserts), not Unicode lowercase.
#[crate::probe::hit]
pub fn search(world: &mut World, arg: &Arg) -> String {
    let Some(needle) = arg.args.0.first().map(|s| s.to_lowercase()) else {
        return json(std::iter::empty());
    };
    json(
        history(world)
            .iter()
            .filter(|x| x.message.encode_utf16().count() < 4096 && x.message.to_lowercase().contains(&needle)),
    )
}

fn history(world: &World) -> &VecDeque<ChatEntry> {
    static EMPTY: VecDeque<ChatEntry> = VecDeque::new();
    world.get_resource::<ChatHistory>().map_or(&EMPTY, |h| &h.entries)
}

/// `ReplyWithObject(IEnumerable<ChatEntry>)`: Newtonsoft, indented.
fn json<'a>(entries: impl Iterator<Item = &'a ChatEntry>) -> String {
    serde_json::to_string_pretty(&entries.collect::<Vec<_>>()).unwrap_or_default()
}
