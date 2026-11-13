//! What plugins asked for during a managed call, applied once it returned (the host is not
//! re-entered while a call runs).

use bevy_ecs::prelude::*;
use rsf_plugins::Effects;

use crate::conn::chat::{broadcast_to_all_clients, chat_add};

/// Applies `fx`; returns the replies joined by newlines.
pub fn apply(world: &mut World, fx: Effects) -> String {
    for (user, msg) in fx.chat {
        // Oxide.Rust's Server.Broadcast / Player.Message: raw `chat.add 2 0 <msg>`.
        if user == 0 {
            broadcast_to_all_clients(world, "chat.add", &["2".into(), "0".into(), msg]);
        } else if let Some(p) = crate::admin::find_by_id(world, user) {
            chat_add(world, p, msg);
        }
    }
    for (user, line) in fx.client_commands {
        if let Some(p) = crate::admin::find_by_id(world, user) {
            crate::entity::rpc::raw_command(world, p, &line);
        }
    }
    for line in fx.console {
        crate::console::run_server(world, &line);
    }
    fx.replies.join("\n")
}
