//! One junk op (or a short burst), concretized against the live world.

use bevy_ecs::prelude::*;
use rsf_net::{ConsoleCommandC2S, MessageType, Payload, RpcMessage};

use super::Gen;
use super::mutate::{RPC_HEADER, entity_of, mutate, set_entity, set_name, swap_ids};
use crate::case::{Op, hex};
use crate::rng::Rng;
use crate::seeds::Seed;
use crate::view::View;

impl Gen {
    pub fn junk(&self, rng: &mut Rng, world: &mut World, view: &View, conn: u64) -> Vec<Op> {
        let one = |p: Vec<u8>, note: String| vec![Op::send(conn, &p, note)];
        match rng.below(100) {
            0..14 => self.seed(rng, view).map_or_else(Vec::new, |(p, n)| one(p, n)),
            30..40 => self.held(rng, world, view, conn),
            14..30 | 40..42 => {
                let Some((mut p, n)) = self.seed(rng, view) else { return Vec::new() };
                let keep = if p.first() == Some(&MessageType::RPCMessage.wire()) { RPC_HEADER } else { 1 };
                let other = self.any_seed(rng).map(Seed::raw);
                let mut how = Vec::new();
                for _ in 0..rng.range(1, 4) {
                    how.push(mutate(rng, &mut p, keep, other.as_deref()));
                }
                one(p, format!("{n} mut:{}", how.join("+")))
            }
            42..46 => {
                let Some((mut p, n)) = self.rpc_seed(rng, view) else { return Vec::new() };
                let pool: Vec<u64> = view.items.iter().chain(&view.containers).chain(&view.entities).copied().collect();
                let k = swap_ids(rng, &mut p, RPC_HEADER, |r| {
                    if r.chance(0.15) { r.u64() } else { r.pick(&pool).copied().unwrap_or(0) }
                });
                one(p, format!("{n} ids:{k}"))
            }
            // A real RPC on an entity of another type.
            46..52 => {
                let Some((mut p, n)) = self.rpc_seed(rng, view) else { return Vec::new() };
                let types: Vec<&Vec<u64>> = view.by_type.values().collect();
                if let Some(v) = rng.pick(&types).copied()
                    && let Some(id) = rng.pick(v)
                {
                    set_entity(&mut p, *id);
                }
                one(p, format!("{n} wrongtype"))
            }
            // A known RPC name with another name's arguments.
            52..56 => {
                let Some((mut p, n)) = self.rpc_seed(rng, view) else { return Vec::new() };
                let name = rng.pick(&self.names).copied().unwrap_or(0);
                set_name(&mut p, name);
                one(p, format!("{n} rename:{name}"))
            }
            56..66 => super::tick::junk(world, conn, view, rng).map_or_else(Vec::new, |(p, n)| one(p, n)),
            66..74 => {
                let line = self.console.junk(rng, view, &self.items, &self.shortnames);
                let short: String = line.chars().take(60).collect();
                ConsoleCommandC2S(line).encode().map_or_else(|_| Vec::new(), |p| one(p, format!("console:{short}")))
            }
            74..78 => {
                let Some((p, n)) = self.seed(rng, view) else { return Vec::new() };
                let k = *rng.pick(&[50u32, 200, 1000, 3000]).unwrap_or(&50);
                vec![Op::Flood { conn, hex: hex(&p), n: k, note: format!("flood:{n}") }]
            }
            // Reordered, duplicated burst of real packets.
            78..82 => {
                let mut burst: Vec<(Vec<u8>, String)> = (0..rng.range(2, 6)).filter_map(|_| self.seed(rng, view)).collect();
                for i in (1..burst.len()).rev() {
                    burst.swap(i, rng.below(i + 1));
                }
                if let Some(d) = burst.first().cloned() {
                    burst.push(d);
                }
                burst.into_iter().map(|(p, n)| Op::send(conn, &p, format!("burst:{n}"))).collect()
            }
            82..92 => match self.surface.rpc(rng, view, &self.hot) {
                Some((p, n)) => one(p, n),
                None => self.junk(rng, world, view, conn),
            },
            92..96 => {
                let n = rng.range(0, 64);
                let mut p = rng.bytes(n);
                if let Some(b) = p.first_mut()
                    && rng.chance(0.7)
                {
                    *b = 140 + rng.below(40) as u8;
                }
                one(p, "garbage".into())
            }
            _ => self.oversized(rng, view).map_or_else(Vec::new, |(p, n)| one(p, n)),
        }
    }

