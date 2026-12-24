//! Console command lines from every source through one entry point, [`run`]: a player's F1
//! console, the server console (stdin), WebRCON, cfg files and startup arguments. The reply is the return
//! value; the caller delivers it to its source. API and how to add a source: docs/server/ADMIN.md.

pub mod cfg_files;
pub mod stdin;
pub mod text;

use bevy_ecs::prelude::*;

use crate::conn::connection;
use crate::conn::convars::ConsoleVars;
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
    /// A powered CommandBlock (`Option.Server` with `FromCommandBlock`): the server's rights
    /// except `RconOnly`.
    CommandBlock,
}

impl Source {
    /// port: ConsoleSystem.Arg.IsAdmin — every non-connection source (`IsRcon`); a connection
    /// when `connected`, `trusted` (authenticated: for us, approved) and auth level ≠ 0.
    #[crate::probe::hit]
    pub fn is_admin(&self, world: &World) -> bool {
        match self {
            Self::Server | Self::Rcon { .. } | Self::CommandBlock => true,
            Self::Client(c) => connection(world, *c).is_some_and(|c| c.connected && c.auth_level != 0),
        }
    }

    /// `Arg.Connection`.
    pub fn connection(&self) -> Option<ConnId> {
        match self {
            Self::Client(c) => Some(*c),
            Self::Server | Self::Rcon { .. } | Self::CommandBlock => None,
        }
    }

    /// `Connection != null || Option.FromCommandBlock`: `RconOnly` commands are refused.
    pub fn rcon_restricted(&self) -> bool {
        matches!(self, Self::Client(_) | Self::CommandBlock)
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
    /// The line named no parent: [`Arg::resolve`] may find it in any class.
    pub bare: bool,
}

impl Arg {
    /// port: ConsoleSystem.Arg.BuildCommand — a name with no `.` (or a space before the first
    /// one) is `global.`; `None` for an empty line or name.
    #[crate::probe::hit]
    pub fn parse(source: Source, line: &str) -> Option<Self> {
        let mut command = line.trim().to_owned();
        let dot = command.find('.');
        let bare = dot.is_none_or(|d| d == 0 || command[..d].contains(' '));
        if bare {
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
            bare,
        })
    }

    /// `BuildCommand`'s `Index.Server.Find`: the name becomes the entry's; false when vanilla has none.
    pub fn resolve(&mut self, vars: &ConsoleVars) -> bool {
        let found = vars.index().find(&self.name, self.bare).map(str::to_owned);
        let known = found.is_some();
        self.name = found.unwrap_or_else(|| std::mem::take(&mut self.name));
        known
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
    let mut arg = Arg::parse(source.clone(), line)?;
    if let Some(vars) = world.get_resource::<ConsoleVars>() {
        arg.resolve(vars);
    }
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
    crate::conn::convars::run(world, &arg.name, &arg.full, admin, source.rcon_restricted())
}

/// port: ServerConsole.OnInputText (`ConsoleSystem.Run(Option.Server, …)`) — the reply printed
/// to stdout (and streamed to RCON), or vanilla's "Command '…' not found".
#[crate::probe::hit]
pub fn run_server(world: &mut World, line: &str) -> Option<String> {
    run_printed(world, &Source::Server, line)
}

/// [`run`] with `Option.PrintOutput`: the reply, else "Command '…' not found", to stdout and RCON.
pub fn run_printed(world: &mut World, source: &Source, line: &str) -> Option<String> {
    let reply = run(world, source, line);
    let printed = match &reply {
        Some(r) if !r.is_empty() => r.trim_end_matches('\n').to_owned(),
        Some(_) => return reply,
        None => format!("Command '{}' not found", line.trim()),
    };
    println!("{printed}");
    crate::rcon::log::console_line(&printed, crate::rcon::LogType::Generic);
    reply
}

/// port: ConsoleSystem.RunFile with `Option.Server.Quiet()` — each [`file_lines`] line, nothing printed.
#[crate::probe::hit]
pub fn run_file(world: &mut World, text: &str) {
    for line in file_lines(text) {
        run(world, &Source::Server, line);
    }
}

/// A cfg file's commands: its trimmed lines, but for empty ones and those starting with `#`.
pub fn file_lines(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n').map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'))
}
