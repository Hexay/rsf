//! The `HostApi` table handed to the managed side at Init (abi.rs has the layout).

use crate::abi::{ABI_VERSION, HostApi, Str, arg, guarded};
use crate::hooks::{Hook, set_subscribed};
use crate::sites::{Site, set_patched};

extern "C" fn log(level: i32, msg: Str) {
    guarded(|| {
        let m = arg(msg);
        match level {
            0 => tracing::debug!("[plugins] {m}"),
            1 => tracing::info!("[plugins] {m}"),
            2 => tracing::warn!("[plugins] {m}"),
            _ => tracing::error!("[plugins] {m}"),
        }
    })
}

extern "C" fn hook_subscribed(name: Str, on: u8) {
    guarded(|| {
        let name = arg(name);
        if let Some(h) = Hook::from_name(&name) {
            set_subscribed(h, on != 0);
        } else if let Some(s) = Site::from_key(&name) {
            set_patched(s, on != 0);
        }
    })
}

pub(crate) fn host_api() -> HostApi {
    use crate::outbox::{chat, client_command, entity_write, give_item, reply, run_console, send_packet, send_snapshot, set_sky};
    use crate::reads::{entities, entity, group_subscribers, inventory, metabolism, player, sky, team, terrain};
    HostApi {
        abi_version: ABI_VERSION,
        log,
        reply,
        run_console,
        chat,
        hook_subscribed,
        client_command,
        entities,
        entity,
        sky,
        set_sky,
        entity_write,
        give_item,
        send_packet,
        send_snapshot,
        original: crate::sites::original,
        group_subscribers,
        player,
        metabolism,
        inventory,
        team,
        terrain,
        physics: crate::queries::physics,
        nav_sample: crate::queries::nav_sample,
        spawn: crate::queries::spawn,
        container: crate::reads::container,
        set_container: crate::outbox::set_container,
        spawn_populations: crate::reads::spawn_populations,
        spawn_command: crate::outbox::spawn_command,
        water_factor: crate::reads::water_factor,
        world_prefabs: crate::reads::world_prefabs,
        magazine: crate::reads::magazine,
        convar: crate::reads::convar,
        craft_queue: crate::reads::craft_queue,
        weather: crate::reads::weather,
        livestock: crate::reads::livestock,
    }
}
