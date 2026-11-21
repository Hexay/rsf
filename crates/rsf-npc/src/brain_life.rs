//! `BaseAIBrain`'s lifecycle around the think loop: think mode, `Start` / `OnDestroy`, the
//! movement tick invoke, sleeping, grouping (`IAIGroupable`) and the save/state-change messages.
//! Unwired: [`LifeHost`] has no rsf-server implementation yet.

use rsf_ai::math::V3;
use rsf_proto::generated::protobuf as pb;

use crate::brain::{Bodies, Brain, Core};
use crate::design::AiState;

/// `AIThinkMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThinkMode {
    FixedUpdate,
    #[default]
    Interval,
    None,
}

/// `BaseAIBrain`'s group fields (`IAIGroupable`); brains are their entity ids.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Group {
    pub max_group_size: i32,
    /// `groupMembers`.
    pub members: Vec<u64>,
    /// port: BaseAIBrain.IsGrouped
    pub is_grouped: bool,
    /// port: BaseAIBrain.IsGroupLeader
    pub is_group_leader: bool,
    /// port: BaseAIBrain.GroupLeader
    pub group_leader: Option<u64>,
}

/// The lifecycle fields [`Core`] doesn't hold.
#[derive(Debug, Clone, PartialEq)]
pub struct Life {
    /// port: BaseAIBrain.ThinkMode
    pub think_mode: ThinkMode,
    pub use_ai_design: bool,
    pub send_client_current_state: bool,
    pub use_queued_movement_updates: bool,
    pub allowed_to_sleep: bool,
    pub movement_tick_start_delay: f32,
    pub last_movement_tick_time: f32,
    pub loaded_design_index: i32,
    /// port: BaseAIBrain.DesigningPlayer — always null on a dedicated server without designers.
    pub designing_player: Option<u64>,
    pub group: Group,
}

impl Default for Life {
    fn default() -> Self {
        Self {
            think_mode: ThinkMode::Interval,
            use_ai_design: true,
            send_client_current_state: false,
            use_queued_movement_updates: false,
            allowed_to_sleep: true,
            movement_tick_start_delay: 1.0,
            last_movement_tick_time: 0.0,
            loaded_design_index: 0,
            designing_player: None,
            group: Group::default(),
        }
    }
}

/// The engine and the other brains these methods reach.
pub trait LifeHost {
    fn realtime(&self) -> f32;
    /// `InvokeRandomized(TickMovement, delay, 0.1, 0.010000001)` after `CancelInvoke(TickMovement)`.
    fn invoke_tick_movement(&mut self, delay: f32, repeat: f32, random: f32);
    fn cancel_tick_movement(&mut self);
    /// `Navigator != null`, and `Navigator.Think(delta)`.
    fn has_navigator(&mut self) -> bool;
    fn navigator_think(&mut self, delta: f32);
    fn navigator_pause(&mut self);
    /// `Navigator.CurrentNavigationType == Base`.
    fn navigator_is_base_nav(&mut self) -> bool;
    /// `BasePet.queuedMovementsAllowed` / `onlyQueueBaseNavMovements`.
    fn queued_movements_allowed(&self) -> bool;
    fn only_queue_base_nav_movements(&self) -> bool;
    /// `GetBaseEntity() as BasePet` not `inQueue`: enqueue it on `_movementProcessQueue`, set `inQueue`.
    fn enqueue_pet_movement(&mut self);
    /// `Rust.Application.isQuitting`.
    fn is_quitting(&self) -> bool;
    /// `BaseEntity.Query.Server.AddBrain` / `RemoveBrain`.
    fn add_brain(&mut self, owner: u64);
    fn remove_brain(&mut self, owner: u64);
    /// `HumanNPC.VirtualInfoZone` ?? `AIInformationZone.GetForPoint(position)` (OnDestroy), or
    /// `GetForPoint(position, false)` (InitializeAI).
    fn zone_for_brain(&mut self, owner: u64, fall_back_to_nearest: bool) -> Option<u64>;
    fn register_sleepable(&mut self, zone: u64, owner: u64);
    fn unregister_sleepable(&mut self, zone: u64, owner: u64);
    /// `baseEntity.ClientRPC(NetworkGroup("ClientChangeState"), state)`.
    fn client_change_state(&mut self, owner: u64, state: i32);
    /// `DesigningPlayer.ClientRPC(Player("OnDebugAIEventTriggeredStateChange"), …)`.
    fn debug_state_change(&mut self, player: u64, previous: i32, new: i32, source_event: i32);
    // IAIGroupable on another brain (`friendly.GetComponent<IAIGroupable>()`).
    /// `AI.groups`.
    fn groups_enabled(&self) -> bool;
    /// `Senses.Memory.Friendlies` with a groupable component, in list order (null entries dropped).
    fn groupable_friendlies(&mut self) -> Vec<u64>;
    fn other_in_group(&mut self, brain: u64) -> bool;
    fn other_add_member(&mut self, brain: u64, member: u64) -> bool;
    fn other_remove_member(&mut self, brain: u64, member: u64);
    fn other_join_group(&mut self, brain: u64, leader: u64, leader_entity: u64);
    fn other_set_ungrouped(&mut self, brain: u64);
    fn other_set_group_roam_root(&mut self, brain: u64, root: V3);
}

