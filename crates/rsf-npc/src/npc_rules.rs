//! `HumanNPC` / `ScarecrowNPC`'s `IAISenses` / `IAIAttack` answers, their corpse and category
//! overrides, `HumanNPC.Hurt` / `AttackerInfo` and `NPCPlayer.DoThrow`.

use rsf_ai::math::{distance, magnitude, normalized, sub, V3};
use rsf_unity::arr::{arr4, vec3};

use crate::npc_player::{EntityClass, NpcBody, NpcKind, NpcPlayer, POSITION_TICK_RATE};

/// `BaseNpc.AiStatistics.FamilyEnum.Murderer`.
pub const FAMILY_MURDERER: i32 = 8;

/// port: NPCPlayer.get_PositionTickRate
pub fn position_tick_rate() -> f32 {
    POSITION_TICK_RATE
}

/// port: HumanNPC.IsThreat
/// port: ScarecrowNPC.IsThreat
pub fn is_threat(kind: NpcKind, e: Option<EntityClass>) -> bool {
    is_target(kind, e)
}

/// port: ScarecrowNPC.IsTarget
/// HumanNPC's is ported in `senses` (`known_as`); this is both, by kind.
pub fn is_target(kind: NpcKind, e: Option<EntityClass>) -> bool {
    let Some(e) = e else { return false };
    match kind {
        NpcKind::Scarecrow => e.is_player && !e.is_npc,
        _ => (e.is_player && !e.is_npc) || e.is_pet || e.is_scarecrow,
    }
}

/// port: HumanNPC.IsFriendly
/// port: ScarecrowNPC.IsFriendly
pub fn is_friendly(kind: NpcKind, own_prefab: u32, e: Option<EntityClass>) -> bool {
    match kind {
        NpcKind::Scarecrow => false,
        _ => e.is_some_and(|e| e.prefab_id == own_prefab),
    }
}

/// port: HumanNPC.EngagementRange
/// port: ScarecrowNPC.EngagementRange
/// `attack` = the held `AttackEntity`'s (effectiveRange, aiOnlyInRange); brain = (AttackRangeMultiplier, SenseRange).
pub fn engagement_range(attack: Option<(f32, bool)>, attack_range_multiplier: f32, sense_range: f32) -> f32 {
    match attack {
        Some((range, only_in_range)) => {
            let k = if only_in_range { 1.0f32 } else { 2.0 };
            (f64::from(range) * f64::from(k) * f64::from(attack_range_multiplier)) as f32
        }
        None => sense_range,
    }
}

/// port: ScarecrowNPC.IsTargetInRange
/// (in range, dist); HumanNPC's is ported in rsf-server `npc/brain/arms.rs`.
pub fn is_target_in_range(target_pos: V3, me: V3, engagement: f32) -> (bool, f32) {
    let dist = distance(target_pos, me);
    (dist <= engagement, dist)
}

/// port: ScarecrowNPC.CanSeeTarget
pub fn scarecrow_can_see_target(h: &mut dyn NpcBody, entity: Option<u64>) -> bool {
    entity.is_some_and(|e| h.is_visible_center_to_center(e))
}

/// port: ScarecrowNPC.IsOnCooldown
pub fn scarecrow_is_on_cooldown(h: &mut dyn NpcBody) -> bool {
    match h.attack_entity() {
        Some(a) => h.attack_has_cooldown(a),
        None => true,
    }
}

/// port: ScarecrowNPC.StartAttacking
pub fn scarecrow_start_attacking(h: &mut dyn NpcBody, target: u64) -> bool {
    if !h.entity_class(target).is_some_and(|c| c.is_combat) {
        return false;
    }
    scarecrow_attack(h, target);
    true
}

/// port: ScarecrowNPC.Attack
pub fn scarecrow_attack(h: &mut dyn NpcBody, target: u64) {
    let Some(at) = h.entity_server_position(target) else { return };
    let v = sub(at, h.server_position());
    if magnitude(v) > 0.001 {
        let r = rsf_unity::unity::look_rotation(vec3(normalized(v)), vec3([0.0, 1.0, 0.0]));
        h.set_server_rotation(arr4(r));
    }
    if let Some(a) = h.attack_entity() {
        h.attack_server_use(a);
    }
}

/// port: ScarecrowNPC.StopAttacking — empty.
pub fn scarecrow_stop_attacking() {}

/// port: ScarecrowNPC.Categorize
pub fn scarecrow_categorize() -> &'static str {
    "Scarecrow"
}

/// port: ScarecrowNPC.Family
pub fn scarecrow_family() -> i32 {
    FAMILY_MURDERER
}

/// port: HumanNPC.ShouldDropActiveItem
/// port: ScarecrowNPC.ShouldDropActiveItem
pub fn should_drop_active_item() -> bool {
    false
}

/// port: NPCPlayer.EligibleForWounding
pub fn eligible_for_wounding() -> bool {
    false
}

/// port: NPCPlayer.ApplyLoot — the base is empty (HumanNPC/Scarecrow: rsf-server `loot/fill.rs`).
pub fn apply_loot_base() {}

