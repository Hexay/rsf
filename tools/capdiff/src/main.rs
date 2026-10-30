//! capdiff: one player session of a vanilla tap capture against one of ours. See
//! docs/net/CAPDIFF.md.
//!
//! ```text
//! capdiff <vanilla.jsonl> <ours.jsonl> [--vanilla first|last|#N|<conn>] [--ours ...] [--allow FILE] [--names FILE]
//! capdiff dump <capture.jsonl> [--session first|last|#N|<conn>] [--limit N] [--names FILE]
//! capdiff items <capture.jsonl> [--session …] [--ids A,B,…] [--names FILE]
//! capdiff blocks <capture.jsonl> [--session …] [--names FILE]
//! capdiff health <capture.jsonl> [--origin UNIX] [--names FILE]
//! capdiff sessions <capture.jsonl>
//! capdiff spawns <capture.jsonl> [--origin UNIX] [--prefab SUBSTR] [--names FILE]
//! capdiff io <capture.jsonl> [--origin UNIX] [--prefab SUBSTR] [--names FILE]
//! ```
//! Exit 0 when every difference is allow-listed, 1 otherwise, 2 on usage or input errors.

mod allow;
mod cadence;
mod blocks;
mod dump;
mod fields;
mod flatten;
mod health;
mod io;
mod items;
mod report;
mod seq;
mod spawns;

use std::process::ExitCode;

use allow::AllowList;
use capdiff::{names, session};
use names::Names;
use session::Select;

const DEFAULT_NAMES: &str = "out/truth/26139947/stringpool.json";
const DEFAULT_ALLOW: &str = "data/capdiff-allow.toml";

/// One difference; `key` is what the allow-list matches.
pub struct Diff {
    pub key: String,
    pub detail: String,
}

impl Diff {
    pub fn new(key: impl Into<String>, detail: String) -> Self {
        Self {
            key: key.into(),
            detail,
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("capdiff: {e}");
            ExitCode::from(2)
        }
    }
}

struct Opts {
    positional: Vec<String>,
    flags: Vec<(String, String)>,
}

impl Opts {
    fn parse(args: &[String]) -> Result<Self, String> {
        let mut o = Opts {
            positional: Vec::new(),
            flags: Vec::new(),
        };
        let mut it = args.iter();
        while let Some(a) = it.next() {
            if let Some(name) = a.strip_prefix("--") {
                let v = it.next().ok_or_else(|| format!("--{name} needs a value"))?;
                o.flags.push((name.to_owned(), v.clone()));
            } else {
                o.positional.push(a.clone());
            }
        }
        Ok(o)
    }

    fn flag(&self, name: &str) -> Option<&str> {
        self.flags
            .iter()
            .rev()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    fn select(&self, name: &str) -> Result<Select, String> {
        Select::parse(self.flag(name).unwrap_or("first"))
    }

    fn names(&self) -> Result<Names, String> {
        match self.flag("names") {
            Some(p) => Names::load(p),
            None if std::path::Path::new(DEFAULT_NAMES).exists() => Names::load(DEFAULT_NAMES),
            None => Ok(Names::default()),
        }
    }
}

fn run(args: &[String]) -> Result<bool, String> {
    let o = Opts::parse(args)?;
    match o.positional.as_slice() {
        [cmd, path] if cmd == "sessions" => {
            let recs = session::load(path)?;
            for (conn, a, b) in session::player_sessions(&recs) {
                println!("{conn} {:.3}s", b - a);
            }
            Ok(true)
        }
        [cmd, path] if cmd == "blocks" => {
            let recs = session::load(path)?;
            let names = o.names()?;
            let s = session::select(&recs, o.select("session")?, &names)?;
            blocks::print(&s, &names);
            Ok(true)
        }
        [cmd, path] if cmd == "items" => {
            let recs = session::load(path)?;
            let names = o.names()?;
            let s = session::select(&recs, o.select("session")?, &names)?;
            let only = o.flag("ids").map_or(Ok(Vec::new()), |ids| ids.split(',').map(str::parse).collect());
            items::print(&s, &names, &only.map_err(|e| format!("--ids: {e}"))?);
            Ok(true)
        }
        [cmd, path] if cmd == "health" => {
            let origin = o.flag("origin").map(str::parse).transpose().map_err(|e| format!("--origin: {e}"))?;
            health::print(&session::load(path)?, &o.names()?, origin);
            Ok(true)
        }
        [cmd, path] if cmd == "io" => {
            let origin = o.flag("origin").map(str::parse).transpose().map_err(|e| format!("--origin: {e}"))?;
            io::print(&session::load(path)?, &o.names()?, origin, o.flag("prefab"));
            Ok(true)
        }
        [cmd, path] if cmd == "spawns" => {
            let origin = o.flag("origin").map(str::parse).transpose().map_err(|e| format!("--origin: {e}"))?;
            spawns::print(&session::load(path)?, &o.names()?, origin, o.flag("prefab"));
            Ok(true)
        }
        [cmd, path] if cmd == "dump" => {
            let recs = session::load(path)?;
            let s = session::select(&recs, o.select("session")?, &o.names()?)?;
            let limit = o.flag("limit").map_or(Ok(400), str::parse);
            dump::print(&s, limit.map_err(|e| format!("--limit: {e}"))?);
            Ok(true)
        }
        [vanilla, ours] => {
            let names = o.names()?;
            let allow = match o.flag("allow") {
                Some(p) => AllowList::load(p)?,
                None if std::path::Path::new(DEFAULT_ALLOW).exists() => {
                    AllowList::load(DEFAULT_ALLOW)?
                }
                None => AllowList::default(),
            };
            let v = session::select(&session::load(vanilla)?, o.select("vanilla")?, &names)?;
            let s = session::select(&session::load(ours)?, o.select("ours")?, &names)?;
            Ok(report::diff(&v, &s, &allow))
        }
        _ => Err("usage: see tools/capdiff/src/main.rs".into()),
    }
}
