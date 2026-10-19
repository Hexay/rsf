//! Type trees: Unity's self-description of every serialized object, shipped in every Rust
//! bundle. A tree is a flat node list; `level` encodes nesting. `object` walks it.

use crate::reader::Reader;
use std::io;

pub struct Node {
    pub type_name: String,
    pub name: String,
    pub level: u8,
    pub byte_size: i32,
    pub meta_flag: i32,
}

impl Node {
    /// Bit 14: align the cursor to four bytes after this field.
    pub fn aligns(&self) -> bool {
        self.meta_flag & 0x4000 != 0
    }
}

pub struct TypeInfo {
    pub class_id: i32,
    pub script_type_index: i16,
    pub nodes: Vec<Node>,
    /// `typed::tree_hash(&nodes)`; 0 without a tree.
    pub hash: u64,
}

/// Unity's built-in string table, addressed by byte offset with the high bit set; it must match
/// byte for byte.
const COMMON: &str = concat!(
    "AABB\0AnimationClip\0AnimationCurve\0AnimationState\0Array\0Base\0BitField\0bitset\0",
    "bool\0char\0ColorRGBA\0Component\0data\0deque\0double\0dynamic_array\0FastPropertyName\0",
    "first\0float\0Font\0GameObject\0Generic Mono\0GradientNEW\0GUID\0GUIStyle\0int\0list\0",
    "long long\0map\0Matrix4x4f\0MdFour\0MonoBehaviour\0MonoScript\0m_ByteSize\0m_Curve\0",
    "m_EditorClassIdentifier\0m_EditorHideFlags\0m_Enabled\0m_ExtensionPtr\0m_GameObject\0",
    "m_Index\0m_IsArray\0m_IsStatic\0m_MetaFlag\0m_Name\0m_ObjectHideFlags\0m_PrefabInternal\0",
    "m_PrefabParentObject\0m_Script\0m_StaticEditorFlags\0m_Type\0m_Version\0Object\0pair\0",
    "PPtr<Component>\0PPtr<GameObject>\0PPtr<Material>\0PPtr<MonoBehaviour>\0PPtr<MonoScript>\0",
    "PPtr<Object>\0PPtr<Prefab>\0PPtr<Sprite>\0PPtr<TextAsset>\0PPtr<Texture>\0PPtr<Texture2D>\0",
    "PPtr<Transform>\0Prefab\0Quaternionf\0Rectf\0RectInt\0RectOffset\0second\0set\0short\0size\0",
    "SInt16\0SInt32\0SInt64\0SInt8\0staticvector\0string\0TextAsset\0TextMesh\0Texture\0Texture2D\0",
    "Transform\0TypelessData\0UInt16\0UInt32\0UInt64\0UInt8\0unsigned int\0unsigned long long\0",
    "unsigned short\0vector\0Vector2f\0Vector3f\0Vector4f\0m_ScriptingClassIdentifier\0Gradient\0",
    "Type*\0int2_storage\0int3_storage\0BoundsInt\0m_CorrespondingSourceObject\0m_PrefabInstance\0",
    "m_PrefabAsset\0FileSize\0Hash128\0",
);

fn string_at(offset: u32, local: &[u8]) -> String {
    let (buf, off) = if offset & 0x8000_0000 != 0 {
        (COMMON.as_bytes(), (offset & 0x7fff_ffff) as usize)
    } else {
        (local, offset as usize)
    };
    let Some(rest) = buf.get(off..) else {
        return String::new();
    };
    let end = rest.iter().position(|&c| c == 0).unwrap_or(rest.len());
    String::from_utf8_lossy(&rest[..end]).into_owned()
}

/// SerializedFile v19+: version u16, level u8, flags u8, two string offsets, byte size,
/// index, meta flag, then a 64-bit reference type hash.
pub const NODE_SIZE: usize = 32;

/// Reads `count` nodes and their `string_size`-byte string buffer.
pub(crate) fn read_nodes(
    r: &mut Reader<'_>,
    count: usize,
    string_size: usize,
) -> io::Result<Vec<Node>> {
    let raw = r.take(count.saturating_mul(NODE_SIZE))?;
    let strings = r.take(string_size)?;
    let le32 = |c: &[u8], at: usize| u32::from_le_bytes([c[at], c[at + 1], c[at + 2], c[at + 3]]);
    Ok(raw
        .as_chunks::<NODE_SIZE>()
        .0
        .iter()
        .map(|c| Node {
            level: c[2],
            type_name: string_at(le32(c, 4), strings),
            name: string_at(le32(c, 8), strings),
            byte_size: le32(c, 12) as i32,
            meta_flag: le32(c, 20) as i32,
        })
        .collect())
}
