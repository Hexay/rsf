//! The `rcon.*` commands that act on the running listener (`RCon.ban_ip` and friends).

use bevy_ecs::prelude::*;

use super::Rcon;
use super::bans::IpNetwork;
use crate::console::Arg;

const NOT_RUNNING: &str = "No RCON server running";

/// port: Facepunch.RCon.ban_ip
#[crate::probe::hit]
pub fn ban_ip(world: &mut World, arg: &Arg) -> String {
    let Some(rcon) = world.get_resource::<Rcon>() else {
        return NOT_RUNNING.into();
    };
    let Some(a) = arg.args.0.first() else {
        return "Usage: rcon.ban_ip <ip or cidr network>".into();
    };
    match IpNetwork::parse(a) {
        Some(net) => {
            rcon.hub.ban(net);
            format!("Banned {a}")
        }
        None => format!("{a} is not a valid IP address or CIDR formatted network."),
    }
}

/// port: Facepunch.RCon.unban_ip
#[crate::probe::hit]
pub fn unban_ip(world: &mut World, arg: &Arg) -> String {
    let Some(rcon) = world.get_resource::<Rcon>() else {
        return NOT_RUNNING.into();
    };
    let Some(a) = arg.args.0.first() else {
        return "Usage: rcon.unban_ip <ip>".into();
    };
    let Some(net) = IpNetwork::parse(a) else {
        return "Invalid IP address".into();
    };
    if rcon.hub.bans().unban(a, net) {
        format!("Unbanned IP {a}")
    } else {
        format!("IP {a} was not banned")
    }
}

/// port: Facepunch.RCon.clear_rcon_failed_logins
#[crate::probe::hit]
pub fn clear_rcon_failed_logins(world: &mut World, _arg: &Arg) -> String {
    let Some(rcon) = world.get_resource::<Rcon>() else {
        return NOT_RUNNING.into();
    };
    rcon.hub.bans().clear_failed();
    "Cleared failed login attempts".into()
}
