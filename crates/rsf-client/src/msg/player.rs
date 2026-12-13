//! RPCs about a player: loading, corrections, vitals, model state, death and respawn, timers.

use rsf_net::Vector3;
use rsf_proto::Limits;
use rsf_proto::generated::global::ModelState;
use rsf_proto::generated::protobuf::{OceanPaths, PlayerMetabolism, PlayerModifiers, RespawnInformation};

use super::{RpcDef, list_u32};

#[derive(Debug, Clone, PartialEq)]
pub enum PlayerEvent {
    StartLoading,
    /// A portal's loading screen; the flag is always true in the server build.
    StartLoadingQuick(bool),
    FinishLoading,
    /// Teleport or antihack correction; `parent` 0 = world space, else local to that entity.
    ForcePosition { pos: Vector3, parent: u64 },
    /// A forward vector, not angles.
    ForceViewAngles(Vector3),
    /// Full or masked by `changed_mask`: fold with [`super::vitals::Vitals::load`].
    Metabolism(Box<PlayerMetabolism>),
    Modifiers(Box<PlayerModifiers>),
    ModelState(Box<ModelState>),
    Died,
    RespawnInformation(Box<RespawnInformation>),
    /// `BasePlayer.TimeCategory` flags.
    RichPresence(i32),
    HostileLength(f32),
    WeaponDrawnDuration(f32),
    TransferProtection(f32),
    /// Handcuffs and weapon racks force the held slot.
    ActiveBeltSlot { position: i32, item: u64 },
    /// `None`: the whole set changed; `Some(0)`: none in particular.
    UnlockedBlueprint(Option<i32>),
    Wounded { recovery_chance: f32, time_left: f32, duration: f32 },
    /// `parent` 0 = world space.
    InheritedVelocity { velocity: Vector3, parent: u64 },
    MovementToggled(bool),
    /// 0 = stop spectating.
    SpectateTarget(u64),
    Achievement(String),
    /// Both 0 = no pet.
    Pet { prefab: u32, entity: u64 },
    FogOfWar(Vec<u32>),
    /// 0 = none in range.
    ActiveWorkbench(u64),
    GestureStarted(u32),
    GestureCancelled,
    HuntedByPredator(bool),
    CargoPatrolPath(Box<OceanPaths>),
    /// Sent on the deep sea manager, to the player crossing.
    DeepSea { entered: bool },
    WorldNotification { kind: i32, pos: Vector3 },
}

pub(super) const RPCS: &[RpcDef] = &[
    rpc!("StartLoading", "BasePlayer.PlayerInit", PlayerEvent::StartLoading),
    rpc!("StartLoading_Quick", "BasePortal.UsePortal", |r| PlayerEvent::StartLoadingQuick(r.bool()?)),
    rpc!("FinishLoading", "BasePlayer.EnterGame", PlayerEvent::FinishLoading),
    rpc!("ForcePositionTo", "AntiHack.ValidateMoves", |r| PlayerEvent::ForcePosition { pos: r.vector3()?, parent: 0 }),
    rpc!("ForcePositionToParentOffset", "BasePlayer.ServerFinalizePlayers", |r| PlayerEvent::ForcePosition {
        pos: r.vector3()?,
        parent: r.u64()?,
    }),
    rpc!("ForceViewAnglesTo", "BasePlayer.EnterGame", |r| PlayerEvent::ForceViewAngles(r.vector3()?)),
    rpc!("UpdateMetabolism", "PlayerMetabolism.SendChanges", proto PlayerEvent::Metabolism),
    rpc!("UpdateModifiers", "PlayerModifiers.SendChangesToClient", proto PlayerEvent::Modifiers),
    rpc!("OnModelState", "BasePlayer.SendModelState", proto PlayerEvent::ModelState),
    rpc!("OnDied", "BasePlayer.SendDeathInformation", PlayerEvent::Died),
    rpc!("OnRespawnInformation", "BasePlayer.SendRespawnOptions", proto PlayerEvent::RespawnInformation),
    rpc!("UpdateRichPresenceState", "BasePlayer.UpdateTimeCategory", |r| PlayerEvent::RichPresence(r.i32()?)),
    rpc!("SetHostileLength", "BasePlayer.SetHostileDuration", |r| PlayerEvent::HostileLength(r.f32()?)),
    rpc!("SetWeaponDrawnDuration", "BasePlayer.MarkWeaponDrawnDuration", |r| PlayerEvent::WeaponDrawnDuration(r.f32()?)),
    rpc!("SetTransferProtectionDuration", "BasePlayer.EnterGame", |r| PlayerEvent::TransferProtection(r.f32()?)),
    rpc!("SetActiveBeltSlot", "WeaponRack.GivePlayerWeapon", |r| PlayerEvent::ActiveBeltSlot { position: r.i32()?, item: r.u64()? }),
    rpc!("UnlockedBlueprint", "PlayerBlueprints.Unlock", |r| PlayerEvent::UnlockedBlueprint(if r.remaining() == 0 {
        None
    } else {
        Some(r.i32()?)
    })),
    rpc!("CLIENT_GetWoundedInformation", "BasePlayer.SendWoundedInformation", |r| PlayerEvent::Wounded {
        recovery_chance: r.f32()?,
        time_left: r.f32()?,
        duration: r.f32()?,
    }),
    rpc!("SetInheritedVelocity", "BasePlayer.ApplyInheritedVelocity", |r| PlayerEvent::InheritedVelocity {
        velocity: r.vector3()?,
        parent: r.u64()?,
    }),
    rpc!("TogglePlayerMovement", "ConVar.Debugging.enable_player_movement", |r| PlayerEvent::MovementToggled(r.bool()?)),
    rpc!("SpectateTarget", "BasePlayer.SpectatePlayer", |r| PlayerEvent::SpectateTarget(r.u64()?)),
    rpc!("RecieveAchievement", "BasePlayer.GiveAchievement", |r| PlayerEvent::Achievement(r.string()?)),
    rpc!("CLIENT_SetPetPrefabID", "BasePlayer.SendClientPetLink", |r| PlayerEvent::Pet { prefab: r.u32()?, entity: r.u64()? }),
    rpc!("ReceiveFogOfWarImages", "BasePlayer.SendFogImagesToClient", |r| PlayerEvent::FogOfWar(list_u32(&mut r)?)),
    rpc!("RPC_SetActiveWorkbench", "BasePlayer.SendActiveWorkbenchIfChanged", |r| PlayerEvent::ActiveWorkbench(r.u64()?)),
    rpc!("Client_StartGesture", "BasePlayer.Server_StartGesture", |r| PlayerEvent::GestureStarted(r.u32()?)),
    rpc!("Client_RemoteCancelledGesture", "BasePlayer.Server_CancelGesture", PlayerEvent::GestureCancelled),
    rpc!("CL_AddPredatorHuntingPlayer", "Rust.Ai.Gen2.TigerSneakTelegraphGrowl.UpdateTarget", |r| PlayerEvent::HuntedByPredator(r.bool()?)),
    rpc!("ReceiveCargoPatrolPath", "BasePlayer.SendCargoPatrolPath", proto PlayerEvent::CargoPatrolPath),
    rpc!("CLIENT_PlayerEnterOrLeaveDeepSea", "DeepSeaManager.PreTeleportPlayer", |r| PlayerEvent::DeepSea { entered: r.bool()? }),
    rpc!("Client_DoWorldNotification", "BasePlayer.Server_SendWorldNotification", |r| PlayerEvent::WorldNotification {
        kind: r.i32()?,
        pos: r.vector3()?,
    }),
];
