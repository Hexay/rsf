//! `Network.Message.Type` (Facepunch.Network/Network/Message.cs:7-47).

/// `Network.Defines.lowestUserPacket`: wire id = type + 140; ids below it belong to RakNet.
pub const WIRE_OFFSET: u8 = 140;

macro_rules! message_types {
    ($($name:ident = $v:literal, $enc:literal;)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        #[repr(u8)]
        pub enum MessageType {
            $($name = $v,)*
        }

        impl MessageType {
            pub const ALL: &'static [MessageType] = &[$(MessageType::$name,)*];

            pub const fn from_id(id: u8) -> Option<Self> {
                match id {
                    $($v => Some(Self::$name),)*
                    _ => None,
                }
            }

            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$name => stringify!($name),)*
                }
            }

            /// `Message.EncryptionPerType[type]`.
            const fn table_encrypted(self) -> bool {
                match self {
                    $(Self::$name => $enc,)*
                }
            }
        }
    };
}

message_types! {
    First = 0, false;
    Welcome = 1, false;
    Auth = 2, false;
    Approved = 3, false;
    Ready = 4, false;
    Entities = 5, true;
    EntityDestroy = 6, true;
    GroupChange = 7, true;
    GroupDestroy = 8, true;
    RPCMessage = 9, true;
    EntityPosition = 10, true;
    ConsoleMessage = 11, true;
    ConsoleCommand = 12, true;
    Effect = 13, true;
    DisconnectReason = 14, true;
    Tick = 15, true;
    Message = 16, true;
    RequestUserInformation = 17, false;
    GiveUserInformation = 18, false;
    GroupEnter = 19, true;
    GroupLeave = 20, true;
    VoiceData = 21, true;
    EAC = 22, false;
    EntityFlags = 23, true;
    World = 24, false;
    ConsoleReplicatedVars = 25, false;
    QueueUpdate = 26, false;
    SyncVar = 27, true;
    PackedSyncVar = 28, true;
}

impl MessageType {
    pub const fn id(self) -> u8 {
        self as u8
    }

    pub const fn wire(self) -> u8 {
        self as u8 + WIRE_OFFSET
    }

    pub const fn from_wire(b: u8) -> Option<Self> {
        match b.checked_sub(WIRE_OFFSET) {
            Some(id) => Self::from_id(id),
            None => None,
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|t| t.name() == s)
    }

    /// Whether `BaseNetwork.Encrypt` touches this type once a connection's level is above 0:
    /// the table entry, except type 0 and anything >= 28 (BaseNetwork.cs:581-593).
    pub const fn is_encrypted(self) -> bool {
        let id = self as u8;
        id != 0 && id < 28 && self.table_encrypted()
    }
}
