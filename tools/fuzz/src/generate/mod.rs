//! The case generator: episode shapes (who joins, dies, leaves, and when the junk comes) and the
//! junk itself, concretized against the live world so ids point at real things.

pub mod console;
pub mod junk;
pub mod mutate;
pub mod surface;
pub mod tick;

use std::collections::{BTreeMap, HashSet};

use crate::case::Op;
use crate::rng::Rng;
use crate::seeds::Seed;

/// SteamIDs given `+moderatorid`: admin episodes draw from these (and so reconnect into each
/// other's sleepers).
pub const ADMINS: [u64; 6] = [
    76_561_190_000_000_001,
    76_561_190_000_000_002,
    76_561_190_000_000_003,
    76_561_190_000_000_004,
    76_561_190_000_000_005,
    76_561_190_000_000_006,
];
const PLAYER_BASE: u64 = 76_561_190_000_500_000;

/// An op, or a placeholder concretized when its turn comes.
#[derive(Debug, Clone)]
pub enum Plan {
    Op(Op),
    Junk { conn: u64 },
    /// Console gives for an admin.
    Setup { conn: u64 },
}

pub struct Gen {
    pub seeds: Vec<Seed>,
    /// RPC names the corpus has samples of.
    pub seed_names: Vec<u32>,
    pub by_name: BTreeMap<u32, Vec<usize>>,
    /// Those and every surface RPC id.
    pub names: Vec<u32>,
    /// Surface RPCs our server handles (`handled.rs`).
    pub hot: Vec<usize>,
    pub console: console::Console,
    pub surface: surface::Surface,
    pub items: Vec<i32>,
    pub shortnames: Vec<String>,
}

impl Gen {
    pub fn new(
        seeds: Vec<Seed>,
        surface: surface::Surface,
        handled: &HashSet<u32>,
        items: Vec<i32>,
        shortnames: Vec<String>,
    ) -> Self {
        let mut by_name: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        let mut cmds = Vec::new();
        for (i, s) in seeds.iter().enumerate() {
            if let Some(n) = s.name {
                by_name.entry(n).or_default().push(i);
            }
            if s.ty == "ConsoleCommand"
                && let Ok(rsf_net::ConsoleCommandC2S(line)) = rsf_net::Payload::decode(&s.raw())
                && let Some(name) = line.split_whitespace().next()
            {
                cmds.push((name.to_lowercase(), Vec::new()));
            }
        }
        cmds.extend(surface.console.iter().map(|c| (c.name.clone(), c.args.clone())));
        let mut names: Vec<u32> = by_name.keys().copied().chain(surface.rpcs.iter().map(|r| r.id)).collect();
        names.sort_unstable();
        names.dedup();
        let seed_names = by_name.keys().copied().collect();
        let hot = (0..surface.rpcs.len()).filter(|&i| handled.contains(&surface.rpcs[i].id)).collect();
        Self { seeds, seed_names, by_name, names, hot, console: console::Console::new(cmds), surface, items, shortnames }
    }

    /// One episode on connection `conn` (and `conn + 1` for two-player episodes).
    pub fn episode(&self, rng: &mut Rng, conn: u64) -> Vec<Plan> {
        let op = Plan::Op;
        let admin = rng.chance(0.5);
        let userid = |rng: &mut Rng, c: u64| {
            if admin { *rng.pick(&ADMINS).unwrap_or(&ADMINS[0]) } else { PLAYER_BASE + c % 64 }
        };
        let junk = |rng: &mut Rng, c: u64, v: &mut Vec<Plan>| {
            for _ in 0..rng.range(1, 24) {
                v.push(Plan::Junk { conn: c });
            }
        };
        let mut v = Vec::new();
        match rng.below(100) {
            // Before any handshake, and from a connection that never connected.
            0..8 => {
                v.push(op(Op::Connect { conn }));
                junk(rng, conn, &mut v);
                v.push(op(Op::Disconnect { conn }));
                junk(rng, conn + 1, &mut v);
            }
            // Dead or wounded.
            8..18 => {
                v.push(op(Op::Join { conn, userid: userid(rng, conn) }));
                v.push(op(Op::Kill { conn, wounded: rng.chance(0.4) }));
                junk(rng, conn, &mut v);
                v.push(op(Op::Probe { conn }));
                v.push(op(Op::Disconnect { conn }));
            }
            // After disconnect: the sleeper stays, the connection is gone.
            18..24 => {
                v.push(op(Op::Join { conn, userid: userid(rng, conn) }));
                v.push(op(Op::Disconnect { conn }));
                junk(rng, conn, &mut v);
            }
            // Two players: junk aimed at the other's entities.
            24..34 => {
                let b = conn + 1;
                v.push(op(Op::Join { conn, userid: userid(rng, conn) }));
                v.push(op(Op::Join { conn: b, userid: PLAYER_BASE + 64 + b % 64 }));
                v.push(Plan::Setup { conn });
                junk(rng, conn, &mut v);
                v.push(op(Op::Probe { conn }));
                v.push(op(Op::Probe { conn: b }));
                v.push(op(Op::Disconnect { conn: b }));
                v.push(op(Op::Disconnect { conn }));
            }
            _ => {
                v.push(op(Op::Join { conn, userid: userid(rng, conn) }));
                if admin {
                    v.push(Plan::Setup { conn });
                }
                junk(rng, conn, &mut v);
                v.push(op(Op::Probe { conn }));
                if rng.chance(0.7) {
                    v.push(op(Op::Disconnect { conn }));
                }
            }
        }
        if rng.chance(0.3) {
            v.push(op(Op::Advance { ms: rng.range(100, 5000) as u64 }));
        }
        v
    }

    /// Admin gives so the junk has items to move, split, drop and use.
    pub fn setup(&self, rng: &mut Rng, conn: u64) -> Vec<Op> {
        let mut lines: Vec<String> = (0..rng.range(1, 4))
            .filter_map(|_| rng.pick(&self.items).map(|id| format!("inventory.giveid {id} {}", rng.range(1, 1000))))
            .collect();
        for _ in 0..rng.range(1, 4) {
            if let Some(name) = rng.pick(KIT) {
                lines.push(format!("inventory.give {name} {}", rng.range(1, 500)));
            }
        }
        lines
            .into_iter()
            .filter_map(|line| {
                let p = rsf_net::Payload::encode(&rsf_net::ConsoleCommandC2S(line.clone())).ok()?;
                Some(Op::send(conn, &p, format!("setup:{line}")))
            })
            .collect()
    }
}

/// Items whose held entities and deployables have the RPC handlers our server implements.
const KIT: &[&str] = &[
    "building.planner", "hammer", "rifle.ak", "ammo.rifle", "pistol.revolver", "ammo.pistol", "bow.hunting",
    "arrow.wooden", "wood", "stones", "metal.fragments", "box.wooden", "box.wooden.large", "furnace",
    "door.hinged.wood", "lock.code", "lock.key", "sleepingbag", "cupboard.tool", "bandage", "syringe.medical",
    "largemedkit", "waterjug", "hatchet", "pickaxe", "spear.wooden", "grenade.f1", "explosive.timed",
    "torch", "campfire", "backpack", "rock", "seed.hemp", "planter.small",
];