impl<B: Bodies> Brain<B> {
    /// `BaseAIBrain.ShouldServerThink` with its `ThinkMode` gate ([`Brain::should_server_think`] is
    /// the Interval branch).
    pub fn should_server_think_mode(&self, life: &Life, time: f32) -> bool {
        match life.think_mode {
            ThinkMode::None => false,
            ThinkMode::Interval => self.should_server_think(time),
            ThinkMode::FixedUpdate => false,
        }
    }

    /// port: BaseAIBrain.HasState
    pub fn has_state(&self, s: AiState) -> bool {
        self.bodies.has(s)
    }

    /// port: BaseAIBrain.OnStateChanged
    /// The base half; subclass overrides run through [`Bodies::on_state_changed`].
    pub fn on_state_changed_base(&self, life: &Life, h: &mut dyn LifeHost) {
        if life.send_client_current_state {
            let s = self.core.current.map_or(AiState::None, |s| s).as_i32();
            h.client_change_state(self.core.owner, s);
        }
    }

    /// port: BaseAIBrain.SaveComponent
    pub fn save_component(&self, life: &Life) -> Option<pb::BrainComponent> {
        let s = self.core.current.filter(|_| life.send_client_current_state)?;
        Some(pb::BrainComponent { current_state: s.as_i32() })
    }
}

/// port: BaseAIBrain.SendStateChangeEvent
pub fn send_state_change_event(life: &Life, h: &mut dyn LifeHost, previous: i32, new: i32, source_event: i32) {
    if let Some(p) = life.designing_player {
        h.debug_state_change(p, previous, new, source_event);
    }
}

/// port: BaseAIBrain.GetBrainBaseEntity
pub fn brain_base_entity(core: &Core) -> u64 {
    core.owner
}

/// port: BaseAIBrain.ForceSetAge
pub fn force_set_age(core: &mut Core, age: f32) {
    core.age = age;
}

/// port: BaseAIBrain.SetThinkMode
pub fn set_think_mode(life: &mut Life, mode: ThinkMode) {
    life.think_mode = mode;
}

/// port: BaseAIBrain.GetStateList
/// `states.Keys` in insertion order: the brain class's `AddStates` order.
pub fn state_list(added: &[AiState]) -> Vec<AiState> {
    added.to_vec()
}

/// port: BaseAIBrain.AddState
/// Duplicates are dropped (vanilla warns); `newState.Reset()` is the body's.
pub fn add_state(states: &mut Vec<AiState>, s: AiState) -> bool {
    if states.contains(&s) {
        return false;
    }
    states.push(s);
    true
}

/// port: BaseAIBrain.OnAIDesignLoadedAtIndex — the base is empty.
pub fn on_ai_design_loaded_at_index(_index: i32) {}

/// port: BaseAIBrain.StartMovementTick
pub fn start_movement_tick(life: &mut Life, h: &mut dyn LifeHost) {
    life.last_movement_tick_time = h.realtime();
    h.cancel_tick_movement();
    h.invoke_tick_movement(life.movement_tick_start_delay, 0.1, 0.010_000_001);
}

/// port: BaseAIBrain.StopMovementTick
pub fn stop_movement_tick(h: &mut dyn LifeHost) {
    h.cancel_tick_movement();
}

/// port: BaseAIBrain.TickMovement
pub fn tick_movement(life: &mut Life, h: &mut dyn LifeHost) {
    if h.queued_movements_allowed() && life.use_queued_movement_updates && h.has_navigator() {
        if h.only_queue_base_nav_movements() && !h.navigator_is_base_nav() {
            do_movement_tick(life, h);
            return;
        }
        h.enqueue_pet_movement();
    } else {
        do_movement_tick(life, h);
    }
}

/// port: BaseAIBrain.DoMovementTick
pub fn do_movement_tick(life: &mut Life, h: &mut dyn LifeHost) {
    let now = h.realtime();
    let delta = now - life.last_movement_tick_time;
    life.last_movement_tick_time = now;
    if h.has_navigator() {
        h.navigator_think(delta);
    }
}

/// `BaseAIBrain`'s explicit `IAISleepable.AllowedToSleep` (untagged: TagResolver can't name an
/// explicit interface impl).
pub fn allowed_to_sleep(life: &Life) -> bool {
    life.allowed_to_sleep
}

/// `BaseAIBrain`'s explicit `IAISleepable.SleepAI` (untagged, as [`allowed_to_sleep`]).
pub fn sleep_ai(core: &mut Core, h: &mut dyn LifeHost) {
    if !core.sleeping {
        core.sleeping = true;
        if h.has_navigator() {
            h.navigator_pause();
        }
        stop_movement_tick(h);
    }
}

