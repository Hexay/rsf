//! What the client sends for the survive loop: server-bound RPCs ([`Call`]) and console commands
//! ([`Command`]). Byte-checked against the real client's packets where a tap holds the action
//! (crates/rsf-client/tests/msg_send.rs; docs/client/MESSAGES.md § Client-sent).

use rsf_net::{NetResult, Payload, RpcMessage};

use crate::client::Client;
use crate::error::Result;

/// `StringPool.Get` of the handler names: MD5 of the lowercased name, first four bytes LE.
pub mod ids {
    pub const MOVE_ITEM: u32 = 3_041_092_525;
    pub const ITEM_CMD: u32 = 3_482_449_460;
    pub const PICKUP: u32 = 2_778_075_470;
    pub const RPC_OPEN_LOOT: u32 = 331_989_034;
    pub const RPC_LOOT_PLAYER: u32 = 3_692_395_068;
    pub const RPC_LOOT_CORPSE: u32 = 2_278_459_738;
    pub const RPC_OPEN_DOOR: u32 = 3_314_360_565;
    pub const RPC_CLOSE_DOOR: u32 = 3_999_508_679;
    pub const RPC_KNOCK_DOOR: u32 = 1_487_779_344;
    pub const RPC_ASSIST: u32 = 970_468_557;
    pub const REQUEST_RESPAWN_INFORMATION: u32 = 52_352_806;
    pub const BROADCAST_SIGNAL_FROM_CLIENT: u32 = 1_552_640_099;
    pub const ON_PLAYER_LANDED: u32 = 1_998_170_713;
    pub const CLIENT_LOADING_COMPLETE: u32 = 3_782_818_894;
    pub const CLIENT_KEEP_CONNECTION_ALIVE: u32 = 935_768_323;
}

/// Handler name (`Type.Method` on the server) and id of every [`Call`].
pub const CALLS: &[(&str, u32)] = &[
    ("PlayerInventory.MoveItem", ids::MOVE_ITEM),
    ("PlayerInventory.ItemCmd", ids::ITEM_CMD),
    ("WorldItem.Pickup", ids::PICKUP),
    ("StorageContainer.RPC_OpenLoot", ids::RPC_OPEN_LOOT),
    ("BasePlayer.RPC_LootPlayer", ids::RPC_LOOT_PLAYER),
    ("LootableCorpse.RPC_LootCorpse", ids::RPC_LOOT_CORPSE),
    ("Door.RPC_OpenDoor", ids::RPC_OPEN_DOOR),
    ("Door.RPC_CloseDoor", ids::RPC_CLOSE_DOOR),
    ("Door.RPC_KnockDoor", ids::RPC_KNOCK_DOOR),
    ("BasePlayer.RPC_Assist", ids::RPC_ASSIST),
    ("BasePlayer.RequestRespawnInformation", ids::REQUEST_RESPAWN_INFORMATION),
    ("BaseEntity.BroadcastSignalFromClient", ids::BROADCAST_SIGNAL_FROM_CLIENT),
    ("BasePlayer.OnPlayerLanded", ids::ON_PLAYER_LANDED),
    ("BasePlayer.ClientLoadingComplete", ids::CLIENT_LOADING_COMPLETE),
    ("BasePlayer.ClientKeepConnectionAlive", ids::CLIENT_KEEP_CONNECTION_ALIVE),
];

/// A server-bound RPC. The entity it goes to is the caller's: our player unless noted.
#[derive(Debug, Clone, PartialEq)]
pub enum Call {
    /// `amount` 0 = the whole stack; `slot` -1 = any.
    MoveItem { item: u64, container: u64, slot: i8, amount: u32 },
    /// `PlayerInventory.ItemCmd`: "drop", "consume", "unwrap", … with the amount the command takes.
    ItemCmd { item: u64, command: String, amount: i32 },
    /// To a dropped item or a collectible.
    Pickup,
    /// To a storage entity.
    OpenLoot,
    /// To a sleeping or wounded player.
    LootPlayer,
    /// To a corpse.
    LootCorpse,
    /// To a door.
    OpenDoor,
    CloseDoor,
    KnockDoor,
    /// To a wounded player.
    Assist,
    /// Asks for `PlayerEvent::RespawnInformation`.
    RequestRespawnInformation,
    /// To the held entity: `msg::entity::signal`, re-broadcast to everyone else.
    Signal { signal: i32, arg: String },
    /// The landing speed, for fall damage.
    Landed { velocity: f32 },
    LoadingComplete,
    KeepAlive,
}

