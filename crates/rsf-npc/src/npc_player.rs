//! `NPCPlayer`'s legacy movement, think entry, aim and corpse/loadout overrides, with the
//! `HumanNPC` / `ScarecrowNPC` entity overrides keyed by [`NpcKind`]. Unwired: [`NpcBody`] has no
//! rsf-server implementation yet (rsf-server's `npc/` keeps its own ports of the wired subset).

use rsf_ai::math::{normalized, sub, V3};
use rsf_unity::arr::{arr, arr4, vec3};

use crate::math::{distance_2d, mathf_sin};

const UP: V3 = [0.0, 1.0, 0.0];

/// Which `NPCPlayer` subclass the entity is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NpcKind {
    /// `NPCPlayer` itself.
    Base,
    #[default]
    Human,
    Scarecrow,
}

/// `NPCPlayer`'s instance fields these methods read and write.
#[derive(Debug, Clone, PartialEq)]
pub struct NpcPlayer {
    pub kind: NpcKind,
    pub legacy_navigation: bool,
    pub random_offset: f32,
    pub final_destination: V3,
    /// port: NPCPlayer.get_IsDormant
    /// port: NPCPlayer.set_IsDormant
    pub is_dormant: bool,
    pub last_position_update_time: f32,
    pub last_movement_tick_time: f32,
    pub last_gun_shot_time: f32,
    pub loadout_name: Option<String>,
    /// `startHealth` / `maxHealthOverride`.
    pub start_health: f32,
    pub max_health_override: f32,
    /// HumanNPC `aimConeScale`.
    pub aim_cone_scale: f32,
    /// HumanNPC `lastDismountTime`.
    pub last_dismount_time: f32,
    /// Scarecrow `wasSoulReleased`.
    pub was_soul_released: bool,
}

impl Default for NpcPlayer {
    fn default() -> Self {
        Self {
            kind: NpcKind::Human,
            legacy_navigation: true,
            random_offset: 0.0,
            final_destination: [0.0; 3],
            is_dormant: false,
            last_position_update_time: 0.0,
            last_movement_tick_time: 0.0,
            last_gun_shot_time: 0.0,
            loadout_name: None,
            start_health: 0.0,
            max_health_override: 0.0,
            aim_cone_scale: 2.0,
            last_dismount_time: 0.0,
            was_soul_released: false,
        }
    }
}

/// `NPCPlayer.PositionTickRate`.
pub const POSITION_TICK_RATE: f32 = 0.1;

