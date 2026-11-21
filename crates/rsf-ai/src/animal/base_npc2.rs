//! `BaseNPC2` (the Gen2 animals' base): the mount reservation (`mountHost` / `mountAnchorIndex`,
//! the `Busy` flag), brain registration and the life-story shot hook. `NPCMountable`, the agent
//! and the FSM are the host's.

/// `BaseEntity.Flags.Busy` (`BaseNPC2.Mounted`).
pub const MOUNTED: u32 = 0x2000;

pub trait Npc2Env {
    fn is_server(&self) -> bool;
    /// `StartSetFlags(SendNetworkUpdate).Set(flag, value)`.
    fn set_flag_networked(&mut self, flag: u32, value: bool);
    /// `EntityRef<BaseEntity>.Get(serverside: true)` has an `NPCMountable`.
    fn has_mountable(&mut self, host: u64) -> bool;
    /// `NPCMountable.ReleaseAnchor(this)` on `host`'s mountable.
    fn release_anchor(&mut self, host: u64);
    /// `GetParentEntity()`'s `NPCMountable.TryReclaimAnchor(this, out index)`; None at any null or
    /// a failed reclaim. Returns (parent, index).
    fn reclaim_parent_anchor(&mut self) -> Option<(u64, i32)>;
    /// `MountAgent?.Pause(this)`.
    fn pause_mount_agent(&mut self);
    /// `ResumeMountedState()`: `MountFsm?.ResumeMounted()`.
    fn resume_mounted_state(&mut self);
    /// `AI.npcHealthMultiplier`.
    fn npc_health_multiplier(&self) -> f32;
    /// `HasBrain = true` + `Query.Server.AddBrain(this)` / `Query.Server.RemoveBrain(this)`.
    fn add_brain(&mut self);
    fn remove_brain(&mut self);
    /// `Application.isQuitting`.
    fn is_quitting(&self) -> bool;
    /// `info.InitiatorPlayer.LifeStoryShotHit(info.Weapon)`.
    fn life_story_shot_hit(&mut self, player: u64, weapon: Option<u64>);
}

/// `BaseNPC2.mountHost` / `mountAnchorIndex`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MountSlot {
    pub host: Option<u64>,
    pub anchor_index: i32,
}

impl Default for MountSlot {
    fn default() -> Self {
        Self { host: None, anchor_index: -1 }
    }
}

/// port: Rust.Ai.Gen2.BaseNPC2.get_IsNpc
pub fn is_npc() -> bool {
    true
}

/// port: Rust.Ai.Gen2.BaseNPC2.get_MovesOnNavmesh
pub fn moves_on_navmesh() -> bool {
    true
}

/// port: Rust.Ai.Gen2.BaseNPC2.SetMountedFlag
fn set_mounted_flag(env: &mut impl Npc2Env, mounted: bool) {
    env.set_flag_networked(MOUNTED, mounted);
}

/// port: Rust.Ai.Gen2.BaseNPC2.InitShared — after `base.InitShared()`; returns `startHealth`.
pub fn init_shared(env: &mut impl Npc2Env, start_health: f32) -> f32 {
    if !env.is_server() {
        return start_health;
    }
    let h = rsf_unity::mathf::max(1.0, start_health * env.npc_health_multiplier());
    env.add_brain();
    h
}

/// port: Rust.Ai.Gen2.BaseNPC2.OnAttacked — after `base.OnAttacked(info)`.
pub fn on_attacked(env: &mut impl Npc2Env, initiator_player: Option<u64>, melee_damage: bool, weapon: Option<u64>) {
    if !env.is_server() {
        return;
    }
    if let Some(p) = initiator_player
        && !melee_damage
    {
        env.life_story_shot_hit(p, weapon);
    }
}

impl MountSlot {
    /// port: Rust.Ai.Gen2.BaseNPC2.get_HasMountReservation
    pub fn has_mount_reservation(&self) -> bool {
        self.host.is_some()
    }

    /// port: Rust.Ai.Gen2.BaseNPC2.get_Mount — the host whose `NPCMountable` it is.
    pub fn mount(&self, env: &mut impl Npc2Env) -> Option<u64> {
        self.host.filter(|&h| env.has_mountable(h))
    }

    /// port: Rust.Ai.Gen2.BaseNPC2.ReleaseMountOnDestroy
    fn release_mount_on_destroy(&mut self, env: &mut impl Npc2Env) {
        if let Some(h) = self.mount(env) {
            env.release_anchor(h);
        }
        *self = Self::default();
    }

    /// port: Rust.Ai.Gen2.BaseNPC2.PostServerLoad — after `base.PostServerLoad()`.
    pub fn post_server_load(&mut self, env: &mut impl Npc2Env) {
        if self.has_mount_reservation() {
            return;
        }
        let Some((host, index)) = env.reclaim_parent_anchor() else {
            set_mounted_flag(env, false);
            return;
        };
        self.host = Some(host);
        self.anchor_index = index;
        set_mounted_flag(env, true);
        env.pause_mount_agent();
        env.resume_mounted_state();
    }

    /// port: Rust.Ai.Gen2.BaseNPC2.DestroyShared — after `base.DestroyShared()`.
    pub fn destroy_shared(&mut self, env: &mut impl Npc2Env) {
        if env.is_server() && !env.is_quitting() {
            self.release_mount_on_destroy(env);
            env.remove_brain();
        }
    }
}
