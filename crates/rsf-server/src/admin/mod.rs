//! `ConVar.Admin`'s moderation commands (and `server.writecfg`, the siege guns' admin commands
//! from `vehicle::ballista::ammo`): every one `[ServerVar]`, so only
//! an admin source runs them (`console::Source::is_admin`); and the admin `Paste` RPC (`paste`).
//! docs/server/ADMIN.md.

pub mod containers;
pub mod groups;
pub mod kick;
pub mod mute;
pub mod paste;
pub mod status;

use bevy_ecs::prelude::*;

use crate::console::Arg;
use crate::deployable::signs::sculpture_commands as sculpture;
use crate::entity::player::{Player, flags};
use crate::net::ConnId;

pub type Command = fn(&mut World, &Arg) -> String;

const COMMANDS: &[(&str, Command)] = &[
    ("global.entid", crate::conn::admin_entid::entid),
    ("global.fillcontainer", containers::fill_container),
    ("global.fillcontainer_radius", containers::fill_container_radius),
    ("global.clearcontainer", containers::clear_container),
    ("global.clearcontainer_radius", containers::clear_container_radius),
    ("global.fillinventory", containers::fill_inventory),
    ("entity.spawngrid", crate::conn::admin_spawn_item::spawn_grid),
    ("entity.spawnitem",crate::conn::admin_spawn_item::spawn_item),
    ("debug.deleteentitybyid", crate::conn::admin_spawn_item::delete_entity_by_id),
    ("global.kick", kick::kick),
    ("global.skick", kick::skick),
    ("global.kickall", kick::kickall),
    ("global.ban", kick::ban),
    ("global.banid", kick::banid),
    ("global.unban", kick::unban),
    ("global.moderatorid", groups::moderatorid),
    ("global.ownerid", groups::ownerid),
    ("global.removemoderator", groups::removemoderator),
    ("global.removeowner", groups::removeowner),
    ("global.skipqueueid", groups::skipqueueid),
    ("global.removeskipqueue", groups::removeskipqueue),
    ("global.banlist", groups::banlist),
    ("global.banlistex", groups::banlistex),
    ("global.listid", groups::listid),
    ("server.save", crate::persist::save_command),
    ("server.readcfg", crate::console::cfg_files::readcfg_command),
    ("server.writecfg", crate::console::cfg_files::writecfg),
    ("server.resetserveremoji", crate::notify::server_emoji::reset),
    ("relationshipmanager.wipecontacts", crate::notify::contacts_wipe::wipecontacts),
    ("relationshipmanager.wipe_all_contacts", crate::notify::contacts_wipe::wipe_all_contacts),
    ("basesculpture.listsavedsculptures", sculpture::list_saved_sculptures),
    ("basesculpture.savesculpture", sculpture::save_sculpture),
    ("basesculpture.loadsculpture", sculpture::load_sculpture),
    ("basesculpture.applyrandomshapes", sculpture::apply_random_shapes),
    ("basesculpture.printcrc", sculpture::print_crc),
    ("global.mute", mute::mute),
    ("global.unmute", mute::unmute),
    ("global.mutelist", mute::mutelist),
    ("global.status", status::status),
    ("global.players", status::players),
    ("global.say", status::say),
    ("chat.tail", crate::conn::chat_history::tail),
    ("chat.search", crate::conn::chat_history::search),
    ("rcon.ban_ip", crate::rcon::commands::ban_ip),
    ("rcon.unban_ip", crate::rcon::commands::unban_ip),
    ("rcon.clear_rcon_failed_logins", crate::rcon::commands::clear_rcon_failed_logins),
    ("ballistagun.reload", crate::vehicle::ballista::ammo::reload_command),
    ("cannon.adminfire", crate::vehicle::ballista::ammo::admin_fire),
    ("playerboat.sink", crate::vehicle::player_boat_damage::sink_command),
    ("catapult.reload", crate::vehicle::catapult::reload::reload_command),
    ("catapult.fire", crate::vehicle::catapult::fire::fire_command),
    ("eventschedule.triggerevent", crate::events::schedule::trigger_event_command),
    ("supply.drop", crate::events::convars_port::supply_drop),
    ("spawn.cargoshipevent", crate::events::convars_port::spawn_cargoshipevent),
    ("ai.addignoreplayer", crate::npc::ignored::add),
    ("ai.removeignoreplayer", crate::npc::ignored::remove),
    ("ai.clearignoredplayers", crate::npc::ignored::clear),
    ("ai.printignoredplayers", crate::npc::ignored::print),
    ("heli.call", crate::events::heli::convars::call),
    ("heli.calltome", crate::events::heli::convars::calltome),
    ("heli.drop", crate::events::heli::convars::drop),
    ("heli.strafe", crate::events::heli::convars::strafe),
    ("heli.orbit", crate::events::heli::convars::orbit),
    ("heli.orbitstrafe", crate::events::heli::convars::orbitstrafe),
    ("heli.move", crate::events::heli::convars::move_to),
    ("heli.flee", crate::events::heli::convars::flee),
    ("heli.patrol", crate::events::heli::convars::patrol),
    ("heli.death", crate::events::heli::convars::death),
    ("decay.forcedecaytick", crate::privilege::cycle::force_decay_tick_command),
    ("stability.refresh_stability", crate::stability::refresh_stability_command),
    ("rentableshop.processrenttick", crate::deployable::rentable::close::process_rent_tick),
    ("debug.puzzlereset",crate::spawn_group::puzzlereset_command),
    ("spawn.fill_populations", crate::populate::fill_populations_command),
    ("cargoship.egress", crate::events::cargo::egress_command),
    ("bradleyapc.spawnroadbradley", crate::events::bradley::road::spawn_command),
    ("travellingvendor.startevent", crate::events::vendor::start_event_command),
    ("deepsea.open", crate::deep_sea_open::open_command),
    ("deepsea.close", crate::deep_sea_close::close_command),
    ("deepsea.settimetowipe", crate::deep_sea_close::set_time_to_wipe_command),
    ("deepsea.enterdeepsea", crate::deep_sea_travel::enter_command),
    ("deepsea.leavedeepsea", crate::deep_sea_travel::leave_command),
    ("debug.foodspoilinginventoryhours", crate::clocks::spoil_swap::inventory_hours_command),
    ("watertreatmentflowratebroadcast.force_flow_rate", crate::io::treatment_cmd::force_flow_rate),
    ("watertreatmentflowratebroadcast.get_num_listeners", crate::io::treatment_cmd::get_num_listeners),
    ("watertreatmentflowratebroadcast.get_num_broadcasters", crate::io::treatment_cmd::get_num_broadcasters),
    ("watertreatmentwatertank.force_pressure", crate::io::treatment_cmd::force_pressure),
    ("watertreatmentwatertank.debug_wtp_pressure", crate::io::treatment_cmd::debug_wtp_pressure),
    ("cassette.clearcassettes", crate::deployable::media::cassette::clear_cassettes),
    ("cassette.clearcassettesbyuser", crate::deployable::media::cassette::clear_cassettes_by_user),
];

