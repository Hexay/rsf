//! PuzzleReset's timer, `ResetTick` every 10 s: the counters, the unlooted pause, the player
//! block and the pre-reset radiation level; `DoReset` once the spacing has run out.

use bevy_ecs::prelude::*;
use serde_json::Value;

use super::data::{b, f, vec};
use super::{SpawnGroups, puzzle};
use crate::entity::player::{Player, flags, life};
use crate::entity::{Networkable, Transform};
use crate::math::Vec3;
use crate::truth::Prefabs;

/// `resetTickTime`.
pub const RESET_TICK_TIME: f32 = 10.0;

/// A reset's serialized fields (truth spawngroups.json `puzzles`).
#[derive(Debug, Clone, Default)]
pub struct Cfg {
    pub position: Vec3,
    /// `playerDetectionOrigin.position` (truth `$origin`).
    pub origin: Option<Vec3>,
    pub players_block: bool,
    pub check_aiz: bool,
    pub radius: f32,
    pub min_height: f32,
    pub time_between: f32,
    pub scale_with_server_population: bool,
    pub pause_until_looted: bool,
    pub radiation_reset: bool,
    pub ignore_above_ground: bool,
    /// `resetPositions` in world space (truth `$resetWorld`).
    pub reset_world: Vec<Vec3>,
}

impl Cfg {
    pub fn parse(p: &Value) -> Self {
        let origin = p.get("$origin").filter(|o| !o.is_null()).map(|_| vec(p, "$origin"));
        let reset_world = p.get("$resetWorld").and_then(Value::as_array).map_or_else(Vec::new, |a| {
            a.iter().map(|v| Vec3::new(f(v, "x"), f(v, "y"), f(v, "z"))).collect()
        });
        // TODO: broadcastResetMessage (no active reset of 26139947's sets it)
        Self {
            position: vec(p, "$position"),
            origin,
            players_block: b(p, "playersBlockReset"),
            check_aiz: b(p, "CheckSleepingAIZForPlayers"),
            radius: f(p, "playerDetectionRadius"),
            min_height: f(p, "minimumHeightOffset"),
            time_between: f(p, "timeBetweenResets"),
            scale_with_server_population: b(p, "scaleWithServerPopulation"),
            pause_until_looted: b(p, "pauseUntilLooted"),
            radiation_reset: b(p, "radiationReset"),
            ignore_above_ground: b(p, "ignoreAboveGroundPlayers"),
            reset_world,
        }
    }
}

/// port: PuzzleReset.Load — an entity's saved fields over the prefab's (`resetPositions`: the
/// truth's world points stand; the counters start at zero as ResetTimer's).
#[crate::probe::hit]
pub fn load(cfg: &mut Cfg, saved: &rsf_proto::generated::protobuf::PuzzleReset) {
    cfg.players_block = saved.player_blocks_reset;
    if cfg.origin.is_some() {
        let o = &saved.player_detection_origin;
        cfg.origin = Some(Vec3::new(o.x, o.y, o.z));
    }
    cfg.radius = saved.player_detection_radius;
    cfg.time_between = saved.time_between_resets;
    cfg.check_aiz = saved.check_sleeping_aiz_for_players;
    cfg.radiation_reset = saved.radiation_reset;
    cfg.pause_until_looted = saved.pause_until_looted;
}

/// A reset's state, on its invoke sender.
#[derive(Component, Debug, Clone, Default)]
pub struct Timer {
    pub cfg: Cfg,
    current_total: f32,
    paused_unlooted: f32,
    pub(super) elapsed: f32,
    pub(super) empty_with_rads: f32,
    blocked_with_rads: f32,
    pub(super) has_entered: bool,
    blocked: f32,
    /// `lastNormalizedRadiation`
    pub last_rad: f32,
}

impl Timer {
    pub fn new(cfg: Cfg) -> Self {
        Self { cfg, ..Default::default() }
    }

    /// port: PuzzleReset.ResetTimeCounters
    #[crate::probe::hit]
    pub fn reset_counters(&mut self) {
        (self.elapsed, self.paused_unlooted, self.blocked, self.empty_with_rads, self.blocked_with_rads, self.current_total) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        self.has_entered = false;
    }
}

/// The convars `ResetTick` reads (defaults: truth convars.json).
#[derive(Resource, Debug, Clone, Copy)]
pub struct Convars {
    pub multiplier: f32,
    pub pause_unlooted: bool,
    pub radiation: bool,
    pub empty_time: f32,
    pub pre_reset_time: f32,
    pub radiation_override: bool,
    pub radiation_amount: f32,
    pub radius_multiplier: f32,
    pub max_radius_increase: f32,
    pub warnings: bool,
}