/// The corpse overrides `NPCPlayer.CreateCorpse` reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorpseRules {
    pub path: &'static str,
    pub take_children: bool,
    pub keep_clothing_intact: bool,
    /// None = `displayName`.
    pub override_name: Option<&'static str>,
    pub copy_inventory: bool,
}

/// port: NPCPlayer.get_CorpsePath
/// port: NPCPlayer.get_ShouldCorpseTakeChildren
/// port: NPCPlayer.get_KeepCorpseClothingIntact
/// port: NPCPlayer.get_OverrideCorpseName
/// port: NPCPlayer.get_CopyInventoryToCorpse
/// port: ScarecrowNPC.get_CorpsePath
/// port: ScarecrowNPC.get_ShouldCorpseTakeChildren
/// port: ScarecrowNPC.get_OverrideCorpseName
pub fn corpse_rules(kind: NpcKind) -> CorpseRules {
    match kind {
        NpcKind::Scarecrow => CorpseRules {
            path: "assets/prefabs/npc/murderer/murderer_corpse.prefab",
            take_children: false,
            keep_clothing_intact: true,
            override_name: Some("Scarecrow"),
            copy_inventory: true,
        },
        _ => CorpseRules {
            path: "assets/prefabs/npc/scientist/scientist_corpse.prefab",
            take_children: true,
            keep_clothing_intact: true,
            override_name: None,
            copy_inventory: true,
        },
    }
}

/// `HitInfo` as `HumanNPC.Hurt` touches it.
pub trait HurtInfo {
    fn scale_all(&mut self, k: f32);
    /// `info.Initiator` when non-null and not this entity (`EqualNetID`).
    fn other_initiator(&self) -> Option<u64>;
}

/// port: HumanNPC.Hurt
/// `base_hurt` = `NPCPlayer`'s (BasePlayer) Hurt; `set_known` = `Brain.Senses.Memory.SetKnown(initiator, this, null)`.
pub fn human_hurt(is_mounted: bool, info: &mut dyn HurtInfo, base_hurt: &mut dyn FnMut(&mut dyn HurtInfo), set_known: &mut dyn FnMut(u64)) {
    if is_mounted {
        info.scale_all(0.1);
    }
    base_hurt(info);
    if let Some(i) = info.other_initiator() {
        set_known(i);
    }
}

/// `PlayerLifeStory.DeathInfo`'s names `HumanNPC.AttackerInfo` sets.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AttackerNames {
    pub inflictor_name: Option<String>,
    pub attacker_name: String,
}

/// port: HumanNPC.AttackerInfo
/// After `base.AttackerInfo`. `belt0` = belt slot 0's shortname; `seat_weapon` = a mounted
/// `MountedWeaponSeat`'s `Owner.WeaponDef.shortname`; `death_icon` = a valid `DeathIconOverride`'s path.
pub fn human_attacker_info(belt0: Option<&str>, seat_weapon: Option<&str>, death_icon: Option<&str>, short_prefab_name: &str, out: &mut AttackerNames) {
    match belt0 {
        None => {
            if let Some(w) = seat_weapon {
                out.inflictor_name = Some(w.to_string());
            }
        }
        Some(s) => out.inflictor_name = Some(s.to_string()),
    }
    out.attacker_name = match death_icon {
        // Path.GetFileNameWithoutExtension
        Some(p) => std::path::Path::new(p).file_stem().map_or(String::new(), |s| s.to_string_lossy().into_owned()),
        None => short_prefab_name.to_string(),
    };
}

/// `DoThrow`'s `WaitForSeconds(1.5f)`.
pub const DO_THROW_WAIT: f32 = 1.5;

/// The thrown weapon calls `DoThrow`'s second half makes.
pub trait ThrowBody {
    fn set_aiming(&mut self, on: bool);
    fn position(&mut self) -> V3;
    fn target_position(&mut self, target: u64) -> V3;
    fn reset_attack_cooldown(&mut self, weapon: u64);
    fn server_throw(&mut self, weapon: u64, at: V3);
    /// `Invoke(EquipTest, 0.5f)`.
    fn invoke_equip_test(&mut self, delay: f32);
}

/// port: NPCPlayer.DoThrow — the coroutine's two halves around [`DO_THROW_WAIT`]: this sets
/// `modelState.aiming`; the host resumes [`do_throw_finish`] after the wait.
pub fn do_throw_begin(h: &mut dyn ThrowBody) {
    h.set_aiming(true);
}

/// After the wait: aim at the target, throw, re-equip in 0.5 s.
// TODO(exact): SetAimDirection is virtual; HumanNPC's override (rsf-server npc/brain/aim.rs) applies there, this calls the base
pub fn do_throw_finish(npc: &mut NpcPlayer, body: &mut dyn NpcBody, h: &mut dyn ThrowBody, weapon: u64, target: u64) {
    let at = h.target_position(target);
    let me = h.position();
    npc.set_aim_direction(body, normalized(sub(at, me)));
    h.reset_attack_cooldown(weapon);
    h.server_throw(weapon, at);
    h.set_aiming(false);
    h.invoke_equip_test(0.5);
}
