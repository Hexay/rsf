//! RPCs that only drive UI: plugin panels (`CommunityEntity`), toasts, entity panels.

use rsf_proto::Limits;
use rsf_proto::generated::protobuf::{CommunityEntityDestroyUIs, CustomPie, CustomVitals};

use super::RpcDef;

#[derive(Debug, Clone, PartialEq)]
pub enum UiEvent {
    /// A plugin's panel list as CUI JSON.
    AddUi(String),
    DestroyUi(String),
    DestroyUis(Box<CommunityEntityDestroyUIs>),
    CustomVitals(Box<CustomVitals>),
    CustomPie(Box<CustomPie>),
    /// "Blocked by <entity>": a phrase token and its English text.
    BlockedByToast { entity: u64, token: String, english: String },
    /// An error phrase token with one formatted phrase token.
    FormattedErrorToast { token: String, arg: String },
    /// A smart alarm's pairing prompt.
    SetupNotification { title: String, body: String },
    /// An RF object's frequency or a command block's command.
    OpenPanel(PanelValue),
    /// An arcade machine host's message to the players around it.
    ArcadeEntityMessage { id: u32, message: String },
    ArcadeDestroyEntity(u32),
}

#[derive(Debug, Clone, PartialEq)]
pub enum PanelValue {
    Frequency(i32),
    Command(String),
}

pub(super) const RPCS: &[RpcDef] = &[
    rpc!("AddUI", "cui.cui_test", |r| UiEvent::AddUi(r.string()?)),
    rpc!("DestroyUI", "cui.endtest", |r| UiEvent::DestroyUi(r.string()?)),
    rpc!("DestroyUIs", "CommunityEntity.SendDestroyUIs", proto UiEvent::DestroyUis),
    rpc!("RPC_UpdateVitals", "CommunityEntity.SendCustomVitals", proto UiEvent::CustomVitals),
    rpc!("OpenPie", "CommunityEntity.SendPie", proto UiEvent::CustomPie),
    rpc!("CLIENT_ShowBlockedByToast", "BasePlayer.ShowBlockedByEntityToast", |r| UiEvent::BlockedByToast {
        entity: r.u64()?,
        token: r.string()?,
        english: r.string()?,
    }),
    rpc!("Client_ShowFormattedErrorToast", "BaseCombatEntity.RPC_PickupStart", |r| UiEvent::FormattedErrorToast {
        token: r.string()?,
        arg: r.string()?,
    }),
    rpc!("SetupNotification", "SmartAlarm.StartSetupNotification", |r| UiEvent::SetupNotification {
        title: r.string()?,
        body: r.string()?,
    }),
    // Gotcha: two layouts under one name and no tag between them. An i32 frequency is 4 bytes; a
    // string is its u32 length plus that many bytes, so only the empty command is 4 bytes too.
    rpc!("CLIENT_OpenPanel", "RFBroadcaster.SERVER_RequestOpenPanel", |r| UiEvent::OpenPanel(if r.remaining() == 4 {
        PanelValue::Frequency(r.i32()?)
    } else {
        PanelValue::Command(r.string()?)
    })),
    rpc!("GetEntityMessage", "BaseArcadeMachine.BroadcastEntityMessage", |r| UiEvent::ArcadeEntityMessage {
        id: r.u32()?,
        message: r.string()?,
    }),
    rpc!("DestroyEntity", "BaseArcadeMachine.DestroyMessageFromHost", |r| UiEvent::ArcadeDestroyEntity(r.u32()?)),
];
