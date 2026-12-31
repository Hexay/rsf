//! `rsf.pins` for several replayed players in one server. Vanilla state everyone shares — its
//! runtime world, effects, animals, fireballs, bodies and the `Random` draws — is read once off the
//! whole capture (`Group::merged`) on the pins' clock; what one player's actions rolled (gives,
//! consumes, its InventoryUpdate runs, the bites it took) per member, moved onto that clock and
//! merged in vanilla's order. See docs/net/replay/SESSIONS.md § Several sessions.

use std::collections::{BTreeMap, HashSet};

use capdiff::names::Names;
use serde_json::{Value, json};

use crate::group::{Group, Member};
use crate::{
    aim_ticks, animals, bodies, draws, fire, impacts, merges, missions, npc_hits, npc_throws, npcs, pins, saved, teams,
    ticks, vehicle_tracks, vehicles, world, wounds,
};

/// Seconds after `m`'s life start → seconds on the pins' clock.
fn shift(g: &Group, m: &Member) -> f64 {
    m.unix(m.life.finish_loading) - g.origin()
}

/// `live_save`: the `.sav` was copied from the running vanilla server at the window's start.
/// `probe_bites`: vanilla's probed bites and eats, which replace the wire's (players' included);
/// `notified_bites`: `bite_evidence::bites`;
/// `probed_despawns`: saved entities' timers its probes saw run (`saved::probed_despawns`).
/// `uid_base`: vanilla's last given uid at the window's start (`world::runtime_world_since`).
pub fn build(
    g: &Group,
    saved: &HashSet<u64>,
    (rand, aim, spawns): (&[draws::Rec], &[aim_ticks::Rec], &[capdiff::session::Spawn]),
    names: &Names,
    (live_save, uid_base): (bool, Option<u64>),
    (probe_bites, notified_bites, probed_despawns): (Option<Vec<animals::Bite>>, Vec<crate::bite_evidence::NotifiedBite>, Vec<saved::SavedDespawn>),
    draws_from: Option<f64>,
) -> Value {
    let (plan, span) = (&g.merged, &g.span);
    let mut w = world::runtime_world_since(plan, span, saved, names, uid_base);
    world::apply_spawn_records(&mut w, spawns, plan, span);
    let subfill_ids = draws::subfill_ids(rand, plan, span, spawns);
    let mut gives = Vec::new();
    let mut consumes = Vec::new();
    let mut by_user: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    let mut periods: BTreeMap<String, Vec<[f64; 2]>> = BTreeMap::new();
    let mut team_updates: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    let mut mission_sends: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    let mut mission_at_once: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    let mut spawns: BTreeMap<String, Vec<[f32; 4]>> = BTreeMap::new();
    let mut new_players: BTreeMap<String, Vec<[f32; 4]>> = BTreeMap::new();
    let evidence = crate::bite_evidence::Evidence::new(probe_bites.is_some(), plan, names).with_bites(notified_bites);
    let mut a = animals::animals(plan, span, names, &evidence);
    // A wire "bite" by a non-biter is a hurt trigger's hit (siege tower), which no probe bite replaces.
    let biters: HashSet<u64> = probe_bites.iter().flatten().map(|b| b.attacker).collect();
    let replaced = |b: &animals::Bite| crate::probe_bites::covers(b.damage_type) && biters.contains(&b.attacker);
    if let Some(mut bites) = probe_bites {
        crate::own_traps::drop_own(&mut bites, &plan.session.packets, names);
        a.bites.retain(|b| b.target == 0 && !replaced(b));
        a.bites.extend(bites);
    } else {
        a.bites.extend(crate::wire_eats::read(plan, span, names));
        let on_pins = |m: &Member, t: f64| m.unix(t) - g.origin();
        let online = g.members.iter().map(|m| (m.plan.session.own_id, m.plan.session.userid, on_pins(m, 0.0), on_pins(m, m.life.end)));
        crate::bite_evidence::name_sleepers(&mut a.bites, &online.collect::<Vec<_>>());
    }
    let team_runs = teams::invoke_runs(rand, g.origin());
    let queue_starts = missions::queue_starts(&g.members, names);
    for m in &g.members {
        let at = |t: f64| m.unix(t);
        gives.extend(pins::gives_at(&m.plan, &m.life, names).into_iter().map(|(t, x)| (at(t), x)));
        consumes.extend(pins::consumes_at(&m.plan, &m.life, names).into_iter().map(|(t, x)| (at(t), x)));
        let d = shift(g, m);
        let user = m.plan.session.userid;
        let ticks: Vec<f64> = ticks::inventory_ticks(&m.plan, &m.life, names).into_iter().map(|t| t + d).collect();
        if let Some(p) = ticks::inventory_period(&ticks) {
            periods.entry(user.to_string()).or_default().push([ticks[0], p]);
        }
        by_user.entry(user.to_string()).or_default().extend(ticks);
        let runs = match &team_runs {
            Some(runs) => m.plan.session.own_id.and_then(|id| runs.get(&id)).cloned().unwrap_or_default(),
            None => teams::team_updates(&m.plan, &m.life, names).into_iter().map(|t| t + d).collect(),
        };
        team_updates.entry(user.to_string()).or_default().extend(runs);
        for (t, at_once) in missions::mission_sends(m, &queue_starts, names) {
            mission_sends.entry(user.to_string()).or_default().push(t + d);
            if at_once {
                mission_at_once.entry(user.to_string()).or_default().push(t + d);
            }
        }
        spawns.entry(user.to_string()).or_default().extend(&m.spawns);
        if !m.preconnected && let Some(p) = crate::plan::new_player_point(&m.plan) {
            new_players.entry(user.to_string()).or_default().push(p);
        }
        let own = animals::animals(&m.plan, &m.life, names, &evidence).bites.into_iter();
        let own = own.filter(|b| b.target == 0 && !replaced(b));
        a.bites.extend(own.map(|b| animals::Bite { t: b.t + d, userid: user, ..b }));
    }
    a.bites.sort_by(|x, y| x.t.total_cmp(&y.t));
    let mut hits = npc_hits::npc_hits(g, names);
    npc_hits::split_with_bites(&mut hits, &mut a.bites);
    let impacts = impacts::impacts(plan, span, names);
    let merges = merges::merges(plan, span, names, &impacts.iter().map(|i| i.uid).collect());
    gives.sort_by(|x, y| x.0.total_cmp(&y.0));
    consumes.sort_by(|x, y| x.0.total_cmp(&y.0));
    let (saved_fires, spreads) = crate::fire_saved::saved_fireballs(plan, span, names, saved);
    let mut npcs = npcs::npcs(plan, span, saved, names);
    let joins = joins(g);
    a.pins.iter_mut().for_each(|p| start_at_join(&mut p.start, &mut p.track, &joins));
    npcs.iter_mut().filter(|n| n.parent == 0).for_each(|n| start_at_join(&mut n.start, &mut n.track, &joins));
    a.pins.iter_mut().for_each(|p| mark_join_snapshots(&mut p.track, &joins));
    npcs.iter_mut().for_each(|n| mark_join_snapshots(&mut n.track, &joins));
    let throws = npc_throws::throws(plan, span, saved, names, &npcs);
    npc_hits::drop_thrown(&mut hits, &throws);
    let contacts: Vec<f64> = missions::contacts_sends(plan, names).into_iter().map(|t| t - g.origin()).collect();
    let mut spawned: Vec<(f64, String, u64)> = Vec::new();
    let mut net_prefabs = std::collections::BTreeMap::new();
    for m in &g.members {
        crate::life::net_prefabs::net_prefabs(&m.plan, &mut net_prefabs);
        spawned.extend(crate::life::spawn_ids::spawn_ids(&m.plan, &m.life).into_iter().map(|(t, a, id)| (m.unix(t), a, id)));
    }
    spawned.sort_by(|a, b| a.0.total_cmp(&b.0));
    let spawned_ids: HashSet<u64> = spawned.iter().map(|s| s.2).collect();
    let mut out = json!({
        "spots": pins::bonus_spots(plan, span, names),
        "world": w.world,
        "gone": w.gone,
        "gives": gives.into_iter().map(|x| x.1).collect::<Vec<_>>(),
        "consumes": consumes.into_iter().map(|x| x.1).collect::<Vec<_>>(),
        "launches": pins::launches(plan, span, names),
        "fireballs": fire::fireballs(plan, span, names).into_iter().filter(|f| !spreads.iter().any(|s| s.uid == f.uid)).collect::<Vec<_>>(),
        "draws": draws::for_life(rand, plan, span, draws_from),        "ballista_ticks": aim_ticks::for_life(aim, plan, span),
        "ballista_sends": aim_ticks::sends(aim, plan, span, names),
        "animals": a,
        "lookups": pins::lookups(plan, span, names),
        "despawns": pins::despawns(plan, span),
        "impacts": impacts,
        "bodies": bodies::bodies(plan, span, names),
        "fixed_grid": bodies::fixed_grid(plan, span, names),
        "game_lag": bodies::game_lag(plan, span, names),
        "inventory_ticks_by_user": by_user,
        "spawns": spawns,
        "hold_clock": true,
        "previous_lives": saved::previous_lives(g),
        "saved_despawns": saved::with_probed(saved::saved_despawns(plan, span, saved, names), &probed_despawns, span),
        "live_save": live_save,
        "start_health": wounds::start_health(g),
        "start_metabolism": wounds::start_metabolism(g),
        "wounded_before": wounds::wounded_before(g),
        "hostile_before": wounds::hostile_before(g, names),
        "npc_hits": hits,
        "merges": merges,
        "missions": missions::missions(plan, names),
        "vehicle_collisions": vehicles::collisions(plan, span, names),
        "mounts": vehicles::mounts(g, names),
        "vehicle_pushes": vehicles::pushes(g, names),
        "vehicle_tracks": vehicle_tracks::tracks(plan, span, names, (saved, &spawned_ids), &aim_ticks::unridden(aim, plan, span), &crate::snapshot_viewers::viewers(g.members.iter().map(|m| &m.plan.session))),
        "saved_fireballs": saved_fires,
        "fireball_spreads": spreads,
        "update_phases_by_user": crate::phases::by_user_of_group(g),
        "vehicle_deaths": crate::vehicle_deaths::deaths(plan, span, names),
        "contacts_phase": contacts.first().copied(),
        "npc_throws": throws,
        "npcs": npcs,
    });
    out["thrown_bodies"] = json!(bodies::thrown(plan, span, names));
    // json!'s recursion limit caps the literal's keys.
    let rest = [
        ("contacts_sends", json!(contacts)),
        ("draw_tags", json!(draws::tags_for_life(rand, plan, span, draws_from))),
        ("draw_tag_times", json!(draws::tag_times(rand, plan, span, draws_from, g.origin()))),
        ("team_ids", json!(teams::team_ids(plan, names))),
        ("team_updates_by_user", json!(team_updates)),
        ("team_runs_recorded", json!(team_runs.is_some())),
        ("greeting_runs", json!(crate::shop_runs::greetings(rand, g.origin()))),
        ("team_first_lifetimes", json!(teams::first_lifetimes(plan, span, names))),
        ("inventory_periods_by_user", json!(periods)),
        ("mission_sends_by_user", json!(mission_sends)),
        ("mission_at_once_by_user", json!(mission_at_once)),
        ("modifiers_unsent_users", json!(crate::modifier_sends::unsent_users(g, names))),
        ("enter_games_by_user", json!(crate::modifier_sends::enter_games(g))),
        ("hack_ticks", json!(crate::hack_ticks::hack_ticks(plan, names, g.origin()))),
        ("plant_ticks", json!(crate::plant_ticks::plant_ticks(plan, g.origin()))),
        ("presence_sends_by_user", json!(crate::presence_sends::by_user(g, names))),
        ("chicken_ticks", json!(crate::chicken_ticks::chicken_ticks(plan, g.origin()))),
        ("saved_wounds", json!(wounds::saved_wounds(g, names))),
        ("previous_life_stories", json!(saved::previous_life_stories(g, names))),
        ("window_closes", json!(saved::window_closes(plan, span, saved))),
        ("item_tracks", json!(crate::item_tracks::item_tracks(plan, span, names, saved))),
        ("group_invokes_by_user", json!(crate::group_invokes::by_user(g, names))),
        ("given_uids_by_user", json!(crate::give_uids::by_user(g, names))),
        ("group_switches_by_user", json!(crate::group_invokes::switches_by_user(g, names))),
    ];
    for (k, v) in rest {
        out[k] = v;
    }
    out["new_players"] = json!(new_players);
    out["hosted"] = json!(w.hosted);
    out["subscription_passes_by_user"] = json!(crate::sub_passes::by_user_of_group(g));
    let rest = crate::rest_pins::of_group(g);
    out["at_rest"] = rest["at_rest"].clone();
    out["rest_unproven"] = rest["rest_unproven"].clone();
    out["spawn_ids"] =json!(spawned.into_iter().map(|(_, a, id)| (a, id)).collect::<Vec<_>>());
    out["subfill_ids"] = json!(subfill_ids);
    out["net_prefabs"] = json!(net_prefabs);
    out["animals"]["eggs"] = json!(crate::eggs::eggs(plan, span, saved, names));
    out["warm_caches"] = json!(crate::warm_caches::warm_caches(&g.merged));
    let (view, missions) = crate::player_state::player_state(&g.merged);
    (out["player_view_angles"], out["player_missions"]) = (json!(view), json!(missions));
    out["player_points"] = json!(crate::player_state::points_of_interest(&g.merged, span.finish_loading, names));
    out["accepted_missions"] =json!(crate::player_state::accepted_missions(&g.merged));
    out["clan_last_seen"] = json!(crate::player_state::clan_last_seen(&g.merged, names));
    out
}

