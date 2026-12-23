//! Signs: `Signage` (and `NeonSign`), `CarvablePumpkin` and `PhotoFrame` — who may edit, the
//! edit history, texture slots, neon frame colours and what `Save` writes. Texture CRCs come from
//! FileStorage, which the server does not run: an accepted upload is a slot the port keeps at its
//! old value (docs/server/DEPLOYABLES.md § Signs).

mod access;
pub mod boombox;
mod content;
mod destroy;
pub mod fish_mount;
mod io_flag;
mod neon;
mod save;
mod sync;

pub use access::{can_lock_sign, can_unlock_sign, can_update_sign};
pub use content::{
    clear_content, ensure_initialized, load_sign, log_edit, post_init_shared, server_init, set_texture_crcs, update_slot,
};
pub use destroy::{SignEnv, do_server_destroy, frame_server_init, parent_easel, remove_from_easel};
pub use io_flag::{
    Notify, Toggle, do_update, flags_value, on_send_network_update, on_state_toggled, photo_flag_toggled,
    send_network_update,
};
pub use neon::{Lights, Neon, clamp_color, ensure_lights, set_animation_speed};
pub use save::{SignSave, owner_info, save_photo_frame, save_sign, should_network_owner_info};
pub use sync::{
    BLACK, SyncRead, auto_load, auto_save, on_sync_var, ornate_server_init, ornate_set_frame_text, ornate_set_text_colour,
    read_autosave, reset_sync_vars, set_easel_id, set_frame_text, set_shutter_open, set_text_colour, shutter_flag_toggled, toggle_shutter,
    base_write, weaver_id, write_autosave, write_autosave_base, write_sync_var,
};

use crate::flags::LOCKED;

/// The class that declares the family's methods (vanilla copies them per class, with differences).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// `Signage` and its `NeonSign`.
    Signage,
    CarvablePumpkin,
    PhotoFrame,
}

impl Class {
    /// From a type chain, most derived first.
    pub fn of<'a>(mut chain: impl Iterator<Item = &'a str>) -> Option<Self> {
        chain.find_map(|t| match t {
            "Signage" => Some(Self::Signage),
            "CarvablePumpkin" => Some(Self::CarvablePumpkin),
            "PhotoFrame" => Some(Self::PhotoFrame),
            _ => None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Signage => "Signage",
            Self::CarvablePumpkin => "CarvablePumpkin",
            Self::PhotoFrame => "PhotoFrame",
        }
    }

    /// `textureIDs` slots (`Signage`, `CarvablePumpkin`) rather than one overlay CRC.
    pub fn has_slots(self) -> bool {
        self != Self::PhotoFrame
    }
}

/// The PhotoFrame subclasses that declare sync vars of their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Frame {
    Plain,
    Ornate,
    Shutter,
}

impl Frame {
    /// From a type chain, most derived first.
    pub fn of<'a>(mut chain: impl Iterator<Item = &'a str>) -> Self {
        chain
            .find_map(|t| match t {
                "OrnateFrame" => Some(Self::Ornate),
                "ShutterFrame" => Some(Self::Shutter),
                _ => None,
            })
            .unwrap_or(Self::Plain)
    }
}

/// A sign's server state.
#[derive(Debug, Clone, PartialEq)]
pub struct Sign {
    pub id: u64,
    pub class: Class,
    pub frame: Frame,
    pub flags: i32,
    pub owner_id: u64,
    /// `paintableSources.Length`.
    pub texture_count: usize,
    /// `textureIDs`; `None` before `EnsureInitialized`.
    pub texture_ids: Option<Vec<u32>>,
    /// `PhotoFrame._overlayTextureCrc`.
    pub overlay_crc: u32,
    /// `PhotoFrame._photoEntity.uid`.
    pub photo_entity: u64,
    pub edit_history: Vec<u64>,
    /// `EaselId` (sync var 0 of `Signage` and `PhotoFrame`).
    pub easel_id: u64,
    /// `_cachedParentEasel` (kept across `EaselId` changes, as vanilla's).
    pub cached_easel: Option<u64>,
    /// `OrnateFrame.FrameText` (sync var 1).
    pub frame_text: Option<String>,
    /// `OrnateFrame.TextColour` (sync var 2).
    pub text_colour: [f32; 4],
    /// `ShutterFrame.IsShutterOpen` (sync var 1).
    pub shutter_open: bool,
    /// `Signage.RequiredHeldEntity.itemid`.
    pub required_held: Option<i32>,
    /// `GetParentEntity() is RentableShop`: its `ShopOwnerId`.
    pub rentable_shop_owner: Option<u64>,
    pub neon: Option<Neon>,
    /// [`Sign::has_toggle_type`].
    pub has_toggle: bool,
}

impl Sign {
    pub fn new(id: u64, class: Class, texture_count: usize, neon: bool) -> Self {
        Self {
            id,
            class,
            frame: Frame::Plain,
            flags: 0,
            owner_id: 0,
            texture_count,
            texture_ids: None,
            overlay_crc: 0,
            photo_entity: 0,
            edit_history: Vec::new(),
            easel_id: 0,
            cached_easel: None,
            frame_text: None,
            text_colour: [0.0; 4],
            shutter_open: false,
            required_held: None,
            rentable_shop_owner: None,
            neon: neon.then(Neon::default),
            has_toggle: false,
        }
    }

    /// Whether type `ty` carries an `EntityFlag_Toggle` (the signs capture: CarvablePumpkin's
    /// `_components.0`, FlagTogglePhotoFrame's `_components.1`).
    pub fn has_toggle_type(ty: &str) -> bool {
        matches!(ty, "CarvablePumpkin" | "FlagTogglePhotoFrame")
    }

    pub fn locked(&self) -> bool {
        self.flags & LOCKED != 0
    }
}

/// The editing player, as the checks read it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Player {
    pub id: u64,
    pub userid: u64,
    /// `BasePlayer.playerFlags`.
    pub flags: i32,
    /// The player's own `OwnerID` (a rentable shop's test).
    pub owner_id: u64,
    /// `GetHeldEntity().GetItem().info.itemid`.
    pub held_item: Option<i32>,
}

impl Player {
    pub const IS_ADMIN: i32 = 0x4;
    pub const IS_DEVELOPER: i32 = 0x80;

    pub fn admin_or_dev(&self) -> bool {
        self.flags & (Self::IS_ADMIN | Self::IS_DEVELOPER) != 0
    }
}
