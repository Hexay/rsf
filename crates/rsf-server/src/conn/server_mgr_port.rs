//! `ServerMgr` small helpers (ServerMgr.cs:69-75, 522-529, 1780-1798, 1918-1927). Breadth
//! pass: unwired.

use rsf_net::GroupEnter;

use crate::net::{ConnId, Outbox, SendInfo};

/// `ServerMgr.FrameCount` (static) and `runFrameUpdate`.
#[derive(bevy_ecs::prelude::Resource, Debug, Clone, Copy, Default)]
pub struct ServerMgrState {
    pub frame_count: i32,
    pub run_frame_update: bool,
}

/// port: ServerMgr.get_FrameCount
#[crate::probe::hit]
pub fn frame_count(s: &ServerMgrState) -> i32 {
    s.frame_count
}

/// port: ServerMgr.set_FrameCount — `Update` sets it to `Time.frameCount` once `runFrameUpdate`.
#[crate::probe::hit]
pub fn set_frame_count(s: &mut ServerMgrState, frame: i32) {
    s.frame_count = frame;
}

/// port: ServerMgr.get_runFrameUpdate — set once the server opened (`OpenConnection`).
#[crate::probe::hit]
pub fn run_frame_update(s: &ServerMgrState) -> bool {
    s.run_frame_update
}

/// port: ServerMgr.set_runFrameUpdate
#[crate::probe::hit]
pub fn set_run_frame_update(s: &mut ServerMgrState, on: bool) {
    s.run_frame_update = on;
}

/// port: ServerMgr.IsClientBranchAllowed — a release server refuses only `main` clients.
#[crate::probe::hit]
pub fn is_client_branch_allowed(server_branch: &str, client_branch: &str) -> bool {
    if server_branch == "release" {
        return client_branch != "main";
    }
    true
}

/// port: ServerMgr.get_AvailableSlots — `maxplayers` less the active players and the queue's
/// reserved slots (may go negative).
#[crate::probe::hit]
pub fn available_slots(max_players: i32, active_players: i32, reserved: i32) -> i32 {
    max_players - active_players - reserved
}

/// port: ServerMgr.GamemodeName — the active game mode's `shortname`, else "rust". TODO(exact):
/// ours runs no `BaseGameMode`.
#[crate::probe::hit]
pub fn gamemode_name(active: Option<&str>) -> String {
    active.unwrap_or("rust").to_owned()
}

/// port: ServerMgr.GamemodeTitle — the active game mode's `gamemodeTitle`, else "Survival".
#[crate::probe::hit]
pub fn gamemode_title(active: Option<&str>) -> String {
    active.unwrap_or("Survival").to_owned()
}

/// port: ServerMgr.OnEnterVisibility — `GroupEnter` to the connection.
#[crate::probe::hit]
pub fn on_enter_visibility(outbox: &mut Outbox, conn: ConnId, group: u32) {
    outbox.send_payload(conn, &GroupEnter(group), SendInfo::RELIABLE);
}