    /// Equip one of our held items, then RPCs its type takes (surface-shaped or a corpus
    /// sample on the same prefab), some mutated.
    fn held(&self, rng: &mut Rng, world: &mut World, view: &View, conn: u64) -> Vec<Op> {
        let Some(&(uid, held)) = rng.pick(&view.held) else { return Vec::new() };
        let mut ops: Vec<Op> = super::tick::equip(world, conn, uid).map(|t| Op::send(conn, &t, "held:equip")).into_iter().collect();
        let prefab = view.prefab_of(held);
        let samples: Vec<&Seed> = self.seeds.iter().filter(|s| s.name.is_some() && s.prefab.is_some() && s.prefab == prefab).collect();
        for _ in 0..rng.range(1, 4) {
            let r = match rng.pick(&samples) {
                Some(s) if rng.chance(0.5) => {
                    let mut p = s.raw();
                    set_entity(&mut p, held);
                    Some((p, format!("rpc:{}", s.name.unwrap_or(0))))
                }
                _ => self.surface.rpc_on(rng, view, held),
            };
            if let Some((mut p, n)) = r {
                if rng.chance(0.4) {
                    mutate(rng, &mut p, RPC_HEADER, None);
                }
                ops.push(Op::send(conn, &p, format!("held:{n}")));
            }
        }
        ops
    }

    fn any_seed(&self, rng: &mut Rng) -> Option<&Seed> {
        rng.pick(&self.seeds)
    }

    /// A corpus packet, an RPC aimed at our world.
    fn seed(&self, rng: &mut Rng, view: &View) -> Option<(Vec<u8>, String)> {
        if rng.chance(0.75) {
            return self.rpc_seed(rng, view);
        }
        let s = self.any_seed(rng)?;
        let mut p = s.raw();
        if s.name.is_some() {
            let id = self.target(rng, s, &p, view);
            set_entity(&mut p, id);
        }
        Some((p, format!("seed:{}", s.ty)))
    }

    fn rpc_seed(&self, rng: &mut Rng, view: &View) -> Option<(Vec<u8>, String)> {
        let name = *rng.pick(&self.seed_names)?;
        let s = &self.seeds[*rng.pick(self.by_name.get(&name)?)?];
        let mut p = s.raw();
        let id = self.target(rng, s, &p, view);
        set_entity(&mut p, id);
        Some((p, format!("rpc:{name}")))
    }

    /// Our entity matching the seed's target: own player, same prefab or declaring type, same id.
    fn target(&self, rng: &mut Rng, s: &Seed, raw: &[u8], view: &View) -> u64 {
        if s.own
            && rng.chance(0.85)
            && let Some(own) = view.own
        {
            return own;
        }
        let like = s.prefab.and_then(|p| view.by_prefab.get(&p)).or_else(|| s.on.as_ref().and_then(|t| view.by_type.get(t)));
        if let Some(v) = like
            && rng.chance(0.8)
            && let Some(id) = rng.pick(v)
        {
            return *id;
        }
        let orig = entity_of(raw).unwrap_or(0);
        if view.entities.binary_search(&orig).is_ok() && rng.chance(0.7) {
            return orig;
        }
        match rng.below(4) {
            0 => view.own.unwrap_or(orig),
            1 => *rng.pick(&[0, 1, u64::MAX, 1 << 32]).unwrap_or(&0),
            _ => rng.pick(&view.entities).copied().unwrap_or(orig),
        }
    }

    /// RPC arguments or a console line far past any limit.
    fn oversized(&self, rng: &mut Rng, view: &View) -> Option<(Vec<u8>, String)> {
        let n = rng.range(70_000, 2_000_000);
        if rng.chance(0.5) {
            let (p, name) = self.rpc_seed(rng, view)?;
            let m = RpcMessage::decode(&p).ok()?;
            let mut args = m.args;
            args.extend(std::iter::repeat_n(0x41, n));
            let p = RpcMessage { args, ..m }.encode().ok()?;
            Some((p, format!("{name} oversized:{n}")))
        } else {
            let p = ConsoleCommandC2S("A".repeat(n)).encode().ok()?;
            Some((p, format!("console oversized:{n}")))
        }
    }
}
