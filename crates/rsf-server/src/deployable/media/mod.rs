//! Cassettes and what plays them; boomboxes, instruments, megaphones and microphone stands; telephones and mobile phones.

pub mod cassette;
pub mod cassette_player;
pub mod phone;
pub mod phone_book;
pub mod phone_rpc;
pub mod recorder;
pub mod sound;
pub mod stations;
mod vector_fields;
mod voicemail;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::Handler;
use crate::entity::save::SaveInfo;

pub fn handler(key: &str) -> Option<Handler> {
    let (class, method) = key.split_once('.')?;
    if matches!(class, "Telephone" | "MobilePhone") {
        return phone_handler(method);
    }
    Some(match key {
        "DeployableBoomBox.ServerTogglePlay" | "HeldBoomBox.ServerTogglePlay" | "ModularCarRadio.ServerTogglePlay" => {
            sound::toggle_play
        }
        "DeployableBoomBox.Server_UpdateRadioIP"
        | "HeldBoomBox.Server_UpdateRadioIP"
        | "ModularCarRadio.Server_UpdateRadioIP" => sound::update_radio_ip,
        "DeployableBoomBox.Server_UpdateVolume" => sound::update_volume,
        "RecorderTool.Server_TogglePlaying" | "DeployedRecorder.ServerTogglePlay" => recorder::toggle_playing,
        "RecorderTool.OnCassetteRecordingEnded" => recorder::on_cassette_recording_ended,
        "Cassette.Server_MakeNewFile" => cassette::make_new_file,
        "Megaphone.Server_ToggleBroadcasting" => sound::toggle_broadcasting,
        "MicrophoneStand.SetMode" => sound::set_mode,
        "InstrumentTool.Server_PlayNote" | "StaticInstrument.Server_PlayNote" => sound::play_note,
        "InstrumentTool.Server_StopNote" | "StaticInstrument.Server_StopNote" => sound::stop_note,
        _ => return None,
    })
}

fn phone_handler(method: &str) -> Option<Handler> {
    Some(match method {
        "ClearCurrentUser" => phone_rpc::clear_current_user,
        "SetCurrentUser" => phone_rpc::set_current_user,
        "InitiateCall" => phone_rpc::initiate_call,
        "AnswerPhone" => phone_rpc::answer_phone,
        "ServerHangUp" => phone_rpc::server_hang_up,
        "UpdatePhoneName" => phone_rpc::update_phone_name,
        "Server_RequestPhoneDirectory" => phone_rpc::request_phone_directory,
        "Server_AddSavedNumber" => phone_rpc::add_saved_number,
        "Server_RemoveSavedNumber" => phone_rpc::remove_saved_number,
        "Server_RequestCurrentState" => phone_rpc::request_current_state,
        "ServerSendVoicemail" => voicemail::send,
        "ServerPlayVoicemail" => voicemail::play,
        "ServerStopVoicemail" => voicemail::stop,
        "ServerDeleteVoicemail" => voicemail::delete,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    /// repeating 0.1 s while busy
    PhoneWatch,
    PhoneTimeOutDialing,
    PhoneTimeOutCall,
    /// repeating 1 s while playing
    BoomBoxCondition,
    /// repeating while broadcasting
    MegaphoneCondition,
    PhoneTriggerTimeOut,
    CassetteInserted,
}

impl Timer {
    pub const ALL: [Self; 7] = [
        Self::PhoneWatch,
        Self::PhoneTimeOutDialing,
        Self::PhoneTimeOutCall,
        Self::BoomBoxCondition,
        Self::MegaphoneCondition,
        Self::PhoneTriggerTimeOut,
        Self::CassetteInserted,
    ];

    pub fn method(self) -> &'static str {
        match self {
            Self::PhoneWatch => "PhoneController.WatchForDisconnects",
            Self::PhoneTimeOutDialing => "PhoneController.TimeOutDialing",
            Self::PhoneTimeOutCall => "PhoneController.TimeOutCall",
            Self::BoomBoxCondition => "BoomBox.DeductCondition",
            Self::MegaphoneCondition => "Megaphone.UpdateItemCondition",
            Self::PhoneTriggerTimeOut => "PhoneController.TriggerTimeOut",
            Self::CassetteInserted => "Cassette.DelayedCassetteInserted",
        }
    }
}

fn timer(t: Timer) -> super::Timer {
    super::Timer::Media(t)
}

pub fn run_timer(world: &mut World, e: Entity, t: Timer) {
    match t {
        Timer::PhoneWatch => phone::watch_for_disconnects(world, e),
        Timer::PhoneTimeOutDialing => phone::time_out_dialing(world, e),
        Timer::PhoneTimeOutCall => phone::time_out_call(world, e),
        Timer::BoomBoxCondition => sound::deduct_condition(world, e),
        Timer::MegaphoneCondition => sound::megaphone_condition(world, e),
        Timer::PhoneTriggerTimeOut => phone::trigger_time_out(world, e),
        Timer::CassetteInserted => cassette::delayed_cassette_inserted(world, e),
    }
}

pub fn server_init(world: &mut World, e: Entity) {
    phone::ensure(world, e);
    sound::server_init(world, e);
}

pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    phone_book::save(world, e, info, msg);
    sound::save(world, e, info, msg);
}
