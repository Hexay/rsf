//! Console commands with edge arguments: the user commands a random bot may run (the catalog's
//! deny list holds), and the admin commands bot setup itself uses. Arguments by surface type at
//! their edges, too few or too many, junk words, very long lines, invalid UTF-8.

use rsf_net::junk::WORDS;
use rsf_net::{MessageType, NetWriter};
use serde_json::json;

use super::super::agent::Bot;
use super::super::catalog;
use super::super::rng::Rng;
use super::super::view::View;
use crate::error::Result;

/// Admin commands the bots run in setup (typed args as in surface.json).
const ADMIN: [(&str, &[&str]); 3] = [
    ("inventory.giveid", &["int", "int"]),
    ("inventory.give", &["string", "int"]),
    ("global.teleportpos", &["vector3"]),
];

/// A value of surface type `t`, at its edges most of the time.
fn typed(r: &mut Rng, t: &str, v: &View) -> String {
    let pick = |r: &mut Rng, xs: &[&str]| (*r.pick(xs).unwrap_or(&"")).to_owned();
    let edge = r.chance(0.7);
    match t {
        "int" | "uint" | "long" | "ulong" | "ticks" | "timestamp" if edge => {
            pick(r, &["-1", "0", "2147483648", "-9223372036854775809", "18446744073709551616", "NaN", "1e10", ""])
        }
        "float" if edge => pick(r, &["NaN", "inf", "-inf", "1e39", "-0", "3.4e38", "1e-45"]),
        "bool" => pick(r, &["1", "0", "true", "false", "maybe", "", "-1"]),
        "vector3" if edge => pick(r, &["NaN,NaN,NaN", "1e39,0,0", "inf,-inf,0", "1,2", "", "1e30,1e30,1e30", "0,-1e9,0"]),
        "vector3" => format!("{:.1},{:.1},{:.1}", v.pos.x, v.pos.y + 1.0, v.pos.z),
        "entityid" | "itemid" if edge => pick(r, &["0", "18446744073709551615", "4294967296", "-1"]),
        "entityid" => r.pick(&v.near).map_or_else(|| "0".into(), |n| n.id.to_string()),
        "itemid" => r.pick(&v.items).map_or_else(|| "0".into(), |i| i.uid.to_string()),
        "player" => pick(r, &["rsfbot0", "76561190000000001", "", "\"\"", "*"]),
        "string" if edge => pick(r, WORDS),
        _ => r.below(100).to_string(),
    }
}

/// `(name, arg types)` of every command this scenario may run.
fn commands(bot: &Bot) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = bot
        .sh
        .surface
        .console
        .iter()
        .filter(|c| !c.admin && !c.var && catalog::console_ok(&c.name, c.admin, c.var))
        .map(|c| (c.name.clone(), c.args.clone()))
        .collect();
    out.extend(ADMIN.iter().map(|(n, a)| ((*n).to_owned(), a.iter().map(|s| (*s).to_owned()).collect())));
    out
}

pub async fn run(bot: &mut Bot, r: &mut Rng, seed: u64) -> Result<()> {
    let cmds = commands(bot);
    let Some((name, types)) = r.pick(&cmds).cloned() else { return Ok(()) };
    let v = bot.view();
    let mut args: Vec<String> = types.iter().map(|t| typed(r, t, &v)).collect();
    let mut shape = "typed";
    match r.below(10) {
        0 if !args.is_empty() => {
            args.truncate(r.below(args.len()));
            shape = "too-few";
        }
        1 => {
            let n = 1 + r.below(3);
            args.extend((0..n).map(|_| (*r.pick(WORDS).unwrap_or(&"")).to_owned()));
            shape = "too-many";
        }
        2 if r.chance(0.3) => {
            let n = if r.chance(0.2) { 70_000 } else { 4096 };
            args.push("A".repeat(n));
            shape = "long";
        }
        _ => {}
    }
    let line = std::iter::once(name.clone()).chain(args.iter().cloned()).collect::<Vec<_>>().join(" ");
    let shown: String = line.chars().take(200).collect();
    // Invalid UTF-8 can only go out as a raw packet: `ConsoleCommandC2S` holds a String.
    let garbage = r.chance(0.05);
    let packet = garbage.then(|| {
        let mut b = line.as_bytes().to_vec();
        b.extend([b' ', 0xFF, 0xFE, 0xC0]);
        let mut w = NetWriter::new(MessageType::ConsoleCommand);
        w.u32(b.len() as u32).raw(&b);
        w.finish()
    });
    let label = if garbage { "invalid-utf8" } else { shape };
    let detail = json!({"line": shown, "len": line.len()});
    super::send(bot, (seed, label), &name, detail, 0, |c| match packet {
        Some(p) => c.send_packet(p),
        None => c.console(&line),
    })
    .await
    .map(drop)
}
