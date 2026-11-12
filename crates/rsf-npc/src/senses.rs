//! `AIBrainSenses` (Update, the AiCaresAbout filter, GetNearest*) and `HumanNPC.GetBestTarget`
//! over [`SenseHost`]. Memory: [`SenseMemory`].

use rsf_ai::math::{distance, dot, inverse_lerp, normalized, sub, V3};

use crate::sense_memory::{KnownAs, SenseMemory};

/// `EntityType` flags.
pub const SENSE_PLAYER: i32 = 1;
pub const SENSE_NPC: i32 = 2;
pub const SENSE_BASE_PLAYER_NPC: i32 = 0x40;

/// The owner's `IAISenses` class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OwnerKind {
    #[default]
    Human,
    Scarecrow,
}

/// What the filter reads off a candidate.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Facts {
    pub pos: V3,
    pub health: f32,
    pub prefab_id: u32,
    pub transfer_protected: bool,
    /// `BasePlayer` (NPCs included) / `IsNpc` / `BasePet` / `ScarecrowNPC` / `BaseNpc` (animals).
    pub player: bool,
    pub npc: bool,
    pub pet: bool,
    pub scarecrow: bool,
    pub base_npc: bool,
    pub combat: bool,
    pub dead: bool,
    pub in_tutorial: bool,
    pub ducked: bool,
}

/// `AIBrainSenses.Init`'s arguments and the brain fields the filter reads.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Params {
    pub memory_duration: f32,
    pub max_range: f32,
    pub target_lost_range: f32,
    pub vision_cone: f32,
    pub check_vision: bool,
    pub check_los: bool,
    pub ignore_non_vision_sneakers: bool,
    pub listen_range: f32,
    pub hostile_targets_only: bool,
    pub sense_friendlies: bool,
    pub ignore_safe_zone_players: bool,
    pub ignore_tutorial_players: bool,
    pub sense_types: i32,
    pub refresh_known_los: bool,
    pub known_players_los_interval: f32,
    pub ignore_sneakers_max_distance: f32,
    pub ignore_non_vision_max_distance: f32,
    pub owner_kind: OwnerKind,
    pub owner_prefab_id: u32,
}

