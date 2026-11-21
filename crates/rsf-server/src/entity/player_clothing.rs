//! BasePlayer's clothing-derived state, respawn gates and inventory-radiation invoke (breadth pass, unwired).

use bevy_ecs::prelude::*;

use super::player_move::MoveScales;

/// The clothing fields `UpdateMoveSpeedFromClothing` sets besides `MoveScales`.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct ClothingState {
    pub clothing_accuracy_bonus: f32,
    pub clothing_blocks_aiming: bool,
    pub equipping_blocked: bool,
    pub egg_vision: f32,
    pub weight: f32,
}

/// port: BasePlayer.UpdateMoveSpeedFromClothing — each wearable's movement, aim and weight terms.
#[crate::probe::hit]
pub fn update_move_speed_from_clothing(world: &mut World, player: Entity) {
    // TODO(exact): needs ItemModWearable (blocksAiming, blocksEquipping, accuracyBonus, eggVision,
    // weight, movementProperties) and ItemModContainerArmorSlot.TotalSpeedReduction; truth has none.
    let (mut num, mut num2, num3) = (0.0f32, 0.0f32, 0.0f32);
    let worn = world.get::<super::inventory::PlayerInventory>(player).map_or(0, |i| i.containers.0[crate::item::moves::WEAR].items.len());
    for _ in 0..worn {
        let num7 = 0.0f32;
        num = num.max(num7);
        num2 += num7;
    }
    let state = ClothingState::default();
    let mut scales = world.get::<MoveScales>(player).copied().unwrap_or_default();
    scales.clothing_move_speed_reduction = num2.max(num);
    scales.clothing_water_speed_bonus = num3;
    world.entity_mut(player).insert((scales, state));
    if state.equipping_blocked {
        super::inventory::update_active_item(world, player, 0);
    }
}

/// port: BasePlayer.SV_ClothingChanged
#[crate::probe::hit]
pub fn sv_clothing_changed(world: &mut World, player: Entity) {
    // UpdateProtectionFromClothing: ours computes it per hit (combat::protection::base_protection).
    update_move_speed_from_clothing(world, player);
}

/// port: BasePlayer.HasRespawnOptions
#[crate::probe::hit]
pub fn has_respawn_options(world: &World, player: Entity) -> bool {
    let Some(user) = world.get::<super::player::Player>(player).map(|p| p.userid) else { return false };
    !crate::base::respawn::spawn_options(world, user).is_empty()
}

/// port: BasePlayer.InNoRespawnZone — any TriggerNoRespawnZone the player is in.
#[crate::probe::hit]
pub fn in_no_respawn_zone(_world: &World, _player: Entity) -> bool {
    // TODO(exact): needs TriggerNoRespawnZone.InNoRespawnZone (no such triggers modelled).
    false
}

/// `inventoryRads` and whether `InflictRadsFromInventory` repeats (every 1 s from 1 s).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct InventoryRads {
    pub amount: f32,
    pub invoking: bool,
}

/// port: BasePlayer.PlayerInventoryRadioactivityChange — the repeat runs while ≥ 2500 rads are carried.
#[crate::probe::hit]
pub fn player_inventory_radioactivity_change(world: &mut World, player: Entity, rad_amount: f32, has_rads: bool) {
    // `Radiation.water_inventory_damage` (default true; not a convar of ours)
    let water_inventory_damage = true;
    if !water_inventory_damage {
        return;
    }
    let mut r = world.get::<InventoryRads>(player).copied().unwrap_or_default();
    r.amount = rad_amount;
    if !has_rads || rad_amount < 2500.0 {
        r.invoking = false;
    } else if !r.invoking {
        // TODO(exact): needs BasePlayer.InflictRadsFromInventory on InvokeRepeating(1, 1).
        r.invoking = true;
    }
    world.entity_mut(player).insert(r);
}
