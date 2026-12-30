//! Door, lock and sleeping-bag field types of [`super::base_fields::BaseFields`].

/// `Door`.
#[derive(Debug, Clone, Default)]
pub struct DoorFields {
    pub can_take_lock: bool,
    pub has_hatch: bool,
    pub can_hand_open: bool,
    pub can_reverse_open: bool,
    pub knock_effect: Option<String>,
    pub open_anim_length: f32,
    pub close_anim_length: f32,
    /// The animator's open/close state lengths (doorclips.json; else the anim lengths): when
    /// `SendMessageToEntityOnAnimationFinish` clears `Busy`.
    pub open_clip: f32,
    pub close_clip: f32,
    pub can_take_closer: bool,
    pub can_take_knocker: bool,
    pub can_npc_open: bool,
    pub is_security_door: bool,
    pub check_phys_boxes_on_open: bool,
    /// `HasVehiclePushBoxes`
    pub vehicle_push_boxes: bool,
    /// The boxes' colliders and clip poses (doorboxes.json; `None`: not dumped, no trigger runs).
    pub push_boxes: Option<std::sync::Arc<Vec<super::door_boxes::PushBox>>>,
    pub gesture: Option<GestureDoorFields>,
    /// `DoorOneWayHandOpen.AutoCloseTime`
    pub auto_close: Option<f32>,
}

/// `GestureDoor`; `push` / `kick` are the `GestureConfig` references.
#[derive(Debug, Clone, Default)]
pub struct GestureDoorFields {
    pub push: Option<String>,
    pub kick: Option<String>,
    pub push_delay: f32,
    pub kick_delay: f32,
    pub weapon_delay: f32,
}

/// `BaseLock` + `CodeLock` + `KeyLock`.
#[derive(Debug, Clone, Default)]
pub struct LockFields {
    /// `itemType` (shortname): what `RPC_TakeLock` gives back.
    pub item_type: Option<String>,
    pub can_remove: bool,
    /// `CodeLock.effectUnlocked/Locked/Denied/CodeChanged/Shock`.
    pub effect_unlocked: Option<String>,
    pub effect_locked: Option<String>,
    pub effect_denied: Option<String>,
    pub effect_code_changed: Option<String>,
    pub effect_shock: Option<String>,
    /// `KeyLock.keyItemType` (shortname).
    pub key_item_type: Option<String>,
}

/// `SleepingBag`.
#[derive(Debug, Clone, Default)]
pub struct BagFields {
    pub seconds_between_reuses: f32,
    pub nice_name: String,
    pub spawn_offset: [f32; 3],
    /// `RespawnInformation.SpawnOptions.RespawnType` as its wire value.
    pub respawn_type: i32,
    pub can_be_public: bool,
    pub can_reassign_to_friends: bool,
    pub per_player_respawn_cooldown: bool,
    pub is_static: bool,
    pub clear_hostile: bool,
    pub counts_towards_bag_limit: bool,
}