/// The `BasePlayer` / `AttackEntity` / agent calls these methods make.
pub trait NpcBody {
    fn time(&self) -> f32;
    fn realtime(&self) -> f32;
    fn is_client(&self) -> bool {
        false
    }
    fn is_alive(&mut self) -> bool;
    fn is_wounded(&mut self) -> bool;
    fn is_mounted(&mut self) -> bool;
    fn sync_position(&mut self) -> bool;
    fn is_destroyed(&mut self) -> bool;
    fn kill(&mut self);
    fn debug_log(&mut self, msg: &str);
    /// `transform.position`.
    fn position(&mut self) -> V3;
    fn server_position(&mut self) -> V3;
    fn set_server_position(&mut self, p: V3);
    /// `ValidBounds.Test(this, pos)`.
    fn valid_bounds(&mut self, pos: V3) -> bool;
    /// `NavAgent.SetDestination(pos)`.
    fn nav_agent_set_destination(&mut self, pos: V3);
    fn nav_agent_has_path(&mut self) -> bool;
    fn nav_agent_next_position_ws(&mut self) -> V3;
    fn nav_agent_speed(&mut self) -> f32;
    fn set_nav_agent_speed(&mut self, v: f32);
    /// `BasePlayer.GetSpeed(running, ducking, crawling)`.
    fn get_speed(&mut self, running: f32, ducking: f32, crawling: f32) -> f32;
    fn eyes_body_forward(&mut self) -> V3;
    /// `GetHeldEntity() as AttackEntity`.
    fn attack_entity(&mut self) -> Option<u64>;
    /// `AttackEntity.ModifyAIAim(aim)` (the no-sway overload).
    fn modify_ai_aim(&mut self, attack: u64, aim: V3) -> V3;
    /// `eyes.rotation = r; viewAngles = euler; ServerRotation = r`.
    fn set_eyes_rotation(&mut self, r: [f32; 4], view_angles: V3);
    /// `Random.Range(0, n)` for `EquipLoadout`.
    fn range_int(&mut self, site: &'static str, min: i32, max: i32) -> i32;
    /// `loads[i].niceName` and `GiveToPlayer(this)`.
    fn give_loadout(&mut self, index: usize) -> String;
    /// `NPCPlayer.EquipWeapon(skipDeployDelay)` (ported in rsf-server `npc/equip.rs`).
    fn equip_weapon(&mut self, skip_deploy_delay: bool);
    /// `HeldEntity is Chainsaw` → `ServerNPCStart()`.
    fn start_held_chainsaw(&mut self);
    /// `AttackEntity.effectiveRange`, `aiOnlyInRange`, `HasAttackCooldown()`.
    fn attack_effective_range(&mut self, attack: u64) -> (f32, bool);
    fn attack_has_cooldown(&mut self, attack: u64) -> bool;
    /// `AttackEntity.ServerUse()`.
    fn attack_server_use(&mut self, attack: u64);
    fn set_server_rotation(&mut self, r: [f32; 4]);
    /// `BasePlayer.DismountObject()` (the base).
    fn base_dismount_object(&mut self);
    /// `AIThinkManager.Remove(this)` then `base.DoServerDestroy()`.
    fn think_manager_remove(&mut self);
    fn base_do_server_destroy(&mut self);
    /// `entity.IsVisible(owner.CenterPoint(), entity.CenterPoint())`.
    fn is_visible_center_to_center(&mut self, entity: u64) -> bool;
    /// `entity is BasePlayer`, `entity.IsNpc`, `entity is BasePet`, `entity is ScarecrowNPC`, `prefabID`.
    fn entity_class(&mut self, entity: u64) -> Option<EntityClass>;
    fn prefab_id(&self) -> u32;
    fn entity_position(&mut self, entity: u64) -> Option<V3>;
    fn entity_server_position(&mut self, entity: u64) -> Option<V3>;
    /// `NPCPlayer.AmmoFractionRemaining`.
    fn ammo_fraction_remaining(&mut self) -> f32;
}

/// What the `IsTarget` / `IsFriendly` family reads off an entity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntityClass {
    pub is_player: bool,
    pub is_npc: bool,
    pub is_pet: bool,
    pub is_scarecrow: bool,
    pub is_combat: bool,
    pub prefab_id: u32,
}

/// port: NPCPlayer.get_IsNpc
pub fn is_npc() -> bool {
    true
}

/// port: NPCPlayer.IsNavRunning — the base (ScientistNPC and pets override it).
pub fn is_nav_running_base() -> bool {
    false
}

/// port: NPCPlayer.TickAi — the base is empty.
pub fn tick_ai_base(_delta: f32) {}

/// port: NPCPlayer.ServerThink — the base ticks the AI; the brain think is [`think_if_due`].
pub fn server_think_base(delta: f32) {
    tick_ai_base(delta);
}

/// port: HumanNPC.ServerThink
/// port: ScarecrowNPC.ServerThink
/// `base.ServerThink(delta)`, then `Brain.DoThink()` when `Brain.ShouldServerThink()`.
pub fn think_if_due(delta: f32, should_think: bool, do_think: &mut dyn FnMut()) {
    server_think_base(delta);
    if should_think {
        do_think();
    }
}

/// port: HumanNPC.TryThink
/// port: ScarecrowNPC.TryThink
/// `ServerThink_Internal()` (ported in rsf-server `npc/brain/think.rs`).
pub fn try_think(server_think_internal: &mut dyn FnMut()) {
    server_think_internal();
}