/// port: BaseAIBrain.Start
/// `AddStates` is the brain class's (its [`Bodies`]); then `InitializeAI`'s engine half.
pub fn start(core: &Core, life: &mut Life, h: &mut dyn LifeHost) {
    add_states();
    initialize_ai_registration(core, life, h);
}

/// port: BaseAIBrain.AddStates — the base resets `states` (a [`Bodies`] set is fixed at build).
pub fn add_states() {}

/// `InitializeAI`'s zone / tree / movement-tick registration; the design load is
/// [`Brain::load_design`], `Senses.Init` is [`crate::senses::Senses::init`].
fn initialize_ai_registration(core: &Core, life: &mut Life, h: &mut dyn LifeHost) {
    if life.use_ai_design
        && let Some(z) = h.zone_for_brain(core.owner, false)
    {
        h.register_sleepable(z, core.owner);
    }
    h.add_brain(core.owner);
    start_movement_tick(life, h);
}

/// port: BaseAIBrain.OnDestroy
pub fn on_destroy(core: &mut Core, life: &mut Life, h: &mut dyn LifeHost) {
    if h.is_quitting() {
        return;
    }
    h.remove_brain(core.owner);
    if let Some(z) = h.zone_for_brain(core.owner, true) {
        h.unregister_sleepable(z, core.owner);
    }
    leave_group(core, life, h);
    stop_movement_tick(h);
}

/// port: BaseAIBrain.InGroup
pub fn in_group(life: &Life) -> bool {
    life.group.is_grouped
}

/// port: BaseAIBrain.UpdateGroup
pub fn update_group(core: &mut Core, life: &mut Life, h: &mut dyn LifeHost) {
    if !h.groups_enabled() || life.group.max_group_size <= 0 || in_group(life) {
        return;
    }
    let friendlies = h.groupable_friendlies();
    if friendlies.is_empty() {
        return;
    }
    let mut first_free = None;
    for f in friendlies {
        if h.other_in_group(f) && h.other_add_member(f, core.owner) {
            break;
        }
        if first_free.is_none() && !h.other_in_group(f) {
            first_free = Some(f);
        }
    }
    if !in_group(life)
        && let Some(f) = first_free
    {
        add_member(core, life, h, f);
    }
}

/// port: BaseAIBrain.AddMember
pub fn add_member(core: &mut Core, life: &mut Life, h: &mut dyn LifeHost, member: u64) -> bool {
    let g = &mut life.group;
    if g.is_grouped && !g.is_group_leader {
        return g.group_leader.is_some_and(|l| h.other_add_member(l, member));
    }
    if g.max_group_size <= 0 {
        return false;
    }
    if g.members.contains(&member) {
        return true;
    }
    if g.members.len() as i32 + 1 >= g.max_group_size {
        return false;
    }
    g.members.push(member);
    g.is_grouped = true;
    g.is_group_leader = true;
    g.group_leader = Some(core.owner);
    let rt = h.realtime();
    core.memory.entity.set(Some(core.owner), 6, rt);
    h.other_join_group(member, core.owner, core.owner);
    true
}

/// port: BaseAIBrain.JoinGroup
pub fn join_group(core: &mut Core, life: &mut Life, realtime: f32, leader: u64, leader_entity: u64) {
    core.memory.entity.set(Some(leader_entity), 6, realtime);
    life.group.group_leader = Some(leader);
    life.group.is_group_leader = false;
    life.group.is_grouped = true;
}

/// port: BaseAIBrain.SetGroupRoamRootPosition
pub fn set_group_roam_root_position(core: &mut Core, life: &Life, h: &mut dyn LifeHost, root: V3) {
    if life.group.is_group_leader {
        for &m in &life.group.members {
            h.other_set_group_roam_root(m, root);
        }
    }
    let rt = h.realtime();
    core.memory.position.set(Some(root), 5, rt);
}

/// port: BaseAIBrain.LeaveGroup
pub fn leave_group(core: &mut Core, life: &mut Life, h: &mut dyn LifeHost) {
    if !in_group(life) {
        return;
    }
    if life.group.is_group_leader {
        let Some(&heir) = life.group.members.first() else { return };
        remove_member(life, h, heir);
        for i in (0..life.group.members.len()).rev() {
            let m = life.group.members[i];
            if m != heir {
                remove_member(life, h, m);
                h.other_add_member(heir, m);
            }
        }
        life.group.members.clear();
    } else if let Some(l) = life.group.group_leader {
        h.other_remove_member(l, core.owner);
    }
}

/// port: BaseAIBrain.RemoveMember
pub fn remove_member(life: &mut Life, h: &mut dyn LifeHost, member: u64) {
    let g = &mut life.group;
    if !g.is_group_leader {
        return;
    }
    let Some(i) = g.members.iter().position(|&m| m == member) else { return };
    g.members.remove(i);
    h.other_set_ungrouped(member);
    if g.members.is_empty() {
        set_ungrouped(life);
    }
}

/// port: BaseAIBrain.SetUngrouped
pub fn set_ungrouped(life: &mut Life) {
    life.group.is_grouped = false;
    life.group.is_group_leader = false;
    life.group.group_leader = None;
}
