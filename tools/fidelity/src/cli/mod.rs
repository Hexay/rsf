//! Subcommand dispatch and the shared flag parser.

mod attrib;
mod capture;
mod compare;
mod drawmatch;
mod passes;
mod rdc;
mod settings;
mod statediff;

use std::collections::HashMap;

/// Positional arguments plus `--name value` flags.
pub struct Args {
    pub positional: Vec<String>,
    flags: HashMap<String, String>,
}

impl Args {
    pub fn parse(args: &[String]) -> Result<Self, String> {
        let mut out = Self {
            positional: Vec::new(),
            flags: HashMap::new(),
        };
        let mut it = args.iter();
        while let Some(a) = it.next() {
            match a.strip_prefix("--") {
                Some(name) => {
                    let v = it.next().ok_or_else(|| format!("--{name} needs a value"))?;
                    out.flags.insert(name.to_string(), v.clone());
                }
                None => out.positional.push(a.clone()),
            }
        }
        Ok(out)
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.flags.get(name).map(String::as_str)
    }

    pub fn or<'a>(&'a self, name: &str, default: &'a str) -> &'a str {
        self.get(name).unwrap_or(default)
    }

    pub fn pos(&self, i: usize, what: &str) -> Result<&str, String> {
        self.positional
            .get(i)
            .map(String::as_str)
            .ok_or_else(|| format!("missing {what}"))
    }

    /// Errors on flags outside `known`.
    pub fn only(&self, known: &[&str]) -> Result<(), String> {
        match self.flags.keys().find(|k| !known.contains(&k.as_str())) {
            Some(k) => Err(format!("unknown flag --{k}")),
            None => Ok(()),
        }
    }
}

pub fn run(args: &[String]) -> Result<u8, String> {
    let (cmd, rest) = args.split_first().ok_or("no command")?;
    let a = Args::parse(rest)?;
    match cmd.as_str() {
        "check" => settings::check(&a),
        "settings" => settings::settings(&a),
        "client-args" => settings::client_args(&a),
        "windows" => capture::windows(&a),
        "grab" => capture::grab(&a),
        "capture" => capture::capture(&a),
        "compare" => compare::compare(&a),
        "passes" => passes::passes(&a),
        "drawmatch" => drawmatch::drawmatch(&a),
        "attrib" => attrib::attrib(&a),
        "rdc" => rdc::rdc(&a),
        "statediff" => statediff::statediff(&a),
        "-h" | "--help" | "help" => Err("help".into()),
        other => Err(format!("unknown command {other}")),
    }
}
