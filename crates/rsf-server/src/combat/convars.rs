//! The damage convars at their vanilla defaults (out/truth/26139947/convars.json); not settable
//! yet.

/// `server.arrowdamage`, `bulletdamage`, `meleedamage`, `bleedingdamage`.
pub const ARROW_DAMAGE: f32 = 1.0;
pub const BULLET_DAMAGE: f32 = 1.0;
pub const MELEE_DAMAGE: f32 = 1.0;
pub const BLEEDING_DAMAGE: f32 = 1.0;
/// `server.arrowarmor`, `bulletarmor`, `meleearmor`, `bleedingarmor`.
pub const ARROW_ARMOR: f32 = 1.0;
pub const BULLET_ARMOR: f32 = 1.0;
pub const MELEE_ARMOR: f32 = 1.0;
pub const BLEEDING_ARMOR: f32 = 1.0;
/// `server.pvpbulletdamagemultiplier`; `pvp_ttk_*` are 1 (no scaling).
pub const PVP_BULLET_DAMAGE: f32 = 1.0;
/// `server.max_explosive_protection`.
pub const MAX_EXPLOSIVE_PROTECTION: f32 = 0.75;
/// `Radiation.MaxExposureProtection`.
pub const MAX_EXPOSURE_PROTECTION: f32 = 1.0;
/// `server.woundingenabled`, `crawlingenabled`.
pub const WOUNDING_ENABLED: bool = true;
pub const CRAWLING_ENABLED: bool = true;
/// `server.crawlingminimumhealth` / `crawlingmaximumhealth` — ints, so `Random.Range(int,int)`.
pub const CRAWLING_MIN_HEALTH: i32 = 7;
pub const CRAWLING_MAX_HEALTH: i32 = 12;
/// `server.woundedrecoverchance`, `incapacitatedrecoverchance`, `woundedmaxfoodandwaterbonus`,
/// `woundedmaxoverfedchance`.
pub const WOUNDED_RECOVER_CHANCE: f32 = 0.2;
pub const INCAPACITATED_RECOVER_CHANCE: f32 = 0.1;
pub const WOUNDED_MAX_FOOD_AND_WATER_BONUS: f32 = 0.25;
pub const WOUNDED_MAX_OVERFED_CHANCE: f32 = 1.0;
/// `server.rewounddelay` (seconds).
pub const REWOUND_DELAY: f32 = 60.0;
/// `player.woundforever`.
pub const WOUND_FOREVER: bool = false;
/// `server.corpses`, `server.corpsedespawn` (seconds), `server.debrisdespawn`.
pub const CORPSES: bool = true;
pub const CORPSE_DESPAWN: f32 = 300.0;
pub const DEBRIS_DESPAWN: f32 = 30.0;
/// `server.metabolismtick` (seconds).
pub const METABOLISM_TICK: f32 = 1.0;
/// `player.dropbackpackondeath` / `dropbackpackondowned`.
pub const DROP_BACKPACK_ON_DEATH: bool = true;
pub const DROP_BACKPACK_ON_DOWNED: bool = true;
/// `server.skipdeathscreenfade`.
pub const SKIP_DEATH_SCREEN_FADE: bool = false;