impl Call {
    pub fn name_id(&self) -> u32 {
        match self {
            Self::MoveItem { .. } => ids::MOVE_ITEM,
            Self::ItemCmd { .. } => ids::ITEM_CMD,
            Self::Pickup => ids::PICKUP,
            Self::OpenLoot => ids::RPC_OPEN_LOOT,
            Self::LootPlayer => ids::RPC_LOOT_PLAYER,
            Self::LootCorpse => ids::RPC_LOOT_CORPSE,
            Self::OpenDoor => ids::RPC_OPEN_DOOR,
            Self::CloseDoor => ids::RPC_CLOSE_DOOR,
            Self::KnockDoor => ids::RPC_KNOCK_DOOR,
            Self::Assist => ids::RPC_ASSIST,
            Self::RequestRespawnInformation => ids::REQUEST_RESPAWN_INFORMATION,
            Self::Signal { .. } => ids::BROADCAST_SIGNAL_FROM_CLIENT,
            Self::Landed { .. } => ids::ON_PLAYER_LANDED,
            Self::LoadingComplete => ids::CLIENT_LOADING_COMPLETE,
            Self::KeepAlive => ids::CLIENT_KEEP_CONNECTION_ALIVE,
        }
    }

    pub fn args(&self) -> Vec<u8> {
        match self {
            Self::MoveItem { item, container, slot, amount } => crate::action::move_item_args(*item, *container, *slot, *amount),
            Self::ItemCmd { item, command, amount } => {
                let mut args = item.to_le_bytes().to_vec();
                push_string(&mut args, command);
                args.extend(amount.to_le_bytes());
                args
            }
            Self::Signal { signal, arg } => {
                let mut args = signal.to_le_bytes().to_vec();
                push_string(&mut args, arg);
                args
            }
            Self::Landed { velocity } => velocity.to_le_bytes().to_vec(),
            _ => Vec::new(),
        }
    }

    /// The whole packet, id byte first.
    pub fn packet(&self, entity: u64) -> NetResult<Vec<u8>> {
        RpcMessage { entity, name_id: self.name_id(), args: self.args() }.encode()
    }
}

/// `NetWrite.String`: `u32` byte length, then UTF-8.
fn push_string(out: &mut Vec<u8>, s: &str) {
    out.extend((s.len() as u32).to_le_bytes());
    out.extend(s.as_bytes());
}

/// A console command the server runs for this player.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// `up_to`: craft as many as the resources allow, at most `amount` (and at most 5).
    CraftAdd { item: i32, amount: i32, skin: u64, up_to: bool, attachment: u64 },
    CraftCancel { task: i32 },
    CraftFastTrack { task: i32 },
    Respawn,
    RespawnSleepingBag { bag: u64 },
    Chat(String),
    TeamChat(String),
    EndLoot,
    Kill,
}

/// `ConsoleSystem.BuildCommand` for string arguments: each quoted, a `"` inside as `\"`.
pub fn build_command(name: &str, args: &[&str]) -> String {
    let mut line = name.to_owned();
    for arg in args {
        line.push_str(" \"");
        line.push_str(&arg.replace('"', "\\\""));
        line.push('"');
    }
    line
}

impl Command {
    pub fn line(&self) -> String {
        // C#'s `bool.ToString()`.
        let flag = |b: bool| if b { "True" } else { "False" };
        match self {
            Self::CraftAdd { item, amount, skin, up_to, attachment } => build_command(
                "craft.add",
                &[&item.to_string(), &amount.to_string(), &skin.to_string(), flag(*up_to), &attachment.to_string()],
            ),
            Self::CraftCancel { task } => build_command("craft.canceltask", &[&task.to_string()]),
            Self::CraftFastTrack { task } => build_command("craft.fasttracktask", &[&task.to_string()]),
            Self::Respawn => "respawn".into(),
            Self::RespawnSleepingBag { bag } => build_command("respawn_sleepingbag", &[&bag.to_string()]),
            Self::Chat(text) => build_command("chat.say", &[text]),
            Self::TeamChat(text) => build_command("chat.teamsay", &[text]),
            Self::EndLoot => "inventory.endloot".into(),
            Self::Kill => "kill".into(),
        }
    }
}

impl Client {
    pub fn call(&mut self, entity: u64, call: &Call) -> Result<()> {
        self.rpc(entity, call.name_id(), call.args())
    }

    pub fn command(&mut self, command: &Command) -> Result<()> {
        self.console(&command.line())
    }
}
