//! Commands mods queue for the bridge to apply on Unity's main thread. Text lives in one arena
//! so the buffer is pointer-free and the C# side reads it with two base pointers.

/// One command mods can queue. Discriminants are the `kind` values the bridge switches on.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    ChatTo { player: u64, text: String },
    Broadcast { text: String },
    SpawnEntity { prefab: String, pos: [f32; 3] },
    Log { msg: String },
}

pub const KIND_CHAT_TO: u32 = 1;
pub const KIND_BROADCAST: u32 = 2;
pub const KIND_SPAWN_ENTITY: u32 = 3;
pub const KIND_LOG: u32 = 4;

/// Layout mirrored by `CommandRepr` in `bridge/src/RsfHost.cs`; change both together.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CommandRepr {
    pub kind: u32,
    pub text_len: u32,
    pub target: u64,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub text_offset: u32,
}

#[derive(Default)]
pub struct CommandBuffer {
    items: Vec<CommandRepr>,
    text: Vec<u8>,
}

impl CommandBuffer {
    pub fn push(&mut self, command: Command) {
        let (kind, target, pos, text) = match command {
            Command::ChatTo { player, text } => (KIND_CHAT_TO, player, [0.0; 3], text),
            Command::Broadcast { text } => (KIND_BROADCAST, 0, [0.0; 3], text),
            Command::SpawnEntity { prefab, pos } => (KIND_SPAWN_ENTITY, 0, pos, prefab),
            Command::Log { msg } => (KIND_LOG, 0, [0.0; 3], msg),
        };
        // Arena offsets are u32: a frame queuing >4 GiB of text is a bug upstream, so saturate.
        let text_offset = u32::try_from(self.text.len()).unwrap_or(u32::MAX);
        let text_len = u32::try_from(text.len()).unwrap_or(u32::MAX);
        self.text.extend_from_slice(text.as_bytes());
        self.items.push(CommandRepr { kind, text_len, target, x: pos[0], y: pos[1], z: pos[2], text_offset });
    }

    pub fn items(&self) -> &[CommandRepr] {
        &self.items
    }

    pub fn text(&self) -> &[u8] {
        &self.text
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.text.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_packed_into_one_arena() {
        let mut buf = CommandBuffer::default();
        buf.push(Command::ChatTo { player: 7, text: "hi".into() });
        buf.push(Command::SpawnEntity { prefab: "box".into(), pos: [1.0, 2.0, 3.0] });
        let [a, b] = buf.items() else { panic!("expected two commands") };
        assert_eq!((a.kind, a.target, a.text_offset, a.text_len), (KIND_CHAT_TO, 7, 0, 2));
        assert_eq!((b.kind, b.text_offset, b.text_len, b.y), (KIND_SPAWN_ENTITY, 2, 3, 2.0));
        assert_eq!(buf.text(), b"hibox");
    }

    #[test]
    fn command_repr_layout_matches_bridge() {
        assert_eq!(size_of::<CommandRepr>(), 32);
        assert_eq!(align_of::<CommandRepr>(), 8);
    }
}
