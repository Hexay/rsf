//! `Rust.Ai.SimpleAIMemory`: what a brain's senses remember (lists in insertion order; `LOS` is
//! a HashSet, only queried by membership). Timestamps are `realtimeSinceStartup`.

use rsf_ai::math::V3;

/// `SimpleAIMemory.SeenInfo` (`Danger` is never written).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seen {
    pub ent: u64,
    pub pos: V3,
    pub ts: f32,
}

/// What `SetKnown` asks of the entity and the owner's `IAISenses`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KnownAs {
    pub player: bool,
    pub npc: bool,
    pub target: bool,
    pub threat: bool,
    pub friendly: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SenseMemory {
    pub all: Vec<Seen>,
    pub players: Vec<u64>,
    pub los: Vec<u64>,
    pub targets: Vec<u64>,
    pub threats: Vec<u64>,
    pub friendlies: Vec<u64>,
}

impl SenseMemory {
    /// port: Rust.Ai.SimpleAIMemory.SetKnown
    /// `as_` = None when the owner is no `IAISenses`. Returns whether it was a threat (the caller
    /// stamps `LastThreatTimestamp` when it passed its senses). Gotcha: the ignore list is checked
    /// by the caller (`PlayerIgnoreList`, admin-only).
    pub fn set_known(&mut self, ent: u64, pos: V3, k: KnownAs, senses: bool, ignore_players: bool, rt: f32) -> bool {
        let threat = senses && k.threat;
        if let Some(s) = self.all.iter_mut().find(|s| s.ent == ent) {
            s.pos = pos;
            s.ts = rt.max(s.ts);
            return threat;
        }
        if k.player {
            if ignore_players && !k.npc {
                return threat;
            }
            self.players.push(ent);
        }
        if senses {
            if k.target {
                self.targets.push(ent);
            }
            if k.friendly {
                self.friendlies.push(ent);
            }
            if threat {
                self.threats.push(ent);
            }
        }
        self.all.push(Seen { ent, pos, ts: rt });
        threat
    }

    /// port: Rust.Ai.SimpleAIMemory.SetLOS
    pub fn set_los(&mut self, ent: u64, flag: bool) {
        let has = self.los.contains(&ent);
        if flag && !has {
            self.los.push(ent);
        } else if !flag && has {
            self.los.retain(|&e| e != ent);
        }
    }

    /// port: Rust.Ai.SimpleAIMemory.IsLOS
    pub fn is_los(&self, ent: Option<u64>) -> bool {
        ent.is_some_and(|e| self.los.contains(&e))
    }

    /// port: Rust.Ai.SimpleAIMemory.Forget
    /// `alive(ent)` = the entity is not destroyed (Unity's null): a dead reference only leaves `All`.
    pub fn forget(&mut self, seconds_old: f32, rt: f32, is_player: &mut dyn FnMut(u64) -> Option<bool>) {
        let mut i = 0;
        while i < self.all.len() {
            let s = self.all[i];
            let old = f64::from(rt) - f64::from(s.ts) >= f64::from(seconds_old);
            if !old {
                i += 1;
                continue;
            }
            if let Some(player) = is_player(s.ent) {
                let rm = |l: &mut Vec<u64>| {
                    if let Some(p) = l.iter().position(|&e| e == s.ent) {
                        l.remove(p);
                    }
                };
                if player {
                    rm(&mut self.players);
                }
                rm(&mut self.targets);
                rm(&mut self.threats);
                rm(&mut self.friendlies);
                self.los.retain(|&e| e != s.ent);
            }
            self.all.remove(i);
        }
    }
}
