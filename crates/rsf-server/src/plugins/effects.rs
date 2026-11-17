//! What plugins asked for during a managed call, applied once it returned (the host is not
//! re-entered while a call runs).

use bevy_ecs::prelude::*;
use rsf_plugins::{Effects, SkyTime};

use crate::conn::chat::{broadcast_to_all_clients, chat_add};

/// Applies `fx`; returns the replies joined by newlines.
pub fn apply(world: &mut World, fx: Effects) -> String {
    for (user, msg) in fx.chat {
        // Oxide.Rust's Server.Broadcast / Player.Message: raw `chat.add 2 0 <msg>`.
        if user == 0 {
            broadcast_to_all_clients(world, "chat.add", &["2".into(), "0".into(), msg]);
        } else if let Some(p) = crate::admin::find_by_id(world, user) {
            chat_add(world, p, msg);
        }
    }
    for (user, line) in fx.client_commands {
        if let Some(p) = crate::admin::find_by_id(world, user) {
            crate::entity::rpc::raw_command(world, p, &line);
        }
    }
    for line in fx.console {
        crate::console::run_server(world, &line);
    }
    if let Some(t) = fx.sky {
        set_sky(world, t);
    }
    for w in fx.writes {
        super::writes::entity(world, w);
    }
    for (site, call) in fx.calls {
        super::route::original(world, site, &call);
    }
    for g in fx.gives {
        super::writes::give(world, g);
    }
    for set in fx.containers {
        super::writes::container(world, set);
    }
    for cmd in fx.spawn_commands {
        crate::populate::plugin::apply(world, &cmd);
    }
    for p in fx.packets {
        super::net::send(world, p);
    }
    for (user, net_id) in fx.snapshots {
        super::net::snapshot(world, user, net_id);
    }
    fx.replies.join("\n")
}

/// A plugin set `TOD_Sky.Cycle`: `TOD_CycleParameters` keeps `Hour`, `Day`, `Month`, `Year` as
/// fields, clamped by `CheckRange` (year 1–9999, month 1–12, day 1–days in month, hour 0–24); the
/// f32 hour is kept as is (the next frame's `DateTime` round trip rounds it to the millisecond,
/// as vanilla's does).
fn set_sky(world: &mut World, t: SkyTime) {
    let Some(mut c) = world.get_resource_mut::<crate::metabolism::tod::TodClock>() else { return };
    let (y, m) = (i64::from(t.year.clamp(1, 9999)), i64::from(t.month.clamp(1, 12)));
    let first = days_from_civil(y, m, 1);
    let next = if m == 12 { days_from_civil(y + 1, 1, 1) } else { days_from_civil(y, m + 1, 1) };
    let d = i64::from(t.day).clamp(1, next - first);
    c.set_cycle(first + d - 1, t.hour.clamp(0.0, 24.0));
}

/// Days since 0001-01-01 of a proleptic Gregorian date (inverse of `tod::Cycle::date`).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let (era, yoe) = (y.div_euclid(400), y.rem_euclid(400));
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 306
}

#[cfg(test)]
mod tests {
    use super::days_from_civil;

    #[test]
    fn civil_days_match_the_clock_epoch() {
        assert_eq!(days_from_civil(1, 1, 1), 0);
        assert_eq!(days_from_civil(1970, 1, 1), 719_162);
        assert_eq!(days_from_civil(2024, 2, 29), 738_944);
        assert_eq!(days_from_civil(2024, 3, 1) - days_from_civil(2024, 2, 1), 29);
    }
}