/// port: HumanNPC.get_Brain — a `ScientistBrain` handle.
/// port: HumanNPC.set_Brain
/// port: ScarecrowNPC.get_Brain — a `ScarecrowBrain` handle.
/// port: ScarecrowNPC.set_Brain
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BrainRef(pub Option<u64>);

impl NpcPlayer {
    /// port: NPCPlayer.TickMovement
    pub fn tick_movement(&mut self, h: &mut dyn NpcBody, nav_running: bool) {
        let now = h.realtime();
        let delta = now - self.last_movement_tick_time;
        self.last_movement_tick_time = now;
        self.movement_update(h, delta, nav_running);
    }

    /// port: NPCPlayer.MovementUpdate
    /// `nav_running` = `IsNavRunning()` (the subclass's), `HasPath` = it and `NavAgent.hasPath`.
    pub fn movement_update(&mut self, h: &mut dyn NpcBody, delta: f32, nav_running: bool) {
        if !self.legacy_navigation || h.is_client() || !h.is_alive() || h.is_wounded() || (!h.is_mounted() && !nav_running) {
            return;
        }
        if self.is_dormant || !h.sync_position() {
            if nav_running {
                let at = h.server_position();
                h.nav_agent_set_destination(at);
            }
            return;
        }
        let mut to = h.position();
        if nav_running && h.nav_agent_has_path() {
            to = h.nav_agent_next_position_ws();
        }
        if self.validate_next_position(h, to) {
            self.update_speed(h, delta);
            self.update_position_and_rotation(h, to);
        }
    }

    /// `NPCPlayer.ValidateNextPosition` (private; BaseNavigator's twin is ported in `nav_move`).
    fn validate_next_position(&self, h: &mut dyn NpcBody, to: V3) -> bool {
        if !h.valid_bounds(to) && !h.is_destroyed() {
            // TODO(exact): `this.ToString()` / `Vector3.ToString()` formatting
            h.debug_log(&format!("Invalid NavAgent Position: {to:?} (destroying)"));
            h.kill();
            return false;
        }
        true
    }

    /// `NPCPlayer.UpdateSpeed` (private).
    fn update_speed(&self, h: &mut dyn NpcBody, delta: f32) {
        let b = self.desired_move_speed(h);
        let a = h.nav_agent_speed();
        h.set_nav_agent_speed(rsf_unity::mathf::lerp(a, b, delta * 8.0));
    }

    /// `NPCPlayer.DesiredMoveSpeed`.
    pub fn desired_move_speed(&self, h: &mut dyn NpcBody) -> f32 {
        let running = mathf_sin(h.time() + self.random_offset);
        h.get_speed(running, 0.0, 0.0)
    }

    /// `NPCPlayer.UpdatePositionAndRotation` (the base).
    fn update_position_and_rotation(&mut self, h: &mut dyn NpcBody, to: V3) {
        self.last_position_update_time = h.time();
        h.set_server_position(to);
        let aim = self.aim_direction(h);
        self.set_aim_direction(h, aim);
    }

    /// `NPCPlayer.GetAimDirection` (the base; HumanNPC's returns the navigator's facing override first).
    pub fn aim_direction(&self, h: &mut dyn NpcBody) -> V3 {
        let me = h.position();
        if distance_2d(self.final_destination, me) >= 1.0 {
            let n = normalized(sub(self.final_destination, me));
            return [n[0], 0.0, n[2]];
        }
        h.eyes_body_forward()
    }

    /// port: NPCPlayer.SetAimDirection
    /// The base; HumanNPC's override is ported in rsf-server `npc/brain/aim.rs`.
    pub fn set_aim_direction(&mut self, h: &mut dyn NpcBody, mut aim: V3) {
        if rsf_unity::arr::eq(aim, [0.0; 3]) {
            return;
        }
        if let Some(a) = h.attack_entity() {
            aim = h.modify_ai_aim(a, aim);
        }
        let r = rsf_unity::unity::look_rotation(vec3(aim), vec3(UP));
        let euler = arr(rsf_unity::unity::euler_angles(r));
        h.set_eyes_rotation(arr4(r), euler);
        self.last_position_update_time = h.time();
    }