/// Each member joining inside the window: its `[Ready, FinishLoading]` on the pins' clock.
/// Each in-window join's `(Ready, FinishLoading, userid)` on the pins' clock.
fn joins(g: &Group) -> Vec<(f64, f64, u64)> {
    let o = g.origin();
    let inside = g.members.iter().filter(|m| !m.preconnected);
    inside.map(|m| (m.unix(m.plan.ready) - o, m.unix(m.life.finish_loading) - o, m.plan.session.userid)).collect()
}

/// A snapshot to a joiner inside its join is its join's (SnapshotQueue), not an update's delivery.
fn mark_join_snapshots(track: &mut [animals::Step], joins: &[(f64, f64, u64)]) {
    for s in track.iter_mut().filter(|s| s.viewer != 0) {
        s.join = joins.iter().any(|&(r, f, u)| u == s.viewer && s.t >= r && s.t <= f);
    }
}

/// First seen in a join's snapshot (a window's pins' clock starts before anyone joined): vanilla
/// had it in the world all along, so it starts posed there instead of hidden, and the joiner's
/// snapshot is no update of ours (world-paint's lamb).
fn start_at_join(start: &mut Option<animals::Step>, track: &mut Vec<animals::Step>, joins: &[(f64, f64, u64)]) {
    let joined = |s: &animals::Step| s.group.is_some() && joins.iter().any(|&(r, f, _)| s.t >= r && s.t <= f);
    if start.is_none() && track.first().is_some_and(joined) {
        *start = Some(track.remove(0));
    }
}