/// The engine side: clocks, the grids, entity facts and the owner's sight.
pub trait SenseHost {
    fn time(&self) -> f32;
    fn realtime(&self) -> f32;
    fn owner_pos(&mut self) -> V3;
    /// `eyes.BodyForward()` (player owners; `transform.forward` otherwise).
    fn owner_forward(&mut self) -> V3;
    /// None: destroyed.
    fn facts(&mut self, id: u64) -> Option<Facts>;
    /// `PlayerGrid.Query` / `BrainGrid.Query` broad phase, in grid order.
    fn players_in_sphere(&mut self, pos: V3, range: f32) -> Vec<u64>;
    fn brains_in_sphere(&mut self, pos: V3, range: f32) -> Vec<u64>;
    /// `AiCaresAbout` as recorded, when the host answers the filter instead of the port.
    fn cares_about_answer(&mut self, _id: u64) -> Option<bool> {
        None
    }
    fn in_safe_zone(&mut self, id: u64) -> bool;
    /// `TimeSinceLastNoise <= 1 && CanLastNoiseBeHeard(owner pos, range)`.
    fn heard(&mut self, id: u64, listen_range: f32) -> bool;
    fn is_hostile(&mut self, id: u64) -> bool;
    /// The owner's `IAIAttack.CanSeeTarget`.
    fn can_see(&mut self, id: u64) -> bool;
    /// `AI.ignoreplayers` / `AI.accuratevisiondistance` / `AIBrainSenses.UpdateInterval`.
    fn ignore_players(&self) -> bool {
        false
    }
    fn accurate_vision_distance(&self) -> bool {
        true
    }
    fn update_interval(&self) -> f32 {
        0.5
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Senses {
    pub p: Params,
    pub memory: SenseMemory,
    pub next_update_time: f32,
    pub next_known_players_los_update_time: f32,
    pub last_threat_timestamp: f32,
}

impl Senses {
    /// port: AIBrainSenses.Update
    pub fn update(&mut self, h: &mut dyn SenseHost) {
        self.update_senses(h);
        self.update_known_players_los(h);
    }

    /// port: AIBrainSenses.UpdateSenses
    fn update_senses(&mut self, h: &mut dyn SenseHost) {
        let time = h.time();
        if time < self.next_update_time {
            return;
        }
        self.next_update_time = time + h.update_interval();
        let st = self.p.sense_types;
        if st != 0 {
            if st == SENSE_PLAYER {
                self.sense(h, true);
            } else {
                self.sense(h, false);
                if st & SENSE_PLAYER != 0 {
                    self.sense(h, true);
                }
            }
        }
        let rt = h.realtime();
        self.memory.forget(self.p.memory_duration, rt, &mut |e| h.facts(e).map(|f| f.player));
    }

    /// port: AIBrainSenses.SensePlayers
    /// Also `SenseBrains` (`players` false). The query fills ≤ 64 results.
    fn sense(&mut self, h: &mut dyn SenseHost, players: bool) {
        let pos = h.owner_pos();
        let cands = if players { h.players_in_sphere(pos, self.p.max_range) } else { h.brains_in_sphere(pos, self.p.max_range) };
        let mut hits = Vec::new();
        for c in cands {
            if hits.len() >= 64 {
                break;
            }
            let ok = match h.cares_about_answer(c) {
                Some(r) => r,
                None => self.ai_cares_about(c, h),
            };
            if ok {
                hits.push(c);
            }
        }
        for e in hits {
            self.set_known(e, h);
        }
    }

    /// `Memory.SetKnown(ent, owner, this)`.
    pub fn set_known(&mut self, ent: u64, h: &mut dyn SenseHost) {
        let Some(f) = h.facts(ent) else { return };
        let k = self.known_as(&f);
        let rt = h.realtime();
        if self.memory.set_known(ent, f.pos, k, true, h.ignore_players(), rt) {
            self.last_threat_timestamp = rt;
        }
    }

    /// port: HumanNPC.IsTarget
    /// Also ScarecrowNPC's, IsThreat (= IsTarget) and IsFriendly.
    fn known_as(&self, f: &Facts) -> KnownAs {
        let target = match self.p.owner_kind {
            OwnerKind::Human => (f.player && !f.npc) || f.pet || f.scarecrow,
            OwnerKind::Scarecrow => f.player && !f.npc,
        };
        let friendly = self.p.owner_kind == OwnerKind::Human && f.prefab_id == self.p.owner_prefab_id;
        KnownAs { player: f.player, npc: f.npc, target, threat: target, friendly }
    }

    /// port: AIBrainSenses.UpdateKnownPlayersLOS
    fn update_known_players_los(&mut self, h: &mut dyn SenseHost) {
        let time = h.time();
        if time < self.next_known_players_los_update_time {
            return;
        }
        self.next_known_players_los_update_time = time + self.p.known_players_los_interval;
        let players = self.memory.players.clone();
        for p in players {
            let Some(f) = h.facts(p) else { continue };
            if f.npc {
                continue;
            }
            let see = h.can_see(p);
            self.memory.set_los(p, see);
            let me = h.owner_pos();
            if self.p.refresh_known_los && see && distance(f.pos, me) <= self.p.target_lost_range {
                self.set_known(p, h);
            }
        }
    }

    /// port: AIBrainSenses.AiCaresAbout
    /// The owner (`EqualNetID`) and non-server entities never reach here (the grids hold ours).
    pub fn ai_cares_about(&mut self, id: u64, h: &mut dyn SenseHost) -> bool {
        let Some(f) = h.facts(id) else { return false };
        if f.health <= 0.0 || f.transfer_protected || !self.is_valid_sense_type(&f) {
            return false;
        }
        if f.player && (f.dead || (self.p.ignore_tutorial_players && f.in_tutorial)) {
            return false;
        }
        if self.p.ignore_safe_zone_players && f.player && h.in_safe_zone(id) {
            return false;
        }
        if self.p.listen_range > 0.0 && f.combat && h.heard(id, self.p.listen_range) {
            return true;
        }
        if self.p.sense_friendlies && self.known_as(&f).friendly {
            return true;
        }
        let me = h.owner_pos();
        let mut dist = f32::INFINITY;
        if f.combat && h.accurate_vision_distance() {
            dist = distance(me, f.pos);
            if dist > self.p.max_range {
                return false;
            }
        }
        if self.p.check_vision && !self.is_target_in_vision(f.pos, h) {
            if !self.p.ignore_non_vision_sneakers {
                return false;
            }
            if f.player && !f.npc {
                if !h.accurate_vision_distance() {
                    dist = distance(me, f.pos);
                }
                if (f.ducked && dist >= self.p.ignore_sneakers_max_distance) || dist >= self.p.ignore_non_vision_max_distance {
                    return false;
                }
            }
        }
        if self.p.hostile_targets_only && f.combat && !h.is_hostile(id) && !f.scarecrow {
            return false;
        }
        if self.p.check_los {
            let see = h.can_see(id);
            self.memory.set_los(id, see);
            if !see {
                return false;
            }
        }
        true
    }

    /// port: AIBrainSenses.IsValidSenseType
    fn is_valid_sense_type(&self, f: &Facts) -> bool {
        let st = self.p.sense_types;
        if f.player {
            if f.npc {
                if f.pet || f.scarecrow || st & SENSE_BASE_PLAYER_NPC != 0 {
                    return true;
                }
            } else if st & SENSE_PLAYER != 0 {
                return true;
            }
        }
        // WorldItem / Corpse / TimedExplosive / Chair never reach the player or brain grids.
        st & SENSE_NPC != 0 && f.base_npc
    }

    /// port: AIBrainSenses.IsTargetInVision
    fn is_target_in_vision(&self, at: V3, h: &mut dyn SenseHost) -> bool {
        let me = h.owner_pos();
        dot(h.owner_forward(), normalized(sub(at, me))) >= self.p.vision_cone
    }

    /// port: AIBrainSenses.GetNearest
    /// Vanilla bug kept: the best distance is never updated, so this is the LAST live entity of
    /// the list within range, not the nearest.
    pub fn nearest(&self, list: &[u64], range_fraction: f32, h: &mut dyn SenseHost) -> Option<u64> {
        let me = h.owner_pos();
        let max = f64::from(range_fraction) * f64::from(self.p.max_range);
        let mut result = None;
        for &e in list {
            let Some(f) = h.facts(e) else { continue };
            if f.health <= 0.0 {
                continue;
            }
            let d = distance(f.pos, me);
            if f64::from(d) <= max && d < f32::INFINITY {
                result = Some(e);
            }
        }
        result
    }
}

/// port: HumanNPC.GetBestTarget
/// `eyes` = `eyes.position`, `forward` = `eyes.BodyForward()`; strict max over `Senses.Players`.
pub fn best_target(senses: &Senses, me: V3, eyes: V3, forward: V3, sense_range: f32, vision_cone: f32, h: &mut dyn SenseHost) -> Option<u64> {
    let mut best = None;
    let mut score = -1.0f32;
    for &p in &senses.memory.players {
        let Some(f) = h.facts(p) else { continue };
        if f.health <= 0.0 {
            continue;
        }
        let d = distance(f.pos, me);
        let mut s = 1.0 - inverse_lerp(1.0, sense_range, d);
        let v = dot(normalized(sub(f.pos, eyes)), forward);
        s += inverse_lerp(vision_cone, 1.0, v) / 2.0;
        s += if senses.memory.is_los(Some(p)) { 2.0 } else { 0.0 };
        if s > score {
            best = Some(p);
            score = s;
        }
    }
    best
}
