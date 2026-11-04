//! The Rust.Clans value types: `ClanResult`, roles, members, invites, logs.

/// port: ClanResult — the `result` of `ClanActionResult`, by its ordinal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClanResult {
    Fail,
    Success,
    Timeout,
    NoClan,
    NotFound,
    NoPermission,
    InvalidTextEmpty,
    InvalidTextTooShort,
    InvalidTextTooLong,
    InvalidTextInvalidCharacters,
    InvalidTextGeneric,
    InvalidLogo,
    InvalidColor,
    DuplicateName,
    RoleNotEmpty,
    CannotSwapLeader,
    CannotDeleteLeader,
    CannotKickLeader,
    CannotDemoteLeader,
    AlreadyInAClan,
    CantModifyClanHere,
    ClanIsFull,
}

/// `ClanUtility.LeaderRank`
pub const LEADER_RANK: i32 = 1;

/// port: ClanRole
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Role {
    pub role_id: i32,
    pub rank: i32,
    pub name: String,
    pub can_set_motd: bool,
    pub can_set_logo: bool,
    pub can_invite: bool,
    pub can_kick: bool,
    pub can_promote: bool,
    pub can_demote: bool,
    pub can_set_player_notes: bool,
    pub can_access_logs: bool,
    pub can_access_score_events: bool,
}

/// port: ClanMember
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Member {
    pub steam_id: u64,
    pub role_id: i32,
    pub joined: i64,
    pub last_seen: i64,
    pub notes: Option<String>,
}

/// port: ClanInvite
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Invite {
    pub steam_id: u64,
    pub recruiter: u64,
    pub timestamp: i64,
}

/// port: ClanInvitation
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Invitation {
    pub clan_id: i64,
    pub recruiter: u64,
    pub timestamp: i64,
}

/// port: ClanLogEntry
#[derive(Debug, Clone, PartialEq)]
pub struct LogEntry {
    pub timestamp: i64,
    pub event: String,
    pub args: [Option<String>; 4],
}

/// port: ClanLeaderboardEntry
#[derive(Debug, Clone, PartialEq)]
pub struct LeaderboardEntry {
    pub clan_id: i64,
    pub name: Option<String>,
    pub score: i64,
}

/// port: ClanScoreEvent (as read back)
#[derive(Debug, Clone, PartialEq)]
pub struct ScoreEvent {
    pub timestamp: i64,
    pub kind: i32,
    pub score: i32,
    pub multiplier: i32,
    pub steam_id: u64,
    pub other_steam_id: u64,
    pub other_clan_id: i64,
    pub args: [Option<String>; 2],
}

/// port: ClanData — a clans row.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClanData {
    pub name: String,
    pub created: i64,
    pub creator: u64,
    pub motd: Option<String>,
    pub motd_timestamp: i64,
    pub motd_author: u64,
    pub logo: Option<Vec<u8>>,
    /// `Color32.ToInt32` (r in the high byte).
    pub color: i32,
    pub score: i64,
}

/// port: ClanDataSource
pub mod source {
    pub const BASIC: u32 = 1;
    pub const MOTD: u32 = 2;
    pub const LOGO: u32 = 4;
    pub const ROLES: u32 = 8;
    pub const MEMBERS: u32 = 0x10;
    pub const INVITES: u32 = 0x20;
    pub const SCORE: u32 = 0x40;
    pub const ALL: u32 = u32::MAX;
}
