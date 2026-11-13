//! CCTV_RC / PoweredRemoteControlEntity identifiers (docs/server/DEPLOYABLES.md § IO graph):
//! `SetID` (Server_SetID, Server_AdminUpdateIdentifier), `UpdateIdentifier` against the RC
//! registry (`RemoteControlEntity.IDInUse`: installed controllables only, which the host answers).

use serde_json::Value;

use crate::env::{self, Env, traced, traced_on};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Camera {
    pub id: u64,
    /// `rcIdentifier`
    pub identifier: String,
    pub is_static: bool,
}

/// port: ComputerStation.IsValidIdentifier
pub fn is_valid_identifier(env: &mut dyn Env, s: &str) -> bool {
    traced_on(env, "ComputerStation.IsValidIdentifier", None, &[("str", Value::from(s))], |_| valid(s))
}

/// `IsValidIdentifier`'s body: 1–32 letters or digits (`char.IsLetterOrDigit`).
pub fn valid(s: &str) -> bool {
    !s.is_empty() && s.chars().count() <= 32 && s.chars().all(char::is_alphanumeric)
}

/// port: RemoteControlEntity.IDInUse — the host's registry.
pub fn id_in_use(env: &mut dyn Env, id: &str) -> bool {
    traced_on(env, "RemoteControlEntity.IDInUse", None, &[("id", Value::from(id))], |env| env.id_in_use(id))
}

/// port: PoweredRemoteControlEntity.CanChangeID — `CanBuild() && IsBuildingAuthed()`.
pub fn can_change_id(env: &mut dyn Env, cam: &Camera, player: u64) -> bool {
    traced(env, "PoweredRemoteControlEntity.CanChangeID", cam.id, &[("player", Value::from(player))], |env| {
        env::can_build(env, player) && traced(env, "BasePlayer.IsBuildingAuthed", player, &[], |env| env.is_building_authed(player))
    })
}

/// `CanChangeID` as a callee (see `Env::answer`).
fn change_check(env: &mut dyn Env, cam: &Camera, player: u64) -> bool {
    match env.answer("PoweredRemoteControlEntity.CanChangeID").and_then(|v| v.as_bool()) {
        Some(b) => traced(env, "PoweredRemoteControlEntity.CanChangeID", cam.id, &[("player", Value::from(player))], |_| b),
        None => can_change_id(env, cam, player),
    }
}

/// port: PoweredRemoteControlEntity.UpdateIdentifier — kept when the id is in use; true when the
/// host sends a network update (not while a save loads).
pub fn update_identifier(env: &mut dyn Env, cam: &mut Camera, new_id: &str) {
    let args = [("newID", Value::from(new_id)), ("clientSend", Value::Bool(false))];
    traced(env, "PoweredRemoteControlEntity.UpdateIdentifier", cam.id, &args, |env| {
        if !id_in_use(env, new_id) {
            cam.identifier = new_id.to_string();
        }
    })
}

/// port: PoweredRemoteControlEntity.SetID — a static camera only with `bypass`; the old id must be
/// empty or valid and the current one, the new one valid. True when it ran `UpdateIdentifier`
/// (the host's network update).
pub fn set_id(env: &mut dyn Env, cam: &mut Camera, player: u64, old: &str, new: &str, bypass: bool) -> bool {
    let args = [("player", Value::from(player)), ("oldID", Value::from(old)), ("newID", Value::from(new)), ("bypassChecks", Value::Bool(bypass))];
    let id = cam.id;
    let mut updated = false;
    traced(env, "PoweredRemoteControlEntity.SetID", id, &args, |env| {
        if (cam.is_static && !bypass) || !(change_check(env, cam, player) || bypass) {
            return;
        }
        if (old.is_empty() || is_valid_identifier(env, old)) && is_valid_identifier(env, new) && old == cam.identifier {
            update_identifier(env, cam, new);
            updated = true;
        }
    });
    updated
}
