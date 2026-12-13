//! RPCs any world entity sends its network group: signals, animal montages, aim, doors, sounds,
//! building blocks, and the manager entities' world lists (trees, global entities).

use rsf_net::Vector3;
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::{GlobalEntityCollection, GrowableEntity, Tree, TreeList};

use super::RpcDef;

/// `BaseEntity.Signal`.
pub mod signal {
    pub const ATTACK: i32 = 0;
    pub const ALT_ATTACK: i32 = 1;
    pub const DRY_FIRE: i32 = 2;
    pub const RELOAD: i32 = 3;
    pub const DEPLOY: i32 = 4;
    pub const FLINCH_HEAD: i32 = 5;
    pub const FLINCH_CHEST: i32 = 6;
    pub const FLINCH_STOMACH: i32 = 7;
    pub const FLINCH_REAR_HEAD: i32 = 8;
    pub const FLINCH_REAR_TORSO: i32 = 9;
    pub const THROW: i32 = 10;
    pub const RELAX: i32 = 11;
    pub const GESTURE: i32 = 12;
    pub const PHYS_IMPACT: i32 = 13;
    pub const EAT: i32 = 14;
    pub const STARTLED: i32 = 15;
    pub const ADMIRE: i32 = 16;
}

#[derive(Debug, Clone, PartialEq)]
pub enum EntityEvent {
    /// [`signal`]; `source`: the userid whose own prediction already played it, else 0.
    Signal { signal: i32, arg: String, source: u64 },
    /// `Animator.StringToHash` of the state; `additive` plays on layer 1.
    Montage { state: i32, additive: bool },
    MontageStopped,
    /// A turret's aim; `force` (ballista only) snaps instead of lerping.
    AimDir { dir: Vector3, force: bool },
    /// An AI brain's `AIState`.
    AiState(i32),
    DoorInterrupted { was_opening: bool, reverse: bool },
    Knock { from: Vector3 },
    CodeEntryFailed,
    /// A hackable crate's timer, in seconds.
    HackProgress { seconds: i32, required: i32 },
    PlayAudioFrom(u64),
    StopPlayingAudio(u64),
    VendingSounds { sell_order: Option<i32> },
    /// `Some(true)`: filling from a container, `Some(false)`: from the world, `None`: stopped.
    FillingSounds(Option<bool>),
    /// A building block's `BuildingGrade.Enum` and skin after an upgrade.
    UpgradeEffect { grade: i32, skin: u64 },
    RefreshSkin,
    ReskinResult { result: i32, entity: u64 },
    /// A cell of the tree manager's list; the empty form opens or closes a batch.
    Trees(Option<Box<TreeList>>),
    TreeSpawned(Box<Tree>),
    TreeDestroyed(u64),
    GlobalEntities(Box<GlobalEntityCollection>),
    PlantQuality(Box<GrowableEntity>),
    /// A deep sea teleport: world position and euler angles.
    SnapPosition { pos: Vector3, rot: Vector3 },
    /// A radius map marker's two colours (rgb, alpha) and radius.
    MarkerUpdate { color1: Vector3, alpha1: f32, color2: Vector3, alpha2: f32, radius: f32 },
    PhysPush { entity: u64, force: Vector3, at: Vector3 },
}