impl Default for Convars {
    fn default() -> Self {
        Self {
            multiplier: 1.0,
            pause_unlooted: true,
            radiation: true,
            empty_time: 120.0,
            pre_reset_time: 300.0,
            radiation_override: false,
            radiation_amount: 3.0,
            radius_multiplier: 1.5,
            max_radius_increase: 20.0,
            warnings: true,
        }
    }
}

impl Convars {
    pub fn set(world: &mut World, name: &str, value: &str) -> bool {
        let (fl, on) = (value.parse::<f32>().ok(), crate::config::parse_bool(value));
        let mut c = world.get_resource_or_insert_with(Convars::default);
        match name {
            "debug.puzzleresettimemultiplier" => c.multiplier = fl.unwrap_or(c.multiplier),
            "server.pauseunlootedpuzzles" => c.pause_unlooted = on.unwrap_or(c.pause_unlooted),
            "server.monumentpuzzleresetradiation" => c.radiation = on.unwrap_or(c.radiation),
            "server.monumentpuzzleresetradiationplayeremptytime" => c.empty_time = fl.unwrap_or(c.empty_time),
            "server.monumentpuzzleresetradiationpreresettime" => c.pre_reset_time = fl.unwrap_or(c.pre_reset_time),
            "server.monumentpuzzleresetradiationoverride" => c.radiation_override = on.unwrap_or(c.radiation_override),
            "server.monumentpuzzleresetradiationamount" => c.radiation_amount = fl.unwrap_or(c.radiation_amount),
            "server.monumentpuzzleresetradiationradiusmultiplier" => c.radius_multiplier = fl.unwrap_or(c.radius_multiplier),
            "server.monumentpuzzleresetradiationmaxradiusincrease" => c.max_radius_increase = fl.unwrap_or(c.max_radius_increase),
            "server.monumentpuzzleresetwarnings" => c.warnings = on.unwrap_or(c.warnings),
            _ => return false,
        }
        true
    }
}

/// port: PuzzleReset.AnyPlayersWithinDistance (`isInvisible`: none here). With
/// `ignoreAboveGroundPlayers` an underground player is skipped (vanilla's test, as written).
#[crate::probe::hit]
pub fn any_players_within(world: &mut World, origin: Vec3, radius: f32, height_offset: f32, ignore_above_ground: bool, include_sleepers: bool) -> bool {
    let floor = origin.y - radius + height_offset;
    let mut q = world.query::<(Entity, &Player, &Transform)>();
    let w = &*world;
    q.iter(w).any(|(e, p, t)| {
        let sleeping = p.flags & flags::SLEEPING != 0;
        let listed = if include_sleepers { p.flags & flags::CONNECTED != 0 || sleeping } else { p.flags & flags::CONNECTED != 0 };
        listed
            && p.lifestate == life::ALIVE
            && (include_sleepers || !sleeping)
            && t.position.y >= floor
            && crate::events::heli::flight::distance(t.position.into(), origin.into()) < radius
            && !(ignore_above_ground && crate::entity::underground::is_underground(w, e, true))
    })
}

/// port: PuzzleReset.PassesResetCheck — TODO the radiation zone's `HasPlayersInRange` branch
/// (an AIZ reset with radiation: none in 26139947).
#[crate::probe::hit]
fn passes_reset_check(world: &mut World, cfg: &Cfg) -> bool {
    if !cfg.players_block {
        return true;
    }
    if cfg.check_aiz {
        let sleeping = crate::npc::brain::zone_sleeping_at(world, [cfg.position.x, cfg.position.y, cfg.position.z]);
        if !sleeping {
            try_ddraw_ai_zone();
        }
        return sleeping;
    }
    let origin = cfg.origin.unwrap_or(cfg.position);
    !any_players_within(world, origin, cfg.radius, cfg.min_height, cfg.ignore_above_ground, false)
}

/// `server.drawpuzzleresets` (default off; not settable here).
const DRAW_PUZZLE_RESETS: bool = false;

/// port: PuzzleReset.TryDDrawAIZone — only with `server.drawpuzzleresets`.
#[crate::probe::hit]
fn try_ddraw_ai_zone() {
    if !DRAW_PUZZLE_RESETS {
        return;
    }
    // TODO(exact): the two DDraw boxes to admins inside the AI zone's first wake trigger.
}

