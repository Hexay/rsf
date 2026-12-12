//! Unity `SerializedFile` (v22+): type table with trees, object table, script types,
//! externals and SerializeReference type table. Parsed from the node's bytes; every offset
//! below is relative to the node start, which is also what Unity aligns against.

use crate::reader::{Reader, bad};
use crate::typetree::{self, Node, TypeInfo};
use std::io;

pub const CLASS_GAMEOBJECT: i32 = 1;
pub const CLASS_TRANSFORM: i32 = 4;
pub const CLASS_MATERIAL: i32 = 21;
pub const CLASS_MESHRENDERER: i32 = 23;
pub const CLASS_TEXTURE2D: i32 = 28;
pub const CLASS_MESHFILTER: i32 = 33;
pub const CLASS_MESH: i32 = 43;
pub const CLASS_MESHCOLLIDER: i32 = 64;
pub const CLASS_ANIMATIONCLIP: i32 = 74;
pub const CLASS_CUBEMAP: i32 = 89;
pub const CLASS_AVATAR: i32 = 90;
pub const CLASS_ANIMATORCONTROLLER: i32 = 91;
pub const CLASS_ANIMATOR: i32 = 95;
pub const CLASS_MONOBEHAVIOUR: i32 = 114;
pub const CLASS_MONOSCRIPT: i32 = 115;
pub const CLASS_SKINNEDMESHRENDERER: i32 = 137;
pub const CLASS_ASSETBUNDLE: i32 = 142;
pub const CLASS_TEXTURE2DARRAY: i32 = 187;
pub const CLASS_LODGROUP: i32 = 205;
pub const CLASS_ANIMATOROVERRIDECONTROLLER: i32 = 221;

pub struct Object {
    pub path_id: i64,
    /// Byte offset within the serialized file.
    pub start: usize,
    pub size: u32,
    pub class_id: i32,
    /// Index into `SerializedFile::types`.
    pub type_index: usize,
}

/// A `[SerializeReference]` type: its tree plus the managed type it names.
pub struct RefType {
    pub info: TypeInfo,
    pub class_name: String,
    pub namespace: String,
    pub assembly: String,
}

pub struct SerializedFile {
    pub version: u32,
    pub unity_version: String,
    pub platform: i32,
    pub objects: Vec<Object>,
    pub types: Vec<TypeInfo>,
    /// MonoScript PPtrs (fileID, pathID) that `TypeInfo::script_type_index` indexes.
    pub script_refs: Vec<(i32, i64)>,
    pub ref_types: Vec<RefType>,
    /// Files a PPtr's fileID indexes, 1-based; 0 is this file.
    pub externals: Vec<String>,
}

impl SerializedFile {
    /// The object's type tree; empty when the file was built without trees.
    pub fn nodes(&self, o: &Object) -> &[Node] {
        self.types
            .get(o.type_index)
            .map_or(&[], |t| t.nodes.as_slice())
    }
}

/// Parses `data`, which must be exactly one SerializedFile node.
pub fn read(data: &[u8]) -> io::Result<SerializedFile> {
    let mut r = Reader::new(data);
    // Legacy big-endian header; since v22 only the version is meaningful here.
    r.skip(8)?;
    let version = r.u32_be()?;
    r.skip(4)?;
    if version < 22 {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            format!("serialized file version {version} is older than this reader supports"),
        ));
    }
    let _endianness = r.u8()?;
    r.skip(3)?;
    let _metadata_size = r.u32_be()?;
    let file_size = r.i64_be()?;
    let data_offset = r.i64_be()?;
    r.skip(8)?;
    if file_size as u64 != data.len() as u64 {
        return Err(bad(format!(
            "header says {file_size} bytes, node holds {}",
            data.len()
        )));
    }

    let unity_version = r.cstring()?;
    let platform = r.i32_le()?;
    let trees = r.u8()? != 0;

    let count = r.u32_le()? as usize;
    let mut types = Vec::with_capacity(count.min(1 << 16));
    for _ in 0..count {
        types.push(read_type(&mut r, trees, false)?);
    }

    let count = r.u32_le()? as usize;
    let mut objects = Vec::with_capacity(count.min(1 << 24));
    for _ in 0..count {
        r.align(4)?;
        let path_id = r.i64_le()?;
        let offset = r.i64_le()?;
        let size = r.u32_le()?;
        let type_index = r.i32_le()? as usize;
        let start =
            usize::try_from(data_offset + offset).map_err(|_| bad("negative object offset"))?;
        if start + size as usize > data.len() {
            return Err(bad(format!("object {path_id} runs past the file")));
        }
        let class_id = types.get(type_index).map_or(-1, |t| t.class_id);
        objects.push(Object {
            path_id,
            start,
            size,
            class_id,
            type_index,
        });
    }

    let count = r.u32_le()? as usize;
    let mut script_refs = Vec::with_capacity(count.min(1 << 16));
    for _ in 0..count {
        let file_id = r.i32_le()?;
        r.align(4)?;
        script_refs.push((file_id, r.i64_le()?));
    }

    let count = r.u32_le()? as usize;
    let mut externals = Vec::with_capacity(count.min(1 << 16));
    for _ in 0..count {
        let _temp_empty = r.cstring()?;
        r.skip(16 + 4)?; // guid, type
        externals.push(r.cstring()?);
    }

    let count = r.u32_le()? as usize;
    let mut ref_types = Vec::with_capacity(count.min(1 << 16));
    for _ in 0..count {
        let info = read_type(&mut r, trees, true)?;
        let mut names = [String::new(), String::new(), String::new()];
        if trees {
            for n in &mut names {
                *n = r.cstring()?;
            }
        }
        let [class_name, namespace, assembly] = names;
        ref_types.push(RefType {
            info,
            class_name,
            namespace,
            assembly,
        });
    }

    Ok(SerializedFile {
        version,
        unity_version,
        platform,
        objects,
        types,
        script_refs,
        ref_types,
        externals,
    })
}

/// One type entry. With trees, ref types carry their managed names (read by the caller)
/// where other types carry a dependency list.
fn read_type(r: &mut Reader<'_>, trees: bool, is_ref: bool) -> io::Result<TypeInfo> {
    let class_id = r.i32_le()?;
    let _stripped = r.u8()?;
    let script_type_index = r.i16_le()?;
    if (is_ref && script_type_index >= 0) || class_id == CLASS_MONOBEHAVIOUR {
        r.skip(16)?; // script id hash
    }
    r.skip(16)?; // old type hash
    let mut nodes = Vec::new();
    if trees {
        let count = r.u32_le()? as usize;
        let strings = r.u32_le()? as usize;
        nodes = typetree::read_nodes(r, count, strings)?;
        if !is_ref {
            let deps = r.u32_le()? as usize;
            r.skip(
                deps.checked_mul(4)
                    .ok_or_else(|| bad("dependency count overflow"))?,
            )?;
        }
    }
    let hash = if nodes.is_empty() {
        0
    } else {
        crate::typed::tree_hash(&nodes)
    };
    Ok(TypeInfo {
        class_id,
        script_type_index,
        nodes,
        hash,
    })
}
