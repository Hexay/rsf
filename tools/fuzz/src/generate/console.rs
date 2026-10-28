//! Console commands with junk arguments: every command our server runs, every one the corpus
//! clients sent, and the surface's.

use crate::rng::Rng;
use crate::view::View;

/// What `conn::console` and its callees dispatch (craft.*, inventory.give*, decay.*).
pub const OURS: &[&str] = &[
    "global.teleportpos",
    "teleportpos",
    "global.respawn",
    "respawn",
    "server.save",
    "global.respawn_sleepingbag",
    "global.respawn_sleepingbag_remove",
    "global.combatlog",
    "server.combatlog_outgoing",
    "inventory.endloot",
    "inventory.give",
    "inventory.giveid",
    "inventory.giveto",
    "inventory.giveall",
    "craft.add",
    "craft.cancel",
    "craft.canceltask",
    "craft.fasttracktask",
    "decay.tick",
    "decay.scale",
    "decay.upkeep",
    "decay.upkeep_period_minutes",
    "decay.upkeep_grief_protection",
    "decay.upkeep_heal_scale",
    "decay.upkeep_inside_decay_scale",
    "decay.outside_test_range",
    "decay.delay_override",
    "decay.duration_override",
    "decay.upkeep_group_window_hours",
    "decay.upkeep_group_max_multiplier",
    "decay.upkeep_group_history_max",
    "decay.upkeep_lock_min_users",
    "decay.high_wall_upkeep",
];

const WORDS: &[&str] = &[
    "", "0", "-1", "1", "2147483647", "2147483648", "-2147483649", "4294967296", "9223372036854775807",
    "NaN", "nan", "inf", "-Infinity", "1e40", "-0", "0x10", "1.5", "true", "\"\"", "\"", "main", "belt", "wear",
    "3", "99999999", "-99999999", ",", "1,2", "NaN,NaN,NaN", "1e38,1e38,1e38", "0,-1e9,0", "\u{0}", "\u{202e}",
    "ﾟ", "🦀", "\\", "%s%n", "\r\n",
];

pub struct Console {
    /// Every known command with its surface arg types (empty: unknown).
    pub all: Vec<(String, Vec<String>)>,
}

impl Console {
    pub fn new(mut extra: Vec<(String, Vec<String>)>) -> Self {
        let mut all: Vec<(String, Vec<String>)> = OURS.iter().map(|s| ((*s).to_owned(), Vec::new())).collect();
        all.append(&mut extra);
        // Typed entries first, so the dedup keeps them.
        all.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.len().cmp(&a.1.len())));
        all.dedup_by(|a, b| a.0 == b.0);
        Self { all }
    }

    /// Half the time one of the commands our server runs, else any known one.
    pub fn junk(&self, rng: &mut Rng, view: &View, items: &[i32], shortnames: &[String]) -> String {
        let (mut line, types) = if rng.chance(0.5) {
            ((*rng.pick(OURS).unwrap_or(&"")).to_owned(), Vec::new())
        } else {
            rng.pick(&self.all).cloned().unwrap_or_default()
        };
        if !types.is_empty() && rng.chance(0.6) {
            for t in &types {
                line.push(' ');
                line.push_str(&typed(rng, t, view));
            }
        } else {
            for _ in 0..rng.below(5) {
                line.push(' ');
                line.push_str(&self.arg(rng, view, items, shortnames));
            }
        }
        if rng.chance(0.03) {
            line.push(' ');
            line.push_str(&"A".repeat(rng.range(1000, 200_000)));
        }
        // Vanilla's admin gives take a negative amount unchecked (ConVar.Inventory.give), so a
        // negative stack from one is parity, and would mask a negative amount from an RPC.
        if line.starts_with("inventory.give") {
            line = line.replace('-', "");
        }
        line
    }

    fn arg(&self, rng: &mut Rng, view: &View, items: &[i32], shortnames: &[String]) -> String {
        match rng.below(7) {
            0 => rng.pick(items).map_or_else(String::new, i32::to_string),
            1 => rng.pick(shortnames).cloned().unwrap_or_default(),
            2 => rng.pick(&view.entities).map_or_else(String::new, u64::to_string),
            3 => rng.pick(&view.items).map_or_else(String::new, u64::to_string),
            4 => format!("{},{},{}", rng.u64() as i32, rng.u64() as f32, rng.u64() as i16),
            _ => (*rng.pick(WORDS).unwrap_or(&"")).to_owned(),
        }
    }
}

/// A value of surface type `t`, at its edges half the time.
fn typed(rng: &mut Rng, t: &str, view: &View) -> String {
    let edge = rng.chance(0.5);
    let pick = |rng: &mut Rng, v: &[&str]| (*rng.pick(v).unwrap_or(&"")).to_owned();
    match t {
        "int" | "uint" | "long" | "ulong" | "ticks" | "timestamp" if edge => {
            pick(rng, &["-1", "2147483648", "-9223372036854775809", "18446744073709551616", "NaN", ""])
        }
        "int" | "uint" | "long" | "ulong" | "ticks" | "timestamp" => rng.below(100).to_string(),
        "float" if edge => pick(rng, &["NaN", "inf", "-inf", "1e39", "-0", "3.4e38"]),
        "float" => format!("{:.2}", rng.below(1000) as f32 / 10.0),
        "bool" => pick(rng, &["1", "0", "true", "false", "maybe", ""]),
        "vector3" if edge => pick(rng, &["NaN,NaN,NaN", "1e39,0,0", "inf,-inf,0", "1,2", ""]),
        "vector3" => format!("{},{},{}", rng.below(100), rng.below(100), rng.below(100)),
        "entityid" | "itemid" => rng.pick(&view.entities).map_or_else(|| "0".into(), u64::to_string),
        "player" => pick(rng, &["fuzz", "76561190000000001", "", "\"\""]),
        _ => pick(rng, WORDS),
    }
}
