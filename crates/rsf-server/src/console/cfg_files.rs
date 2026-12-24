//! `serverauto.cfg` and `server.cfg` of the server's cfg folder: `server.readcfg`, `server.writecfg`
//! and the reading and writing every cfg file shares. The boot's own read: `config::boot`.

use std::io::{Error, ErrorKind, Result, Write};
use std::path::Path;

use bevy_ecs::prelude::World;

use super::Arg;
use crate::conn::convars::ConsoleVars;
use crate::users::ServerUsers;

/// port: ConVar.Server.readcfg — `serverauto.cfg`, then `server.cfg`, each through `run_file` when it
/// exists. An unreadable file ends it (vanilla's exception), what ran before stays.
#[crate::probe::hit]
pub fn read_cfg(dir: &Path, mut run_file: impl FnMut(&Path, &str)) -> Result<&'static str> {
    std::fs::create_dir_all(dir)?;
    for file in ["serverauto.cfg", "server.cfg"] {
        let path = dir.join(file);
        if let Some(text) = read_all_text(&path)? {
            run_file(&path, &text);
        }
    }
    Ok("Server Config Loaded")
}

/// `server.readcfg` on the running server.
pub fn readcfg_command(world: &mut World, _: &Arg) -> String {
    let Some(dir) = cfg_dir(world) else { return "No cfg folder (rsf.cfgdir none)".into() };
    let mut texts = Vec::new();
    let reply = read_cfg(&dir, |_, text| texts.push(text.to_owned()));
    for text in texts {
        // Gotcha: a `server.readcfg` line would run this again without end (vanilla's stack overflows)
        let again = |l: &str| Arg::parse(super::Source::Server, l).is_some_and(|a| matches!(a.parts(), ("server" | "global", "readcfg")));
        let lines: Vec<&str> = super::file_lines(&text).filter(|l| !again(l)).collect();
        super::run_file(world, &lines.join("\n"));
    }
    reply.map_or_else(|e| failed("server.readcfg", &e), str::to_owned)
}

/// port: ConVar.Server.writecfg — `serverauto.cfg` from the live variables, then `ServerUsers.Save`.
#[crate::probe::hit]
pub fn writecfg(world: &mut World, _: &Arg) -> String {
    if let (Some(dir), Some(vars)) = (cfg_dir(world), world.get_resource::<ConsoleVars>())
        && let Err(e) = write_auto(&dir, vars)
    {
        return failed("server.writecfg", &e);
    }
    crate::users::cfg::save(world);
    "Config Saved".into()
}

/// `serverauto.cfg`, whole: only the saved variables, so a comment or an unknown line in it goes, as in vanilla.
pub fn write_auto(dir: &Path, vars: &ConsoleVars) -> Result<()> {
    write_all_text(&dir.join("serverauto.cfg"), &vars.save_to_config_string())
}

fn cfg_dir(world: &World) -> Option<std::path::PathBuf> {
    world.get_resource::<ServerUsers>()?.dir.clone()
}

/// `ConsoleSystem.Internal`'s reply for a command that threw.
fn failed(name: &str, e: &Error) -> String {
    tracing::error!("{name}: {e}");
    format!("Error: {name} - {e}")
}

/// `File.Exists` + `File.ReadAllText`: `None` without the file; UTF-8 unless a byte order mark says
/// UTF-16, bad bytes as U+FFFD.
pub fn read_all_text(path: &Path) -> Result<Option<String>> {
    if !path.is_file() {
        return Ok(None);
    }
    let bytes = std::fs::read(path)?;
    let utf16 = |b: &[u8], unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| unit(*c)).collect();
        String::from_utf16_lossy(&units)
    };
    Ok(Some(match bytes.as_slice() {
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xff, 0xfe, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => utf16(rest, u16::from_be_bytes),
        all => String::from_utf8_lossy(all).into_owned(),
    }))
}

/// `File.WriteAllText` through a temporary file and a rename, so a crash leaves the old file or the new
/// one. As vanilla's, it fails on a file this process may not write, and writes through a symlink.
pub fn write_all_text(path: &Path, text: &str) -> Result<()> {
    let dir = path.parent().ok_or(ErrorKind::InvalidInput)?;
    std::fs::create_dir_all(dir)?;
    let target = if path.exists() { path.canonicalize()? } else { path.to_owned() };
    let old = match std::fs::OpenOptions::new().write(true).open(&target) {
        Ok(f) => Some(f.metadata()?.permissions()),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let mut name = target.file_name().ok_or(ErrorKind::InvalidInput)?.to_owned();
    name.push(".tmp");
    let tmp = target.with_file_name(name);
    let written = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        if let Some(p) = old {
            f.set_permissions(p)?;
        }
        f.sync_all()?;
        std::fs::rename(&tmp, &target)
    })();
    if written.is_err() {
        _ = std::fs::remove_file(&tmp);
    }
    written
}
