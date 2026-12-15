//! A replayed window's players' `UpdateNetworkGroup` invokes vanilla had pending at their join
//! (`rsf.pins` `group_invokes_by_user`, tools/replay group_invokes.rs): the save keeps no invokes.
//! And when each invoke ran (`group_switches_by_user`): its frame is vanilla's frame timing, so
//! the invoke fires before or after the player's update of that frame (vehicles-ramupdate user 5:
//! vanilla +5.019 s after the teleport, past the 19.031 update; ours +5.000, before it, and the
//! limited pass chain ran one update early).

use bevy_ecs::prelude::*;

use super::player::Player;
use super::network::PendingGroupUpdate;
use crate::gather::pins::SpawnPins;
use crate::sim::SimTime;

/// A pinned switch this close (s) to ours' due time is that invoke's run.
pub const GUARD: f32 = 0.05;
/// Half the invoke's delay: a switch later than this belongs to the next 5 s invoke.
const LATE: f32 = super::network::GROUP_UPDATE_DELAY / 2.0;

/// Whether `e`'s invoke due at `at` (sim s) runs now: at the pinned switch within [`GUARD`] of
/// `at` (or late: [`pinned_switch`]; the pin is used up), else at `at`.
pub fn invoke_due(world: &mut World, e: Entity, at: f32) -> bool {
    let now = world.resource::<SimTime>().seconds();
    let Some((userid, k, t)) = pinned_switch(world, e, at) else { return now >= at };
    if now < t {
        return false;
    }
    if let Some(v) = world.resource_mut::<SpawnPins>().group_switches.get_mut(&userid) {
        v.remove(k);
    }
    tracing::debug!("group switch pin: user {userid} invoke due {at:.3} ran at pinned {t:.3}");
    true
}

/// The pinned switch nearest `at` within [`GUARD`], as (userid, index, sim s less the send lag).
/// Without `tt` records (no `frame_origin`) vanilla's `Time.time` lag can't be warped out, and it
/// only ever lags wall stamps, so a late switch up to [`LATE`] past `at` is this invoke's run.
/// Gotcha: not before the session finished loading (offline, asleep, receiving the snapshot):
/// switches then aren't pinned, so a later pin is another switch's (netvis-reconnect user 1).
fn pinned_switch(world: &World, e: Entity, at: f32) -> Option<(u64, usize, f32)> {
    let player = world.get::<Player>(e)?;
    let userid = player.userid;
    let offset = f64::from(world.resource::<SimTime>().seconds()) - crate::populate::pinned::clock(world)?;
    let pins = world.get_resource::<SpawnPins>()?;
    let loading = player.owner.is_none() || player.has(super::player::flags::SLEEPING) || player.has(super::player::flags::RECEIVING_SNAPSHOT);
    let late = if pins.clocks.frame_origin.is_some() || loading { GUARD } else { LATE };
    let pins = pins.group_switches.get(&userid)?;
    let lag = crate::populate::pinned::SEND_LAG;
    pins.iter()
        .enumerate()
        .map(|(k, &t)| (k, (t + offset) as f32 - lag))
        .filter(|&(_, t)| t - at > -GUARD && t - at < late)
        .min_by(|a, b| (a.1 - at).abs().total_cmp(&(b.1 - at).abs()))
        .map(|(k, t)| (userid, k, t))
}

/// At the window start (`populate::pinned::start_clock`): each group's member order as vanilla's
/// tap recorded it (`clock_ticks.group_order`, tap GroupOrderTap). A live save's order is
/// pre-window join/swap-remove history the .sav does not keep. Recorded ids ours lacks are skipped,
/// unless [`match_aside`] finds ours' holder.
pub fn seed_order(world: &mut World) {
    let Some((order, members)) = world.get_resource::<SpawnPins>().map(|p| (p.clocks.group_order.clone(), p.clocks.group_members.clone())) else { return };
    if order.is_empty() {
        return;
    }
    let mut keys: Vec<(u32, Vec<super::NetId>)> = order
        .iter()
        .filter_map(|(g, ids)| Some((g.parse().ok()?, ids.iter().map(|&i| super::NetId(i)).collect())))
        .collect();
    keys.sort_unstable_by_key(|(g, _)| *g);
    let (mut matched, mut unmatched) = (0, 0);
    for (g, ids) in &mut keys {
        if let Some(m) = members.get(&g.to_string()) {
            let (a, b) = match_aside(world, *g, ids, m);
            matched += a;
            unmatched += b;
        }
    }
    let mut groups = world.resource_mut::<super::groups::Groups>();
    let (mut absent, mut rest) = (0, groups.ids().filter(|g| keys.binary_search_by_key(g, |(k, _)| *k).is_err()).map(|g| groups.members(g).len()).sum::<usize>());
    for (g, ids) in &keys {
        let (a, r) = groups.seed_order(*g, ids);
        absent += a;
        rest += r;
    }
    tracing::info!(
        "group order pin: {} groups seeded; {matched} aside members matched by prefab+position ({unmatched} aside unmatched), {absent} recorded members absent in ours (skipped), {rest} of ours unrecorded (kept after)",
        order.len()
    );
}

