//! `AIBrainSenses` (Update, the AiCaresAbout filter, GetNearest*) and `HumanNPC.GetBestTarget`
//! over [`SenseHost`]. Memory: [`SenseMemory`].

use rsf_ai::math::{distance, dot, normalized, sub, V3};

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
    /// With an answered `AiCaresAbout`: the `SetLOS` it made, if any.
    fn cares_about_los(&mut self, _id: u64) -> Option<bool> {
        None
    }
    fn in_safe_zone(&mut self, id: u64) -> bool;
    /// A combat entity's `lastNoiseTime` and `LastNoisePosition`.
    fn last_noise(&mut self, id: u64) -> (f32, V3);
    fn is_hostile(&mut self, id: u64) -> bool;
    /// The owner's `IAIAttack.CanSeeTarget`.
    fn can_see(&mut self, id: u64) -> bool;
    /// `Memory.IsLOS(ent)`, a host call so a probe can trace it.
    fn memory_is_los(&mut self, m: &SenseMemory, id: u64) -> bool {
        m.is_los(Some(id))
    }
    /// `AI.ignoreplayers` / `AI.accuratevisiondistance` / `AIBrainSenses.UpdateInterval`.
    fn ignore_players(&self) -> bool {
        false
    }
    /// `SimpleAIMemory.PlayerIgnoreList.Contains(id)`.
    fn on_ignore_list(&self, _id: u64) -> bool {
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
    /// port: AIBrainSenses.get_Memory
    /// port: AIBrainSenses.set_Memory
    pub memory: SenseMemory,
    pub next_update_time: f32,
    pub next_known_players_los_update_time: f32,
    pub last_threat_timestamp: f32,
}

impl Senses {
    /// port: AIBrainSenses.Init
    /// `p` carries the arguments and the owner-type picks (`knownPlayersLOSUpdateInterval`, the
    /// `IAISenses` kind); owner / brain references are the host's.
    pub fn init(&mut self, p: Params, realtime: f32) {
        self.p = p;
        self.last_threat_timestamp = realtime;
    }

    /// port: AIBrainSenses.ignoreSafeZonePlayers
    pub fn ignore_safe_zone_players(&self) -> bool {
        self.p.ignore_safe_zone_players
    }

    /// port: AIBrainSenses.TargetLostRange
    pub fn target_lost_range(&self) -> f32 {
        self.p.target_lost_range
    }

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
                Some(r) => {
                    if let Some(los) = h.cares_about_los(c) {
                        self.memory.set_los(c, los);
                    }
                    r
                }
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
        self.set_known_with(ent, h, true);
    }
    /// `Memory.SetKnown(ent, owner, senses)`; `senses` false = null (HumanNPC.Hurt's).
    pub fn set_known_with(&mut self, ent: u64, h: &mut dyn SenseHost, senses: bool) {
        let Some(f) = h.facts(ent) else { return };
        if h.on_ignore_list(ent) {
            return;
        }
        let k = self.known_as(&f);
        let rt = h.realtime();
        if senses && k.threat {
            self.last_threat_timestamp = rt;
        }
        self.memory.set_known(ent, f.pos, k, h.ignore_players(), rt);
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
        if self.p.listen_range > 0.0 && f.combat && self.heard(id, h) {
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

    /// port: BaseCombatEntity.CanLastNoiseBeHeard
    /// With `TimeSinceLastNoise <= 1` ahead of it, as `AiCaresAbout` reads them.
    fn heard(&self, id: u64, h: &mut dyn SenseHost) -> bool {
        let (t, at) = h.last_noise(id);
        h.time() - t <= 1.0 && distance(h.owner_pos(), at) <= self.p.listen_range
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
}