/// The command named `name` (full, lowercase).
pub fn find(name: &str) -> Option<Command> {
    COMMANDS.iter().find(|(n, _)| *n == name).map(|(_, c)| *c)
}

/// `arg.Player()`: the player whose console it came from.
pub fn caller(world: &World, arg: &Arg) -> Option<Entity> {
    world.resource::<crate::entity::groups::SubscriberIndex>().0.get(&arg.source.connection()?).copied()
}

/// Whether `name` (as typed: `banid` or `global.banid`) is one of these commands.
pub fn is_command(name: &str) -> bool {
    let full = if name.contains('.') { name.to_lowercase() } else { format!("global.{}", name.to_lowercase()) };
    find(&full).is_some()
}

/// `BasePlayer.activePlayerList`: connected players, by connection.
pub fn active_players(world: &World) -> Vec<Entity> {
    crate::entity::network::subscribers_in_order(world)
}

/// `BasePlayer.sleepingPlayerList`: disconnected sleepers, by SteamID.
pub fn sleeping_players(world: &mut World) -> Vec<Entity> {
    let mut v: Vec<(u64, Entity)> = world
        .query::<(Entity, &Player)>()
        .iter(world)
        .filter(|(_, p)| p.owner.is_none() && p.has(flags::SLEEPING))
        .map(|(e, p)| (p.userid, e))
        .collect();
    v.sort();
    v.into_iter().map(|(_, e)| e).collect()
}

