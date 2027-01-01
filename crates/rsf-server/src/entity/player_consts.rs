//! Player bit constants, re-exported by `entity::player`.

/// `BasePlayer.PlayerFlags` (BasePlayer.cs:163-196), the ones M1 sets.
pub mod flags {
    pub const IS_ADMIN: i32 = 0x4;
    pub const RECEIVING_SNAPSHOT: i32 = 0x8;
    pub const SLEEPING: i32 = 0x10;
    pub const SPECTATING: i32 = 0x20;
    pub const IS_DEVELOPER: i32 = 0x80;
    pub const CONNECTED: i32 = 0x100;
    pub const CHAT_MUTE: i32 = 0x1000;
    pub const SERVER_FALL: i32 = 0x40000;
}

/// `BaseCombatEntity.LifeState`.
pub mod life {
    pub const ALIVE: i32 = 0;
    pub const DEAD: i32 = 1;
}

/// `ModelState.Flag` (Rust.Data/ModelState.cs:9-30), the ones we use.
pub mod model_flags {
    pub const DUCKED: i32 = 1;
    pub const ON_GROUND: i32 = 4;
    pub const SLEEPING: i32 = 8;
    pub const SPRINTING: i32 = 0x10;
    pub const FLYING: i32 = 0x40;
    pub const MOUNTED: i32 = 0x200;
    pub const RELAXED: i32 = 0x400;
    pub const CRAWLING: i32 = 0x1000;
    pub const LOADING: i32 = 0x2000;
    pub const RAGDOLLING: i32 = 0x20000;
}

/// `BUTTON` (Assembly-CSharp/BUTTON.cs), the ones that end sleeping.
pub mod buttons {
    pub const FORWARD: i32 = 0x2;
    pub const BACKWARD: i32 = 0x4;
    pub const LEFT: i32 = 0x8;
    pub const RIGHT: i32 = 0x10;
    pub const JUMP: i32 = 0x20;
    pub const DUCK: i32 = 0x40;
    pub const USE: i32 = 0x100;
    pub const FIRE_PRIMARY: i32 = 0x400;
    pub const FIRE_SECONDARY: i32 = 0x800;
}