/// Animals and corpses vanilla's pinned bites and eats name that ours cannot have: in neither
/// the save nor any pin (fights no viewer saw: rsf_server::animal::bite skips them).
pub fn unseen(pins: &Value, saved: &HashSet<u64>) -> HashSet<u64> {
    let uids = |k: &Value| k.as_array().into_iter().flatten().filter_map(|p| p["uid"].as_u64()).collect::<Vec<_>>();
    let known: HashSet<u64> =
        [uids(&pins["world"]), uids(&pins["animals"]["pins"]), uids(&pins["npcs"])].concat().into_iter().collect();
    let bites = pins["animals"]["bites"].as_array().into_iter().flatten();
    bites
        .flat_map(|b| [b["attacker"].as_u64(), b["target"].as_u64()])
        .flatten()
        .filter(|&u| u != 0 && !saved.contains(&u) && !known.contains(&u))
        .collect()
}

/// `gone` without the uids vanilla's end save still holds: their `EntityDestroy` before the window
/// was a subscriber leave (a dead bot's held entities going into its backpack), not a kill.
pub fn spare_survivors(pins: &mut Value, end_save: &std::path::Path) {
    let Ok(end) = rsf_server::world::sav::load(end_save) else { return };
    let alive: HashSet<u64> = end.entities.iter().filter_map(|e| e.base_networkable.as_ref().map(|n| n.uid.0)).collect();
    if let Some(gone) = pins["gone"].as_array_mut() {
        gone.retain(|u| u.as_u64().is_none_or(|u| !alive.contains(&u)));
    }
}

