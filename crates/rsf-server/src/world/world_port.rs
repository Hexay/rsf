//! The static `World` class's names and properties (World.cs:30-160) and Facepunch's
//! `MurmurHash`. Breadth pass: unwired; the live server keeps size/seed/checksum in `WorldInfo`.

/// `MapUploader`'s state `World` reads.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MapUploader {
    pub is_uploaded: bool,
    pub original_name: String,
    pub original_map_file_name: String,
    pub original_save_file_name: String,
}

/// `World`'s static properties plus the engine values its names read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WorldStatics {
    pub seed: u32,
    pub salt: u32,
    pub size: u32,
    pub checksum: String,
    pub timestamp: i64,
    pub url: String,
    pub procedural: bool,
    pub transfer: bool,
    pub loaded_from_save: bool,
    pub uploader: MapUploader,
    /// `UnityEngine.Application.loadedLevelName`.
    pub loaded_level_name: String,
    /// `ConVar.Server.rootFolder`.
    pub root_folder: String,
    /// `NexusServer.Started`.
    pub nexus_started: bool,
}

/// port: World.get_Seed
#[crate::probe::hit]
pub fn seed(w: &WorldStatics) -> u32 {
    w.seed
}

/// port: World.get_Size
#[crate::probe::hit]
pub fn size(w: &WorldStatics) -> u32 {
    w.size
}

/// port: World.get_Checksum
#[crate::probe::hit]
pub fn checksum(w: &WorldStatics) -> &str {
    &w.checksum
}

/// port: World.get_Timestamp
#[crate::probe::hit]
pub fn timestamp(w: &WorldStatics) -> i64 {
    w.timestamp
}

/// port: World.get_Url
#[crate::probe::hit]
pub fn url(w: &WorldStatics) -> &str {
    &w.url
}

/// port: World.set_Url
#[crate::probe::hit]
pub fn set_url(w: &mut WorldStatics, v: String) {
    w.url = v;
}

/// port: World.get_Procedural
#[crate::probe::hit]
pub fn procedural(w: &WorldStatics) -> bool {
    w.procedural
}

/// port: World.get_Transfer
#[crate::probe::hit]
pub fn transfer(w: &WorldStatics) -> bool {
    w.transfer
}

/// port: World.get_Nexus — `NexusServer.Started`.
#[crate::probe::hit]
pub fn nexus(w: &WorldStatics) -> bool {
    w.nexus_started
}

/// port: World.get_LoadedFromSave
#[crate::probe::hit]
pub fn loaded_from_save(w: &WorldStatics) -> bool {
    w.loaded_from_save
}

/// port: World.set_LoadedFromSave
#[crate::probe::hit]
pub fn set_loaded_from_save(w: &mut WorldStatics, v: bool) {
    w.loaded_from_save = v;
}

/// port: World.CanLoadFromUrl
#[crate::probe::hit]
pub fn can_load_from_url(w: &WorldStatics) -> bool {
    !w.url.is_empty()
}

/// `WWW.UnEscapeURL`: `%xx` decoded as UTF-8.
// TODO(exact): Unity's UnEscapeURL `+` handling and invalid-escape behaviour (engine code, not decompiled).
fn unescape_url(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        match (b[i], b.get(i + 1).copied().and_then(hex), b.get(i + 2).copied().and_then(hex)) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 3;
            }
            (c, ..) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `Path.GetFileNameWithoutExtension`.
fn file_name_without_extension(path: &str) -> &str {
    let file = path.rsplit(['/', '\\']).next().unwrap_or("");
    file.rfind('.').map_or(file, |i| &file[..i])
}

/// port: World.get_Name
#[crate::probe::hit]
pub fn name(w: &WorldStatics) -> String {
    if w.uploader.is_uploaded {
        return w.uploader.original_name.clone();
    }
    if can_load_from_url(w) {
        return file_name_without_extension(&unescape_url(&w.url)).to_owned();
    }
    w.loaded_level_name.clone()
}

/// `Name.Replace(" ", "").ToLower() + "." + Size + "." + Seed + ".289"`.
// TODO(exact): C# ToLower is culture-sensitive; Rust's is invariant Unicode.
fn procedural_stem(w: &WorldStatics) -> String {
    format!("{}.{}.{}.289", name(w).replace(' ', "").to_lowercase(), w.size, w.seed)
}

/// port: World.get_MapFileName
#[crate::probe::hit]
pub fn map_file_name(w: &WorldStatics) -> String {
    if w.uploader.is_uploaded {
        return w.uploader.original_map_file_name.clone();
    }
    if can_load_from_url(w) {
        return format!("{}_{}.map", name(w), murmur_hash_unsigned(&w.url));
    }
    format!("{}.map", procedural_stem(w))
}

/// port: World.get_SaveFileName
#[crate::probe::hit]
pub fn save_file_name(w: &WorldStatics) -> String {
    if w.uploader.is_uploaded {
        return w.uploader.original_save_file_name.clone();
    }
    if can_load_from_url(w) {
        return format!("{}.289.sav", name(w));
    }
    format!("{}.sav", procedural_stem(w))
}

/// port: World.get_MapFolderName
#[crate::probe::hit]
pub fn map_folder_name(w: &WorldStatics) -> &str {
    &w.root_folder
}

/// port: World.get_SaveFolderName
#[crate::probe::hit]
pub fn save_folder_name(w: &WorldStatics) -> &str {
    &w.root_folder
}

/// port: World.GetServerBrowserMapName
#[crate::probe::hit]
pub fn server_browser_map_name(w: &WorldStatics) -> String {
    if w.uploader.is_uploaded || !can_load_from_url(w) {
        return name(w);
    }
    if name(w).starts_with("proceduralmap.") { "Procedural Map".to_owned() } else { "Custom Map".to_owned() }
}

/// port: MurmurHashEx.MurmurHashUnsigned — UTF-8 bytes (null = empty).
#[crate::probe::hit]
pub fn murmur_hash_unsigned(s: &str) -> u32 {
    murmur_unsigned(s.as_bytes())
}

/// port: MurmurHash.Unsigned — seed 1337, 4-byte blocks; a short tail block mixes in without the
/// block rotate/multiply.
#[crate::probe::hit]
pub fn murmur_unsigned(bytes: &[u8]) -> u32 {
    let mut h: u32 = 1337;
    let mut len: u32 = 0;
    for chunk in bytes.chunks(4) {
        len = len.wrapping_add(chunk.len() as u32);
        let mut k = chunk.iter().enumerate().fold(0u32, |k, (i, &b)| k | u32::from(b) << (8 * i));
        k = k.wrapping_mul(3_432_918_353).rotate_left(15).wrapping_mul(461_845_907);
        h ^= k;
        if chunk.len() == 4 {
            h = h.rotate_left(13).wrapping_mul(5).wrapping_add(3_864_292_196);
        }
    }
    h ^= len;
    h ^= h >> 16;
    h = h.wrapping_mul(2_246_822_507);
    h ^= h >> 13;
    h = h.wrapping_mul(3_266_489_909);
    h ^ (h >> 16)
}
