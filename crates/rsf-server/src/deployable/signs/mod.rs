//! Signs and paintables, neon signs, photo frames, spray cans and wallpaper, easels, sculptures,
//! trophies, balloons, figurines, wanted posters.

pub mod access;
pub mod content;
pub mod decal;
pub mod decor;
mod fields;
pub mod frame_io;
pub mod jpg;
pub mod loading;
pub mod painted_item;
mod reskin;
mod save;
pub mod scenario;
mod sculpture;
pub mod sculpture_commands;
pub mod sculpture_data;
pub mod sculpture_mesh;
pub mod signage;
pub(crate) mod spray;
pub mod state;
mod sync;

pub use sync::reset as reset_sync_vars;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::Handler;
use crate::entity::save::SaveInfo;

pub fn handler(key: &str) -> Option<Handler> {
    Some(match key {
        "Signage.LockSign" | "CarvablePumpkin.LockSign" | "PhotoFrame.LockSign" | "PartyBalloon.LockBalloon" => {
            signage::lock_sign
        }
        "Signage.UnLockSign" | "CarvablePumpkin.UnLockSign" | "PhotoFrame.UnLockSign" | "PartyBalloon.UnLockBalloon" => {
            signage::unlock_sign
        }
        "Signage.UpdateSign" | "CarvablePumpkin.UpdateSign" => signage::update_sign,
        "PhotoFrame.UpdateSign" => signage::photo_frame_update_sign,
        "NeonSign.SetAnimationSpeed" => signage::neon_set_animation_speed,
        "NeonSign.UpdateNeonColors" => signage::neon_update_colors,
        "OrnateFrame.RPC_ConfigureFrame" => signage::configure_frame,
        "ShutterFrame.RPC_ToggleShutter" => signage::toggle_shutter,
        "PartyBalloon.RPC_ConfigureBalloon" => signage::configure_balloon,
        "WantedPoster.UpdatePoster" => signage::update_poster,
        "WantedPoster.ClearPlayer" => signage::clear_poster,
        "BaseSculpture.SV_LockSculpture" => sculpture::lock_sculpture,
        "BaseSculpture.SV_UnlockSculpture" => sculpture::unlock_sculpture,
        "BaseSculpture.SV_SendSculptureUpdate" => sculpture::send_sculpture_update,
        "SprayCan.Server_SetEntityColour" => spray::set_entity_colour,
        "SprayCan.CreateSpray" => spray::create_spray,
        "SprayCan.ChangeItemSkin" => reskin::change_item_skin,
        "SprayCan.ChangeWallpaper" => spray::change_wallpaper,
        "SprayCan.BeginFreehandSpray" => spray::begin_freehand_spray,
        "SprayCanSpray.Server_RequestWaterClear" => spray::request_water_clear,
        "WallpaperPlanner.SERVER_SwitchMode" => spray::switch_mode,
        "WallpaperPlanner.SERVER_ChangeWallpaperToolSkin" => spray::change_tool_skin,
        "SprayCanSpray_Freehand.Server_AddPointMidSpray" | "SprayCanSpray_Freehand.Server_FinishEditing" => {
            decor::freehand_noop
        }
        "FishMount.UseFish" => decor::use_fish,
        "DeployedFigurine.Server_Poke" => decor::poke_figurine,
        "HuntingTrophy.ServerRequestSubmit" => decor::trophy_submit,
        "HuntingTrophy.ServerRequestClear" => decor::trophy_clear,
        "EaselDeployable.Server_StartPainting" | "EaselDeployable.Server_StopPainting" => decor::easel_noop,
        "PaintedItemStorageEntity.Server_UpdateImage" => painted_item::update_image,
        "ImageStorageEntity.ImageRequested" => decor::image_requested,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    SprayClearBusy,
    SprayOutOfAuth,
    FishClearBusy,
    FigurineClearBusy,
    SculptureResetBlock,
}

impl Timer {
    pub const ALL: [Self; 5] =
        [Self::SprayClearBusy, Self::SprayOutOfAuth, Self::FishClearBusy, Self::FigurineClearBusy, Self::SculptureResetBlock];

    pub fn method(self) -> &'static str {
        match self {
            Self::SculptureResetBlock => "BaseSculpture.ResetBlockExcludeLayers",
            Self::SprayClearBusy => "SprayCan.ClearBusy",
            Self::SprayOutOfAuth => "SprayCanSpray.ApplyOutOfAuthConditionPenalty",
            Self::FishClearBusy => "FishMount.ClearBusy",
            Self::FigurineClearBusy => "DeployedFigurine.ClearBusy",
        }
    }
}

pub fn run_timer(world: &mut World, e: Entity, t: Timer) {
    match t {
        Timer::SprayClearBusy => spray::clear_busy(world, e),
        Timer::SprayOutOfAuth => decal::out_of_auth_penalty(world, e),
        Timer::FishClearBusy | Timer::FigurineClearBusy => decor::clear_busy(world, e),
        Timer::SculptureResetBlock => sculpture_mesh::reset_block_exclude_layers(world, e),
    }
}

pub fn server_init(world: &mut World, e: Entity) {
    sync::server_init(world, e);
    frame_io::server_init(world, e);
    sculpture_data::server_init(world, e);
}

pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    save::save(world, e, info, msg);
    decor::save_skull_trophy(world, e, info, msg);
}