pub(super) const RPCS: &[RpcDef] = &[
    rpc!("SignalFromServer", "BaseEntity.SignalBroadcast", |r| EntityEvent::Signal {
        signal: r.i32()?,
        arg: String::new(),
        source: r.u64()?,
    }),
    rpc!("SignalFromServerEx", "BaseEntity.SignalBroadcast", |r| EntityEvent::Signal {
        signal: r.i32()?,
        arg: r.string()?,
        source: r.u64()?,
    }),
    rpc!("CL_PlayMontageDelayed", "Rust.Ai.Gen2.RootMotionPlayer.PlayServer", |r| EntityEvent::Montage { state: r.i32()?, additive: false }),
    rpc!("CL_PlayAdditiveMontage", "Rust.Ai.Gen2.RootMotionPlayer.PlayServerAdditive", |r| EntityEvent::Montage {
        state: r.i32()?,
        additive: true,
    }),
    rpc!("CL_StopMontage", "Rust.Ai.Gen2.RootMotionPlayer.StopServer", EntityEvent::MontageStopped),
    rpc!("CLIENT_ReceiveAimDir", "AutoTurret.SendAimDirImmediate", |r| EntityEvent::AimDir {
        dir: r.vector3()?,
        force: r.remaining() != 0 && r.bool()?,
    }),
    rpc!("ClientChangeState", "BaseAIBrain.OnStateChanged", |r| EntityEvent::AiState(r.i32()?)),
    rpc!("OnDoorInterrupted", "Door.OnObjects", |r| EntityEvent::DoorInterrupted { was_opening: r.bool()?, reverse: r.bool()? }),
    rpc!("ClientKnock", "DoorKnocker.Knock", |r| EntityEvent::Knock { from: r.vector3()? }),
    rpc!("CodeEntryFailed", "ModularCar.RPC_TryMountWithKeycode", EntityEvent::CodeEntryFailed),
    rpc!("UpdateHackProgress", "HackableLockedCrate.HackProgress", |r| EntityEvent::HackProgress { seconds: r.i32()?, required: r.i32()? }),
    rpc!("Client_PlayAudioFrom", "ConnectedSpeaker.OnFlagsChanged", |r| EntityEvent::PlayAudioFrom(r.u64()?)),
    rpc!("Client_StopPlayingAudio", "ConnectedSpeaker.OnFlagsChanged", |r| EntityEvent::StopPlayingAudio(r.u64()?)),
    rpc!("CLIENT_StartVendingSounds", "VendingMachine.SetPendingOrder", |r| EntityEvent::VendingSounds { sell_order: Some(r.i32()?) }),
    rpc!("CLIENT_CancelVendingSounds", "VendingMachine.ClearPendingOrder", EntityEvent::VendingSounds { sell_order: None }),
    rpc!("CLIENT_StartFillingSoundsContainer", "BaseLiquidVessel.StartFilling", EntityEvent::FillingSounds(Some(true))),
    rpc!("CLIENT_StartFillingSoundsWorld", "BaseLiquidVessel.StartFilling", EntityEvent::FillingSounds(Some(false))),
    rpc!("CLIENT_StopFillingSounds", "BaseLiquidVessel.StopFilling", EntityEvent::FillingSounds(None)),
    rpc!("DoUpgradeEffect", "BuildingBlock.DoUpgradeToGrade", |r| EntityEvent::UpgradeEffect { grade: r.i32()?, skin: r.u64()? }),
    rpc!("RefreshSkin", "BuildingBlock.DoRotation", EntityEvent::RefreshSkin),
    rpc!("Client_ReskinResult", "SprayCan.ChangeItemSkin", |r| EntityEvent::ReskinResult { result: r.i32()?, entity: r.u64()? }),
    RpcDef {
        name: "CLIENT_ReceiveTrees",
        writer: "TreeManager.SendSnapshot",
        decode: |r| Ok(EntityEvent::Trees(if r.remaining() == 0 { None } else { Some(Box::new(r.proto(Limits::NONE)?)) }).into()),
    },
    rpc!("CLIENT_TreeSpawned", "TreeManager.OnTreeSpawned", proto EntityEvent::TreeSpawned),
    rpc!("CLIENT_TreeDestroyed", "TreeManager.OnTreeDestroyed", |r| EntityEvent::TreeDestroyed(r.u64()?)),
    rpc!("CLIENT_EntityUpdates", "GlobalNetworkHandler.SendGlobalEntities", proto EntityEvent::GlobalEntities),
    rpc!("RPC_ReceiveQualityUpdate", "GrowableEntity.RPC_RequestQualityUpdate", proto EntityEvent::PlantQuality),
    rpc!("SnapPositionTo", "DeepSeaManager.TeleportEntity", |r| EntityEvent::SnapPosition { pos: r.vector3()?, rot: r.vector3()? }),
    rpc!("MarkerUpdate", "MapMarkerGenericRadius.SendUpdate", |r| EntityEvent::MarkerUpdate {
        color1: r.vector3()?,
        alpha1: r.f32()?,
        color2: r.vector3()?,
        alpha2: r.f32()?,
        radius: r.f32()?,
    }),
    rpc!("ClientPhysPush", "CeilingLight.OnAttacked", |r| EntityEvent::PhysPush { entity: r.u64()?, force: r.vector3()?, at: r.vector3()? }),
];
