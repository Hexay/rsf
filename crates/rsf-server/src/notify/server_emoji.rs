//! `RustEmojiLibrary`'s server emoji: the pictures in the server's `serveremoji` folder, listed and sent to clients that ask.

use std::path::{Path, PathBuf};

use bevy_ecs::prelude::*;
use rsf_deploy::file_storage::Kind;
use rsf_net::NetReader;

use crate::config::ServerConfig;
use crate::console::Arg;
use crate::deployable::ctx::Args;
use crate::deployable::signs::{access::is_valid_png, jpg::is_valid_jpg};
use crate::entity::file_request::FileRequests;
use crate::entity::file_storage;
use crate::entity::rpc_server::RpcError;

const MAX_FILE_SIZE_BYTES: u64 = 250_000;
const MAX_TEX_SIZE_PIXELS: i32 = 256;

/// One entry of `allServerEmoji`: the file's name without extension, its crc and type.
pub(crate) struct Emoji {
    name: String,
    crc: u32,
    kind: Kind,
}

/// `Server.GetServerFolder("serveremoji")`
fn folder(world: &World) -> Option<PathBuf> {
    Some(world.get_resource::<ServerConfig>()?.cfg_dir.as_ref()?.parent()?.join("serveremoji"))
}

/// port: RustEmojiLibrary.FindAllServerEmoji
#[crate::probe::hit]
pub fn find_all(world: &mut World) {
    if world.get_resource_or_init::<FileRequests>().emoji.is_some() {
        return;
    }
    let mut all: Vec<Emoji> = Vec::new();
    let files = folder(world).and_then(|dir| std::fs::read_dir(dir).ok());
    for path in files.into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.is_file()) {
        match read(&path) {
            Ok(Some((name, kind, data))) => {
                let crc = file_storage::store_emoji(world, &data, kind);
                if all.iter().all(|e| e.name != name) {
                    all.push(Emoji { name, crc, kind });
                }
            }
            Ok(None) => {}
            Err(e) => tracing::info!("Exception loading {} - {e}", path.display()),
        }
    }
    world.resource_mut::<FileRequests>().emoji = Some(all);
}

/// The emoji in the file at `path`; `None` when vanilla passes it over.
fn read(path: &Path) -> std::io::Result<Option<(String, Kind, Vec<u8>)>> {
    if path.metadata()?.len() > MAX_FILE_SIZE_BYTES {
        tracing::info!("{} file size is too big for emoji, max file size is {MAX_FILE_SIZE_BYTES} bytes", path.display());
        return Ok(None);
    }
    let file = path.file_name().unwrap_or_default().to_string_lossy();
    let Some((name, extension)) = file.rsplit_once('.') else { return Ok(None) };
    let kind = match extension {
        "png" => Kind::Png,
        "jpg" => Kind::Jpg,
        _ => return Ok(None),
    };
    let data = std::fs::read(path)?;
    let size = MAX_TEX_SIZE_PIXELS;
    let valid = if kind == Kind::Png { is_valid_png(&data, size, size) } else { is_valid_jpg(&data, size, size, true) };
    if !valid {
        tracing::info!("{} is an invalid {extension}", path.display());
        return Ok(None);
    }
    Ok(Some((name.to_owned(), kind, data)))
}

/// port: RustEmojiLibrary.ResetServerEmoji — also `server.resetserveremoji`.
#[crate::probe::hit]
pub fn reset(world: &mut World, _: &Arg) -> String {
    world.get_resource_or_init::<FileRequests>().emoji = None;
    find_all(world);
    String::new()
}

/// port: BasePlayer.RequestServerEmoji
#[crate::probe::hit]
pub fn request_server_emoji(world: &mut World, player: Entity) {
    find_all(world);
    let Some(all) = world.resource::<FileRequests>().emoji.as_ref().filter(|all| !all.is_empty()) else { return };
    let list = all.iter().fold(Args::new().i32(all.len() as i32 * 3), |list, e| {
        list.string(&e.name).string(&e.crc.to_string()).string(&(e.kind as i32).to_string())
    });
    super::rpc_to_player(world, player, player, "ClientReceiveEmojiList", list.0);
}

/// port: BasePlayer.ServerRequestEmojiData
#[crate::probe::hit]
pub fn server_request_emoji_data(world: &mut World, player: Entity, args: &[u8]) -> Result<(), RpcError> {
    let name = NetReader::new(args).game_string(256)?;
    let all = world.get_resource::<FileRequests>().and_then(|f| f.emoji.as_ref());
    let Some((crc, kind)) = all.and_then(|all| all.iter().find(|e| e.name == name)).map(|e| (e.crc, e.kind)) else {
        return Ok(());
    };
    let data = file_storage::get_emoji(world, crc, kind).ok_or(RpcError::InHandler("ServerRequestEmojiData"))?;
    let mut reply = Args::new().u32(data.len() as u32);
    reply.0.extend(data.iter());
    let reply = reply.string(&name).u32(crc).i32(kind as i32);
    super::rpc_to_player(world, player, player, "ClientReceiveEmojiData", reply.0);
    Ok(())
}
