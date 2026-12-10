//! Ours-side det settings not mirrored yet (research/det-handover.md § Det settings), each with the
//! line that owns it: `det-summary` names the one a scenario's first divergence matches. A row
//! leaves when its owner lands the fix; a divergence no row matches is a new cause.

pub struct Known {
    /// Any of these substrings in the first divergence's text or context.
    pub keys: &'static [&'static str],
    pub owner: &'static str,
    pub what: &'static str,
}

pub const KNOWN: &[Known] = &[
    Known {
        keys: &["FoodSpoiling", "spoil"],
        owner: "fix-clocks",
        what: "spoil queue: 7 jobs/frame (clocks/spoil_queue.rs JOBS_PER_FRAME); det drains every work queue",
    },
    Known { keys: &["TreeManager", "SendPendingTrees"], owner: "fix-clocks", what: "TreeManager: one cell/player/frame; det sends all" },
    Known {
        keys: &["RustNavigation", "BackgroundTileBuilder", "RebuildTilesInBounds"],
        owner: "fix-clocks",
        what: "Gen2 nav tiles land a frame late; det builds them synchronously",
    },
    Known {
        keys: &["WorkQueue", "RunQueue", "RunList", "LifeStory", "RelationshipUpdate", "BotCollider", "UpdateAutoTurret"],
        owner: "fix-clocks",
        what: "budgeted work queues: det runs every job each frame (34 runners, IO budgets)",
    },
    Known {
        keys: &["NewGuid", "respawnId", "System.Random", "BuriedItems", "EventRecord", "projectileGroupId"],
        owner: "fix-monooracle",
        what: "DetClock's seeded System.Random / Guid.NewGuid (det-ids.jsonl) not ported",
    },
    Known {
        keys: &["ragdoll", "Ragdoll", "player_corpse", "corpse"],
        owner: "fix-car-sim, fix-thrown",
        what: "physx: corpse ragdolls not simulated",
    },
    Known {
        keys: &["item_drop", "DroppedItem", "droppeditem", "backpack", "world_model"],
        owner: "fix-car-sim, fix-thrown",
        what: "physx: dropped item / backpack rest poses",
    },
    Known { keys: &["generic_world"], owner: "fix-car-sim, fix-thrown", what: "physx: generic_world bodies" },
    Known { keys: &["takes f-1"], owner: "fix-snapqueue", what: "boot spawn order (fix-bootorder: hives, NPCDwelling crates)" },
    Known {
        keys: &["ValidateAgainstTerrain", "ItemModConsumeChance"],
        owner: "unowned",
        what: "Time.frameCount: det = 1<<24 + frames since start (tools/tap DetClock.FrameCount)",
    },
];

/// The known cause `text` matches, if any.
pub fn find(text: &str) -> Option<&'static Known> {
    KNOWN.iter().find(|k| k.keys.iter().any(|s| text.contains(s)))
}
