//! `bans.cfg` / `users.cfg`: console scripts (`banid`, `ownerid`, `moderatorid`, `skipqueueid`
//! lines) run at boot, rewritten whole by every saving command. Byte-compatible with vanilla's.

use std::path::Path;

use bevy_ecs::prelude::*;

use super::{ServerUsers, User, UserGroup};
use crate::console_args::quote_safe;

/// port: ServerUsers.Load — clear, then `bans.cfg` and `users.cfg` run as quiet server-console
/// scripts. Nothing without a cfg dir.
#[crate::probe::hit]
pub fn load(world: &mut World) {
    let Some(dir) = world.get_resource_mut::<ServerUsers>().and_then(|mut u| {
        u.clear();
        u.dir.clone()
    }) else {
        return;
    };
    for file in ["bans.cfg", "users.cfg"] {
        let path = dir.join(file);
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        if !text.is_empty() {
            tracing::info!("Running {}", path.display());
            crate::console::run_file(world, &text);
        }
    }
}

/// port: ServerUsers.Save — expired entries dropped, then both files rewritten (the cfg dir
/// created as `GetServerFolder` does). Bans noted "EAC" are not written.
#[crate::probe::hit]
pub fn save(world: &mut World) {
    let now = super::now(world);
    let Some(mut users) = world.get_resource_mut::<ServerUsers>() else {
        return;
    };
    users.remove_expired(now);
    let Some(dir) = users.dir.clone() else {
        return;
    };
    let bans: String = users
        .all(UserGroup::Banned, now)
        .filter(|u| u.notes != "EAC")
        .map(|u| format!("{} {}\r\n", line("banid", u), u.expiry))
        .collect();
    let mut groups = String::new();
    for (cmd, g) in [("ownerid", UserGroup::Owner), ("moderatorid", UserGroup::Moderator), ("skipqueueid", UserGroup::SkipQueue)] {
        for u in users.all(g, now) {
            groups.push_str(&line(cmd, u));
            groups.push_str("\r\n");
        }
    }
    if let Err(e) = write(&dir, &bans, &groups) {
        tracing::error!("ServerUsers.Save {}: {e}", dir.display());
    }
}

/// `<cmd> <id> "<username>" "<notes>"`, both values sanitized and quoted.
fn line(cmd: &str, u: &User) -> String {
    let (name, notes) = (sanitize_config_value(&u.username), sanitize_config_value(&u.notes));
    format!("{cmd} {} {} {}", u.steamid, quote_safe(&name), quote_safe(&notes))
}

fn write(dir: &Path, bans: &str, users: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join("bans.cfg"), bans)?;
    std::fs::write(dir.join("users.cfg"), users)
}

/// port: ConsoleSystem.SanitizeConfigValue — line breaks removed.
#[crate::probe::hit]
fn sanitize_config_value(s: &str) -> String {
    s.replace(['\r', '\n'], "")
}