/// Lowers each in-window pin's `at` to the earliest `at` of any later uid: vanilla gives uids in
/// spawn order, so a later uid's sighting bounds an earlier uid's spawn (first sight can lag it
/// by a minute, when no viewer was near, leaving its network group short in ours meanwhile).
pub fn bound_by_later_uids(world: &mut [Value]) {
    let mut order: Vec<usize> = (0..world.len()).filter(|&i| world[i]["at"].is_f64()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(world[i]["uid"].as_u64().unwrap_or(0)));
    let mut bound = f64::INFINITY;
    let mut lowered = 0;
    for i in order {
        let at = world[i]["at"].as_f64().unwrap_or(f64::INFINITY);
        if at > bound {
            world[i]["at"] = json!(bound);
            lowered += 1;
        }
        bound = bound.min(at);
    }
    tracing::info!("pins: {lowered} spawns moved up to a later uid's first sight");
}

/// The newest id of `pins` alive at the window's start: a boot pin's, or vanilla's last given.
pub fn alive_at_start(pins: &Value) -> u64 {
    let boot = pins["world"].as_array().into_iter().flatten().filter(|p| p["at"].is_null());
    boot.filter_map(|p| p["uid"].as_u64()).chain(pins["uid_base"].as_u64()).max().unwrap_or(0)
}

/// The pins file: `pins` with `clock_ticks`, compact (tens of MB, parsed back on every replay).
pub fn to_string(pins: &Value, clock_ticks: &crate::clock_ticks::ClockTicks) -> Result<String, String> {
    #[derive(serde::Serialize)]
    struct File<'a> {
        clock_ticks: &'a crate::clock_ticks::ClockTicks<'a>,
        #[serde(flatten)]
        rest: &'a Value,
    }
    serde_json::to_string(&File { clock_ticks, rest: pins }).map_err(|e| e.to_string())
}