    /// port: NPCPlayer.GetNetworkTime
    pub fn network_time(&self, h: &mut dyn NpcBody) -> f32 {
        if h.realtime() - self.last_position_update_time > POSITION_TICK_RATE * 2.0 {
            return h.time();
        }
        self.last_position_update_time
    }

    /// port: NPCPlayer.EquipLoadout
    /// `count` = `loads.Length` (null counts as empty).
    pub fn equip_loadout(&mut self, h: &mut dyn NpcBody, count: usize) {
        if count == 0 {
            return;
        }
        let i = h.range_int("NPCPlayer.EquipLoadout", 0, count as i32);
        self.loadout_name = Some(h.give_loadout(i.max(0) as usize));
    }

    /// port: NPCPlayer.EquipTest
    pub fn equip_test(&self, h: &mut dyn NpcBody) {
        self.equip_weapon(h, true);
    }

    /// port: HumanNPC.EquipWeapon
    /// port: ScarecrowNPC.EquipWeapon
    pub fn equip_weapon(&self, h: &mut dyn NpcBody, skip_deploy_delay: bool) {
        h.equip_weapon(skip_deploy_delay);
        if self.kind == NpcKind::Scarecrow {
            h.start_held_chainsaw();
        }
    }

    /// port: NPCPlayer.GetPosition
    pub fn get_position(&self, h: &mut dyn NpcBody) -> V3 {
        h.position()
    }

    /// port: NPCPlayer.GetAttackEntity
    pub fn get_attack_entity(&self, h: &mut dyn NpcBody) -> Option<u64> {
        h.attack_entity()
    }

    /// port: HumanNPC.StartHealth
    /// port: ScarecrowNPC.StartHealth
    pub fn start_health(&self) -> f32 {
        self.start_health
    }

    /// port: HumanNPC.StartMaxHealth
    /// port: ScarecrowNPC.StartMaxHealth
    pub fn start_max_health(&self) -> f32 {
        self.start_health
    }

    /// port: HumanNPC.MaxHealth
    /// port: ScarecrowNPC.MaxHealth
    pub fn max_health(&self) -> f32 {
        if self.max_health_override > 0.0 { self.max_health_override } else { self.start_health }
    }

    /// port: HumanNPC.IsLoadBalanced
    pub fn is_load_balanced(&self) -> bool {
        self.kind == NpcKind::Human
    }

    /// port: HumanNPC.GetAimSwayScalar
    pub fn aim_sway_scalar(&self, time: f32) -> f32 {
        1.0 - rsf_unity::mathf::inverse_lerp(1.0, 3.0, time - self.last_gun_shot_time)
    }

    /// port: HumanNPC.GetAimConeScale
    /// `NPCPlayer`'s base is 1.
    pub fn aim_cone_scale(&self) -> f32 {
        if self.kind == NpcKind::Human { self.aim_cone_scale } else { 1.0 }
    }

    /// port: HumanNPC.DismountObject
    pub fn dismount_object(&mut self, h: &mut dyn NpcBody) {
        h.base_dismount_object();
        if self.kind == NpcKind::Human {
            self.last_dismount_time = h.time();
        }
    }

    /// port: HumanNPC.DoServerDestroy
    /// port: ScarecrowNPC.DoServerDestroy
    pub fn do_server_destroy(&self, h: &mut dyn NpcBody) {
        h.think_manager_remove();
        h.base_do_server_destroy();
    }

    /// port: HumanNPC.GetAmmoFraction
    pub fn ammo_fraction(&self, h: &mut dyn NpcBody) -> f32 {
        h.ammo_fraction_remaining()
    }

    /// port: ScarecrowNPC.ServerInit
    /// After `NPCPlayer.ServerInit` (the host's); `Brain = GetComponent<ScarecrowBrain>()` is the host's.
    pub fn scarecrow_server_init(&mut self, think: &mut crate::think::ThinkManager, npc: u64, is_client: bool) {
        if !is_client {
            think.add(npc);
            self.was_soul_released = false;
        }
    }
}

pub use crate::npc_rules::*;