/// A live save's boot children (`children::restored`: map markers, crate markers) hold aside ids:
/// each recorded id of `group` ours lacks is replaced by ours' unrecorded aside member of the same
/// prefab and world position bits, one-to-one only. Returns (matched, ours' aside members left unmatched).
fn match_aside(world: &World, group: u32, ids: &mut [super::NetId], members: &[[u32; 4]]) -> (usize, usize) {
    let index = &world.resource::<super::NetIndex>().0;
    let recorded: std::collections::HashSet<super::NetId> = ids.iter().copied().collect();
    let key = |id: super::NetId| -> Option<[u32; 4]> {
        let e = *index.get(&id)?;
        let (n, t) = (world.get::<super::Networkable>(e)?, world.get::<super::Transform>(e)?);
        Some([n.prefab_id, t.position.x.to_bits(), t.position.y.to_bits(), t.position.z.to_bits()])
    };
    let mut ours: std::collections::HashMap<[u32; 4], Vec<super::NetId>> = std::collections::HashMap::new();
    for &id in world.resource::<super::groups::Groups>().members(group) {
        if id.0 > super::NetIds::ASIDE && !recorded.contains(&id) {
            if let Some(k) = key(id) {
                ours.entry(k).or_default().push(id);
            }
        }
    }
    let total: usize = ours.values().map(Vec::len).sum();
    if total == 0 || members.len() != ids.len() {
        return (0, total);
    }
    let mut theirs: std::collections::HashMap<[u32; 4], Vec<usize>> = std::collections::HashMap::new();
    for (i, &id) in ids.iter().enumerate() {
        if !index.contains_key(&id) {
            theirs.entry(members[i]).or_default().push(i);
        }
    }
    let mut matched = 0;
    for (k, slots) in &theirs {
        if let (&[i], Some(&[o])) = (&slots[..], ours.get(k).map(Vec::as_slice)) {
            ids[i] = o;
            matched += 1;
        }
    }
    (matched, total - matched)
}

/// From its pinned join on, a pinned player in game gets its pending invoke: queued before any of
/// ours (`isCallingUpdateNetworkGroup` blocked those), so the earlier run stands. Gotcha: not
/// before the join; a user's earlier session in the window owns the same player
/// (turret-hostile-s7: seeded at the start, its `calling` blocked every move's schedule).
pub fn seed(world: &mut World) {
    let Some(clock) = crate::populate::pinned::clock(world) else { return };
    if world.get_resource::<SpawnPins>().is_none_or(|p| p.group_invokes.is_empty()) {
        return;
    }
    let offset = f64::from(world.resource::<SimTime>().seconds()) - clock;
    let players: Vec<(Entity, u64, bool)> =
        super::net_cached::with_query::<(Entity, &Player), (), _>(world, |q, w| q.iter(w).map(|(e, p)| (e, p.userid, p.owner.is_some())).collect());
    for (e, userid, owned) in players {
        let mut pins = world.resource_mut::<SpawnPins>();
        let Some(sessions) = pins.group_invokes.get_mut(&userid) else { continue };
        // A run before its join (tools/replay `loading_switch`) was pending on the offline sleeper.
        let Some(&[_, t]) = sessions.first().filter(|p| if owned { p[0] <= clock } else { p[1] < p[0] }) else { continue };
        sessions.remove(0);
        let at = (t + offset) as f32;
        let mut ent = world.entity_mut(e);
        match ent.get_mut::<PendingGroupUpdate>() {
            Some(mut p) => p.at = Some(p.at.map_or(at, |a| a.min(at))),
            None => {
                ent.insert(PendingGroupUpdate { at: Some(at), calling: true });
            }
        }
    }
}