fn is_npc_prefab(prefabs: &Prefabs, id: u32) -> bool {
    let npc = ["BaseNpc", "NPCPlayer", "SimpleShark", "RidableHorse", "WildlifeHazard", "BaseNPC2"];
    prefabs.get(id).is_some_and(|p| npc.iter().any(|c| p.is(c)))
}

/// port: PuzzleReset.HasPuzzleBeenPartialLooted
#[crate::probe::hit]
fn has_partial_looted(world: &World, sender: Entity) -> bool {
    let groups = world.get::<puzzle::Puzzle>(sender).map(|p| p.0.clone()).unwrap_or_default();
    if groups.is_empty() {
        return true;
    }
    let (live, prefabs) = (&world.resource::<SpawnGroups>().live, world.resource::<Prefabs>());
    for g in groups {
        let l = &live[g];
        let npcs = l.def.prefabs.iter().any(|(p, _)| p.is_some_and(|p| is_npc_prefab(prefabs, p)));
        let behavior = l.def.reset_behavior.as_str();
        if l.def.respawn_max.is_finite() || behavior == "Exclude" || (npcs && behavior != "Include") {
            continue;
        }
        if (l.spawned.len() as i32) < l.def.max_population.min(l.def.points.len() as i32) {
            return true;
        }
        let looted = |e: Entity| {
            world.get::<Networkable>(e).is_some_and(|n| prefabs.get(n.prefab_id).is_some_and(|p| p.is("LootContainer")))
                && world.get::<crate::base::storage::HasBeenLooted>(e).is_some()
        };
        if l.spawned.iter().any(|&(e, _)| looted(e)) {
            return true;
        }
    }
    false
}

/// port: PuzzleReset.get_canUseRadiationReset
#[crate::probe::hit]
pub fn can_use_radiation_reset(cfg: &Cfg, c: &Convars) -> bool {
    cfg.radiation_reset && c.radiation
}

/// port: PuzzleReset.GetResetSpacing — `PlayerCount` as the spawn fill's (`populate::fill`).
#[crate::probe::hit]
pub fn get_reset_spacing(world: &World, cfg: &Cfg) -> f32 {
    let scale = if cfg.scale_with_server_population {
        let c = crate::spawn::SpawnConvars::default();
        let players = world.resource::<crate::entity::groups::SubscriberIndex>().0.len() as u32;
        1.0 - c.player_lerp(c.min_rate, c.max_rate, players)
    } else {
        1.0
    };
    cfg.time_between * scale
}

/// port: PuzzleReset.ResetTick
#[crate::probe::hit]
pub fn reset_tick(world: &mut World, sender: Entity) {
    let c = world.get_resource::<Convars>().copied().unwrap_or_default();
    let Some(mut t) = world.entity_mut(sender).take::<Timer>() else { return };
    let mut num = RESET_TICK_TIME * c.multiplier;
    t.current_total += num;
    if t.cfg.pause_until_looted && c.pause_unlooted && !has_partial_looted(world, sender) {
        t.paused_unlooted += num;
        world.entity_mut(sender).insert(t);
        return;
    }
    let can_rad = can_use_radiation_reset(&t.cfg, &c);
    if can_rad {
        let blocked = !passes_reset_check(world, &t.cfg);
        if blocked {
            t.has_entered = true;
        }
        if !t.has_entered {
            num = 0.0;
        }
        t.elapsed += num;
        if blocked {
            t.blocked += num;
            t.blocked_with_rads += num;
        } else if t.last_rad > 0.0 {
            t.empty_with_rads += num;
        }
    } else if passes_reset_check(world, &t.cfg) {
        t.elapsed += num;
    } else {
        t.blocked += num;
    }
    let spacing = get_reset_spacing(world, &t.cfg);
    if t.elapsed > spacing && (!can_rad || t.empty_with_rads > c.empty_time) {
        puzzle::do_reset(world, sender, &t.cfg, false);
        t.last_rad = 0.0;
        t.reset_counters();
    }
    let left = spacing - t.elapsed;
    if can_rad && (left < c.pre_reset_time || c.radiation_override) {
        t.last_rad = if c.radiation_override { 0.95 } else { 1.0 - (left / c.pre_reset_time).clamp(0.0, 1.0) };
        super::puzzle_rad::set_amount(world, sender, &t.cfg, can_rad, t.last_rad);
        super::puzzle_rad::notify(world, sender, &t.cfg);
    }
    world.entity_mut(sender).insert(t);
}
