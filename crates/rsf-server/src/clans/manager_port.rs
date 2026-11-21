//! `ClanManager` lifecycle: the singleton, backend choice and its save field
//! (ClanManager.cs:42, 1585-1720). Breadth pass: unwired — `clans::Clans` is the live state.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{ClanManager as ProtoClanManager, Entity as ProtoEntity};

/// `ServerInstance`, `_backendType` and whether `Backend` was created.
#[derive(Resource, Debug, Clone, Default)]
pub struct ClanManagerState {
    pub server_instance: Option<Entity>,
    pub backend_type: Option<String>,
    pub backend: Option<Backend>,
}

/// The `IClanBackend` implementations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Backend {
    /// `LocalClanBackend(rootFolder, 289, Clan.maxMemberCount)`.
    Local { root_folder: String, max_members: i32 },
    Nexus,
}

/// port: ClanManager.get_ServerInstance
#[crate::probe::hit]
pub fn server_instance(s: &ClanManagerState) -> Option<Entity> {
    s.server_instance
}

/// port: ClanManager.set_ServerInstance
#[crate::probe::hit]
pub fn set_server_instance(s: &mut ClanManagerState, e: Option<Entity>) {
    s.server_instance = e;
}

/// port: ClanManager.get_Backend
#[crate::probe::hit]
pub fn backend(s: &ClanManagerState) -> Option<&Backend> {
    s.backend.as_ref()
}

/// port: ClanManager.set_Backend
#[crate::probe::hit]
pub fn set_backend(s: &mut ClanManagerState, b: Option<Backend>) {
    s.backend = b;
}

/// port: ClanManager.InitShared — the first manager is the instance; a second logs and is
/// destroyed (false).
#[crate::probe::hit]
pub fn init_shared(s: &mut ClanManagerState, e: Entity) -> bool {
    if s.server_instance.is_some() {
        tracing::error!("Major fuckup! Server ClanManager spawned twice, contact Developers!");
        return false;
    }
    s.server_instance = Some(e);
    true
}

/// port: ClanManager.ChooseBackendType — "nexus" under a started Nexus, else "local".
#[crate::probe::hit]
pub fn choose_backend_type(nexus_started: bool) -> &'static str {
    if nexus_started { "nexus" } else { "local" }
}

/// port: ClanManager.CreateBackendInstance — anything else throws `NotSupportedException`.
#[crate::probe::hit]
pub fn create_backend_instance(kind: &str, root_folder: &str, max_members: i32) -> Result<Backend, String> {
    match kind {
        "local" => Ok(Backend::Local { root_folder: root_folder.to_owned(), max_members }),
        "nexus" => Ok(Backend::Nexus),
        _ => Err(format!("Clan backend '{kind}' is not supported")),
    }
}

/// port: ClanManager.Spawn — after base. A save with clans disabled: true = `Invoke(Kill, 0.1)`.
/// A fresh server picks its backend type; a save keeps the loaded one.
#[crate::probe::hit]
pub fn spawn(s: &mut ClanManagerState, loading_save: bool, clans_enabled: bool, nexus_started: bool) -> bool {
    if loading_save {
        if !clans_enabled {
            tracing::warn!("Clan manager was loaded from a save, but the server has the clan system disabled - destroying clan manager!");
            return true;
        }
        return false;
    }
    let t = choose_backend_type(nexus_started);
    tracing::info!("Clan manager will use backend type: {t}");
    s.backend_type = Some(t.to_owned());
    false
}

/// port: ClanManager.Initialize — (ServerMgr awaits it) the backend from `_backendType`; the change
/// tracker's `HandleEvents` repeats (1 s, 0.25 s ± 0.1). TODO(exact): the async `backend.Initialize`.
#[crate::probe::hit]
pub fn initialize(s: &mut ClanManagerState, root_folder: &str, max_members: i32) -> Result<(), String> {
    let kind = s.backend_type.clone().filter(|t| !t.trim().is_empty()).ok_or("Clan backend type has not been assigned!")?;
    s.backend = Some(create_backend_instance(&kind, root_folder, max_members)?);
    Ok(())
}

/// port: ClanManager.Save — for disk: `clanManager.backendType`.
#[crate::probe::hit]
pub fn save(s: &ClanManagerState, for_disk: bool, msg: &mut ProtoEntity) {
    if for_disk {
        msg.clan_manager = Some(Box::new(ProtoClanManager { backend_type: s.backend_type.clone() }));
    }
}

/// port: ClanManager.Load
#[crate::probe::hit]
pub fn load(s: &mut ClanManagerState, msg: &ProtoEntity) {
    if let Some(c) = msg.clan_manager.as_deref() {
        s.backend_type = c.backend_type.clone();
    }
}
