//! `rsf.pins` for several replayed players in one server. Vanilla state everyone shares — its
//! runtime world, effects, animals, fireballs, bodies and the `Random` draws — is read once off the
//! whole capture (`Group::merged`) on the pins' clock; what one player's actions rolled (gives,
//! consumes, its InventoryUpdate runs, the bites it took) per member, moved onto that clock and
//! merged in vanilla's order. See docs/net/REPLAY.md § Several sessions.

use std::collections::{BTreeMap, HashSet};

use capdiff::names::Names;
use serde_json::{Value, json};

use crate::group::{Group, Member};
use crate::{
    animals, bodies, draws, fire, impacts, merges, missions, npc_hits, npcs, pins, saved, teams, ticks,
    vehicle_tracks, vehicles, world, wounds,
};

/// Seconds after `m`'s life start → seconds on the pins' clock.
fn shift(g: &Group, m: &Member) -> f64 {
    m.unix(m.life.finish_loading) - g.origin()
}

/// `live_save`: the `.sav` was copied from the running vanilla server at the window's start.
pub fn build(g: &Group, saved: &HashSet<u64>, rand: &[draws::Rec], names: &Names, live_save: bool) -> Value {
    let (plan, span) = (&g.merged, &g.span);
    let w = world::runtime_world(plan, span, saved, names);
    let mut gives = Vec::new();
    let mut consumes = Vec::new();
    let mut by_user: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    let mut spawns: BTreeMap<String, Vec<[f32; 4]>> = BTreeMap::new();
    let mut a = animals::animals(plan, span, names);
    let mut team_updates: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for m in &g.members {
        let sends = teams::team_updates(g, m, names);
        team_updates.entry(m.plan.session.userid.to_string()).or_default().extend(sends);
        let at = |t: f64| m.unix(t);
        gives.extend(pins::gives_at(&m.plan, &m.life, names).into_iter().map(|(t, x)| (at(t), x)));
        consumes.extend(pins::consumes_at(&m.plan, &m.life, names).into_iter().map(|(t, x)| (at(t), x)));
        let d = shift(g, m);
        let user = m.plan.session.userid;
        let ticks = ticks::inventory_ticks(&m.plan, &m.life, names).into_iter().map(|t| t + d);
        by_user.entry(user.to_string()).or_default().extend(ticks);
        spawns.entry(user.to_string()).or_default().extend(&m.spawns);
        let own = animals::animals(&m.plan, &m.life, names).bites.into_iter().filter(|b| b.target == 0);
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
    json!({
        "spots": pins::bonus_spots(plan, span, names),
        "world": w.world,
        "gone": w.gone,
        "gives": gives.into_iter().map(|x| x.1).collect::<Vec<_>>(),
        "consumes": consumes.into_iter().map(|x| x.1).collect::<Vec<_>>(),
        "launches": pins::launches(plan, span, names),
        "fireballs": fire::fireballs(plan, span, names),
        "draws": draws::for_life(rand, plan, span),
        "animals": a,
        "lookups": pins::lookups(plan, span, names),
        "despawns": pins::despawns(plan, span),
        "impacts": impacts,
        "bodies": bodies::bodies(plan, span, names),
        "fixed_grid": bodies::fixed_grid(plan, span, names),
        "inventory_ticks_by_user": by_user,
        "spawns": spawns,
        "hold_clock": true,
        "previous_lives": saved::previous_lives(g),
        "saved_despawns": saved::saved_despawns(plan, span, saved, names),
        "live_save": live_save,
        "start_health": wounds::start_health(g),
        "wounded_before": wounds::wounded_before(g),
        "npc_hits": hits,
        "merges": merges,
        "missions": missions::missions(plan, names),
        "vehicle_collisions": vehicles::collisions(plan, span, names),
        "mounts": vehicles::mounts(g),
        "vehicle_pushes": vehicles::pushes(g, names),
        "vehicle_tracks": vehicle_tracks::tracks(plan, span, names, saved),
        "saved_fireballs": saved_fires,
        "fireball_spreads": spreads,
        "update_phases_by_user": crate::phases::by_user_of_group(g),
        "npcs": npcs::npcs(plan, span, saved, names),
        "vehicle_deaths": crate::vehicle_deaths::deaths(plan, span, names),
        "contacts_phase": missions::contacts_send(plan, names).map(|t| t - g.origin()),
        "team_updates_by_user": team_updates.into_iter().map(|(u, mut v)| {
            v.sort_by(f64::total_cmp);
            (u, v)
        }).collect::<BTreeMap<_, _>>(),
        "clans": teams::clans(g, names),
    })
}
