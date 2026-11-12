//! Console command lines from every source through one entry point, [`run`]: a player's F1
//! console, the server console (stdin), WebRCON, cfg files and startup arguments. The reply is the return
//! value; the caller delivers it to its source. API and how to add a source: docs/server/ADMIN.md.

pub mod stdin;
pub mod text;

use bevy_ecs::prelude::*;

use crate::conn::connection;
use crate::console_args::{Args, split_args};
use crate::net::ConnId;

/// Where a command line came from (`ConsoleSystem.Option`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// A player's console (`ConsoleNetwork.OnClientCommand`: `Option.Server.FromConnection`).
    Client(ConnId),
    /// The server console, cfg files and startup arguments (`Option.Server`, which sets
    /// `FromRcon`): full rights.
    Server,
    /// A WebRCON client (`Option.Server.Quiet().FromRconConnection`): full rights. `conn` is the
    /// listener's connection id, `name` the command's `Name`.
    Rcon { conn: i32, ip: std::net::IpAddr, name: String },
}

impl Source {
    /// port: ConsoleSystem.Arg.IsAdmin — every non-connection source (`IsRcon`); a connection
    /// when `connected`, `trusted` (authenticated: for us, approved) and auth level ≠ 0.
    #[crate::probe::hit]
    pub fn is_admin(&self, world: &World) -> bool {
        match self {
            Self::Server | Self::Rcon { .. } => true,
            Self::Client(c) => connection(world, *c).is_some_and(|c| c.connected && c.auth_level != 0),
        }
    }

    /// `Arg.Connection`.
    pub fn connection(&self) -> Option<ConnId> {
        match self {
            Self::Client(c) => Some(*c),
            Self::Server | Self::Rcon { .. } => None,
        }
    }
}

/// `ConsoleSystem.Arg`: the parsed line and who ran it.
#[derive(Debug, Clone)]
pub struct Arg {
    pub source: Source,
    /// Full lowercase name, `global.` added when the line has no parent.
    pub name: String,
    /// `FullString`: everything after the name, trimmed.
    pub full: String,
    pub args: Args,
}

impl Arg {
    /// port: ConsoleSystem.Arg.BuildCommand — a name with no `.` (or a space before the first
    /// one) is `global.`; `None` for an empty line or name.
    #[crate::probe::hit]
    pub fn parse(source: Source, line: &str) -> Option<Self> {
        let mut command = line.trim().to_owned();
        let dot = command.find('.');
        if dot.is_none_or(|d| d == 0 || command[..d].contains(' ')) {
            command = format!("global.{command}");
        }
        let start = command.find('.')? + 1;
        let space = command[start..].find(' ').map(|i| i + start);
        let end = space.unwrap_or(command.len());
        if end <= start {
            return None;
        }
        let full = space.map_or(String::new(), |s| command[s + 1..].trim().to_owned());
        Some(Self {
            source,
            name: command[..end].to_lowercase(),
            args: Args(split_args(&full)),
            full,
        })
    }

    /// The `parent.sub` halves of the name.
    pub fn parts(&self) -> (&str, &str) {
        self.name.split_once('.').unwrap_or(("global", &self.name))
    }
}

/// port: ConsoleSystem.RunWithResult — `None` when nothing ran (no such command, or not one this
/// source may run); else the reply, "" for none. Plugin commands first (`+rsf.plugins`), then
/// player commands (they need the caller's player), then the admin commands, then the variables.
#[crate::probe::hit]
pub fn run(world: &mut World, source: &Source, line: &str) -> Option<String> {
    let arg = Arg::parse(source.clone(), line)?;
    if let Some(reply) = crate::plugins::console(world, source, line) {
        return Some(reply);
    }
    let admin = source.is_admin(world);
    if let Source::Client(conn) = source
        && let Some(reply) = crate::conn::console::run_player(world, *conn, &arg, admin)
    {
        return Some(reply.unwrap_or_default());
    }
    if let Some(cmd) = crate::admin::find(&arg.name) {
        return admin.then(|| cmd(world, &arg));
    }
    crate::conn::convars::run(world, &arg.name, &arg.full, admin)
}

/// port: ServerConsole.OnInputText (`ConsoleSystem.Run(Option.Server, …)`) — the reply printed
/// to stdout (and streamed to RCON), or vanilla's "Command '…' not found".
#[crate::probe::hit]
pub fn run_server(world: &mut World, line: &str) -> Option<String> {
    let reply = run(world, &Source::Server, line);
    let printed = match &reply {
        Some(r) if !r.is_empty() => r.trim_end_matches('\n').to_owned(),
        Some(_) => return reply,
        None => format!("Command '{}' not found", line.trim()),
    };
    println!("{printed}");
    crate::rcon::log::console_line(&printed, crate::rcon::LogType::Generic);
    reply
}

/// port: ConsoleSystem.RunFile with `Option.Server.Quiet()` — each non-empty line not starting
/// with `#`, nothing printed.
#[crate::probe::hit]
pub fn run_file(world: &mut World, text: &str) {
    for line in text.split('\n').map(str::trim) {
        if !line.is_empty() && !line.starts_with('#') {
            run(world, &Source::Server, line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_get_global_and_lose_case() {
        let a = Arg::parse(Source::Server, "  BanID 7656 \"a b\" r ").unwrap();
        assert_eq!((a.name.as_str(), a.full.as_str()), ("global.banid", "7656 \"a b\" r"));
        assert_eq!(a.args.0, ["7656", "a b", "r"]);
        assert_eq!(Arg::parse(Source::Server, "server.writecfg").unwrap().parts(), ("server", "writecfg"));
        assert_eq!(Arg::parse(Source::Server, "say a.b").unwrap().name, "global.say");
        assert!(Arg::parse(Source::Server, "   ").is_none());
        assert!(Arg::parse(Source::Server, "x.").is_none());
    }
}