/// port: BasePlayer.FindByID — an active player.
#[crate::probe::hit]
pub fn find_by_id(world: &World, id: u64) -> Option<Entity> {
    active_players(world).into_iter().find(|&e| world.get::<Player>(e).is_some_and(|p| p.userid == id))
}

/// port: BasePlayer.Find (`Arg.GetPlayer`) — an active player by SteamID, name prefix or address.
#[crate::probe::hit]
pub fn find_active(world: &World, s: &str) -> Option<Entity> {
    if let Some(e) = s.parse::<u64>().ok().and_then(|id| find_by_id(world, id)) {
        return Some(e);
    }
    find_by_name_or_ip(world, s, &active_players(world))
}

/// port: BasePlayer.FindAwakeOrSleeping (`Arg.GetPlayerOrSleeper`)
/// inlines: BasePlayer.FindSleeping
#[crate::probe::hit]
pub fn find_awake_or_sleeping(world: &mut World, s: &str) -> Option<Entity> {
    let sleepers = sleeping_players(world);
    if let Ok(id) = s.parse::<u64>() {
        let by_id = find_by_id(world, id).or_else(|| {
            sleepers.iter().copied().find(|&e| world.get::<Player>(e).is_some_and(|p| p.userid == id))
        });
        if by_id.is_some() {
            return by_id;
        }
    }
    let mut all = active_players(world);
    all.extend(sleepers);
    find_by_name_or_ip(world, s, &all)
}

/// port: BasePlayer.FindByNameOrIP — a display name starting with `s` (any case), else a
/// connection whose address is `s`.
#[crate::probe::hit]
fn find_by_name_or_ip(world: &World, s: &str, list: &[Entity]) -> Option<Entity> {
    let lower = s.to_lowercase();
    let name = |e: &&Entity| world.get::<Player>(**e).is_some_and(|p| p.name.to_lowercase().starts_with(&lower));
    let ip = |e: &&Entity| {
        conn_of(world, **e).and_then(|c| crate::conn::connection(world, c)).is_some_and(|c| c.addr.to_string() == s)
    };
    list.iter().find(name).or_else(|| list.iter().find(ip)).copied()
}

/// `player.net.connection`: the player's connection while it has one.
pub fn conn_of(world: &World, e: Entity) -> Option<ConnId> {
    world.get::<Player>(e).and_then(|p| p.owner)
}

pub fn display_name(world: &World, e: Entity) -> String {
    world.get::<Player>(e).map(|p| p.name.clone()).unwrap_or_default()
}

pub fn userid(world: &World, e: Entity) -> u64 {
    world.get::<Player>(e).map_or(0, |p| p.userid)
}

/// The SteamID argument `i` (`GetUInt64(i, 0)`), or vanilla's refusal for one below 7e16.
pub fn steamid_arg(arg: &Arg, i: usize) -> Result<u64, String> {
    let id = arg.args.uint64(i, 0);
    if id < 70_000_000_000_000_000 {
        return Err(format!("This doesn't appear to be a 64bit steamid: {id}"));
    }
    Ok(id)
}
